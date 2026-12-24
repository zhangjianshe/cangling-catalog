use std::collections::HashMap;

use catalog_core::{
    AvailabilityStatus, CatalogError, CatalogSearchFilter, CatalogSearchHit, ConsoleUser,
    Constellation, CreateModelDatasetRequest, DailyIngestStatRow, DatasetAccessTokenView,
    DatasetActivityLog, DatasetCollaborator, DatasetMosaicSceneEntry, GeometryGranularity,
    ImageryAsset, ImageryItem, ImageryOffering, IngestJob, IngestJobQueueSummary, IngestJobStatus,
    IngestStatsResponse, ModelDataset, ModelDatasetManifest, ModelDatasetManifestItem, RasterMeta,
    Satellite, SatelliteTleRecord, SensorType, StorageBackendKind, UpdateModelDatasetRequest,
    UserDirectoryEntry, UserIssuedDatasetTokenView, UserPersonalTokenView, UserProfileView,
    hex_encode,
};
use catalog_geo::NormalizedFootprint;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Connection as _, PgPool, Postgres, QueryBuilder, Row, postgres::PgPoolOptions};
use uuid::Uuid;

/// PostGIS 元数据与时空索引仓储层。
/// 查询严格遵守 AGENTS.md 性能红线：
/// - 尽可能携带 `acquisition_time` 条件触发声明式范围分区裁剪；
/// - `WHERE` 中仅使用 `ST_Intersects(i.footprint, ...)` 命中 GiST 索引；
/// - 仅在 `SELECT` 投影阶段对命中集转 `::geography` 计算真实椭球交集面积。
#[derive(Debug, Clone)]
pub struct CatalogRepository {
    pool: PgPool,
}

impl CatalogRepository {
    pub async fn connect(database_url: &str, max_connections: u32) -> Result<Self, CatalogError> {
        let pool = PgPoolOptions::new()
            .max_connections(max_connections.max(2))
            .connect(database_url)
            .await
            .map_err(|e| CatalogError::Internal(format!("连接 PostGIS 数据库失败: {e}")))?;
        Ok(Self { pool })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// 执行 `migrations/` 下的版本化 SQL 迁移（统一使用 `cc_schema_migrations` 记录表与专属咨询锁，避免多服务共库冲突；
    /// 若检测到旧版无前缀 `cangling-catalog` 存量表，先在单事务内无损原地重命名为 `cc_*`）。
    pub async fn migrate(&self) -> Result<(), CatalogError> {
        const CC_MIGRATE_LOCK_ID: i64 = 0x6363_6361_7461_6c67; // "cccatalg"

        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|e| CatalogError::Internal(format!("获取数据库迁移连接失败: {e}")))?;

        sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(CC_MIGRATE_LOCK_ID)
            .execute(&mut *conn)
            .await
            .map_err(|e| CatalogError::Internal(format!("获取数据库迁移咨询锁失败: {e}")))?;

        let res = Self::run_cc_migrations_locked(&mut conn).await;

        let _ = sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(CC_MIGRATE_LOCK_ID)
            .execute(&mut *conn)
            .await;

        res
    }

    async fn run_cc_migrations_locked(
        conn: &mut sqlx::pool::PoolConnection<Postgres>,
    ) -> Result<(), CatalogError> {
        let migrator = sqlx::migrate!("../../migrations");

        sqlx::query(
            "CREATE TABLE IF NOT EXISTS cc_schema_migrations (
                version        BIGINT PRIMARY KEY,
                description    TEXT NOT NULL,
                installed_on   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                success        BOOLEAN NOT NULL,
                checksum       BYTEA NOT NULL,
                execution_time BIGINT NOT NULL
            )",
        )
        .execute(&mut **conn)
        .await
        .map_err(|e| CatalogError::Internal(format!("初始化 cc_schema_migrations 表失败: {e}")))?;

        Self::upgrade_legacy_unprefixed_schema_if_present(conn, &migrator).await?;

        let applied_rows = sqlx::query(
            "SELECT version, checksum, success FROM cc_schema_migrations ORDER BY version ASC",
        )
        .fetch_all(&mut **conn)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取 cc_schema_migrations 失败: {e}")))?;

        let mut applied: HashMap<i64, Vec<u8>> = HashMap::with_capacity(applied_rows.len());
        for r in applied_rows {
            let ver: i64 = r.get("version");
            let ok: bool = r.get("success");
            if !ok {
                return Err(CatalogError::Internal(format!(
                    "检测到未成功的数据库迁移记录 version={ver}，请排查后重试"
                )));
            }
            let cs: Vec<u8> = r.get("checksum");
            applied.insert(ver, cs);
        }

        for m in migrator.iter() {
            if m.migration_type.is_down_migration() {
                continue;
            }
            if let Some(existing_cs) = applied.get(&m.version) {
                if existing_cs.as_slice() != m.checksum.as_ref() {
                    return Err(CatalogError::Internal(format!(
                        "数据库迁移版本 {} ({}) 校验和不一致，请勿篡改已执行迁移脚本",
                        m.version, m.description
                    )));
                }
                continue;
            }

            let started = std::time::Instant::now();
            let mut tx = conn.begin().await.map_err(|e| {
                CatalogError::Internal(format!("开启迁移版本 {} 事务失败: {e}", m.version))
            })?;

            sqlx::raw_sql(&m.sql).execute(&mut *tx).await.map_err(|e| {
                CatalogError::Internal(format!(
                    "执行迁移版本 {} ({}) 失败: {e}",
                    m.version, m.description
                ))
            })?;

            let elapsed_ns = started.elapsed().as_nanos().min(i64::MAX as u128) as i64;
            sqlx::query(
                "INSERT INTO cc_schema_migrations (
                    version, description, installed_on, success, checksum, execution_time
                 ) VALUES ($1, $2, NOW(), TRUE, $3, $4)",
            )
            .bind(m.version)
            .bind(m.description.as_ref())
            .bind(m.checksum.as_ref())
            .bind(elapsed_ns)
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                CatalogError::Internal(format!(
                    "记录迁移版本 {} 至 cc_schema_migrations 失败: {e}",
                    m.version
                ))
            })?;

            tx.commit().await.map_err(|e| {
                CatalogError::Internal(format!("提交迁移版本 {} 事务失败: {e}", m.version))
            })?;
        }

        Ok(())
    }

    async fn upgrade_legacy_unprefixed_schema_if_present(
        conn: &mut sqlx::pool::PoolConnection<Postgres>,
        migrator: &sqlx::migrate::Migrator,
    ) -> Result<(), CatalogError> {
        let probe = sqlx::query(
            "SELECT
                EXISTS (SELECT 1 FROM pg_tables WHERE schemaname = current_schema() AND tablename = 'cc_imagery_items') AS has_cc_items,
                EXISTS (SELECT 1 FROM pg_tables WHERE schemaname = current_schema() AND tablename = 'imagery_items') AS has_legacy_items,
                EXISTS (SELECT 1 FROM pg_tables WHERE schemaname = current_schema() AND tablename = 'imagery_assets') AS has_legacy_assets,
                EXISTS (SELECT 1 FROM pg_tables WHERE schemaname = current_schema() AND tablename = '_sqlx_migrations') AS has_legacy_sqlx",
        )
        .fetch_one(&mut **conn)
        .await
        .map_err(|e| CatalogError::Internal(format!("检测存量数据库表结构失败: {e}")))?;

        let has_cc_items: bool = probe.get("has_cc_items");
        let has_legacy_items: bool = probe.get("has_legacy_items");
        let has_legacy_assets: bool = probe.get("has_legacy_assets");
        let has_legacy_sqlx: bool = probe.get("has_legacy_sqlx");

        if has_cc_items || !has_legacy_items || !has_legacy_assets {
            return Ok(());
        }

        const LEGACY_TO_CC_TABLES: &[(&str, &str)] = &[
            ("constellations", "cc_constellations"),
            ("satellites", "cc_satellites"),
            ("imagery_items", "cc_imagery_items"),
            ("imagery_items_pre2020", "cc_imagery_items_pre2020"),
            ("imagery_items_2020", "cc_imagery_items_2020"),
            ("imagery_items_2021", "cc_imagery_items_2021"),
            ("imagery_items_2022", "cc_imagery_items_2022"),
            ("imagery_items_2023", "cc_imagery_items_2023"),
            ("imagery_items_2024", "cc_imagery_items_2024"),
            ("imagery_items_2025", "cc_imagery_items_2025"),
            ("imagery_items_2026", "cc_imagery_items_2026"),
            ("imagery_items_2027", "cc_imagery_items_2027"),
            ("imagery_items_default", "cc_imagery_items_default"),
            ("imagery_assets", "cc_imagery_assets"),
            ("imagery_offerings", "cc_imagery_offerings"),
            ("ingest_jobs", "cc_ingest_jobs"),
            ("model_datasets", "cc_model_datasets"),
            ("model_dataset_items", "cc_model_dataset_items"),
            ("admin_users", "cc_admin_users"),
            ("admin_sessions", "cc_admin_sessions"),
            ("catalog_system_settings", "cc_system_settings"),
            ("dataset_collaborators", "cc_dataset_collaborators"),
            ("dataset_access_tokens", "cc_dataset_access_tokens"),
            ("user_access_tokens", "cc_user_access_tokens"),
            ("dataset_activity_logs", "cc_dataset_activity_logs"),
        ];

        let mut tx = conn
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启存量表前缀升级事务失败: {e}")))?;

        for (old_tbl, new_tbl) in LEGACY_TO_CC_TABLES {
            let exists_row = sqlx::query(
                "SELECT
                    EXISTS (SELECT 1 FROM pg_tables WHERE schemaname = current_schema() AND tablename = $1) AS has_old,
                    EXISTS (SELECT 1 FROM pg_tables WHERE schemaname = current_schema() AND tablename = $2) AS has_new",
            )
            .bind(*old_tbl)
            .bind(*new_tbl)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("检查存量表 {old_tbl} 失败: {e}")))?;

            let has_old: bool = exists_row.get("has_old");
            let has_new: bool = exists_row.get("has_new");
            if has_old && !has_new {
                let ddl = format!("ALTER TABLE {old_tbl} RENAME TO {new_tbl}");
                sqlx::query(&ddl).execute(&mut *tx).await.map_err(|e| {
                    CatalogError::Internal(format!("重命名存量表 {old_tbl} -> {new_tbl} 失败: {e}"))
                })?;
            }
        }

        // 重命名归属 cc_* 表上的历史 idx_* 索引为 idx_cc_*
        let legacy_idx_rows = sqlx::query(
            "SELECT indexname
             FROM pg_indexes
             WHERE schemaname = current_schema()
               AND tablename LIKE 'cc_%'
               AND indexname LIKE 'idx_%'
               AND indexname NOT LIKE 'idx_cc_%'",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询存量索引列表失败: {e}")))?;

        for r in legacy_idx_rows {
            let old_idx: String = r.get("indexname");
            if let Some(rest) = old_idx.strip_prefix("idx_")
                && old_idx
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                let new_idx = format!("idx_cc_{rest}");
                let ddl = format!("ALTER INDEX IF EXISTS {old_idx} RENAME TO {new_idx}");
                let _ = sqlx::query(&ddl).execute(&mut *tx).await;
            }
        }

        // 重命名显式命名的检查约束以对齐新迁移脚本
        const LEGACY_CONSTRAINTS: &[(&str, &str, &str)] = &[
            (
                "cc_ingest_jobs",
                "ingest_jobs_source_kind_check",
                "cc_ingest_jobs_source_kind_check",
            ),
            (
                "cc_ingest_jobs",
                "ingest_jobs_status_check",
                "cc_ingest_jobs_status_check",
            ),
            (
                "cc_admin_users",
                "admin_users_role_check",
                "cc_admin_users_role_check",
            ),
            (
                "cc_admin_users",
                "admin_users_auth_source_check",
                "cc_admin_users_auth_source_check",
            ),
        ];
        for (tbl, old_c, new_c) in LEGACY_CONSTRAINTS {
            let has_c: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1
                    FROM pg_constraint c
                    JOIN pg_class t ON t.oid = c.conrelid
                    JOIN pg_namespace n ON n.oid = t.relnamespace
                    WHERE n.nspname = current_schema()
                      AND t.relname = $1
                      AND c.conname = $2
                )",
            )
            .bind(*tbl)
            .bind(*old_c)
            .fetch_one(&mut *tx)
            .await
            .unwrap_or(false);
            if has_c {
                let ddl = format!("ALTER TABLE {tbl} RENAME CONSTRAINT {old_c} TO {new_c}");
                let _ = sqlx::query(&ddl).execute(&mut *tx).await;
            }
        }

        if has_legacy_sqlx {
            let known: HashMap<(i64, String), &[u8]> = migrator
                .iter()
                .filter(|m| !m.migration_type.is_down_migration())
                .map(|m| ((m.version, m.description.to_string()), m.checksum.as_ref()))
                .collect();

            let legacy_migs = sqlx::query(
                "SELECT version, description, installed_on, execution_time, success
                 FROM _sqlx_migrations
                 ORDER BY version ASC",
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("读取历史 _sqlx_migrations 失败: {e}")))?;

            let mut all_ours = true;
            for r in &legacy_migs {
                let ver: i64 = r.get("version");
                let desc: String = r.get("description");
                let ok: bool = r.get("success");
                let inst_on: DateTime<Utc> = r.get("installed_on");
                let exec_time: i64 = r.get("execution_time");

                if let Some(new_cs) = known.get(&(ver, desc.clone())) {
                    if ok {
                        sqlx::query(
                            "INSERT INTO cc_schema_migrations (
                                version, description, installed_on, success, checksum, execution_time
                             ) VALUES ($1, $2, $3, TRUE, $4, $5)
                             ON CONFLICT (version) DO NOTHING",
                        )
                        .bind(ver)
                        .bind(&desc)
                        .bind(inst_on)
                        .bind(*new_cs)
                        .bind(exec_time)
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| {
                            CatalogError::Internal(format!(
                                "同步历史迁移记录 version={ver} 失败: {e}"
                            ))
                        })?;
                    }
                } else {
                    all_ours = false;
                }
            }

            if all_ours {
                sqlx::query("DROP TABLE _sqlx_migrations")
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| {
                        CatalogError::Internal(format!("清理旧 _sqlx_migrations 表失败: {e}"))
                    })?;
            }
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交存量表 cc_ 前缀升级事务失败: {e}")))?;

        Ok(())
    }

    pub async fn ping(&self) -> Result<(), CatalogError> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .map(|_| ())
            .map_err(|e| CatalogError::Internal(format!("数据库健康检查失败: {e}")))
    }

    pub async fn list_constellations(&self) -> Result<Vec<Constellation>, CatalogError> {
        let rows = sqlx::query(
            "SELECT code, name, operator, is_commercial, description
             FROM cc_constellations
             ORDER BY is_commercial DESC, code ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询星座字典失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| Constellation {
                code: r.get("code"),
                name: r.get("name"),
                operator: r.get("operator"),
                is_commercial: r.get("is_commercial"),
                description: r.get("description"),
            })
            .collect())
    }

    pub async fn list_satellites(&self) -> Result<Vec<Satellite>, CatalogError> {
        let rows = sqlx::query(
            "SELECT satellite_id, constellation, norad_id, sensor_type,
                    native_gsd_m::float8 AS native_gsd_m,
                    swath_width_km::float8 AS swath_width_km,
                    bands_spec, status, tle_epoch
             FROM cc_satellites
             ORDER BY constellation ASC, satellite_id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询卫星字典失败: {e}")))?;

        rows.into_iter()
            .map(|r| {
                let st_raw: String = r.get("sensor_type");
                Ok(Satellite {
                    satellite_id: r.get("satellite_id"),
                    constellation: r.get("constellation"),
                    norad_id: r.get("norad_id"),
                    sensor_type: SensorType::parse_db(&st_raw)?,
                    native_gsd_m: r.get("native_gsd_m"),
                    swath_width_km: r.get("swath_width_km"),
                    bands_spec: r.get("bands_spec"),
                    status: r.get("status"),
                    tle_epoch: r.get("tle_epoch"),
                })
            })
            .collect()
    }

    /// 核心时空与多模态属性组合检索（支持 AOI 真实椭球交集覆盖率计算）。
    pub async fn search_items(
        &self,
        filter: &CatalogSearchFilter,
    ) -> Result<Vec<CatalogSearchHit>, CatalogError> {
        // 将 bbox 或 intersects 归一化为合法 WGS84 GeoJSON 字符串（含跨反子午线切分保护）
        let target_geojson: Option<String> = if let Some(geom) = &filter.intersects {
            let norm = NormalizedFootprint::from_geojson(geom)?;
            Some(norm.to_geojson().to_string())
        } else if let Some([west, south, east, north]) = filter.bbox {
            let ring = vec![
                [west, south],
                [east, south],
                [east, north],
                [west, north],
                [west, south],
            ];
            let norm = NormalizedFootprint::from_exterior_ring(ring)?;
            Some(norm.to_geojson().to_string())
        } else {
            None
        };

        let mut qb: QueryBuilder<Postgres> = QueryBuilder::new("");
        if let Some(ref geojson) = target_geojson {
            qb.push(
                "WITH target AS (
                    SELECT
                        ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON(",
            );
            qb.push_bind(geojson.clone());
            qb.push(
                "), 4326)) AS geom,
                        ST_Area(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON(",
            );
            qb.push_bind(geojson.clone());
            qb.push(
                "), 4326))::geography) / 1e6 AS aoi_area_km2
                ) ",
            );
        }

        qb.push(
            "SELECT
                i.id, i.stac_id, i.canonical_hash, i.satellite_id, i.constellation,
                i.sensor_type, i.parent_strip_id, i.geometry_granularity, i.product_level,
                i.acquisition_time, i.start_datetime, i.end_datetime,
                ST_AsGeoJSON(i.footprint)::jsonb AS footprint_geojson,
                i.bbox,
                i.area_km2::float8 AS area_km2,
                i.gsd::float8 AS gsd,
                i.cloud_cover::float8 AS cloud_cover,
                i.off_nadir::float8 AS off_nadir,
                i.sun_elevation::float8 AS sun_elevation,
                i.incidence_angle::float8 AS incidence_angle,
                i.properties, i.availability_status, i.has_quicklook, i.is_visible,
                i.created_at, i.updated_at",
        );

        if target_geojson.is_some() {
            qb.push(
                ", ROUND((ST_Area(ST_Intersection(i.footprint, t.geom)::geography) / 1e6)::numeric, 2)::float8 AS overlap_area_km2,
                   ROUND(((ST_Area(ST_Intersection(i.footprint, t.geom)::geography) / 1e6) / NULLIF(t.aoi_area_km2, 0) * 100.0)::numeric, 2)::float8 AS aoi_coverage_pct
                 FROM cc_imagery_items i CROSS JOIN target t",
            );
        } else {
            qb.push(
                ", NULL::float8 AS overlap_area_km2, NULL::float8 AS aoi_coverage_pct
                 FROM cc_imagery_items i",
            );
        }

        qb.push(" WHERE i.is_visible = TRUE");

        if let Some(start) = filter.start_datetime {
            qb.push(" AND i.acquisition_time >= ");
            qb.push_bind(start);
        }
        if let Some(end) = filter.end_datetime {
            qb.push(" AND i.acquisition_time <= ");
            qb.push_bind(end);
        }
        if let Some(st) = filter.sensor_type {
            qb.push(" AND i.sensor_type = ");
            qb.push_bind(st.as_db_str());
        }
        if let Some(ref c) = filter.constellation {
            qb.push(" AND i.constellation = ");
            qb.push_bind(c.trim().to_ascii_uppercase());
        }
        if let Some(ref sat) = filter.satellite_id {
            qb.push(" AND i.satellite_id = ");
            qb.push_bind(sat.trim().to_ascii_uppercase());
        }
        if let Some(max_gsd) = filter.max_gsd {
            qb.push(" AND i.gsd <= ");
            qb.push_bind(max_gsd);
        }
        if let Some(max_cc) = filter.max_cloud_cover {
            qb.push(" AND (i.cloud_cover IS NULL OR i.cloud_cover <= ");
            qb.push_bind(max_cc);
            qb.push(")");
        }
        if let Some(status) = filter.availability_status {
            qb.push(" AND i.availability_status = ");
            qb.push_bind(status.as_db_str());
        }
        if target_geojson.is_some() {
            // 严禁对 i.footprint 包裹转换函数，确保直接命中 GiST 空间索引
            qb.push(" AND ST_Intersects(i.footprint, t.geom)");
            qb.push(" ORDER BY aoi_coverage_pct DESC NULLS LAST, i.acquisition_time DESC");
        } else {
            qb.push(" ORDER BY i.acquisition_time DESC");
        }

        qb.push(" LIMIT ");
        qb.push_bind(i64::from(filter.clamped_limit()));

        let rows = qb
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("执行时空编目检索失败: {e}")))?;

        rows.into_iter().map(map_search_hit_row).collect()
    }

    pub async fn get_item(&self, id_or_stac: &str) -> Result<Option<ImageryItem>, CatalogError> {
        let parsed_uuid = Uuid::parse_str(id_or_stac).ok();
        let row = if let Some(uuid) = parsed_uuid {
            sqlx::query(
                "SELECT
                    i.id, i.stac_id, i.canonical_hash, i.satellite_id, i.constellation,
                    i.sensor_type, i.parent_strip_id, i.geometry_granularity, i.product_level,
                    i.acquisition_time, i.start_datetime, i.end_datetime,
                    ST_AsGeoJSON(i.footprint)::jsonb AS footprint_geojson,
                    i.bbox, i.area_km2::float8 AS area_km2, i.gsd::float8 AS gsd,
                    i.cloud_cover::float8 AS cloud_cover, i.off_nadir::float8 AS off_nadir,
                    i.sun_elevation::float8 AS sun_elevation, i.incidence_angle::float8 AS incidence_angle,
                    i.properties, i.availability_status, i.has_quicklook, i.is_visible,
                    i.created_at, i.updated_at
                 FROM cc_imagery_items i
                 WHERE i.id = $1
                 LIMIT 1",
            )
            .bind(uuid)
            .fetch_optional(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT
                    i.id, i.stac_id, i.canonical_hash, i.satellite_id, i.constellation,
                    i.sensor_type, i.parent_strip_id, i.geometry_granularity, i.product_level,
                    i.acquisition_time, i.start_datetime, i.end_datetime,
                    ST_AsGeoJSON(i.footprint)::jsonb AS footprint_geojson,
                    i.bbox, i.area_km2::float8 AS area_km2, i.gsd::float8 AS gsd,
                    i.cloud_cover::float8 AS cloud_cover, i.off_nadir::float8 AS off_nadir,
                    i.sun_elevation::float8 AS sun_elevation, i.incidence_angle::float8 AS incidence_angle,
                    i.properties, i.availability_status, i.has_quicklook, i.is_visible,
                    i.created_at, i.updated_at
                 FROM cc_imagery_items i
                 WHERE i.stac_id = $1
                 LIMIT 1",
            )
            .bind(id_or_stac)
            .fetch_optional(&self.pool)
            .await
        }
        .map_err(|e| CatalogError::Internal(format!("查询单景元数据失败: {e}")))?;

        row.map(map_imagery_item_row).transpose()
    }

    pub async fn list_assets(&self, item_id: Uuid) -> Result<Vec<ImageryAsset>, CatalogError> {
        let rows = sqlx::query(
            "SELECT asset_id, item_id, item_acq_time, asset_key, asset_role,
                    storage_backend, href, mime_type, file_size_bytes,
                    checksum_sha256, raster_meta, extra_metadata
             FROM cc_imagery_assets
             WHERE item_id = $1
             ORDER BY asset_key ASC",
        )
        .bind(item_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询影像挂载资产失败: {e}")))?;

        rows.into_iter()
            .map(|r| {
                let backend_str: String = r.get("storage_backend");
                let storage_backend = match backend_str.as_str() {
                    "POSIX_SHARED" => StorageBackendKind::PosixShared,
                    "S3_INTERNAL" => StorageBackendKind::S3Internal,
                    "VENDOR_PROXY" => StorageBackendKind::VendorProxy,
                    "OSS_PUBLIC" => StorageBackendKind::OssPublic,
                    other => {
                        return Err(CatalogError::Internal(format!("未知存储后端标识: {other}")));
                    }
                };
                let raw_rm: Value = r.get("raster_meta");
                let raster_meta: Option<RasterMeta> =
                    if raw_rm.is_object() && raw_rm.get("crs").is_some() {
                        serde_json::from_value(raw_rm).ok()
                    } else {
                        None
                    };
                Ok(ImageryAsset {
                    asset_id: r.get("asset_id"),
                    item_id: r.get("item_id"),
                    item_acq_time: r.get("item_acq_time"),
                    asset_key: r.get("asset_key"),
                    asset_role: r.get("asset_role"),
                    storage_backend,
                    href: r.get("href"),
                    mime_type: r.get("mime_type"),
                    file_size_bytes: r.get("file_size_bytes"),
                    checksum_sha256: r.get("checksum_sha256"),
                    raster_meta,
                    extra_metadata: r.get("extra_metadata"),
                })
            })
            .collect()
    }

    /// 异步回填已入库资产的 `raster_meta` 与 `extra_metadata`（例如首次查看历史 TIFF 资产时自动补全逐波段元数据）。
    pub async fn update_asset_raster_and_extra_meta(
        &self,
        asset_id: Uuid,
        raster_meta: Option<&RasterMeta>,
        extra_metadata: &Value,
    ) -> Result<(), CatalogError> {
        let rm_json = match raster_meta {
            Some(rm) => serde_json::to_value(rm).unwrap_or_else(|_| json!({})),
            None => json!({}),
        };
        sqlx::query(
            "UPDATE cc_imagery_assets
             SET raster_meta = CASE WHEN $2 = '{}'::jsonb THEN raster_meta ELSE $2 END,
                 extra_metadata = $3
             WHERE asset_id = $1",
        )
        .bind(asset_id)
        .bind(rm_json)
        .bind(extra_metadata)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新资产波段元数据失败: {e}")))?;
        Ok(())
    }

    /// 幂等写入或更新外部渠道/商业编目映射（`UNIQUE (vendor_code, vendor_scene_id)`）。
    pub async fn upsert_offering(
        &self,
        offering: &ImageryOffering,
        vendor_raw: Option<&Value>,
    ) -> Result<Uuid, CatalogError> {
        let offering_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO cc_imagery_offerings (
                offering_id, item_id, vendor_code, vendor_scene_id, vendor_catalog_raw,
                min_order_area_km2, min_order_width_km, unit_price_per_km2,
                currency, delivery_sla_hours, is_orderable, last_synced_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, NOW())
             ON CONFLICT (vendor_code, vendor_scene_id) DO UPDATE SET
                item_id = EXCLUDED.item_id,
                vendor_catalog_raw = COALESCE(EXCLUDED.vendor_catalog_raw, cc_imagery_offerings.vendor_catalog_raw),
                unit_price_per_km2 = COALESCE(EXCLUDED.unit_price_per_km2, cc_imagery_offerings.unit_price_per_km2),
                is_orderable = EXCLUDED.is_orderable,
                last_synced_at = NOW()
             RETURNING offering_id",
        )
        .bind(offering.offering_id)
        .bind(offering.item_id)
        .bind(&offering.vendor_code)
        .bind(&offering.vendor_scene_id)
        .bind(vendor_raw)
        .bind(offering.min_order_area_km2)
        .bind(offering.min_order_width_km)
        .bind(offering.unit_price_per_km2)
        .bind(&offering.currency)
        .bind(offering.delivery_sla_hours)
        .bind(offering.is_orderable)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入渠道编目映射 cc_imagery_offerings 失败: {e}")))?;

        Ok(offering_id)
    }

    pub async fn list_offerings(
        &self,
        item_id: Uuid,
    ) -> Result<Vec<ImageryOffering>, CatalogError> {
        let rows = sqlx::query(
            "SELECT offering_id, item_id, vendor_code, vendor_scene_id,
                    min_order_area_km2::float8 AS min_order_area_km2,
                    min_order_width_km::float8 AS min_order_width_km,
                    unit_price_per_km2::float8 AS unit_price_per_km2,
                    COALESCE(currency, 'CNY') AS currency,
                    delivery_sla_hours, is_orderable
             FROM cc_imagery_offerings
             WHERE item_id = $1
             ORDER BY vendor_code ASC, vendor_scene_id ASC",
        )
        .bind(item_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询影像渠道编目映射失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| ImageryOffering {
                offering_id: r.get("offering_id"),
                item_id: r.get("item_id"),
                vendor_code: r.get("vendor_code"),
                vendor_scene_id: r.get("vendor_scene_id"),
                min_order_area_km2: r.get("min_order_area_km2"),
                min_order_width_km: r.get("min_order_width_km"),
                unit_price_per_km2: r.get("unit_price_per_km2"),
                currency: r.get("currency"),
                delivery_sla_hours: r.get("delivery_sla_hours"),
                is_orderable: r.get("is_orderable"),
            })
            .collect())
    }

    /// 幂等写入物理影像与单个资产记录。
    pub async fn upsert_item_and_asset(
        &self,
        item: &ImageryItem,
        asset: Option<&ImageryAsset>,
    ) -> Result<Uuid, CatalogError> {
        match asset {
            Some(a) => {
                self.upsert_item_and_assets(item, std::slice::from_ref(a))
                    .await
            }
            None => self.upsert_item_and_assets(item, &[]).await,
        }
    }

    /// 幂等写入物理影像与多个关联资产记录（例如同事务写入 `raw_archive`、`visual_cog` 与 `quicklook`）。
    pub async fn upsert_item_and_assets(
        &self,
        item: &ImageryItem,
        assets: &[ImageryAsset],
    ) -> Result<Uuid, CatalogError> {
        let (final_id, _superseded) = self.upsert_item_and_assets_with_gc(item, assets).await?;
        Ok(final_id)
    }

    /// 幂等写入或原地重导升级物理影像与关联资产（保留原 `cc_imagery_items.id`、数据集成员关联 `cc_model_dataset_items` 与商业渠道 `cc_imagery_offerings`），
    /// 并返回在本次原地覆盖中被新受管文件取代的旧受管资产 `href` 列表，供调用方在事务提交后安全回收旧物理文件。
    pub async fn upsert_item_and_assets_with_gc(
        &self,
        item: &ImageryItem,
        assets: &[ImageryAsset],
    ) -> Result<(Uuid, Vec<String>), CatalogError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启入库事务失败: {e}")))?;

        let mut existing_id: Option<(Uuid, DateTime<Utc>)> = if let Some(ref chash) =
            item.canonical_hash
        {
            sqlx::query_as(
                    "SELECT id, acquisition_time FROM cc_imagery_items WHERE canonical_hash = $1 LIMIT 1",
                )
                .bind(chash)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("查询同景物理指纹失败: {e}")))?
        } else {
            None
        };

        // 二级匹配：按确定性 stac_id 匹配（例如精配准后景中心微移跨过 0.01° canonical_hash 分桶时仍精准复用原记录）
        if existing_id.is_none() && !item.stac_id.trim().is_empty() {
            existing_id = sqlx::query_as(
                "SELECT id, acquisition_time FROM cc_imagery_items WHERE stac_id = $1 LIMIT 1",
            )
            .bind(item.stac_id.trim())
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("按 stac_id 查询既有影像失败: {e}")))?;
        }

        // 三级匹配：针对无固定景号的单文件栅格（如普通 GeoTIFF），按 raw_archive 原始文件 SHA-256 复用原记录
        if existing_id.is_none()
            && let Some(raw_sha) = assets
                .iter()
                .find(|a| a.asset_key == "raw_archive")
                .and_then(|a| a.checksum_sha256.as_deref())
                .filter(|s| !s.is_empty())
        {
            existing_id = sqlx::query_as(
                "SELECT i.id, i.acquisition_time
                 FROM cc_imagery_assets a
                 JOIN cc_imagery_items i
                   ON i.id = a.item_id AND i.acquisition_time = a.item_acq_time
                 WHERE a.checksum_sha256 = $1
                 ORDER BY i.created_at ASC
                 LIMIT 1",
            )
            .bind(raw_sha)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("按原始文件指纹查询既有影像失败: {e}")))?;
        }

        let mut superseded_hrefs: Vec<String> = Vec::new();

        let (final_id, final_acq_time) = if let Some((eid, eacq)) = existing_id {
            if item.availability_status == AvailabilityStatus::LocalArchive {
                // 记录即将被新受管资产覆盖取代的旧受管文件 href，以便事务提交后回收磁盘/S3 空间
                let incoming_keys: std::collections::HashSet<&str> =
                    assets.iter().map(|a| a.asset_key.as_str()).collect();
                let incoming_hrefs: std::collections::HashSet<&str> =
                    assets.iter().map(|a| a.href.as_str()).collect();
                let has_new_html_report = incoming_keys.contains("accuracy_report_html");

                let old_asset_rows = sqlx::query(
                    "SELECT asset_key, href
                     FROM cc_imagery_assets
                     WHERE item_id = $1
                       AND storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')",
                )
                .bind(eid)
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("查询既有受管资产失败: {e}")))?;

                for row in old_asset_rows {
                    let old_key: String = row.get("asset_key");
                    let old_href: String = row.get("href");
                    let being_replaced = incoming_keys.contains(old_key.as_str())
                        || (has_new_html_report
                            && (old_key == "accuracy_report" || old_key == "accuracy_report_json"));
                    if being_replaced
                        && !incoming_hrefs.contains(old_href.as_str())
                        && !superseded_hrefs.contains(&old_href)
                    {
                        superseded_hrefs.push(old_href);
                    }
                }

                if has_new_html_report {
                    sqlx::query(
                        "DELETE FROM cc_imagery_assets
                         WHERE item_id = $1
                           AND asset_key IN ('accuracy_report', 'accuracy_report_json')",
                    )
                    .bind(eid)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| {
                        CatalogError::Internal(format!("清理旧版散装精度报告资产失败: {e}"))
                    })?;
                }

                let geojson_str = item.footprint_geojson.to_string();
                let bbox_slice = item.bbox.as_slice();
                sqlx::query(
                    "UPDATE cc_imagery_items
                     SET availability_status = 'LOCAL_ARCHIVE',
                         canonical_hash = COALESCE($9, canonical_hash),
                         has_quicklook = (has_quicklook OR $3),
                         footprint = ST_Multi(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($4), 4326))),
                         bbox = $5,
                         area_km2 = ROUND((ST_Area(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($4), 4326))::geography) / 1e6)::numeric, 2),
                         gsd = $6,
                         product_level = COALESCE($7, product_level),
                         properties = COALESCE(properties, '{}'::jsonb) || $8::jsonb,
                         updated_at = NOW()
                     WHERE id = $1 AND acquisition_time = $2",
                )
                .bind(eid)
                .bind(eacq)
                .bind(item.has_quicklook)
                .bind(&geojson_str)
                .bind(bbox_slice)
                .bind(item.gsd)
                .bind(&item.product_level)
                .bind(&item.properties)
                .bind(&item.canonical_hash)
                .execute(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("升级同景归档几何与属性失败: {e}")))?;
            } else if item.has_quicklook {
                sqlx::query(
                    "UPDATE cc_imagery_items
                     SET has_quicklook = TRUE,
                         updated_at = NOW()
                     WHERE id = $1 AND acquisition_time = $2",
                )
                .bind(eid)
                .bind(eacq)
                .execute(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("升级同景快视图标记失败: {e}")))?;
            }
            (eid, eacq)
        } else {
            let geojson_str = item.footprint_geojson.to_string();
            let bbox_slice = item.bbox.as_slice();
            sqlx::query(
                "INSERT INTO cc_imagery_items (
                    id, stac_id, canonical_hash, satellite_id, constellation, sensor_type,
                    parent_strip_id, geometry_granularity, product_level,
                    acquisition_time, start_datetime, end_datetime,
                    footprint, bbox, area_km2,
                    gsd, cloud_cover, off_nadir, sun_elevation, incidence_angle,
                    properties, availability_status, has_quicklook, is_visible
                ) VALUES (
                    $1, $2, $3, $4, $5, $6,
                    $7, $8, $9,
                    $10, $11, $12,
                    ST_Multi(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($13), 4326))),
                    $14,
                    ROUND((ST_Area(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($13), 4326))::geography) / 1e6)::numeric, 2),
                    $15, $16, $17, $18, $19,
                    $20, $21, $22, $23
                )",
            )
            .bind(item.id)
            .bind(&item.stac_id)
            .bind(&item.canonical_hash)
            .bind(&item.satellite_id)
            .bind(&item.constellation)
            .bind(item.sensor_type.as_db_str())
            .bind(&item.parent_strip_id)
            .bind(item.geometry_granularity.as_db_str())
            .bind(&item.product_level)
            .bind(item.acquisition_time)
            .bind(item.start_datetime)
            .bind(item.end_datetime)
            .bind(&geojson_str)
            .bind(bbox_slice)
            .bind(item.gsd)
            .bind(item.cloud_cover)
            .bind(item.off_nadir)
            .bind(item.sun_elevation)
            .bind(item.incidence_angle)
            .bind(&item.properties)
            .bind(item.availability_status.as_db_str())
            .bind(item.has_quicklook)
            .bind(item.is_visible)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入 cc_imagery_items 失败: {e}")))?;
            (item.id, item.acquisition_time)
        };

        for a in assets {
            let rm_json = a
                .raster_meta
                .as_ref()
                .and_then(|rm| serde_json::to_value(rm).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            sqlx::query(
                "INSERT INTO cc_imagery_assets (
                    asset_id, item_id, item_acq_time, asset_key, asset_role,
                    storage_backend, href, mime_type, file_size_bytes,
                    checksum_sha256, raster_meta, extra_metadata
                ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
                ON CONFLICT (item_id, asset_key) DO UPDATE SET
                    storage_backend = EXCLUDED.storage_backend,
                    href = EXCLUDED.href,
                    mime_type = EXCLUDED.mime_type,
                    file_size_bytes = EXCLUDED.file_size_bytes,
                    checksum_sha256 = EXCLUDED.checksum_sha256,
                    raster_meta = EXCLUDED.raster_meta,
                    extra_metadata = EXCLUDED.extra_metadata
                WHERE cc_imagery_assets.storage_backend NOT IN ('POSIX_SHARED', 'S3_INTERNAL')
                   OR EXCLUDED.storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')",
            )
            .bind(a.asset_id)
            .bind(final_id)
            .bind(final_acq_time)
            .bind(&a.asset_key)
            .bind(&a.asset_role)
            .bind(a.storage_backend.as_db_str())
            .bind(&a.href)
            .bind(&a.mime_type)
            .bind(a.file_size_bytes)
            .bind(&a.checksum_sha256)
            .bind(rm_json)
            .bind(&a.extra_metadata)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("幂等更新 cc_imagery_assets 失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交入库事务失败: {e}")))?;

        Ok((final_id, superseded_hrefs))
    }

    /// 将已存在的 `REMOTE_CATALOG` 编目条目原地升级为 `LOCAL_ARCHIVE`（保留原 `id`、`canonical_hash` 与 `cc_imagery_offerings` 渠道记录）。
    pub async fn upgrade_item_with_local_archive(
        &self,
        target_item_id: Uuid,
        target_acq_time: DateTime<Utc>,
        measured_item: &ImageryItem,
        local_assets: &[ImageryAsset],
    ) -> Result<(), CatalogError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启远程归档升级事务失败: {e}")))?;

        let geojson_str = measured_item.footprint_geojson.to_string();
        let bbox_slice = measured_item.bbox.as_slice();
        let updated = sqlx::query(
            "UPDATE cc_imagery_items
             SET footprint = ST_Multi(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($3), 4326))),
                 bbox = $4,
                 area_km2 = ROUND((ST_Area(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($3), 4326))::geography) / 1e6)::numeric, 2),
                 gsd = $5,
                 properties = COALESCE(properties, '{}'::jsonb) || $6::jsonb,
                 availability_status = 'LOCAL_ARCHIVE',
                 has_quicklook = TRUE,
                 updated_at = NOW()
             WHERE id = $1 AND acquisition_time = $2",
        )
        .bind(target_item_id)
        .bind(target_acq_time)
        .bind(&geojson_str)
        .bind(bbox_slice)
        .bind(measured_item.gsd)
        .bind(&measured_item.properties)
        .execute(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("原地升级 cc_imagery_items 为 LOCAL_ARCHIVE 失败: {e}")))?;

        if updated.rows_affected() == 0 {
            return Err(CatalogError::NotFound(format!(
                "未找到待升级的影像记录: {target_item_id}"
            )));
        }

        for a in local_assets {
            let rm_json = a
                .raster_meta
                .as_ref()
                .and_then(|rm| serde_json::to_value(rm).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            sqlx::query(
                "INSERT INTO cc_imagery_assets (
                    asset_id, item_id, item_acq_time, asset_key, asset_role,
                    storage_backend, href, mime_type, file_size_bytes,
                    checksum_sha256, raster_meta, extra_metadata
                ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
                ON CONFLICT (item_id, asset_key) DO UPDATE SET
                    asset_role = EXCLUDED.asset_role,
                    storage_backend = EXCLUDED.storage_backend,
                    href = EXCLUDED.href,
                    mime_type = EXCLUDED.mime_type,
                    file_size_bytes = EXCLUDED.file_size_bytes,
                    checksum_sha256 = EXCLUDED.checksum_sha256,
                    raster_meta = EXCLUDED.raster_meta,
                    extra_metadata = EXCLUDED.extra_metadata",
            )
            .bind(a.asset_id)
            .bind(target_item_id)
            .bind(target_acq_time)
            .bind(&a.asset_key)
            .bind(&a.asset_role)
            .bind(a.storage_backend.as_db_str())
            .bind(&a.href)
            .bind(&a.mime_type)
            .bind(a.file_size_bytes)
            .bind(&a.checksum_sha256)
            .bind(rm_json)
            .bind(&a.extra_metadata)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("挂载本地归档资产失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交远程归档升级事务失败: {e}")))?;
        Ok(())
    }

    /// 为外部编目条目幂等缓存本地透明 WebP 快视图资产，并置 `has_quicklook = TRUE`。
    pub async fn save_cached_quicklook_asset(
        &self,
        item_id: Uuid,
        item_acq_time: DateTime<Utc>,
        ql_asset: &ImageryAsset,
    ) -> Result<(), CatalogError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启快视图缓存事务失败: {e}")))?;

        sqlx::query(
            "UPDATE cc_imagery_items
             SET has_quicklook = TRUE, updated_at = NOW()
             WHERE id = $1 AND acquisition_time = $2",
        )
        .bind(item_id)
        .bind(item_acq_time)
        .execute(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新 has_quicklook 标记失败: {e}")))?;

        sqlx::query(
            "INSERT INTO cc_imagery_assets (
                asset_id, item_id, item_acq_time, asset_key, asset_role,
                storage_backend, href, mime_type, file_size_bytes,
                checksum_sha256, raster_meta, extra_metadata
            ) VALUES ($1, $2, $3, 'quicklook', 'overview', $4, $5, 'image/webp', $6, $7, '{}'::jsonb, $8)
            ON CONFLICT (item_id, asset_key) DO UPDATE SET
                storage_backend = EXCLUDED.storage_backend,
                href = EXCLUDED.href,
                mime_type = 'image/webp',
                file_size_bytes = EXCLUDED.file_size_bytes,
                checksum_sha256 = EXCLUDED.checksum_sha256,
                extra_metadata = EXCLUDED.extra_metadata",
        )
        .bind(ql_asset.asset_id)
        .bind(item_id)
        .bind(item_acq_time)
        .bind(ql_asset.storage_backend.as_db_str())
        .bind(&ql_asset.href)
        .bind(ql_asset.file_size_bytes)
        .bind(&ql_asset.checksum_sha256)
        .bind(&ql_asset.extra_metadata)
        .execute(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入缓存快视图资产失败: {e}")))?;

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交快视图缓存事务失败: {e}")))?;
        Ok(())
    }

    /// 按 SHA-256 查询是否已存在相同物理文件的归档影像（支撑 Keeper 秒传去重）。
    pub async fn find_item_by_asset_sha256(
        &self,
        sha256: &str,
    ) -> Result<Option<Uuid>, CatalogError> {
        let normalized = sha256.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            return Ok(None);
        }
        sqlx::query_scalar::<_, Uuid>(
            "SELECT item_id FROM cc_imagery_assets WHERE LOWER(checksum_sha256) = $1 LIMIT 1",
        )
        .bind(normalized)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("按 SHA-256 查重失败: {e}")))
    }

    pub async fn create_ingest_job(&self, job: &IngestJob) -> Result<(), CatalogError> {
        sqlx::query(
            "INSERT INTO cc_ingest_jobs (
                job_id, source_kind, source_ref, file_name, expected_bytes,
                received_bytes, expected_sha256, staging_path, status,
                target_item_id, error_message, review_context, lease_expires_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
            ON CONFLICT (job_id) DO UPDATE SET
                source_kind = EXCLUDED.source_kind,
                source_ref = EXCLUDED.source_ref,
                file_name = EXCLUDED.file_name,
                expected_bytes = EXCLUDED.expected_bytes,
                received_bytes = EXCLUDED.received_bytes,
                expected_sha256 = COALESCE(EXCLUDED.expected_sha256, cc_ingest_jobs.expected_sha256),
                staging_path = EXCLUDED.staging_path,
                status = EXCLUDED.status,
                target_item_id = EXCLUDED.target_item_id,
                error_message = EXCLUDED.error_message,
                review_context = EXCLUDED.review_context,
                lease_expires_at = EXCLUDED.lease_expires_at,
                updated_at = NOW()",
        )
        .bind(job.job_id)
        .bind(&job.source_kind)
        .bind(&job.source_ref)
        .bind(&job.file_name)
        .bind(job.expected_bytes)
        .bind(job.received_bytes)
        .bind(&job.expected_sha256)
        .bind(&job.staging_path)
        .bind(job.status.as_db_str())
        .bind(job.target_item_id)
        .bind(&job.error_message)
        .bind(&job.review_context)
        .bind(job.lease_expires_at)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(|e| CatalogError::Internal(format!("创建 cc_ingest_jobs 记录失败: {e}")))
    }

    pub async fn get_ingest_job(&self, job_id: Uuid) -> Result<Option<IngestJob>, CatalogError> {
        let row = sqlx::query(
            "SELECT job_id, source_kind, source_ref, file_name, expected_bytes,
                    received_bytes, expected_sha256, staging_path, status,
                    target_item_id, error_message, review_context, lease_expires_at,
                    created_at, updated_at
             FROM cc_ingest_jobs
             WHERE job_id = $1",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询 cc_ingest_jobs 失败: {e}")))?;

        row.map(|r| {
            let status_str: String = r.get("status");
            Ok(IngestJob {
                job_id: r.get("job_id"),
                source_kind: r.get("source_kind"),
                source_ref: r.get("source_ref"),
                file_name: r.get("file_name"),
                expected_bytes: r.get("expected_bytes"),
                received_bytes: r.get("received_bytes"),
                expected_sha256: r.get("expected_sha256"),
                staging_path: r.get("staging_path"),
                status: IngestJobStatus::parse_db(&status_str)?,
                target_item_id: r.get("target_item_id"),
                error_message: r.get("error_message"),
                review_context: r
                    .try_get::<Value, _>("review_context")
                    .unwrap_or_else(|_| json!({})),
                lease_expires_at: r.get("lease_expires_at"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
        })
        .transpose()
    }

    /// 查询指定影像条目当前是否已有处于排队或进行中的 `REMOTE_PULL` 下载任务（防止重复派发同一景下载）。
    pub async fn find_active_remote_pull_job(
        &self,
        item_id: Uuid,
    ) -> Result<Option<IngestJob>, CatalogError> {
        let row = sqlx::query(
            "SELECT job_id, source_kind, source_ref, file_name, expected_bytes,
                    received_bytes, expected_sha256, staging_path, status,
                    target_item_id, error_message, review_context, lease_expires_at,
                    created_at, updated_at
             FROM cc_ingest_jobs
             WHERE target_item_id = $1
               AND source_kind = 'REMOTE_PULL'
               AND status IN ('PENDING', 'UPLOADING', 'VALIDATING', 'NORMALIZING', 'INDEXING')
             ORDER BY created_at DESC
             LIMIT 1",
        )
        .bind(item_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询影像活动拉取任务失败: {e}")))?;

        row.map(|r| {
            let status_str: String = r.get("status");
            Ok(IngestJob {
                job_id: r.get("job_id"),
                source_kind: r.get("source_kind"),
                source_ref: r.get("source_ref"),
                file_name: r.get("file_name"),
                expected_bytes: r.get("expected_bytes"),
                received_bytes: r.get("received_bytes"),
                expected_sha256: r.get("expected_sha256"),
                staging_path: r.get("staging_path"),
                status: IngestJobStatus::parse_db(&status_str)?,
                target_item_id: r.get("target_item_id"),
                error_message: r.get("error_message"),
                review_context: r
                    .try_get::<Value, _>("review_context")
                    .unwrap_or_else(|_| json!({})),
                lease_expires_at: r.get("lease_expires_at"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
        })
        .transpose()
    }

    /// 刷新运行中任务的心跳（仅在仍处于进行中状态时）
    pub async fn touch_ingest_job(&self, job_id: Uuid) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE cc_ingest_jobs SET updated_at = NOW()
             WHERE job_id = $1 AND status IN ('PENDING', 'UPLOADING', 'VERIFYING', 'NORMALIZING')",
        )
        .bind(job_id)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(|e| CatalogError::Internal(format!("刷新任务心跳失败: {e}")))
    }

    /// 原子认领心跳超时的进行中 `REMOTE_PULL` 任务（服务重启/崩溃后的孤立任务）。
    /// 认领时立即刷新 `updated_at`，`FOR UPDATE SKIP LOCKED` 保证多实例部署下同一任务只会被一个实例恢复。
    pub async fn claim_stale_remote_pull_jobs(
        &self,
        stale_secs: i64,
        limit: i64,
    ) -> Result<Vec<IngestJob>, CatalogError> {
        let rows = sqlx::query(
            "UPDATE cc_ingest_jobs SET updated_at = NOW()
             WHERE job_id IN (
                 SELECT job_id FROM cc_ingest_jobs
                 WHERE source_kind = 'REMOTE_PULL'
                   AND status IN ('PENDING', 'UPLOADING', 'VERIFYING', 'NORMALIZING')
                   AND updated_at < NOW() - make_interval(secs => $1::double precision)
                 ORDER BY created_at
                 LIMIT $2
                 FOR UPDATE SKIP LOCKED
             )
             RETURNING job_id, source_kind, source_ref, file_name, expected_bytes,
                       received_bytes, expected_sha256, staging_path, status,
                       target_item_id, error_message, review_context, lease_expires_at,
                       created_at, updated_at",
        )
        .bind(stale_secs as f64)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("认领中断的拉取任务失败: {e}")))?;
        rows.into_iter()
            .map(|r| {
                let status_str: String = r.get("status");
                Ok(IngestJob {
                    job_id: r.get("job_id"),
                    source_kind: r.get("source_kind"),
                    source_ref: r.get("source_ref"),
                    file_name: r.get("file_name"),
                    expected_bytes: r.get("expected_bytes"),
                    received_bytes: r.get("received_bytes"),
                    expected_sha256: r.get("expected_sha256"),
                    staging_path: r.get("staging_path"),
                    status: IngestJobStatus::parse_db(&status_str)?,
                    target_item_id: r.get("target_item_id"),
                    error_message: r.get("error_message"),
                    review_context: r
                        .try_get::<Value, _>("review_context")
                        .unwrap_or_else(|_| json!({})),
                    lease_expires_at: r.get("lease_expires_at"),
                    created_at: r.get("created_at"),
                    updated_at: r.get("updated_at"),
                })
            })
            .collect()
    }

    /// 将长时间无任何进展的服务端处理任务（目录扫描/自动盯盘/上传后的校验转码等）标记为失败。
    /// 客户端驱动、可断点续传的 `KEEPER_UPLOAD + UPLOADING` 不处理；`REMOTE_PULL` 走自动恢复流程。
    pub async fn fail_stale_processing_jobs(&self, stale_secs: i64) -> Result<u64, CatalogError> {
        sqlx::query(
            "UPDATE cc_ingest_jobs
             SET status = 'FAILED',
                 error_message = '服务重启或处理进程中断，任务未完成；自动盯盘目录中的源文件会在下次巡检时重新入库，其他来源请重新提交',
                 updated_at = NOW()
             WHERE source_kind <> 'REMOTE_PULL'
               AND status IN ('PENDING', 'UPLOADING', 'VERIFYING', 'NORMALIZING')
               AND NOT (source_kind = 'KEEPER_UPLOAD' AND status = 'UPLOADING')
               AND updated_at < NOW() - make_interval(secs => $1::double precision)",
        )
        .bind(stale_secs as f64)
        .execute(&self.pool)
        .await
        .map(|r| r.rows_affected())
        .map_err(|e| CatalogError::Internal(format!("清理中断的入库任务失败: {e}")))
    }

    pub async fn find_active_or_review_job_by_sha256(
        &self,
        sha256: &str,
    ) -> Result<Option<(Uuid, IngestJobStatus)>, CatalogError> {
        let row = sqlx::query(
            "SELECT job_id, status
             FROM cc_ingest_jobs
             WHERE expected_sha256 = $1
               AND (
                 status IN ('NEEDS_REVIEW', 'REJECTED', 'NORMALIZING', 'VERIFYING', 'UPLOADING', 'PENDING')
                 OR (status = 'COMPLETED' AND target_item_id IS NOT NULL)
               )
             ORDER BY created_at DESC
             LIMIT 1",
        )
        .bind(sha256)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("按 SHA-256 查询待处理/待审核任务失败: {e}")))?;

        row.map(|r| {
            let status_str: String = r.get("status");
            Ok((r.get("job_id"), IngestJobStatus::parse_db(&status_str)?))
        })
        .transpose()
    }

    /// 查找与待强制重导任务同源（按任务 ID、源路径或 SHA-256）关联的所有既有影像 ID，以便彻底清理旧归档。
    pub async fn find_linked_item_ids_for_reimport(
        &self,
        job_id: Uuid,
        source_ref: Option<&str>,
        expected_sha256: Option<&str>,
    ) -> Result<Vec<Uuid>, CatalogError> {
        let rows = sqlx::query(
            "SELECT DISTINCT target_item_id
             FROM cc_ingest_jobs
             WHERE target_item_id IS NOT NULL
               AND (
                 job_id = $1
                 OR ($2::text IS NOT NULL AND source_ref = $2)
                 OR ($3::text IS NOT NULL AND expected_sha256 = $3)
               )",
        )
        .bind(job_id)
        .bind(source_ref)
        .bind(expected_sha256)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询重导关联历史影像失败: {e}")))?;

        let mut ids: Vec<Uuid> = rows.into_iter().map(|r| r.get("target_item_id")).collect();
        if let Some(sha) = expected_sha256
            && let Some(asset_item_id) = self.find_item_by_asset_sha256(sha).await?
            && !ids.contains(&asset_item_id)
        {
            ids.push(asset_item_id);
        }
        Ok(ids)
    }

    /// 强制重新导入前清理同源的历史终态/待审入库任务记录，解除按 SHA-256 / 源路径的幂等拦截。
    pub async fn purge_historical_jobs_for_reimport(
        &self,
        job_id: Uuid,
        source_ref: Option<&str>,
        expected_sha256: Option<&str>,
    ) -> Result<u64, CatalogError> {
        sqlx::query(
            "DELETE FROM cc_ingest_jobs
             WHERE status IN ('COMPLETED', 'FAILED', 'REJECTED', 'NEEDS_REVIEW')
               AND (
                 job_id = $1
                 OR ($2::text IS NOT NULL AND source_ref = $2)
                 OR ($3::text IS NOT NULL AND expected_sha256 = $3)
               )",
        )
        .bind(job_id)
        .bind(source_ref)
        .bind(expected_sha256)
        .execute(&self.pool)
        .await
        .map(|r| r.rows_affected())
        .map_err(|e| CatalogError::Internal(format!("清理历史重导任务记录失败: {e}")))
    }

    pub async fn find_active_or_review_job_by_source_ref(
        &self,
        source_ref: &str,
    ) -> Result<Option<(Uuid, IngestJobStatus)>, CatalogError> {
        let row = sqlx::query(
            "SELECT job_id, status
             FROM cc_ingest_jobs
             WHERE source_ref = $1
               AND status IN ('NEEDS_REVIEW', 'REJECTED', 'NORMALIZING', 'VERIFYING', 'UPLOADING', 'PENDING')
             ORDER BY created_at DESC
             LIMIT 1",
        )
        .bind(source_ref)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("按源路径查询活动入库任务失败: {e}")))?;

        row.map(|r| {
            let status_str: String = r.get("status");
            Ok((r.get("job_id"), IngestJobStatus::parse_db(&status_str)?))
        })
        .transpose()
    }

    pub async fn delete_ephemeral_verifying_job(&self, job_id: Uuid) -> Result<(), CatalogError> {
        sqlx::query("DELETE FROM cc_ingest_jobs WHERE job_id = $1 AND status = 'VERIFYING'")
            .bind(job_id)
            .execute(&self.pool)
            .await
            .map(|_| ())
            .map_err(|e| CatalogError::Internal(format!("清理临时校验任务记录失败: {e}")))
    }

    pub async fn update_ingest_job_offset(
        &self,
        job_id: Uuid,
        received_bytes: i64,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE cc_ingest_jobs
             SET received_bytes = $2, updated_at = NOW()
             WHERE job_id = $1",
        )
        .bind(job_id)
        .bind(received_bytes)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(|e| CatalogError::Internal(format!("更新入库分片偏移失败: {e}")))
    }

    pub async fn update_ingest_job_progress(
        &self,
        job_id: Uuid,
        received_bytes: i64,
        expected_bytes: Option<i64>,
        progress_patch: &Value,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE cc_ingest_jobs
             SET received_bytes = $2,
                 expected_bytes = COALESCE($3, expected_bytes),
                 review_context = COALESCE(review_context, '{}'::jsonb) || $4::jsonb,
                 updated_at = NOW()
             WHERE job_id = $1",
        )
        .bind(job_id)
        .bind(received_bytes)
        .bind(expected_bytes)
        .bind(progress_patch)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(|e| CatalogError::Internal(format!("更新入库任务进度失败: {e}")))
    }

    /// 供多机分布式 `cangling-data worker` 节点基于 `FOR UPDATE SKIP LOCKED` 原子认领下一条待处理的
    /// 高分原始景包预处理任务（`status = 'PENDING'` 且 `source_kind = 'GF_PREPROC'` 或 `review_context.gf_queue = true`）。
    pub async fn claim_next_gf_preproc_job(
        &self,
        worker_id: &str,
        hostname: &str,
        gpu_adapters: &[String],
    ) -> Result<Option<IngestJob>, CatalogError> {
        let patch = json!({
            "gf_worker_id": worker_id,
            "gf_worker_hostname": hostname,
            "gf_worker_gpus": gpu_adapters,
            "gf_claimed_at": Utc::now().to_rfc3339(),
            "progress_pct": 2,
            "progress_stage": format!("已由节点 {} 认领，准备解包高分原始景", worker_id),
        });

        let row = sqlx::query(
            "WITH next_job AS (
                SELECT job_id
                FROM cc_ingest_jobs
                WHERE status = 'PENDING'
                  AND (
                      source_kind = 'GF_PREPROC'
                      OR COALESCE((review_context->>'gf_queue')::boolean, FALSE)
                  )
                ORDER BY created_at ASC
                FOR UPDATE SKIP LOCKED
                LIMIT 1
            )
            UPDATE cc_ingest_jobs j
            SET status = 'NORMALIZING',
                review_context = COALESCE(j.review_context, '{}'::jsonb) || $1::jsonb,
                updated_at = NOW()
            FROM next_job
            WHERE j.job_id = next_job.job_id
            RETURNING j.job_id, j.source_kind, j.source_ref, j.file_name, j.expected_bytes,
                      j.received_bytes, j.expected_sha256, j.staging_path, j.status,
                      j.target_item_id, j.error_message, j.review_context, j.lease_expires_at,
                      j.created_at, j.updated_at",
        )
        .bind(&patch)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("原子认领 GF 预处理任务失败: {e}")))?;

        row.map(|r| {
            let status_str: String = r.get("status");
            Ok(IngestJob {
                job_id: r.get("job_id"),
                source_kind: r.get("source_kind"),
                source_ref: r.get("source_ref"),
                file_name: r.get("file_name"),
                expected_bytes: r.get("expected_bytes"),
                received_bytes: r.get("received_bytes"),
                expected_sha256: r.get("expected_sha256"),
                staging_path: r.get("staging_path"),
                status: IngestJobStatus::parse_db(&status_str)?,
                target_item_id: r.get("target_item_id"),
                error_message: r.get("error_message"),
                review_context: r
                    .try_get::<Value, _>("review_context")
                    .unwrap_or_else(|_| json!({})),
                lease_expires_at: r.get("lease_expires_at"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
        })
        .transpose()
    }

    /// 聚合近期活跃的 `cangling-data` 分布式 GPU Worker 节点状态摘要。
    pub async fn list_active_gf_workers(&self) -> Result<Vec<Value>, CatalogError> {
        let rows = sqlx::query(
            "SELECT
                review_context->>'gf_worker_id' AS worker_id,
                MAX(review_context->>'gf_worker_hostname') AS hostname,
                (ARRAY_AGG(review_context->'gf_worker_gpus' ORDER BY updated_at DESC))[1] AS gpus,
                MAX(updated_at) AS last_seen_at,
                COUNT(*) FILTER (WHERE status = 'NORMALIZING') AS active_jobs,
                COUNT(*) FILTER (WHERE status = 'COMPLETED') AS completed_jobs,
                COUNT(*) FILTER (WHERE status = 'FAILED') AS failed_jobs
             FROM cc_ingest_jobs
             WHERE review_context ? 'gf_worker_id'
               AND updated_at >= NOW() - INTERVAL '24 hours'
             GROUP BY review_context->>'gf_worker_id'
             ORDER BY last_seen_at DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询 GF Worker 节点状态失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| {
                let wid: Option<String> = r.get("worker_id");
                let host: Option<String> = r.get("hostname");
                let gpus: Option<Value> = r.try_get("gpus").ok();
                let last_seen: DateTime<Utc> = r.get("last_seen_at");
                let active_jobs: i64 = r.get("active_jobs");
                let completed_jobs: i64 = r.get("completed_jobs");
                let failed_jobs: i64 = r.get("failed_jobs");
                json!({
                    "worker_id": wid.unwrap_or_default(),
                    "hostname": host.unwrap_or_default(),
                    "gpu_adapters": gpus.unwrap_or_else(|| json!([])),
                    "last_seen_at": last_seen.to_rfc3339(),
                    "active_jobs": active_jobs,
                    "completed_jobs": completed_jobs,
                    "failed_jobs": failed_jobs,
                })
            })
            .collect())
    }

    pub async fn update_ingest_job_status(
        &self,
        job_id: Uuid,
        status: IngestJobStatus,
        target_item_id: Option<Uuid>,
        error_message: Option<&str>,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE cc_ingest_jobs
             SET status = $2,
                 target_item_id = COALESCE($3, target_item_id),
                 error_message = $4,
                 updated_at = NOW()
             WHERE job_id = $1",
        )
        .bind(job_id)
        .bind(status.as_db_str())
        .bind(target_item_id)
        .bind(error_message)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(|e| CatalogError::Internal(format!("更新入库任务状态失败: {e}")))
    }

    pub async fn mark_ingest_job_needs_review(
        &self,
        job_id: Uuid,
        reason: &str,
        review_context: &Value,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE cc_ingest_jobs
             SET status = 'NEEDS_REVIEW',
                 error_message = $2,
                 review_context = $3,
                 updated_at = NOW()
             WHERE job_id = $1",
        )
        .bind(job_id)
        .bind(reason)
        .bind(review_context)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(|e| CatalogError::Internal(format!("标记入库任务待人工审核失败: {e}")))
    }

    pub async fn list_recent_ingest_jobs(
        &self,
        limit: u32,
    ) -> Result<Vec<IngestJob>, CatalogError> {
        self.list_recent_ingest_jobs_filtered(limit, None).await
    }

    pub async fn list_recent_ingest_jobs_filtered(
        &self,
        limit: u32,
        status_group: Option<&str>,
    ) -> Result<Vec<IngestJob>, CatalogError> {
        let clamped = i64::from(limit.clamp(1, 200));
        let mut qb: QueryBuilder<'_, Postgres> = QueryBuilder::new(
            "SELECT job_id, source_kind, source_ref, file_name, expected_bytes,
                    received_bytes, expected_sha256, staging_path, status,
                    target_item_id, error_message, review_context, lease_expires_at,
                    created_at, updated_at
             FROM cc_ingest_jobs",
        );

        match status_group.map(|s| s.trim().to_ascii_uppercase()) {
            Some(ref g) if g == "NEEDS_REVIEW" => {
                qb.push(" WHERE status = 'NEEDS_REVIEW'");
            }
            Some(ref g) if g == "ACTIVE" || g == "PROCESSING" => {
                qb.push(" WHERE status IN ('PENDING', 'UPLOADING', 'VERIFYING', 'NORMALIZING')");
            }
            Some(ref g) if g == "PENDING" => {
                qb.push(" WHERE status IN ('PENDING', 'UPLOADING', 'VERIFYING')");
            }
            Some(ref g) if g == "NORMALIZING" => {
                qb.push(" WHERE status = 'NORMALIZING'");
            }
            Some(ref g) if g == "COMPLETED" => {
                qb.push(" WHERE status = 'COMPLETED'");
            }
            Some(ref g) if g == "FAILED" => {
                qb.push(" WHERE status IN ('FAILED', 'REJECTED')");
            }
            _ => {}
        }

        qb.push(" ORDER BY CASE WHEN status = 'NEEDS_REVIEW' THEN 0 WHEN status IN ('NORMALIZING', 'VERIFYING', 'UPLOADING', 'PENDING') THEN 1 ELSE 2 END, created_at DESC LIMIT ");
        qb.push_bind(clamped);

        let rows = qb
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("查询最近入库任务列表失败: {e}")))?;

        rows.into_iter()
            .map(|r| {
                let status_str: String = r.get("status");
                Ok(IngestJob {
                    job_id: r.get("job_id"),
                    source_kind: r.get("source_kind"),
                    source_ref: r.get("source_ref"),
                    file_name: r.get("file_name"),
                    expected_bytes: r.get("expected_bytes"),
                    received_bytes: r.get("received_bytes"),
                    expected_sha256: r.get("expected_sha256"),
                    staging_path: r.get("staging_path"),
                    status: IngestJobStatus::parse_db(&status_str)?,
                    target_item_id: r.get("target_item_id"),
                    error_message: r.get("error_message"),
                    review_context: r
                        .try_get::<Value, _>("review_context")
                        .unwrap_or_else(|_| json!({})),
                    lease_expires_at: r.get("lease_expires_at"),
                    created_at: r.get("created_at"),
                    updated_at: r.get("updated_at"),
                })
            })
            .collect()
    }

    /// 统计入库队列实时各状态计数及按天（`Asia/Shanghai` 自然日）任务趋势明细。
    pub async fn get_ingest_stats(&self, days: u32) -> Result<IngestStatsResponse, CatalogError> {
        let clamped_days = days.clamp(3, 60);
        let sum_row = sqlx::query(
            "SELECT
                COUNT(*) FILTER (WHERE status IN ('PENDING', 'UPLOADING', 'VERIFYING')) AS pending_count,
                COUNT(*) FILTER (WHERE status = 'NORMALIZING') AS processing_count,
                COUNT(*) FILTER (WHERE status = 'NEEDS_REVIEW') AS needs_review_count,
                COUNT(*) FILTER (WHERE status = 'COMPLETED') AS completed_count,
                COUNT(*) FILTER (WHERE status = 'FAILED') AS failed_count,
                COUNT(*) FILTER (WHERE status = 'REJECTED') AS rejected_count,
                COUNT(*) FILTER (
                    WHERE (created_at AT TIME ZONE 'Asia/Shanghai')::date = (NOW() AT TIME ZONE 'Asia/Shanghai')::date
                ) AS today_total,
                COUNT(*) FILTER (
                    WHERE status = 'COMPLETED'
                      AND (created_at AT TIME ZONE 'Asia/Shanghai')::date = (NOW() AT TIME ZONE 'Asia/Shanghai')::date
                ) AS today_completed,
                COUNT(*) FILTER (
                    WHERE status = 'NEEDS_REVIEW'
                      AND (created_at AT TIME ZONE 'Asia/Shanghai')::date = (NOW() AT TIME ZONE 'Asia/Shanghai')::date
                ) AS today_needs_review
             FROM cc_ingest_jobs",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询入库队列汇总统计失败: {e}")))?;

        let summary = IngestJobQueueSummary {
            pending_count: sum_row.get("pending_count"),
            processing_count: sum_row.get("processing_count"),
            needs_review_count: sum_row.get("needs_review_count"),
            completed_count: sum_row.get("completed_count"),
            failed_count: sum_row.get("failed_count"),
            rejected_count: sum_row.get("rejected_count"),
            today_total: sum_row.get("today_total"),
            today_completed: sum_row.get("today_completed"),
            today_needs_review: sum_row.get("today_needs_review"),
        };

        let day_rows = sqlx::query(
            "WITH days_seq AS (
                SELECT gs::date AS d
                FROM generate_series(
                    (NOW() AT TIME ZONE 'Asia/Shanghai')::date - (($1::int - 1) * INTERVAL '1 day'),
                    (NOW() AT TIME ZONE 'Asia/Shanghai')::date,
                    INTERVAL '1 day'
                ) AS gs
             ),
             agg AS (
                SELECT
                    (created_at AT TIME ZONE 'Asia/Shanghai')::date AS d,
                    COUNT(*) AS total,
                    COUNT(*) FILTER (WHERE status = 'COMPLETED') AS completed,
                    COUNT(*) FILTER (WHERE status = 'NEEDS_REVIEW') AS needs_review,
                    COUNT(*) FILTER (WHERE status = 'NORMALIZING') AS processing,
                    COUNT(*) FILTER (WHERE status IN ('PENDING', 'UPLOADING', 'VERIFYING')) AS pending,
                    COUNT(*) FILTER (WHERE status IN ('FAILED', 'REJECTED')) AS failed,
                    COALESCE(SUM(GREATEST(received_bytes, COALESCE(expected_bytes, 0))), 0)::bigint AS total_bytes
                FROM cc_ingest_jobs
                WHERE created_at >= ((NOW() AT TIME ZONE 'Asia/Shanghai')::date - (($1::int + 1) * INTERVAL '1 day')) AT TIME ZONE 'Asia/Shanghai'
                GROUP BY 1
             )
             SELECT
                TO_CHAR(ds.d, 'YYYY-MM-DD') AS date_str,
                COALESCE(a.total, 0)::bigint AS total,
                COALESCE(a.completed, 0)::bigint AS completed,
                COALESCE(a.needs_review, 0)::bigint AS needs_review,
                COALESCE(a.processing, 0)::bigint AS processing,
                COALESCE(a.pending, 0)::bigint AS pending,
                COALESCE(a.failed, 0)::bigint AS failed,
                COALESCE(a.total_bytes, 0)::bigint AS total_bytes
             FROM days_seq ds
             LEFT JOIN agg a ON a.d = ds.d
             ORDER BY ds.d ASC",
        )
        .bind(clamped_days as i32)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("按天查询入库任务趋势失败: {e}")))?;

        let daily = day_rows
            .into_iter()
            .map(|r| DailyIngestStatRow {
                date: r.get("date_str"),
                total: r.get("total"),
                completed: r.get("completed"),
                needs_review: r.get("needs_review"),
                processing: r.get("processing"),
                pending: r.get("pending"),
                failed: r.get("failed"),
                total_bytes: r.get("total_bytes"),
            })
            .collect();

        Ok(IngestStatsResponse {
            days: clamped_days,
            timezone: "Asia/Shanghai".into(),
            summary,
            daily,
        })
    }

    /// 查询「自动流水线」实时拓扑图所需的按入口在途任务数、当前本地活跃任务进度与影像库总景数快照。
    pub async fn get_pipeline_live_telemetry(&self) -> Result<Value, CatalogError> {
        let counts_row = sqlx::query(
            "SELECT
                COUNT(*) AS total_jobs_count,
                COUNT(*) FILTER (
                    WHERE status IN ('PENDING', 'UPLOADING', 'VERIFYING', 'NORMALIZING')
                ) AS queue_jobs_count,
                COUNT(*) FILTER (
                    WHERE status IN ('PENDING', 'UPLOADING', 'VERIFYING', 'NORMALIZING')
                      AND source_kind IN ('AUTO_WATCH_DIR', 'LOCAL_SCAN')
                ) AS active_watch_jobs,
                COUNT(*) FILTER (
                    WHERE status IN ('PENDING', 'UPLOADING', 'VERIFYING', 'NORMALIZING')
                      AND source_kind = 'KEEPER_UPLOAD'
                ) AS active_client_jobs,
                COUNT(*) FILTER (
                    WHERE status IN ('PENDING', 'UPLOADING', 'VERIFYING', 'NORMALIZING')
                      AND source_kind IN ('REMOTE_PULL', 'EXTERNAL_STAC_SYNC')
                ) AS active_remote_pull_jobs
             FROM cc_ingest_jobs",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询流水线实时入口统计失败: {e}")))?;

        let active_job_row = sqlx::query(
            "SELECT
                job_id,
                file_name,
                source_kind,
                status,
                review_context
             FROM cc_ingest_jobs
             WHERE status IN ('NORMALIZING', 'VERIFYING', 'UPLOADING', 'PENDING')
             ORDER BY
                CASE status
                    WHEN 'NORMALIZING' THEN 0
                    WHEN 'VERIFYING' THEN 1
                    WHEN 'UPLOADING' THEN 2
                    ELSE 3
                END,
                updated_at DESC
             LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询当前活跃入库任务失败: {e}")))?;

        let items_row = sqlx::query(
            "SELECT
                COUNT(*) FILTER (WHERE availability_status = 'LOCAL_ARCHIVE') AS local_items_count,
                COUNT(*) AS total_items_count,
                COUNT(*) FILTER (
                    WHERE availability_status = 'LOCAL_ARCHIVE'
                      AND (created_at AT TIME ZONE 'Asia/Shanghai')::date = (NOW() AT TIME ZONE 'Asia/Shanghai')::date
                ) AS today_local_items_count
             FROM cc_imagery_items
             WHERE is_visible = TRUE",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询影像数据库归档景数失败: {e}")))?;

        let storage_row = sqlx::query(
            "SELECT
                COALESCE(SUM(COALESCE(a.file_size_bytes, 0)), 0)::bigint AS catalog_storage_bytes
             FROM cc_imagery_assets a
             INNER JOIN cc_imagery_items i
               ON i.id = a.item_id AND i.acquisition_time = a.item_acq_time
             WHERE i.is_visible = TRUE
               AND a.storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询影像数据库存储总容量失败: {e}")))?;

        let active_local_job = active_job_row.map(|r| {
            let id: Uuid = r.get("job_id");
            let file_name: String = r.get("file_name");
            let source_kind: String = r.get("source_kind");
            let status: String = r.get("status");
            let rc: Option<Value> = r.get("review_context");
            let progress_pct = rc
                .as_ref()
                .and_then(|v| v.get("progress_pct"))
                .and_then(|v| v.as_u64())
                .map(|n| n.min(100) as u8);
            let progress_stage = rc
                .as_ref()
                .and_then(|v| v.get("progress_stage"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            json!({
                "job_id": id,
                "file_name": file_name,
                "source_kind": source_kind,
                "status": status,
                "progress_pct": progress_pct,
                "progress_stage": progress_stage,
            })
        });

        Ok(json!({
            "total_jobs_count": counts_row.get::<i64, _>("total_jobs_count"),
            "queue_jobs_count": counts_row.get::<i64, _>("queue_jobs_count"),
            "active_watch_jobs": counts_row.get::<i64, _>("active_watch_jobs"),
            "active_client_jobs": counts_row.get::<i64, _>("active_client_jobs"),
            "active_remote_pull_jobs": counts_row.get::<i64, _>("active_remote_pull_jobs"),
            "catalog_local_items_count": items_row.get::<i64, _>("local_items_count"),
            "catalog_total_items_count": items_row.get::<i64, _>("total_items_count"),
            "catalog_today_local_items_count": items_row.get::<i64, _>("today_local_items_count"),
            "catalog_storage_bytes": storage_row.get::<i64, _>("catalog_storage_bytes"),
            "active_local_job": active_local_job,
        }))
    }

    /// 挂载或更新单景影像的衍生解译资产（如 `cangling-daemon` 推理产出的建筑物/耕地无损 PNG 掩膜或矢量成果）。
    pub async fn upsert_derived_asset(&self, asset: &ImageryAsset) -> Result<(), CatalogError> {
        let rm_json = asset
            .raster_meta
            .as_ref()
            .and_then(|rm| serde_json::to_value(rm).ok())
            .unwrap_or_else(|| json!({}));
        sqlx::query(
            "INSERT INTO cc_imagery_assets (
                asset_id, item_id, item_acq_time, asset_key, asset_role,
                storage_backend, href, mime_type, file_size_bytes,
                checksum_sha256, raster_meta, extra_metadata
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            ON CONFLICT (item_id, asset_key) DO UPDATE SET
                asset_role = EXCLUDED.asset_role,
                storage_backend = EXCLUDED.storage_backend,
                href = EXCLUDED.href,
                mime_type = EXCLUDED.mime_type,
                file_size_bytes = EXCLUDED.file_size_bytes,
                checksum_sha256 = EXCLUDED.checksum_sha256,
                raster_meta = EXCLUDED.raster_meta,
                extra_metadata = EXCLUDED.extra_metadata",
        )
        .bind(asset.asset_id)
        .bind(asset.item_id)
        .bind(asset.item_acq_time)
        .bind(&asset.asset_key)
        .bind(&asset.asset_role)
        .bind(asset.storage_backend.as_db_str())
        .bind(&asset.href)
        .bind(&asset.mime_type)
        .bind(asset.file_size_bytes)
        .bind(&asset.checksum_sha256)
        .bind(rm_json)
        .bind(&asset.extra_metadata)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(|e| CatalogError::Internal(format!("挂载衍生资产失败: {e}")))
    }

    /// 创建模型训练/推理数据集（支持按显式 `item_ids` 或 `filter_criteria` 组装，并可一键版本冻结）。
    pub async fn create_model_dataset(
        &self,
        req: &CreateModelDatasetRequest,
        created_by: &str,
    ) -> Result<ModelDataset, CatalogError> {
        let code = req.code.trim();
        if code.is_empty()
            || !code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(CatalogError::InvalidInput(
                "数据集 code 仅允许字母、数字、连字符与下划线".into(),
            ));
        }
        if req.name.trim().is_empty() {
            return Err(CatalogError::InvalidInput("数据集 name 不能为空".into()));
        }
        let role = match req.default_role.trim() {
            "train" | "val" | "test" | "inference" => req.default_role.trim(),
            other => {
                return Err(CatalogError::InvalidInput(format!(
                    "不支持的数据集样本角色: {other}"
                )));
            }
        };

        let aoi_norm_str = if let Some(ref raw_aoi) = req.aoi_geojson {
            Some(
                NormalizedFootprint::from_geojson(raw_aoi)?
                    .to_geojson()
                    .to_string(),
            )
        } else {
            None
        };

        // 解析成员影像列表
        let mut resolved_items: Vec<(Uuid, DateTime<Utc>)> = Vec::new();
        if !req.item_ids.is_empty() {
            for raw_id in &req.item_ids {
                let item = self.get_item(raw_id.trim()).await?.ok_or_else(|| {
                    CatalogError::NotFound(format!("数据集中引用的影像不存在: {raw_id}"))
                })?;
                if !resolved_items.iter().any(|(id, _)| *id == item.id) {
                    resolved_items.push((item.id, item.acquisition_time));
                }
            }
        } else if let Some(ref filter) = req.filter_criteria {
            for hit in self.search_items(filter).await? {
                resolved_items.push((hit.item.id, hit.item.acquisition_time));
            }
        }

        let dataset_id = Uuid::new_v4();
        let filter_json = req
            .filter_criteria
            .as_ref()
            .and_then(|f| serde_json::to_value(f).ok())
            .unwrap_or_else(|| json!({}));
        let patch_json = req
            .patch_spec
            .clone()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({"tile_size": 512, "overlap": 64, "format": "png"}));

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启创建数据集事务失败: {e}")))?;

        let exists: Option<Uuid> =
            sqlx::query_scalar("SELECT dataset_id FROM cc_model_datasets WHERE code = $1")
                .bind(code)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("检查数据集 code 唯一性失败: {e}")))?;
        if exists.is_some() {
            return Err(CatalogError::Conflict(format!(
                "数据集标识 '{code}' 已存在"
            )));
        }

        if let Some(ref aoi_str) = aoi_norm_str {
            sqlx::query(
                "INSERT INTO cc_model_datasets (
                    dataset_id, code, name, task_type, aoi_geom,
                    filter_criteria, patch_spec, item_count, is_frozen
                ) VALUES (
                    $1, $2, $3, $4,
                    ST_Multi(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($5), 4326))),
                    $6, $7, $8, FALSE
                )",
            )
            .bind(dataset_id)
            .bind(code)
            .bind(req.name.trim())
            .bind(req.task_type.trim())
            .bind(aoi_str)
            .bind(&filter_json)
            .bind(&patch_json)
            .bind(resolved_items.len() as i32)
            .execute(&mut *tx)
            .await
        } else {
            sqlx::query(
                "INSERT INTO cc_model_datasets (
                    dataset_id, code, name, task_type, aoi_geom,
                    filter_criteria, patch_spec, item_count, is_frozen
                ) VALUES ($1, $2, $3, $4, NULL, $5, $6, $7, FALSE)",
            )
            .bind(dataset_id)
            .bind(code)
            .bind(req.name.trim())
            .bind(req.task_type.trim())
            .bind(&filter_json)
            .bind(&patch_json)
            .bind(resolved_items.len() as i32)
            .execute(&mut *tx)
            .await
        }
        .map_err(|e| CatalogError::Internal(format!("写入 cc_model_datasets 失败: {e}")))?;

        let description = req
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(500).collect::<String>());
        let region_code = req
            .region_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(32).collect::<String>());
        let region_name = req
            .region_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(128).collect::<String>());
        sqlx::query(
            "UPDATE cc_model_datasets
             SET created_by = $2, description = $3, is_public = $4,
                 region_code = $5, region_name = $6
             WHERE dataset_id = $1",
        )
        .bind(dataset_id)
        .bind(created_by)
        .bind(description)
        .bind(req.is_public)
        .bind(region_code)
        .bind(region_name)
        .execute(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入数据集创建人与区划信息失败: {e}")))?;

        for (item_id, acq_time) in &resolved_items {
            // 若该景下已有 derived_mask / labels 资产，自动关联为 label_asset_id
            let label_asset_id: Option<Uuid> = sqlx::query_scalar(
                "SELECT asset_id FROM cc_imagery_assets
                 WHERE item_id = $1 AND (asset_role = 'labels' OR asset_key = 'derived_mask')
                 ORDER BY created_at DESC LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("查询关联标注资产失败: {e}")))?;

            sqlx::query(
                "INSERT INTO cc_model_dataset_items (
                    dataset_id, item_id, item_acq_time, role, label_asset_id
                ) VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(dataset_id)
            .bind(item_id)
            .bind(acq_time)
            .bind(role)
            .bind(label_asset_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                CatalogError::Internal(format!("写入 cc_model_dataset_items 失败: {e}"))
            })?;
        }

        if !resolved_items.is_empty() {
            sqlx::query(
                "WITH ranked AS (
                    SELECT
                        di.item_id,
                        (ROW_NUMBER() OVER (
                            ORDER BY
                                COALESCE(ROUND(i.cloud_cover::numeric, 0), 0) ASC,
                                i.acquisition_time DESC NULLS LAST,
                                di.item_id ASC
                        ) - 1)::int4 AS seq
                    FROM cc_model_dataset_items di
                    LEFT JOIN cc_imagery_items i
                      ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
                    WHERE di.dataset_id = $1
                 )
                 UPDATE cc_model_dataset_items di
                 SET sort_order = ranked.seq
                 FROM ranked
                 WHERE di.dataset_id = $1 AND di.item_id = ranked.item_id",
            )
            .bind(dataset_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("初始化数据集影像镶嵌顺序失败: {e}")))?;
        }

        let init_count = resolved_items.len() as i32;
        let vis_label = if req.is_public {
            "开放共享"
        } else {
            "私有"
        };
        let create_summary = format!("创建数据集（初始 {init_count} 景 · {vis_label}）");
        let create_details = json!({
            "item_count": init_count,
            "is_public": req.is_public,
            "task_type": req.task_type.trim(),
        });
        sqlx::query(
            "INSERT INTO cc_dataset_activity_logs (
                dataset_id, action_type, actor, item_delta, summary, details
             ) VALUES ($1, 'CREATE', $2, $3, $4, $5)",
        )
        .bind(dataset_id)
        .bind(created_by)
        .bind(init_count)
        .bind(&create_summary)
        .bind(&create_details)
        .execute(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入数据集创建历史记录失败: {e}")))?;

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交数据集事务失败: {e}")))?;

        self.recompute_dataset_spatial_metrics(dataset_id).await?;

        if req.freeze {
            self.freeze_model_dataset(code, Some(created_by)).await
        } else {
            self.get_model_dataset(code)
                .await?
                .ok_or_else(|| CatalogError::Internal("创建后未能读取数据集".into()))
        }
    }

    /// 列出数据集；`owner` 为 `Some` 时返回该用户创建及参与协作的数据集。
    pub async fn list_model_datasets(
        &self,
        owner: Option<&str>,
    ) -> Result<Vec<ModelDataset>, CatalogError> {
        let scope = if owner.is_some() { "mine" } else { "all" };
        self.list_model_datasets_filtered(owner, scope, None).await
    }

    /// 按用户可见性、协作权限与搜索关键字列出数据集：
    /// - `scope_mode = "all"`：管理员查看全库数据集；
    /// - `scope_mode = "mine"`：本人创建 + 本人参与协作（`read`/`write`）的数据集；
    /// - `scope_mode = "appendable"`：本人创建 + 本人具有 `write` 协作权限 + 开放共享数据集；
    /// - `scope_mode = "visible"`：本人创建 + 本人参与协作（`read`/`write`） + 开放共享数据集。
    pub async fn list_model_datasets_filtered(
        &self,
        viewer: Option<&str>,
        scope_mode: &str,
        search_query: Option<&str>,
    ) -> Result<Vec<ModelDataset>, CatalogError> {
        let q_norm = search_query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{s}%"));

        let rows = sqlx::query(
            "SELECT md.dataset_id, md.code, md.name, md.task_type,
                    CASE WHEN md.aoi_geom IS NOT NULL THEN ST_AsGeoJSON(md.aoi_geom)::jsonb ELSE NULL END AS aoi_geojson,
                    md.filter_criteria, md.patch_spec, md.item_count, md.is_frozen, md.manifest_sha256, md.created_at,
                    md.created_by, md.locked_by, md.locked_at, md.description, md.is_public,
                    md.region_code, md.region_name,
                    md.region_area_km2::float8 AS region_area_km2,
                    md.coverage_pct::float8 AS coverage_pct,
                    md.overlap_pct::float8 AS overlap_pct,
                    COALESCE((
                        SELECT SUM(pa.file_size_bytes)::bigint
                        FROM cc_model_dataset_items mdi
                        CROSS JOIN LATERAL (
                            SELECT ia.file_size_bytes
                            FROM cc_imagery_assets ia
                            WHERE ia.item_id = mdi.item_id
                              AND ia.storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')
                              AND ia.asset_key IN ('analytic_cog', 'visual_cog', 'raw_archive')
                              AND ia.file_size_bytes IS NOT NULL
                            ORDER BY CASE ia.asset_key
                                WHEN 'analytic_cog' THEN 1
                                WHEN 'visual_cog' THEN 2
                                WHEN 'raw_archive' THEN 3
                                ELSE 4
                            END ASC,
                            ia.file_size_bytes DESC
                            LIMIT 1
                        ) pa
                        WHERE mdi.dataset_id = md.dataset_id
                    ), 0)::bigint AS total_size_bytes,
                    CASE
                        WHEN $1::text IS NOT NULL AND md.created_by = $1 THEN 'owner'
                        WHEN dc.permission IS NOT NULL THEN dc.permission
                        ELSE NULL
                    END AS my_permission
             FROM cc_model_datasets md
             LEFT JOIN cc_dataset_collaborators dc
                    ON dc.dataset_id = md.dataset_id
                   AND ($1::text IS NOT NULL AND dc.username = $1)
             WHERE (
                    $2 = 'all'
                    OR ($2 = 'mine' AND $1::text IS NOT NULL AND (md.created_by = $1 OR dc.permission IS NOT NULL))
                    OR ($2 = 'appendable' AND $1::text IS NOT NULL AND (md.created_by = $1 OR md.is_public = TRUE OR dc.permission = 'write'))
                    OR ($2 = 'visible' AND $1::text IS NOT NULL AND (md.created_by = $1 OR md.is_public = TRUE OR dc.permission IS NOT NULL))
             )
               AND (
                    $3::text IS NULL
                    OR md.name ILIKE $3
                    OR md.code ILIKE $3
                    OR md.task_type ILIKE $3
                    OR COALESCE(md.created_by, '') ILIKE $3
                    OR COALESCE(md.description, '') ILIKE $3
                    OR COALESCE(md.region_name, '') ILIKE $3
               )
             ORDER BY md.created_at DESC",
        )
        .bind(viewer)
        .bind(scope_mode)
        .bind(q_norm)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询模型数据集列表失败: {e}")))?;

        Ok(rows.into_iter().map(map_model_dataset_row).collect())
    }

    /// 删除数据集（级联移除 `cc_model_dataset_items` 成员关联，不删除任何影像或资产）。
    pub async fn delete_model_dataset(&self, dataset_id: Uuid) -> Result<(), CatalogError> {
        let res = sqlx::query("DELETE FROM cc_model_datasets WHERE dataset_id = $1")
            .bind(dataset_id)
            .execute(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("删除数据集失败: {e}")))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::NotFound("数据集不存在或已被删除".into()));
        }
        Ok(())
    }

    /// 管理员彻底删除单景影像及其关联资产/商业渠道/数据集引用，返回被删资产列表以便调用方清理物理存储文件。
    pub async fn delete_imagery_item(
        &self,
        id_or_stac: &str,
    ) -> Result<(Uuid, String, Vec<ImageryAsset>, Vec<Uuid>), CatalogError> {
        let item = self
            .get_item(id_or_stac)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id_or_stac}")))?;
        let assets = self.list_assets(item.id).await?;

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启删除影像事务失败: {e}")))?;

        let affected_dataset_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT dataset_id FROM cc_model_dataset_items WHERE item_id = $1",
        )
        .bind(item.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询关联数据集失败: {e}")))?;

        if !affected_dataset_ids.is_empty() {
            sqlx::query("DELETE FROM cc_model_dataset_items WHERE item_id = $1")
                .bind(item.id)
                .execute(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("清理数据集影像关联失败: {e}")))?;

            for ds_id in &affected_dataset_ids {
                sqlx::query(
                    "UPDATE cc_model_datasets
                     SET item_count = (SELECT COUNT(*)::int FROM cc_model_dataset_items WHERE dataset_id = $1),
                         updated_at = NOW()
                     WHERE dataset_id = $1",
                )
                .bind(ds_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("更新数据集景数失败: {e}")))?;
            }
        }

        sqlx::query("UPDATE cc_ingest_jobs SET target_item_id = NULL WHERE target_item_id = $1")
            .bind(item.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("解除入库任务关联失败: {e}")))?;

        sqlx::query("DELETE FROM cc_imagery_offerings WHERE item_id = $1")
            .bind(item.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("清理商业渠道记录失败: {e}")))?;

        sqlx::query("DELETE FROM cc_imagery_assets WHERE item_id = $1")
            .bind(item.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("清理影像资产记录失败: {e}")))?;

        let del_res =
            sqlx::query("DELETE FROM cc_imagery_items WHERE id = $1 AND acquisition_time = $2")
                .bind(item.id)
                .bind(item.acquisition_time)
                .execute(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("删除主影像记录失败: {e}")))?;

        if del_res.rows_affected() == 0 {
            return Err(CatalogError::NotFound("影像条目不存在或已被删除".into()));
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交删除影像事务失败: {e}")))?;

        for ds_id in &affected_dataset_ids {
            if let Err(err) = self.recompute_dataset_spatial_metrics(*ds_id).await {
                tracing::warn!("删除影像后重算数据集 {ds_id} 覆盖度/重叠度失败: {err}");
            }
        }

        Ok((item.id, item.stac_id, assets, affected_dataset_ids))
    }

    /// 活跃用户目录检索（供共享「用户选择对话框」使用，仅返回 `is_disabled = FALSE` 账号）。
    pub async fn search_user_directory(
        &self,
        query: Option<&str>,
    ) -> Result<Vec<UserDirectoryEntry>, CatalogError> {
        let q_norm = query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{s}%"));
        let rows = sqlx::query(
            "SELECT username, display_name, auth_source, email
             FROM cc_admin_users
             WHERE is_disabled = FALSE
               AND (
                    $1::text IS NULL
                    OR username ILIKE $1
                    OR COALESCE(display_name, '') ILIKE $1
                    OR COALESCE(email, '') ILIKE $1
               )
             ORDER BY (username = 'admin') DESC, username ASC
             LIMIT 200",
        )
        .bind(q_norm)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("检索用户目录失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| UserDirectoryEntry {
                username: r.get("username"),
                display_name: r.get("display_name"),
                auth_source: r.get("auth_source"),
                email: r.get("email"),
            })
            .collect())
    }

    pub async fn get_dataset_collaborator_permission(
        &self,
        dataset_id: Uuid,
        username: &str,
    ) -> Result<Option<String>, CatalogError> {
        sqlx::query_scalar(
            "SELECT permission FROM cc_dataset_collaborators
             WHERE dataset_id = $1 AND username = $2",
        )
        .bind(dataset_id)
        .bind(username)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集协作权限失败: {e}")))
    }

    pub async fn list_dataset_collaborators(
        &self,
        dataset_id: Uuid,
    ) -> Result<Vec<DatasetCollaborator>, CatalogError> {
        let rows = sqlx::query(
            "SELECT dc.username, u.display_name, u.auth_source, u.email,
                    dc.permission, dc.added_by, dc.created_at, dc.updated_at
             FROM cc_dataset_collaborators dc
             JOIN cc_admin_users u ON u.username = dc.username
             WHERE dc.dataset_id = $1
             ORDER BY (dc.permission = 'write') DESC, dc.created_at ASC",
        )
        .bind(dataset_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集协作者列表失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| DatasetCollaborator {
                username: r.get("username"),
                display_name: r.get("display_name"),
                auth_source: r.get("auth_source"),
                email: r.get("email"),
                permission: r.get("permission"),
                added_by: r.get("added_by"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
            .collect())
    }

    pub async fn upsert_dataset_collaborators(
        &self,
        dataset_id: Uuid,
        owner_username: Option<&str>,
        usernames: &[String],
        permission: &str,
        added_by: &str,
    ) -> Result<Vec<DatasetCollaborator>, CatalogError> {
        if permission != "read" && permission != "write" {
            return Err(CatalogError::InvalidInput(
                "协作者权限仅支持 read（可读）或 write（可写）".into(),
            ));
        }
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启协作者更新事务失败: {e}")))?;

        for raw in usernames {
            let uname = raw.trim();
            if uname.is_empty() {
                continue;
            }
            if owner_username == Some(uname) {
                continue;
            }
            let exists: Option<bool> = sqlx::query_scalar(
                "SELECT TRUE FROM cc_admin_users WHERE username = $1 AND is_disabled = FALSE",
            )
            .bind(uname)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("校验协作者用户存在性失败: {e}")))?;
            if exists.is_none() {
                return Err(CatalogError::NotFound(format!(
                    "用户 '{uname}' 不存在或已被停用"
                )));
            }
            sqlx::query(
                "INSERT INTO cc_dataset_collaborators (dataset_id, username, permission, added_by, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, NOW(), NOW())
                 ON CONFLICT (dataset_id, username) DO UPDATE
                   SET permission = EXCLUDED.permission,
                       updated_at = NOW()",
            )
            .bind(dataset_id)
            .bind(uname)
            .bind(permission)
            .bind(added_by)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入数据集协作者失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交协作者更新事务失败: {e}")))?;
        self.list_dataset_collaborators(dataset_id).await
    }

    pub async fn remove_dataset_collaborator(
        &self,
        dataset_id: Uuid,
        username: &str,
    ) -> Result<(), CatalogError> {
        let res = sqlx::query(
            "DELETE FROM cc_dataset_collaborators WHERE dataset_id = $1 AND username = $2",
        )
        .bind(dataset_id)
        .bind(username.trim())
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("移除数据集协作者失败: {e}")))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::NotFound("该协作者不在当前数据集中".into()));
        }
        Ok(())
    }

    pub async fn list_dataset_access_tokens(
        &self,
        dataset_id: Uuid,
    ) -> Result<Vec<DatasetAccessTokenView>, CatalogError> {
        let rows = sqlx::query(
            "SELECT token_id, dataset_id, name, token_prefix, permission,
                    expires_at, last_used_at, created_by, created_at
             FROM cc_dataset_access_tokens
             WHERE dataset_id = $1
             ORDER BY created_at DESC",
        )
        .bind(dataset_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集 AccessToken 列表失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| DatasetAccessTokenView {
                token_id: r.get("token_id"),
                dataset_id: r.get("dataset_id"),
                name: r.get("name"),
                token_prefix: r.get("token_prefix"),
                permission: r.get("permission"),
                expires_at: r.get("expires_at"),
                last_used_at: r.get("last_used_at"),
                created_by: r.get("created_by"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_dataset_access_token(
        &self,
        dataset_id: Uuid,
        name: &str,
        token_prefix: &str,
        token_hash: &str,
        permission: &str,
        expires_at: Option<DateTime<Utc>>,
        created_by: &str,
    ) -> Result<DatasetAccessTokenView, CatalogError> {
        if permission != "read" && permission != "write" {
            return Err(CatalogError::InvalidInput(
                "AccessToken 权限仅支持 read（可读）或 write（可写）".into(),
            ));
        }
        let clean_name = name.trim();
        if clean_name.is_empty() || clean_name.chars().count() > 64 {
            return Err(CatalogError::InvalidInput(
                "AccessToken 名称长度须在 1~64 个字符之间".into(),
            ));
        }
        let row = sqlx::query(
            "INSERT INTO cc_dataset_access_tokens
                (dataset_id, name, token_prefix, token_hash, permission, expires_at, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             RETURNING token_id, dataset_id, name, token_prefix, permission,
                       expires_at, last_used_at, created_by, created_at",
        )
        .bind(dataset_id)
        .bind(clean_name)
        .bind(token_prefix)
        .bind(token_hash)
        .bind(permission)
        .bind(expires_at)
        .bind(created_by)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建数据集 AccessToken 失败: {e}")))?;

        Ok(DatasetAccessTokenView {
            token_id: row.get("token_id"),
            dataset_id: row.get("dataset_id"),
            name: row.get("name"),
            token_prefix: row.get("token_prefix"),
            permission: row.get("permission"),
            expires_at: row.get("expires_at"),
            last_used_at: row.get("last_used_at"),
            created_by: row.get("created_by"),
            created_at: row.get("created_at"),
        })
    }

    pub async fn revoke_dataset_access_token(
        &self,
        dataset_id: Uuid,
        token_id: Uuid,
    ) -> Result<(), CatalogError> {
        let res = sqlx::query(
            "DELETE FROM cc_dataset_access_tokens WHERE dataset_id = $1 AND token_id = $2",
        )
        .bind(dataset_id)
        .bind(token_id)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("吊销数据集 AccessToken 失败: {e}")))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::NotFound("未找到对应的 AccessToken".into()));
        }
        Ok(())
    }

    /// 校验数据集级 AccessToken 哈希并异步刷新 `last_used_at`，返回 `(token_id, name, permission)`。
    pub async fn verify_and_touch_dataset_access_token(
        &self,
        dataset_id: Uuid,
        token_hash: &str,
    ) -> Result<Option<(Uuid, String, String)>, CatalogError> {
        let row = sqlx::query(
            "UPDATE cc_dataset_access_tokens
             SET last_used_at = NOW()
             WHERE dataset_id = $1
               AND token_hash = $2
               AND (expires_at IS NULL OR expires_at > NOW())
             RETURNING token_id, name, permission",
        )
        .bind(dataset_id)
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("校验数据集 AccessToken 失败: {e}")))?;

        Ok(row.map(|r| (r.get("token_id"), r.get("name"), r.get("permission"))))
    }

    pub async fn get_model_dataset(
        &self,
        code_or_id: &str,
    ) -> Result<Option<ModelDataset>, CatalogError> {
        let row = if let Ok(uuid) = Uuid::parse_str(code_or_id) {
            sqlx::query(
                "SELECT md.dataset_id, md.code, md.name, md.task_type,
                        CASE WHEN md.aoi_geom IS NOT NULL THEN ST_AsGeoJSON(md.aoi_geom)::jsonb ELSE NULL END AS aoi_geojson,
                        md.filter_criteria, md.patch_spec, md.item_count, md.is_frozen, md.manifest_sha256, md.created_at,
                        md.created_by, md.locked_by, md.locked_at, md.description, md.is_public,
                        md.region_code, md.region_name,
                        md.region_area_km2::float8 AS region_area_km2,
                        md.coverage_pct::float8 AS coverage_pct,
                        md.overlap_pct::float8 AS overlap_pct,
                        COALESCE((
                            SELECT SUM(pa.file_size_bytes)::bigint
                            FROM cc_model_dataset_items mdi
                            CROSS JOIN LATERAL (
                                SELECT ia.file_size_bytes
                                FROM cc_imagery_assets ia
                                WHERE ia.item_id = mdi.item_id
                                  AND ia.storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')
                                  AND ia.asset_key IN ('analytic_cog', 'visual_cog', 'raw_archive')
                                  AND ia.file_size_bytes IS NOT NULL
                                ORDER BY CASE ia.asset_key
                                    WHEN 'analytic_cog' THEN 1
                                    WHEN 'visual_cog' THEN 2
                                    WHEN 'raw_archive' THEN 3
                                    ELSE 4
                                END ASC,
                                ia.file_size_bytes DESC
                                LIMIT 1
                            ) pa
                            WHERE mdi.dataset_id = md.dataset_id
                        ), 0)::bigint AS total_size_bytes
                 FROM cc_model_datasets md
                 WHERE md.dataset_id = $1",
            )
            .bind(uuid)
            .fetch_optional(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT md.dataset_id, md.code, md.name, md.task_type,
                        CASE WHEN md.aoi_geom IS NOT NULL THEN ST_AsGeoJSON(md.aoi_geom)::jsonb ELSE NULL END AS aoi_geojson,
                        md.filter_criteria, md.patch_spec, md.item_count, md.is_frozen, md.manifest_sha256, md.created_at,
                        md.created_by, md.locked_by, md.locked_at, md.description, md.is_public,
                        md.region_code, md.region_name,
                        md.region_area_km2::float8 AS region_area_km2,
                        md.coverage_pct::float8 AS coverage_pct,
                        md.overlap_pct::float8 AS overlap_pct,
                        COALESCE((
                            SELECT SUM(pa.file_size_bytes)::bigint
                            FROM cc_model_dataset_items mdi
                            CROSS JOIN LATERAL (
                                SELECT ia.file_size_bytes
                                FROM cc_imagery_assets ia
                                WHERE ia.item_id = mdi.item_id
                                  AND ia.storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')
                                  AND ia.asset_key IN ('analytic_cog', 'visual_cog', 'raw_archive')
                                  AND ia.file_size_bytes IS NOT NULL
                                ORDER BY CASE ia.asset_key
                                    WHEN 'analytic_cog' THEN 1
                                    WHEN 'visual_cog' THEN 2
                                    WHEN 'raw_archive' THEN 3
                                    ELSE 4
                                END ASC,
                                ia.file_size_bytes DESC
                                LIMIT 1
                            ) pa
                            WHERE mdi.dataset_id = md.dataset_id
                        ), 0)::bigint AS total_size_bytes
                 FROM cc_model_datasets md
                 WHERE md.code = $1",
            )
            .bind(code_or_id.trim())
            .fetch_optional(&self.pool)
            .await
        }
        .map_err(|e| CatalogError::Internal(format!("查询模型数据集详情失败: {e}")))?;

        Ok(row.map(map_model_dataset_row))
    }

    /// 冻结模型数据集并重新计算确定性 `manifest_sha256` 指纹，保障训练与评测 100% 可复现。
    pub async fn freeze_model_dataset(
        &self,
        code_or_id: &str,
        locked_by: Option<&str>,
    ) -> Result<ModelDataset, CatalogError> {
        let prev = self.get_model_dataset(code_or_id).await?;
        let manifest = self.get_model_dataset_manifest(code_or_id).await?;
        let was_same_lock = prev.as_ref().is_some_and(|d| {
            d.is_frozen && d.manifest_sha256.as_deref() == Some(manifest.manifest_sha256.as_str())
        });
        sqlx::query(
            "UPDATE cc_model_datasets
             SET is_frozen = TRUE, manifest_sha256 = $2,
                 locked_by = COALESCE($3, locked_by),
                 locked_at = NOW()
             WHERE dataset_id = $1",
        )
        .bind(manifest.dataset_id)
        .bind(&manifest.manifest_sha256)
        .bind(locked_by)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("冻结模型数据集失败: {e}")))?;

        if !was_same_lock {
            let actor_name = locked_by
                .filter(|s| !s.trim().is_empty())
                .or_else(|| prev.as_ref().and_then(|d| d.created_by.as_deref()))
                .unwrap_or("admin");
            let sha_short = &manifest.manifest_sha256[..10.min(manifest.manifest_sha256.len())];
            let summary = format!("锁定数据集版本（{sha_short}…）");
            let details = json!({
                "manifest_sha256": manifest.manifest_sha256,
                "item_count": manifest.items.len(),
            });
            self.append_dataset_activity_log(
                manifest.dataset_id,
                "LOCK",
                actor_name,
                0,
                &summary,
                &details,
            )
            .await?;
        }

        self.get_model_dataset(&manifest.dataset_id.to_string())
            .await?
            .ok_or_else(|| CatalogError::NotFound("冻结后未找到数据集".into()))
    }

    /// 将已锁定数据集切换回“草稿未锁定”状态，清空固化指纹以便继续编辑参数或增删影像。
    pub async fn unfreeze_model_dataset(
        &self,
        code_or_id: &str,
        unlocked_by: Option<&str>,
    ) -> Result<ModelDataset, CatalogError> {
        let ds = self
            .get_model_dataset(code_or_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
        sqlx::query(
            "UPDATE cc_model_datasets
             SET is_frozen = FALSE, manifest_sha256 = NULL, locked_by = NULL, locked_at = NULL
             WHERE dataset_id = $1",
        )
        .bind(ds.dataset_id)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("解锁数据集失败: {e}")))?;

        if ds.is_frozen {
            let actor_name = unlocked_by
                .filter(|s| !s.trim().is_empty())
                .or(ds.created_by.as_deref())
                .unwrap_or("admin");
            let details = json!({
                "previous_manifest_sha256": ds.manifest_sha256,
            });
            self.append_dataset_activity_log(
                ds.dataset_id,
                "UNLOCK",
                actor_name,
                0,
                "解锁数据集版本（转为草稿可编辑）",
                &details,
            )
            .await?;
        }

        self.get_model_dataset(&ds.dataset_id.to_string())
            .await?
            .ok_or_else(|| CatalogError::NotFound("解锁后未找到数据集".into()))
    }

    /// 编辑模型数据集：支持修改名称/用途/备注/切片规格、切换锁定/草稿状态，以及追加/移除关联影像。
    pub async fn update_model_dataset(
        &self,
        code_or_id: &str,
        req: &UpdateModelDatasetRequest,
        actor: &str,
    ) -> Result<ModelDataset, CatalogError> {
        let ds = self
            .get_model_dataset(code_or_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;

        let role = match req.default_role.trim() {
            "" => "train",
            "train" | "val" | "test" | "inference" => req.default_role.trim(),
            other => {
                return Err(CatalogError::InvalidInput(format!(
                    "不支持的数据集样本角色: {other}"
                )));
            }
        };

        let mutating_spec_or_items = req.patch_spec.is_some()
            || !req.add_item_ids.is_empty()
            || !req.remove_item_ids.is_empty();

        // 若数据集当前已锁定，且调用方未显式传入 is_frozen 状态（既未解锁也未重新签发版本），拒绝静默篡改锁定内容
        if ds.is_frozen && req.is_frozen.is_none() && mutating_spec_or_items {
            return Err(CatalogError::Conflict(
                "数据集当前处于“已锁定版本”状态，请先将状态切换为“草稿可编辑”后再修改切片参数或增删影像"
                    .into(),
            ));
        }

        let next_name = match req.name.as_deref() {
            Some(n) => {
                let t = n.trim();
                if t.is_empty() {
                    return Err(CatalogError::InvalidInput("数据集名称不能为空".into()));
                }
                t.to_string()
            }
            None => ds.name.clone(),
        };

        let next_task = match req.task_type.as_deref() {
            Some(t) => {
                let s = t.trim();
                if s.is_empty() {
                    return Err(CatalogError::InvalidInput("任务用途不能为空".into()));
                }
                s.to_string()
            }
            None => ds.task_type.clone(),
        };

        let next_desc = match req.description.as_deref() {
            Some(d) => {
                let s = d.trim();
                if s.is_empty() {
                    None
                } else {
                    Some(s.chars().take(500).collect::<String>())
                }
            }
            None => ds.description.clone(),
        };

        let next_patch = match req.patch_spec {
            Some(ref p) => {
                if !p.is_object() {
                    return Err(CatalogError::InvalidInput(
                        "patch_spec 必须为 JSON 对象".into(),
                    ));
                }
                p.clone()
            }
            None => ds.patch_spec.clone(),
        };

        let mut resolved_remove_ids: Vec<Uuid> = Vec::new();
        for raw_id in &req.remove_item_ids {
            let trimmed = raw_id.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(u) = Uuid::parse_str(trimmed) {
                resolved_remove_ids.push(u);
            } else if let Some(item) = self.get_item(trimmed).await? {
                resolved_remove_ids.push(item.id);
            }
        }

        let mut resolved_add_items: Vec<(Uuid, DateTime<Utc>)> = Vec::new();
        for raw_id in &req.add_item_ids {
            let trimmed = raw_id.trim();
            if trimmed.is_empty() {
                continue;
            }
            let item = self
                .get_item(trimmed)
                .await?
                .ok_or_else(|| CatalogError::NotFound(format!("待添加的影像不存在: {trimmed}")))?;
            if !resolved_add_items.iter().any(|(id, _)| *id == item.id) {
                resolved_add_items.push((item.id, item.acquisition_time));
            }
        }

        let new_aoi_norm_str = if req.clear_region {
            None
        } else if let Some(ref raw_aoi) = req.aoi_geojson {
            Some(
                NormalizedFootprint::from_geojson(raw_aoi)?
                    .to_geojson()
                    .to_string(),
            )
        } else {
            None
        };
        let next_region_code = if req.clear_region {
            None
        } else if let Some(ref rc) = req.region_code {
            let t = rc.trim();
            (!t.is_empty()).then(|| t.chars().take(32).collect::<String>())
        } else {
            ds.region_code.clone()
        };
        let next_region_name = if req.clear_region {
            None
        } else if let Some(ref rn) = req.region_name {
            let t = rn.trim();
            (!t.is_empty()).then(|| t.chars().take(128).collect::<String>())
        } else {
            ds.region_name.clone()
        };

        let next_public = req.is_public.unwrap_or(ds.is_public);
        let target_frozen = req.is_frozen.unwrap_or(ds.is_frozen);
        let need_reset_lock = !target_frozen || !ds.is_frozen || mutating_spec_or_items;

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启编辑数据集事务失败: {e}")))?;

        if req.clear_region {
            sqlx::query(
                "UPDATE cc_model_datasets
                 SET aoi_geom = NULL, region_code = NULL, region_name = NULL,
                     region_area_km2 = NULL, coverage_pct = NULL
                 WHERE dataset_id = $1",
            )
            .bind(ds.dataset_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("清空数据集行政区划失败: {e}")))?;
        } else if let Some(ref aoi_str) = new_aoi_norm_str {
            sqlx::query(
                "UPDATE cc_model_datasets
                 SET aoi_geom = ST_Multi(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($2), 4326))),
                     region_code = $3,
                     region_name = $4
                 WHERE dataset_id = $1",
            )
            .bind(ds.dataset_id)
            .bind(aoi_str)
            .bind(&next_region_code)
            .bind(&next_region_name)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("更新数据集行政区划边界失败: {e}")))?;
        } else if req.region_code.is_some() || req.region_name.is_some() {
            sqlx::query(
                "UPDATE cc_model_datasets
                 SET region_code = $2, region_name = $3
                 WHERE dataset_id = $1",
            )
            .bind(ds.dataset_id)
            .bind(&next_region_code)
            .bind(&next_region_name)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("更新数据集行政区划名称失败: {e}")))?;
        }

        let mut actual_removed: u64 = 0;
        for rem_id in &resolved_remove_ids {
            let res = sqlx::query(
                "DELETE FROM cc_model_dataset_items WHERE dataset_id = $1 AND item_id = $2",
            )
            .bind(ds.dataset_id)
            .bind(rem_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("移除数据集关联影像失败: {e}")))?;
            actual_removed += res.rows_affected();
        }

        let mut actual_added: u64 = 0;
        let add_base_offset = -(resolved_add_items.len() as i32) - 10;
        for (add_idx, (item_id, acq_time)) in resolved_add_items.iter().enumerate() {
            let label_asset_id: Option<Uuid> = sqlx::query_scalar(
                "SELECT asset_id FROM cc_imagery_assets
                 WHERE item_id = $1 AND (asset_role = 'labels' OR asset_key = 'derived_mask')
                 ORDER BY created_at DESC LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("查询关联标注资产失败: {e}")))?;

            let temp_sort_order = add_base_offset + (add_idx as i32);
            let res = sqlx::query(
                "INSERT INTO cc_model_dataset_items (
                    dataset_id, item_id, item_acq_time, role, label_asset_id, sort_order
                ) VALUES ($1, $2, $3, $4, $5, $6)
                ON CONFLICT (dataset_id, item_id) DO NOTHING",
            )
            .bind(ds.dataset_id)
            .bind(item_id)
            .bind(acq_time)
            .bind(role)
            .bind(label_asset_id)
            .bind(temp_sort_order)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("追加数据集关联影像失败: {e}")))?;
            actual_added += res.rows_affected();
        }

        if actual_added > 0 || actual_removed > 0 {
            sqlx::query(
                "WITH ranked AS (
                    SELECT
                        di.item_id,
                        (ROW_NUMBER() OVER (
                            ORDER BY
                                CASE WHEN di.sort_order < 0 THEN 0 ELSE 1 END ASC,
                                CASE WHEN di.sort_order < 0 THEN COALESCE(ROUND(i.cloud_cover::numeric, 0), 0) ELSE 0 END ASC,
                                CASE WHEN di.sort_order < 0 THEN EXTRACT(EPOCH FROM i.acquisition_time) ELSE 0 END DESC NULLS LAST,
                                di.sort_order ASC,
                                di.item_id ASC
                        ) - 1)::int4 AS seq
                    FROM cc_model_dataset_items di
                    LEFT JOIN cc_imagery_items i
                      ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
                    WHERE di.dataset_id = $1
                 )
                 UPDATE cc_model_dataset_items di
                 SET sort_order = ranked.seq
                 FROM ranked
                 WHERE di.dataset_id = $1 AND di.item_id = ranked.item_id",
            )
            .bind(ds.dataset_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("重整数据集影像镶嵌序号失败: {e}")))?;
        }

        if need_reset_lock {
            sqlx::query(
                "UPDATE cc_model_datasets
                 SET name = $2,
                     task_type = $3,
                     description = $4,
                     patch_spec = $5,
                     is_public = $6,
                     item_count = (SELECT COUNT(*)::int FROM cc_model_dataset_items WHERE dataset_id = $1),
                     is_frozen = FALSE,
                     manifest_sha256 = NULL,
                     locked_by = NULL,
                     locked_at = NULL
                 WHERE dataset_id = $1",
            )
            .bind(ds.dataset_id)
            .bind(&next_name)
            .bind(&next_task)
            .bind(&next_desc)
            .bind(&next_patch)
            .bind(next_public)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("更新数据集元数据失败: {e}")))?;
        } else {
            sqlx::query(
                "UPDATE cc_model_datasets
                 SET name = $2,
                     task_type = $3,
                     description = $4,
                     is_public = $5
                 WHERE dataset_id = $1",
            )
            .bind(ds.dataset_id)
            .bind(&next_name)
            .bind(&next_task)
            .bind(&next_desc)
            .bind(next_public)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("更新数据集描述信息失败: {e}")))?;
        }

        let final_item_count: i32 =
            sqlx::query_scalar("SELECT item_count FROM cc_model_datasets WHERE dataset_id = $1")
                .bind(ds.dataset_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("读取更新后数据集景数失败: {e}")))?;

        let actor_clean = if actor.trim().is_empty() {
            "admin"
        } else {
            actor.trim()
        };

        if actual_added > 0 {
            let summary = format!("添加 {actual_added} 景影像（共 {final_item_count} 景）");
            let details = json!({
                "added_count": actual_added,
                "item_count": final_item_count,
            });
            sqlx::query(
                "INSERT INTO cc_dataset_activity_logs (
                    dataset_id, action_type, actor, item_delta, summary, details
                 ) VALUES ($1, 'ADD_ITEMS', $2, $3, $4, $5)",
            )
            .bind(ds.dataset_id)
            .bind(actor_clean)
            .bind(actual_added as i32)
            .bind(&summary)
            .bind(&details)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入添加影像历史记录失败: {e}")))?;
        }

        if actual_removed > 0 {
            let summary = format!("移除 {actual_removed} 景影像（剩余 {final_item_count} 景）");
            let details = json!({
                "removed_count": actual_removed,
                "item_count": final_item_count,
            });
            sqlx::query(
                "INSERT INTO cc_dataset_activity_logs (
                    dataset_id, action_type, actor, item_delta, summary, details
                 ) VALUES ($1, 'REMOVE_ITEMS', $2, $3, $4, $5)",
            )
            .bind(ds.dataset_id)
            .bind(actor_clean)
            .bind(-(actual_removed as i32))
            .bind(&summary)
            .bind(&details)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入移除影像历史记录失败: {e}")))?;
        }

        if next_public != ds.is_public {
            let (act_type, summary) = if next_public {
                ("SET_PUBLIC", "切换为开放共享")
            } else {
                ("SET_PRIVATE", "切换为私有")
            };
            let details = json!({ "is_public": next_public });
            sqlx::query(
                "INSERT INTO cc_dataset_activity_logs (
                    dataset_id, action_type, actor, item_delta, summary, details
                 ) VALUES ($1, $2, $3, 0, $4, $5)",
            )
            .bind(ds.dataset_id)
            .bind(act_type)
            .bind(actor_clean)
            .bind(summary)
            .bind(&details)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入共享状态变更历史记录失败: {e}")))?;
        }

        let mut changed_fields: Vec<&str> = Vec::new();
        if next_name != ds.name {
            changed_fields.push("名称");
        }
        if next_task != ds.task_type {
            changed_fields.push("用途");
        }
        if next_desc != ds.description {
            changed_fields.push("备注");
        }
        if next_patch != ds.patch_spec {
            changed_fields.push("切片规格");
        }
        if req.clear_region
            || new_aoi_norm_str.is_some()
            || next_region_code != ds.region_code
            || next_region_name != ds.region_name
        {
            changed_fields.push("行政区划");
        }
        if !changed_fields.is_empty() {
            let summary = format!("更新数据集参数（{}）", changed_fields.join("、"));
            let details = json!({ "fields": changed_fields });
            sqlx::query(
                "INSERT INTO cc_dataset_activity_logs (
                    dataset_id, action_type, actor, item_delta, summary, details
                 ) VALUES ($1, 'UPDATE_META', $2, 0, $3, $4)",
            )
            .bind(ds.dataset_id)
            .bind(actor_clean)
            .bind(&summary)
            .bind(&details)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入参数变更历史记录失败: {e}")))?;
        }

        if ds.is_frozen && !target_frozen {
            let details = json!({
                "previous_manifest_sha256": ds.manifest_sha256,
            });
            sqlx::query(
                "INSERT INTO cc_dataset_activity_logs (
                    dataset_id, action_type, actor, item_delta, summary, details
                 ) VALUES ($1, 'UNLOCK', $2, 0, '解锁数据集版本（转为草稿可编辑）', $3)",
            )
            .bind(ds.dataset_id)
            .bind(actor_clean)
            .bind(&details)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入解锁历史记录失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交数据集更新事务失败: {e}")))?;

        let should_recompute_metrics = req.clear_region
            || req.aoi_geojson.is_some()
            || !resolved_add_items.is_empty()
            || !resolved_remove_ids.is_empty()
            || ds.overlap_pct.is_none();
        if should_recompute_metrics {
            self.recompute_dataset_spatial_metrics(ds.dataset_id)
                .await?;
        }

        let id_str = ds.dataset_id.to_string();
        if target_frozen && need_reset_lock {
            self.freeze_model_dataset(&id_str, Some(actor)).await
        } else {
            self.get_model_dataset(&id_str)
                .await?
                .ok_or_else(|| CatalogError::Internal("更新后未能读取数据集".into()))
        }
    }

    /// 追加单条数据集变更历史记录
    pub async fn append_dataset_activity_log(
        &self,
        dataset_id: Uuid,
        action_type: &str,
        actor: &str,
        item_delta: i32,
        summary: &str,
        details: &Value,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "INSERT INTO cc_dataset_activity_logs (
                dataset_id, action_type, actor, item_delta, summary, details
             ) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(dataset_id)
        .bind(action_type)
        .bind(actor)
        .bind(item_delta)
        .bind(summary)
        .bind(details)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入数据集变更历史记录失败: {e}")))?;
        Ok(())
    }

    /// 按时间倒序查询指定数据集的历史变更记录
    pub async fn list_dataset_activity_logs(
        &self,
        dataset_id: Uuid,
        limit: i64,
    ) -> Result<Vec<DatasetActivityLog>, CatalogError> {
        let clamped = limit.clamp(1, 200);
        let rows = sqlx::query(
            "SELECT log_id, dataset_id, action_type, actor, item_delta, summary, details, created_at
             FROM cc_dataset_activity_logs
             WHERE dataset_id = $1
             ORDER BY created_at DESC, log_id DESC
             LIMIT $2",
        )
        .bind(dataset_id)
        .bind(clamped)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集历史记录失败: {e}")))?;

        let mut logs = Vec::with_capacity(rows.len());
        for row in rows {
            logs.push(DatasetActivityLog {
                log_id: row.get("log_id"),
                dataset_id: row.get("dataset_id"),
                action_type: row.get("action_type"),
                actor: row.get("actor"),
                item_delta: row.get("item_delta"),
                summary: row.get("summary"),
                details: row.get("details"),
                created_at: row.get("created_at"),
            });
        }
        Ok(logs)
    }

    /// 基于 PostGIS `::geography` 椭球坐标系计算并持久化数据集的区域覆盖度（`coverage_pct`）与多景重叠度（`overlap_pct`）。
    pub async fn recompute_dataset_spatial_metrics(
        &self,
        dataset_id: Uuid,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE cc_model_datasets d
             SET
                 region_area_km2 = CASE
                     WHEN d.aoi_geom IS NOT NULL AND NOT ST_IsEmpty(d.aoi_geom)
                         THEN ROUND((COALESCE(NULLIF(ST_Area(d.aoi_geom::geography), 'NaN'::float8), 0.0) / 1000000.0)::numeric, 3)
                     ELSE NULL
                 END,
                 coverage_pct = sub.cov_pct,
                 overlap_pct = sub.ovl_pct
             FROM (
                 SELECT
                     CASE
                         WHEN ds.aoi_geom IS NULL OR ST_IsEmpty(ds.aoi_geom) THEN NULL
                         WHEN COALESCE(NULLIF(ST_Area(ds.aoi_geom::geography), 'NaN'::float8), 0.0) <= 0.0 THEN 0.00
                         ELSE LEAST(
                             100.00,
                             GREATEST(
                                 0.00,
                                 ROUND(
                                     (
                                         (CASE
                                             WHEN u.ugeom IS NULL OR ST_IsEmpty(u.ugeom) THEN 0.0
                                             ELSE COALESCE(NULLIF(ST_Area(u.ugeom::geography), 'NaN'::float8), 0.0)
                                          END)
                                         / NULLIF(ST_Area(ds.aoi_geom::geography), 'NaN'::float8)
                                         * 100.0
                                     )::numeric,
                                     2
                                 )
                             )
                         )
                     END AS cov_pct,
                     CASE
                         WHEN u.ugeom IS NULL OR ST_IsEmpty(u.ugeom) THEN 0.00
                         WHEN COALESCE(NULLIF(ST_Area(u.ugeom::geography), 'NaN'::float8), 0.0) <= 0.0 THEN 0.00
                         ELSE LEAST(
                             100.00,
                             GREATEST(
                                 0.00,
                                 ROUND(
                                     (
                                         (CASE
                                             WHEN ov.ogeom IS NULL OR ST_IsEmpty(ov.ogeom) THEN 0.0
                                             ELSE COALESCE(NULLIF(ST_Area(ov.ogeom::geography), 'NaN'::float8), 0.0)
                                          END)
                                         / NULLIF(ST_Area(u.ugeom::geography), 'NaN'::float8)
                                         * 100.0
                                     )::numeric,
                                     2
                                 )
                             )
                         )
                     END AS ovl_pct
                 FROM cc_model_datasets ds
                 LEFT JOIN LATERAL (
                     SELECT ST_CollectionExtract(
                         ST_MakeValid(
                             ST_UnaryUnion(
                                 ST_Collect(
                                     CASE
                                         WHEN ds.aoi_geom IS NOT NULL THEN
                                             ST_CollectionExtract(ST_MakeValid(ST_Intersection(i.footprint, ds.aoi_geom)), 3)
                                         ELSE
                                             i.footprint
                                     END
                                 )
                             )
                         ),
                         3
                     ) AS ugeom
                     FROM cc_model_dataset_items di
                     JOIN cc_imagery_items i ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
                     WHERE di.dataset_id = ds.dataset_id AND i.is_visible = TRUE
                 ) u ON TRUE
                 LEFT JOIN LATERAL (
                     WITH clipped AS (
                         SELECT
                             di.item_id,
                             CASE
                                 WHEN ds.aoi_geom IS NOT NULL THEN
                                     ST_CollectionExtract(ST_MakeValid(ST_Intersection(i.footprint, ds.aoi_geom)), 3)
                                 ELSE
                                     i.footprint
                             END AS geom
                         FROM cc_model_dataset_items di
                         JOIN cc_imagery_items i ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
                         WHERE di.dataset_id = ds.dataset_id AND i.is_visible = TRUE
                     ),
                     valid_c AS (
                         SELECT item_id, geom FROM clipped WHERE geom IS NOT NULL AND NOT ST_IsEmpty(geom)
                     )
                     SELECT ST_CollectionExtract(
                         ST_MakeValid(
                             ST_UnaryUnion(
                                 ST_Collect(ST_Intersection(a.geom, b.geom))
                             )
                         ),
                         3
                     ) AS ogeom
                     FROM valid_c a
                     JOIN valid_c b
                       ON a.item_id < b.item_id
                      AND a.geom && b.geom
                      AND ST_Intersects(a.geom, b.geom)
                 ) ov ON TRUE
                 WHERE ds.dataset_id = $1
             ) sub
             WHERE d.dataset_id = $1",
        )
        .bind(dataset_id)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("重算数据集空间覆盖度与重叠度失败: {e}")))?;
        Ok(())
    }

    pub async fn get_model_dataset_manifest(
        &self,
        code_or_id: &str,
    ) -> Result<ModelDatasetManifest, CatalogError> {
        let ds = self
            .get_model_dataset(code_or_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到模型数据集: {code_or_id}")))?;

        let rows = sqlx::query(
            "SELECT
                di.item_id, di.role, di.sort_order,
                i.stac_id, i.satellite_id, i.acquisition_time,
                i.gsd::float8 AS gsd, i.bbox
             FROM cc_model_dataset_items di
             JOIN cc_imagery_items i ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
             WHERE di.dataset_id = $1
             ORDER BY di.sort_order ASC, i.acquisition_time DESC, di.item_id ASC",
        )
        .bind(ds.dataset_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集关联影像条目失败: {e}")))?;

        let mut items = Vec::with_capacity(rows.len());
        let mut digest_hasher = Sha256::new();
        digest_hasher.update(ds.code.as_bytes());
        digest_hasher.update(b"|");
        digest_hasher.update(ds.patch_spec.to_string().as_bytes());

        for r in rows {
            let item_id: Uuid = r.get("item_id");
            let assets = self.list_assets(item_id).await?;
            let data_asset = assets
                .iter()
                .find(|a| a.asset_key == "visual_cog")
                .or_else(|| assets.iter().find(|a| a.asset_key == "analytic_cog"))
                .or_else(|| assets.iter().find(|a| a.asset_key == "raw_archive"));
            let label_asset = assets
                .iter()
                .find(|a| a.asset_role == "labels" || a.asset_key == "derived_mask");

            let bbox_vec: Vec<f64> = r.get("bbox");
            let bbox = if bbox_vec.len() >= 4 {
                [bbox_vec[0], bbox_vec[1], bbox_vec[2], bbox_vec[3]]
            } else {
                [-180.0, -90.0, 180.0, 90.0]
            };
            let stac_id: String = r.get("stac_id");
            let role: String = r.get("role");
            let sort_order: i32 = r.try_get("sort_order").unwrap_or(0);
            let data_sha = data_asset.and_then(|a| a.checksum_sha256.clone());
            let label_sha = label_asset.and_then(|a| a.checksum_sha256.clone());

            digest_hasher.update(b"\n");
            digest_hasher.update(item_id.as_bytes());
            digest_hasher.update(role.as_bytes());
            digest_hasher.update(sort_order.to_le_bytes());
            if let Some(ref s) = data_sha {
                digest_hasher.update(s.as_bytes());
            }
            if let Some(ref ls) = label_sha {
                digest_hasher.update(ls.as_bytes());
            }

            items.push(ModelDatasetManifestItem {
                item_id,
                stac_id,
                satellite_id: r.get("satellite_id"),
                acquisition_time: r.get("acquisition_time"),
                role,
                gsd: r.get("gsd"),
                bbox,
                data_asset_href: data_asset.map(|a| a.href.clone()),
                data_asset_sha256: data_sha,
                raster_meta: data_asset.and_then(|a| a.raster_meta.clone()),
                label_asset_href: label_asset.map(|a| a.href.clone()),
                label_asset_sha256: label_sha,
            });
        }

        let fresh_sha = hex_encode(&digest_hasher.finalize());
        let computed_sha = if ds.is_frozen {
            ds.manifest_sha256.clone().unwrap_or(fresh_sha)
        } else {
            fresh_sha
        };

        Ok(ModelDatasetManifest {
            dataset_id: ds.dataset_id,
            code: ds.code,
            name: ds.name,
            task_type: ds.task_type,
            is_frozen: ds.is_frozen,
            patch_spec: ds.patch_spec,
            item_count: items.len(),
            manifest_sha256: computed_sha,
            items,
        })
    }

    /// 查询版本化模型数据集的整体空间外接矩形 `[west, south, east, north]`（优先取具备本地高清 COG 原图的实际有效范围，避免未拉取的 `REMOTE_CATALOG` 整景大框稀释分辨率与拉远相机）。
    pub async fn get_dataset_mosaic_extent(
        &self,
        code_or_id: &str,
    ) -> Result<(ModelDataset, Option<[f64; 4]>), CatalogError> {
        let (ds, local_bbox, full_bbox, _) = self.list_dataset_mosaic_scenes(code_or_id).await?;
        Ok((ds, local_bbox.or(full_bbox)))
    }

    /// 返回模型数据集中所有可见条目的空间边界及是否已具备本地归档高清 COG 原图，同时计算本地 COG 紧凑包络框与全量包络框。
    pub async fn list_dataset_mosaic_scenes(
        &self,
        code_or_id: &str,
    ) -> Result<
        (
            ModelDataset,
            Option<[f64; 4]>,
            Option<[f64; 4]>,
            Vec<DatasetMosaicSceneEntry>,
        ),
        CatalogError,
    > {
        let ds = self
            .get_model_dataset(code_or_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到模型数据集: {code_or_id}")))?;

        let rows = sqlx::query(
            "SELECT
                i.id,
                i.stac_id,
                i.bbox,
                ST_AsGeoJSON(i.footprint)::jsonb AS footprint_geojson,
                i.has_quicklook,
                i.gsd::float8 AS gsd,
                i.cloud_cover::float8 AS cloud_cover,
                di.sort_order,
                i.acquisition_time,
                i.satellite_id,
                (
                    SELECT ia.file_size_bytes
                    FROM cc_imagery_assets ia
                    WHERE ia.item_id = i.id
                      AND ia.storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')
                      AND ia.asset_key IN ('analytic_cog', 'visual_cog', 'raw_archive')
                      AND ia.file_size_bytes IS NOT NULL
                    ORDER BY CASE ia.asset_key
                        WHEN 'analytic_cog' THEN 1
                        WHEN 'visual_cog' THEN 2
                        WHEN 'raw_archive' THEN 3
                        ELSE 4
                    END ASC,
                    ia.file_size_bytes DESC
                    LIMIT 1
                ) AS file_size_bytes,
                EXISTS (
                    SELECT 1
                    FROM cc_imagery_assets ia
                    WHERE ia.item_id = i.id
                      AND ia.storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')
                      AND ia.asset_key IN ('visual_cog', 'analytic_cog', 'raw_archive')
                ) AS has_local_cog,
                aj.status AS pull_job_status,
                CASE
                    WHEN aj.review_context IS NOT NULL
                     AND jsonb_typeof(aj.review_context->'progress_pct') = 'number'
                    THEN (aj.review_context->>'progress_pct')::int4
                    ELSE NULL
                END AS pull_progress_pct
             FROM cc_model_dataset_items di
             JOIN cc_imagery_items i ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
             LEFT JOIN LATERAL (
                 SELECT ij.status, ij.review_context
                 FROM cc_ingest_jobs ij
                 WHERE ij.target_item_id = i.id
                   AND ij.source_kind = 'REMOTE_PULL'
                   AND ij.status IN ('PENDING', 'UPLOADING', 'VALIDATING', 'NORMALIZING', 'INDEXING')
                 ORDER BY ij.created_at DESC
                 LIMIT 1
             ) aj ON TRUE
             WHERE di.dataset_id = $1 AND i.is_visible = TRUE
             ORDER BY di.sort_order ASC, COALESCE(ROUND(i.cloud_cover::numeric, 0), 0) ASC, i.acquisition_time DESC, i.id ASC",
        )
        .bind(ds.dataset_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集镶嵌景明细失败: {e}")))?;

        let mut scenes = Vec::with_capacity(rows.len());
        let mut local_min_w = f64::INFINITY;
        let mut local_min_s = f64::INFINITY;
        let mut local_max_e = f64::NEG_INFINITY;
        let mut local_max_n = f64::NEG_INFINITY;
        let mut has_any_local = false;

        let mut full_min_w = f64::INFINITY;
        let mut full_min_s = f64::INFINITY;
        let mut full_max_e = f64::NEG_INFINITY;
        let mut full_max_n = f64::NEG_INFINITY;
        let mut has_any_full = false;

        for r in rows {
            let bbox_vec: Vec<f64> = r.get("bbox");
            if bbox_vec.len() < 4 {
                continue;
            }
            let b = [bbox_vec[0], bbox_vec[1], bbox_vec[2], bbox_vec[3]];
            let has_local_cog: bool = r.get("has_local_cog");
            if b.iter().all(|v| v.is_finite()) && b[0] < b[2] && b[1] < b[3] {
                full_min_w = full_min_w.min(b[0]);
                full_min_s = full_min_s.min(b[1]);
                full_max_e = full_max_e.max(b[2]);
                full_max_n = full_max_n.max(b[3]);
                has_any_full = true;
                if has_local_cog {
                    local_min_w = local_min_w.min(b[0]);
                    local_min_s = local_min_s.min(b[1]);
                    local_max_e = local_max_e.max(b[2]);
                    local_max_n = local_max_n.max(b[3]);
                    has_any_local = true;
                }
            }
            scenes.push(DatasetMosaicSceneEntry {
                id: r.get("id"),
                stac_id: r.get("stac_id"),
                bbox: b,
                footprint_geojson: r.get("footprint_geojson"),
                has_local_cog,
                has_quicklook: r.get("has_quicklook"),
                gsd: r.get("gsd"),
                acquisition_time: r.try_get("acquisition_time").ok(),
                satellite_id: r.try_get("satellite_id").ok(),
                file_size_bytes: r.try_get("file_size_bytes").ok().flatten(),
                cloud_cover: r.try_get("cloud_cover").ok().flatten(),
                sort_order: r.try_get("sort_order").unwrap_or(0),
                pull_job_status: if has_local_cog {
                    None
                } else {
                    r.try_get("pull_job_status").ok().flatten()
                },
                pull_progress_pct: if has_local_cog {
                    None
                } else {
                    r.try_get("pull_progress_pct").ok().flatten()
                },
            });
        }

        let local_bbox =
            has_any_local.then_some([local_min_w, local_min_s, local_max_e, local_max_n]);
        let full_bbox = has_any_full.then_some([full_min_w, full_min_s, full_max_e, full_max_n]);
        Ok((ds, local_bbox, full_bbox, scenes))
    }

    /// 针对单个 XYZ 瓦片空间范围，利用 PostGIS GiST 索引检索命中该瓦片的数据集本地归档资产（按云量最低 + 时相最新排序）。
    pub async fn resolve_dataset_mosaic_tile_sources(
        &self,
        code_or_id: &str,
        z: u32,
        x: u32,
        y: u32,
    ) -> Result<(String, Vec<String>), CatalogError> {
        let _ = catalog_geo::xyz_tile_bounds_3857(z, x, y)?;
        let ds = self
            .get_model_dataset(code_or_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到模型数据集: {code_or_id}")))?;

        let rows = sqlx::query(
            "WITH tile_env AS (
                SELECT ST_Transform(ST_TileEnvelope($2, $3, $4), 4326) AS geom_4326
             )
             SELECT
                i.id,
                a.href
             FROM cc_model_dataset_items di
             JOIN cc_imagery_items i
               ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
             CROSS JOIN tile_env te
             JOIN LATERAL (
                SELECT ia.href
                FROM cc_imagery_assets ia
                WHERE ia.item_id = i.id
                  AND ia.storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')
                  AND ia.asset_key IN ('visual_cog', 'analytic_cog', 'raw_archive')
                ORDER BY CASE ia.asset_key
                    WHEN 'visual_cog' THEN 1
                    WHEN 'analytic_cog' THEN 2
                    ELSE 3
                END
                LIMIT 1
             ) a ON TRUE
             WHERE di.dataset_id = $1
               AND i.is_visible = TRUE
               AND ST_Intersects(i.footprint, te.geom_4326)
             ORDER BY di.sort_order ASC, COALESCE(ROUND(i.cloud_cover::numeric, 0), 0) ASC, i.acquisition_time DESC, i.id ASC
             LIMIT 16",
        )
        .bind(ds.dataset_id)
        .bind(z as i32)
        .bind(x as i32)
        .bind(y as i32)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集镶嵌命中景失败: {e}")))?;

        let mut hrefs = Vec::with_capacity(rows.len());
        let mut rev_hasher = Sha256::new();
        rev_hasher.update(ds.dataset_id.as_bytes());
        for r in rows {
            let id: Uuid = r.get("id");
            let href: String = r.get("href");
            rev_hasher.update(id.as_bytes());
            rev_hasher.update(href.as_bytes());
            hrefs.push(href);
        }

        if let Some(ref sha) = ds.manifest_sha256 {
            rev_hasher.update(sha.as_bytes());
        }
        let rev8 = hex_encode(&rev_hasher.finalize())[..8].to_string();
        let cache_prefix = format!("ds_{}_{rev8}", ds.dataset_id.simple());
        Ok((cache_prefix, hrefs))
    }

    /// 针对任意 WGS84 包络框（缺省取数据集整体外接矩形），检索命中该窗口的本地归档资产路径列表（供三维地球北向上动态镶嵌贴图使用）。
    pub async fn resolve_dataset_mosaic_window_sources(
        &self,
        code_or_id: &str,
        bbox_override: Option<[f64; 4]>,
    ) -> Result<([f64; 4], Vec<String>), CatalogError> {
        let (ds, default_bbox) = self.get_dataset_mosaic_extent(code_or_id).await?;
        let bbox = match bbox_override.or(default_bbox) {
            Some(b) => b,
            None => {
                return Err(CatalogError::NotFound(format!(
                    "模型数据集 {code_or_id} 尚未包含有效空间范围的影像条目"
                )));
            }
        };
        let [w, s, e, n] = bbox;
        if !w.is_finite() || !s.is_finite() || !e.is_finite() || !n.is_finite() || w >= e || s >= n
        {
            return Err(CatalogError::InvalidInput(format!(
                "非法 WGS84 包络框: [{w}, {s}, {e}, {n}]"
            )));
        }

        let rows = sqlx::query(
            "SELECT
                a.href
             FROM cc_model_dataset_items di
             JOIN cc_imagery_items i
               ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
             JOIN LATERAL (
                SELECT ia.href
                FROM cc_imagery_assets ia
                WHERE ia.item_id = i.id
                  AND ia.storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')
                  AND ia.asset_key IN ('visual_cog', 'analytic_cog', 'raw_archive')
                ORDER BY CASE ia.asset_key
                    WHEN 'visual_cog' THEN 1
                    WHEN 'analytic_cog' THEN 2
                    ELSE 3
                END
                LIMIT 1
             ) a ON TRUE
             WHERE di.dataset_id = $1
               AND i.is_visible = TRUE
               AND ST_Intersects(i.footprint, ST_MakeEnvelope($2, $3, $4, $5, 4326))
             ORDER BY di.sort_order ASC, COALESCE(ROUND(i.cloud_cover::numeric, 0), 0) ASC, i.acquisition_time DESC, i.id ASC
             LIMIT 16",
        )
        .bind(ds.dataset_id)
        .bind(w)
        .bind(s)
        .bind(e)
        .bind(n)
        .fetch_all(&self.pool)
        .await
        .map_err(|err| CatalogError::Internal(format!("查询数据集三维地球镶嵌源失败: {err}")))?;

        let mut hrefs = Vec::with_capacity(rows.len());
        for r in rows {
            hrefs.push(r.get::<String, _>("href"));
        }
        Ok((bbox, hrefs))
    }

    /// 人工调整或一键自动排序（后拍摄在上、云多在下）数据集影像的镶嵌叠加顺序。
    pub async fn reorder_model_dataset_items(
        &self,
        code_or_id: &str,
        ordered_item_ids: &[Uuid],
        auto_sort: bool,
        actor: &str,
    ) -> Result<usize, CatalogError> {
        let ds = self
            .get_model_dataset(code_or_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到模型数据集: {code_or_id}")))?;
        if ds.is_frozen {
            return Err(CatalogError::Conflict(
                "数据集当前处于锁定版本状态，请先解锁为草稿后再调整镶嵌顺序".into(),
            ));
        }

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启调整数据集镶嵌顺序事务失败: {e}")))?;

        let existing_rows = sqlx::query(
            "SELECT item_id, sort_order
             FROM cc_model_dataset_items
             WHERE dataset_id = $1
             ORDER BY sort_order ASC, item_id ASC",
        )
        .bind(ds.dataset_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取数据集现有影像顺序失败: {e}")))?;

        if existing_rows.len() <= 1 {
            tx.commit().await.ok();
            return Ok(0);
        }

        let before_order: Vec<(Uuid, i32)> = existing_rows
            .iter()
            .map(|r| (r.get::<Uuid, _>("item_id"), r.get::<i32, _>("sort_order")))
            .collect();
        let before_map: HashMap<Uuid, i32> = before_order.iter().copied().collect();

        if auto_sort {
            sqlx::query(
                "WITH ranked AS (
                    SELECT
                        di.item_id,
                        (ROW_NUMBER() OVER (
                            ORDER BY
                                COALESCE(ROUND(i.cloud_cover::numeric, 0), 0) ASC,
                                i.acquisition_time DESC NULLS LAST,
                                di.added_at DESC,
                                di.item_id ASC
                        ) - 1)::int4 AS seq
                    FROM cc_model_dataset_items di
                    LEFT JOIN cc_imagery_items i
                      ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
                    WHERE di.dataset_id = $1
                 )
                 UPDATE cc_model_dataset_items di
                 SET sort_order = ranked.seq
                 FROM ranked
                 WHERE di.dataset_id = $1 AND di.item_id = ranked.item_id",
            )
            .bind(ds.dataset_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("自动重排数据集影像镶嵌顺序失败: {e}")))?;
        } else {
            let mut seen = std::collections::HashSet::with_capacity(before_order.len());
            let mut final_ids = Vec::with_capacity(before_order.len());
            for id in ordered_item_ids {
                if before_map.contains_key(id) && seen.insert(*id) {
                    final_ids.push(*id);
                }
            }
            for (id, _) in &before_order {
                if seen.insert(*id) {
                    final_ids.push(*id);
                }
            }
            let seqs: Vec<i32> = (0..(final_ids.len() as i32)).collect();
            sqlx::query(
                "UPDATE cc_model_dataset_items di
                 SET sort_order = u.seq
                 FROM UNNEST($2::uuid[], $3::int4[]) AS u(item_id, seq)
                 WHERE di.dataset_id = $1 AND di.item_id = u.item_id",
            )
            .bind(ds.dataset_id)
            .bind(&final_ids)
            .bind(&seqs)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("保存人工影像镶嵌顺序失败: {e}")))?;
        }

        let after_rows = sqlx::query(
            "SELECT item_id, sort_order
             FROM cc_model_dataset_items
             WHERE dataset_id = $1
             ORDER BY sort_order ASC, item_id ASC",
        )
        .bind(ds.dataset_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("校验更新后影像镶嵌顺序失败: {e}")))?;

        let mut changed_count = 0usize;
        for (idx, r) in after_rows.iter().enumerate() {
            let id: Uuid = r.get("item_id");
            let new_ord: i32 = r.get("sort_order");
            let prev_at_idx = before_order.get(idx).map(|(bid, _)| *bid);
            if prev_at_idx != Some(id) || before_map.get(&id) != Some(&new_ord) {
                changed_count += 1;
            }
        }

        if changed_count > 0 {
            sqlx::query(
                "UPDATE cc_model_datasets
                 SET manifest_sha256 = NULL
                 WHERE dataset_id = $1 AND is_frozen = FALSE",
            )
            .bind(ds.dataset_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("清理草稿数据集旧校验码失败: {e}")))?;

            let actor_clean = if actor.trim().is_empty() {
                "admin"
            } else {
                actor.trim()
            };
            let total_cnt = after_rows.len();
            let summary = if auto_sort {
                format!("自动排序镶嵌顺序（共 {total_cnt} 景 · 后拍摄在上、云多在下）")
            } else {
                format!("人工调整影像镶嵌叠加顺序（共 {total_cnt} 景）")
            };
            let details = json!({
                "mode": if auto_sort { "auto_sort" } else { "manual" },
                "changed_count": changed_count,
                "item_count": total_cnt,
            });
            sqlx::query(
                "INSERT INTO cc_dataset_activity_logs (
                    dataset_id, action_type, actor, item_delta, summary, details
                 ) VALUES ($1, 'REORDER_ITEMS', $2, 0, $3, $4)",
            )
            .bind(ds.dataset_id)
            .bind(actor_clean)
            .bind(&summary)
            .bind(&details)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入镶嵌顺序变更日志失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交镶嵌顺序变更事务失败: {e}")))?;
        Ok(changed_count)
    }

    /// PostGIS 直出景框覆盖网 MVT 矢量瓦片（支撑百万级景边界实时预览）。
    pub async fn render_footprints_mvt(
        &self,
        z: u32,
        x: u32,
        y: u32,
    ) -> Result<Vec<u8>, CatalogError> {
        let _ = catalog_geo::xyz_tile_bounds_3857(z, x, y)?;
        let row = sqlx::query(
            "WITH bounds AS (
                SELECT
                    ST_TileEnvelope($1, $2, $3) AS env_3857,
                    ST_Transform(ST_TileEnvelope($1, $2, $3), 4326) AS env_4326
            ),
            mvtgeom AS (
                SELECT
                    i.id::text AS id,
                    i.stac_id,
                    i.satellite_id,
                    i.sensor_type,
                    i.gsd::float8 AS gsd,
                    i.cloud_cover::float8 AS cloud_cover,
                    i.availability_status,
                    i.acquisition_time::text AS acquisition_time,
                    ST_AsMVTGeom(ST_Transform(i.footprint, 3857), b.env_3857, 4096, 256, true) AS geom
                FROM cc_imagery_items i
                CROSS JOIN bounds b
                WHERE i.is_visible = TRUE
                  AND ST_Intersects(i.footprint, b.env_4326)
                LIMIT 5000
            )
            SELECT COALESCE(ST_AsMVT(mvtgeom.*, 'footprints', 4096, 'geom'), ''::bytea) AS mvt
            FROM mvtgeom",
        )
        .bind(z as i32)
        .bind(x as i32)
        .bind(y as i32)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("生成景框 MVT 矢量瓦片失败: {e}")))?;

        Ok(row.get::<Vec<u8>, _>("mvt"))
    }

    // ---------------- Web 控制台管理员账户与会话持久化 ----------------

    pub async fn get_admin_password_hash(
        &self,
        username: &str,
    ) -> Result<Option<String>, CatalogError> {
        sqlx::query_scalar::<_, String>(
            "SELECT password_hash FROM cc_admin_users WHERE username = $1",
        )
        .bind(username)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询管理员密码哈希失败: {e}")))
    }

    pub async fn upsert_admin_password_and_clear_sessions(
        &self,
        username: &str,
        password_hash: &str,
    ) -> Result<(), CatalogError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启管理员密码更新事务失败: {e}")))?;

        sqlx::query(
            "INSERT INTO cc_admin_users (username, password_hash, role, updated_at)
             VALUES ($1, $2, 'admin', NOW())
             ON CONFLICT (username) DO UPDATE SET
                 password_hash = EXCLUDED.password_hash,
                 role = 'admin',
                 is_disabled = FALSE,
                 updated_at = NOW()",
        )
        .bind(username)
        .bind(password_hash)
        .execute(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入管理员密码哈希失败: {e}")))?;

        sqlx::query("DELETE FROM cc_admin_sessions WHERE username = $1")
            .bind(username)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("清理历史管理员会话失败: {e}")))?;

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交管理员密码更新事务失败: {e}")))?;
        Ok(())
    }

    pub async fn create_admin_session(
        &self,
        token: &str,
        username: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(), CatalogError> {
        let _ = sqlx::query("DELETE FROM cc_admin_sessions WHERE expires_at <= NOW()")
            .execute(&self.pool)
            .await;

        sqlx::query(
            "INSERT INTO cc_admin_sessions (token, username, expires_at, last_seen_at)
             VALUES ($1, $2, $3, NOW())",
        )
        .bind(token)
        .bind(username)
        .bind(expires_at)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建管理员会话失败: {e}")))?;
        Ok(())
    }

    /// 校验会话并续期，返回 `(username, role, display_name)`；停用账号的会话视为无效。
    pub async fn validate_and_touch_admin_session(
        &self,
        token: &str,
        new_expires_at: DateTime<Utc>,
    ) -> Result<Option<(String, String, Option<String>, String)>, CatalogError> {
        let row = sqlx::query(
            "UPDATE cc_admin_sessions s
             SET last_seen_at = NOW(), expires_at = $2
             FROM cc_admin_users u
             WHERE s.token = $1 AND s.expires_at > NOW()
               AND u.username = s.username AND u.is_disabled = FALSE
             RETURNING s.username, u.role, u.display_name, u.auth_source",
        )
        .bind(token)
        .bind(new_expires_at)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("校验管理员会话失败: {e}")))?;

        if row.is_none() {
            let _ = sqlx::query(
                "DELETE FROM cc_admin_sessions WHERE token = $1 AND expires_at <= NOW()",
            )
            .bind(token)
            .execute(&self.pool)
            .await;
        }
        Ok(row.map(|r| {
            (
                r.get("username"),
                r.get("role"),
                r.get("display_name"),
                r.get("auth_source"),
            )
        }))
    }

    /// 登录用：返回 `(password_hash, role, display_name, is_disabled, auth_source)`。
    pub async fn get_console_user_credential(
        &self,
        username: &str,
    ) -> Result<Option<(String, String, Option<String>, bool, String)>, CatalogError> {
        let row = sqlx::query(
            "SELECT password_hash, role, display_name, is_disabled, auth_source FROM cc_admin_users WHERE username = $1",
        )
        .bind(username)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询账号凭据失败: {e}")))?;
        Ok(row.map(|r| {
            (
                r.get("password_hash"),
                r.get("role"),
                r.get("display_name"),
                r.get("is_disabled"),
                r.get("auth_source"),
            )
        }))
    }

    pub async fn list_console_users(&self) -> Result<Vec<ConsoleUser>, CatalogError> {
        let rows = sqlx::query(
            "SELECT username, role, display_name, is_disabled, auth_source, email, created_at, updated_at
             FROM cc_admin_users ORDER BY (role = 'admin') DESC, created_at ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询账号列表失败: {e}")))?;
        Ok(rows
            .into_iter()
            .map(|r| ConsoleUser {
                username: r.get("username"),
                role: r.get("role"),
                display_name: r.get("display_name"),
                is_disabled: r.get("is_disabled"),
                auth_source: r.get("auth_source"),
                email: r.get("email"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
            .collect())
    }

    /// OIDC (`cangling-auth`) 单点登录成功后幂等建号、平滑归并存量同名账号并绑定 `oidc_sub`。
    /// 返回 `(username, role, display_name, is_disabled)`。
    pub async fn upsert_oidc_console_user(
        &self,
        username: &str,
        oidc_sub: &str,
        mapped_role: &str,
        sync_role: bool,
        display_name: Option<&str>,
        email: Option<&str>,
    ) -> Result<(String, String, Option<String>, bool), CatalogError> {
        // 1. 优先按唯一 `oidc_sub` 命中已绑定账号
        if let Some(existing) = sqlx::query(
            "UPDATE cc_admin_users
             SET display_name = CASE
                   WHEN profile_customized THEN display_name
                   ELSE COALESCE($2, display_name)
                 END,
                 email = CASE
                   WHEN profile_customized THEN email
                   ELSE COALESCE($3, email)
                 END,
                 role = CASE
                   WHEN username = 'admin' THEN 'admin'
                   WHEN $4 THEN $5
                   ELSE role
                 END,
                 updated_at = NOW()
             WHERE oidc_sub = $1
             RETURNING username, role, display_name, is_disabled",
        )
        .bind(oidc_sub)
        .bind(display_name)
        .bind(email)
        .bind(sync_role)
        .bind(mapped_role)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("按 oidc_sub 更新账号失败: {e}")))?
        {
            return Ok((
                existing.get("username"),
                existing.get("role"),
                existing.get("display_name"),
                existing.get("is_disabled"),
            ));
        }

        // 2. 首次绑定或新建账号（若存在同名本地账号则绑定 oidc_sub 同时保留原本地密码哈希）
        let row = sqlx::query(
            "INSERT INTO cc_admin_users (username, password_hash, role, display_name, is_disabled, auth_source, email, oidc_sub, updated_at)
             VALUES ($1, '!oidc-external!', $2, $3, FALSE, 'oidc', $4, $5, NOW())
             ON CONFLICT (username) DO UPDATE
               SET oidc_sub = $5,
                   auth_source = CASE
                     WHEN cc_admin_users.auth_source = 'local' THEN 'local'
                     ELSE 'oidc'
                   END,
                   display_name = CASE
                     WHEN cc_admin_users.profile_customized THEN cc_admin_users.display_name
                     ELSE COALESCE($3, cc_admin_users.display_name)
                   END,
                   email = CASE
                     WHEN cc_admin_users.profile_customized THEN cc_admin_users.email
                     ELSE COALESCE($4, cc_admin_users.email)
                   END,
                   role = CASE
                     WHEN cc_admin_users.username = 'admin' THEN 'admin'
                     WHEN $6 THEN $2
                     ELSE cc_admin_users.role
                   END,
                   updated_at = NOW()
             WHERE cc_admin_users.oidc_sub IS NULL OR cc_admin_users.oidc_sub = $5
             RETURNING username, role, display_name, is_disabled",
        )
        .bind(username)
        .bind(mapped_role)
        .bind(display_name)
        .bind(email)
        .bind(oidc_sub)
        .bind(sync_role)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("同步 OIDC 账号入库失败: {e}")))?;

        let Some(r) = row else {
            return Err(CatalogError::Conflict(format!(
                "用户名 '{username}' 已绑定其他 OIDC 主体标识 (sub)，请联系管理员核查"
            )));
        };
        Ok((
            r.get("username"),
            r.get("role"),
            r.get("display_name"),
            r.get("is_disabled"),
        ))
    }

    /// 当系统管理员切换 OIDC `issuer_url`（例如从本地/测试认证中心切换到线上 `https://auth.cangling.cn`）时，
    /// 清空旧 Issuer 签发的 `oidc_sub` 绑定，使同名账号在首次通过新认证中心 SSO 登录时平滑重新绑定。
    pub async fn clear_all_oidc_subject_bindings(&self) -> Result<u64, CatalogError> {
        let res = sqlx::query(
            "UPDATE cc_admin_users
             SET oidc_sub = NULL, updated_at = NOW()
             WHERE oidc_sub IS NOT NULL",
        )
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("清空旧 OIDC 主体绑定失败: {e}")))?;
        Ok(res.rows_affected())
    }

    pub async fn clear_user_sessions(&self, username: &str) -> Result<(), CatalogError> {
        sqlx::query("DELETE FROM cc_admin_sessions WHERE username = $1")
            .bind(username)
            .execute(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("清理用户历史会话失败: {e}")))?;
        Ok(())
    }

    pub async fn get_user_profile(
        &self,
        username: &str,
    ) -> Result<Option<UserProfileView>, CatalogError> {
        let row = sqlx::query(
            "SELECT username, role, display_name, email, auth_source,
                    profile_customized, created_at, updated_at
             FROM cc_admin_users
             WHERE username = $1 AND is_disabled = FALSE",
        )
        .bind(username)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取用户个人资料失败: {e}")))?;

        Ok(row.map(|r| UserProfileView {
            username: r.get("username"),
            role: r.get("role"),
            display_name: r.get("display_name"),
            email: r.get("email"),
            auth_source: r.get("auth_source"),
            profile_customized: r.get("profile_customized"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        }))
    }

    pub async fn update_user_profile(
        &self,
        username: &str,
        display_name: Option<&str>,
        email: Option<&str>,
    ) -> Result<UserProfileView, CatalogError> {
        let clean_disp = display_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(ref d) = clean_disp
            && d.chars().count() > 64
        {
            return Err(CatalogError::InvalidInput(
                "显示姓名长度不能超过 64 个字符".into(),
            ));
        }
        let clean_email = email
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(ref em) = clean_email
            && (em.chars().count() > 128
                || !em.contains('@')
                || em.starts_with('@')
                || em.ends_with('@')
                || em.chars().any(char::is_whitespace))
        {
            return Err(CatalogError::InvalidInput(
                "请输入有效的联系邮箱地址".into(),
            ));
        }

        let row = sqlx::query(
            "UPDATE cc_admin_users
             SET display_name = $2,
                 email = $3,
                 profile_customized = TRUE,
                 updated_at = NOW()
             WHERE username = $1 AND is_disabled = FALSE
             RETURNING username, role, display_name, email, auth_source,
                       profile_customized, created_at, updated_at",
        )
        .bind(username)
        .bind(clean_disp)
        .bind(clean_email)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新用户个人资料失败: {e}")))?;

        let Some(r) = row else {
            return Err(CatalogError::NotFound(format!(
                "未找到活跃用户: {username}"
            )));
        };
        Ok(UserProfileView {
            username: r.get("username"),
            role: r.get("role"),
            display_name: r.get("display_name"),
            email: r.get("email"),
            auth_source: r.get("auth_source"),
            profile_customized: r.get("profile_customized"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        })
    }

    pub async fn list_user_personal_tokens(
        &self,
        username: &str,
    ) -> Result<Vec<UserPersonalTokenView>, CatalogError> {
        let rows = sqlx::query(
            "SELECT token_id, username, name, token_prefix, permission,
                    expires_at, last_used_at, created_at
             FROM cc_user_access_tokens
             WHERE username = $1
             ORDER BY created_at DESC",
        )
        .bind(username)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询用户个人 Token 列表失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| UserPersonalTokenView {
                token_id: r.get("token_id"),
                username: r.get("username"),
                name: r.get("name"),
                token_prefix: r.get("token_prefix"),
                permission: r.get("permission"),
                expires_at: r.get("expires_at"),
                last_used_at: r.get("last_used_at"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn create_user_personal_token(
        &self,
        username: &str,
        name: &str,
        token_prefix: &str,
        token_hash: &str,
        permission: &str,
        expires_at: Option<DateTime<Utc>>,
    ) -> Result<UserPersonalTokenView, CatalogError> {
        if permission != "read" && permission != "write" {
            return Err(CatalogError::InvalidInput(
                "个人访问令牌权限仅支持 read（可读）或 write（可写）".into(),
            ));
        }
        let clean_name = name.trim();
        if clean_name.is_empty() || clean_name.chars().count() > 64 {
            return Err(CatalogError::InvalidInput(
                "Token 名称长度须在 1~64 个字符之间".into(),
            ));
        }
        let row = sqlx::query(
            "INSERT INTO cc_user_access_tokens
                (username, name, token_prefix, token_hash, permission, expires_at)
             VALUES ($1, $2, $3, $4, $5, $6)
             RETURNING token_id, username, name, token_prefix, permission,
                       expires_at, last_used_at, created_at",
        )
        .bind(username)
        .bind(clean_name)
        .bind(token_prefix)
        .bind(token_hash)
        .bind(permission)
        .bind(expires_at)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建用户个人访问令牌失败: {e}")))?;

        Ok(UserPersonalTokenView {
            token_id: row.get("token_id"),
            username: row.get("username"),
            name: row.get("name"),
            token_prefix: row.get("token_prefix"),
            permission: row.get("permission"),
            expires_at: row.get("expires_at"),
            last_used_at: row.get("last_used_at"),
            created_at: row.get("created_at"),
        })
    }

    pub async fn revoke_user_personal_token(
        &self,
        username: &str,
        token_id: Uuid,
    ) -> Result<(), CatalogError> {
        let res =
            sqlx::query("DELETE FROM cc_user_access_tokens WHERE username = $1 AND token_id = $2")
                .bind(username)
                .bind(token_id)
                .execute(&self.pool)
                .await
                .map_err(|e| CatalogError::Internal(format!("吊销个人访问令牌失败: {e}")))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::NotFound(
                "未找到属于当前账号的指定个人访问令牌".into(),
            ));
        }
        Ok(())
    }

    /// 校验用户个人访问令牌（`clpat_...`）并刷新 `last_used_at`，返回 `(username, role, display_name, permission)`。
    pub async fn verify_and_touch_user_personal_token(
        &self,
        token_hash: &str,
    ) -> Result<Option<(String, String, Option<String>, String)>, CatalogError> {
        let row = sqlx::query(
            "UPDATE cc_user_access_tokens t
             SET last_used_at = NOW()
             FROM cc_admin_users u
             WHERE t.token_hash = $1
               AND (t.expires_at IS NULL OR t.expires_at > NOW())
               AND u.username = t.username
               AND u.is_disabled = FALSE
             RETURNING t.username, u.role, u.display_name, t.permission",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("校验个人访问令牌失败: {e}")))?;

        Ok(row.map(|r| {
            (
                r.get("username"),
                r.get("role"),
                r.get("display_name"),
                r.get("permission"),
            )
        }))
    }

    pub async fn list_user_issued_dataset_tokens(
        &self,
        username: &str,
    ) -> Result<Vec<UserIssuedDatasetTokenView>, CatalogError> {
        let rows = sqlx::query(
            "SELECT t.token_id, t.dataset_id, md.code AS dataset_code, md.name AS dataset_name,
                    t.name, t.token_prefix, t.permission, t.expires_at, t.last_used_at, t.created_at
             FROM cc_dataset_access_tokens t
             JOIN cc_model_datasets md ON md.dataset_id = t.dataset_id
             WHERE t.created_by = $1 OR md.created_by = $1
             ORDER BY t.created_at DESC",
        )
        .bind(username)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询用户签发的数据集 Token 失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| UserIssuedDatasetTokenView {
                token_id: r.get("token_id"),
                dataset_id: r.get("dataset_id"),
                dataset_code: r.get("dataset_code"),
                dataset_name: r.get("dataset_name"),
                name: r.get("name"),
                token_prefix: r.get("token_prefix"),
                permission: r.get("permission"),
                expires_at: r.get("expires_at"),
                last_used_at: r.get("last_used_at"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn revoke_user_issued_dataset_token(
        &self,
        username: &str,
        is_admin: bool,
        token_id: Uuid,
    ) -> Result<(), CatalogError> {
        let res = sqlx::query(
            "DELETE FROM cc_dataset_access_tokens t
             USING cc_model_datasets md
             WHERE t.dataset_id = md.dataset_id
               AND t.token_id = $1
               AND ($3 OR t.created_by = $2 OR md.created_by = $2)",
        )
        .bind(token_id)
        .bind(username)
        .bind(is_admin)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("吊销数据集 AccessToken 失败: {e}")))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::NotFound(
                "未找到属于您或您所创建数据集的指定 AccessToken".into(),
            ));
        }
        Ok(())
    }

    pub async fn create_console_user(
        &self,
        username: &str,
        password_hash: &str,
        role: &str,
        display_name: Option<&str>,
    ) -> Result<(), CatalogError> {
        let res = sqlx::query(
            "INSERT INTO cc_admin_users (username, password_hash, role, display_name, updated_at)
             VALUES ($1, $2, $3, $4, NOW())
             ON CONFLICT (username) DO NOTHING",
        )
        .bind(username)
        .bind(password_hash)
        .bind(role)
        .bind(display_name)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建账号失败: {e}")))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::Conflict(format!(
                "用户名 '{username}' 已存在"
            )));
        }
        Ok(())
    }

    /// 重置任意账号密码并注销其全部会话。
    pub async fn set_console_user_password(
        &self,
        username: &str,
        password_hash: &str,
    ) -> Result<(), CatalogError> {
        let res = sqlx::query(
            "UPDATE cc_admin_users SET password_hash = $2, updated_at = NOW() WHERE username = $1",
        )
        .bind(username)
        .bind(password_hash)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("重置密码失败: {e}")))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::NotFound(format!("账号不存在: {username}")));
        }
        let _ = sqlx::query("DELETE FROM cc_admin_sessions WHERE username = $1")
            .bind(username)
            .execute(&self.pool)
            .await;
        Ok(())
    }

    pub async fn set_console_user_disabled(
        &self,
        username: &str,
        disabled: bool,
    ) -> Result<(), CatalogError> {
        let res = sqlx::query(
            "UPDATE cc_admin_users SET is_disabled = $2, updated_at = NOW() WHERE username = $1",
        )
        .bind(username)
        .bind(disabled)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新账号状态失败: {e}")))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::NotFound(format!("账号不存在: {username}")));
        }
        if disabled {
            let _ = sqlx::query("DELETE FROM cc_admin_sessions WHERE username = $1")
                .bind(username)
                .execute(&self.pool)
                .await;
        }
        Ok(())
    }

    pub async fn delete_admin_session(&self, token: &str) -> Result<(), CatalogError> {
        sqlx::query("DELETE FROM cc_admin_sessions WHERE token = $1")
            .bind(token)
            .execute(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("注销管理员会话失败: {e}")))?;
        Ok(())
    }

    pub async fn get_system_setting_bool(&self, key: &str) -> Result<Option<bool>, CatalogError> {
        let val: Option<Value> = sqlx::query_scalar(
            "SELECT setting_value FROM cc_system_settings WHERE setting_key = $1",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取系统全局配置 {key} 失败: {e}")))?;
        Ok(val.and_then(|v| {
            v.as_bool()
                .or_else(|| v.get("enabled").and_then(Value::as_bool))
        }))
    }

    pub async fn set_system_setting_bool(
        &self,
        key: &str,
        enabled: bool,
    ) -> Result<(), CatalogError> {
        self.set_system_setting_json(key, &serde_json::json!({ "enabled": enabled }))
            .await
    }

    pub async fn get_satellite_tle(
        &self,
        satellite_id: &str,
    ) -> Result<Option<SatelliteTleRecord>, CatalogError> {
        let row = sqlx::query(
            "SELECT satellite_id, constellation, norad_id, sensor_type,
                    swath_width_km::float8 AS swath_width_km,
                    tle_name, tle_line1, tle_line2, tle_epoch, tle_source, tle_fetched_at
             FROM cc_satellites WHERE satellite_id = $1",
        )
        .bind(satellite_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询卫星轨道根数失败: {e}")))?;
        row.map(|r| {
            let st_raw: String = r.get("sensor_type");
            Ok(SatelliteTleRecord {
                satellite_id: r.get("satellite_id"),
                constellation: r.get("constellation"),
                norad_id: r.get("norad_id"),
                sensor_type: SensorType::parse_db(&st_raw)?,
                swath_width_km: r.get("swath_width_km"),
                tle_name: r.get("tle_name"),
                tle_line1: r.get("tle_line1"),
                tle_line2: r.get("tle_line2"),
                tle_epoch: r.get("tle_epoch"),
                tle_source: r.get("tle_source"),
                tle_fetched_at: r.get("tle_fetched_at"),
            })
        })
        .transpose()
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_satellite_tle(
        &self,
        satellite_id: &str,
        norad_id: i32,
        tle_name: Option<&str>,
        line1: &str,
        line2: &str,
        epoch: DateTime<Utc>,
        source: &str,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE cc_satellites
             SET norad_id = $2, tle_name = $3, tle_line1 = $4, tle_line2 = $5,
                 tle_epoch = $6, tle_source = $7, tle_fetched_at = NOW()
             WHERE satellite_id = $1",
        )
        .bind(satellite_id)
        .bind(norad_id)
        .bind(tle_name)
        .bind(line1)
        .bind(line2)
        .bind(epoch)
        .bind(source)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新卫星轨道根数失败: {e}")))?;
        Ok(())
    }

    pub async fn get_system_setting_json(&self, key: &str) -> Result<Option<Value>, CatalogError> {
        sqlx::query_scalar("SELECT setting_value FROM cc_system_settings WHERE setting_key = $1")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("读取系统全局配置 {key} 失败: {e}")))
    }

    pub async fn set_system_setting_json(
        &self,
        key: &str,
        value: &Value,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "INSERT INTO cc_system_settings (setting_key, setting_value, updated_at)
             VALUES ($1, $2, NOW())
             ON CONFLICT (setting_key) DO UPDATE
               SET setting_value = EXCLUDED.setting_value,
                   updated_at = NOW()",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新系统全局配置 {key} 失败: {e}")))?;
        Ok(())
    }
}

fn map_search_hit_row(row: sqlx::postgres::PgRow) -> Result<CatalogSearchHit, CatalogError> {
    let overlap_area_km2: Option<f64> = row.get("overlap_area_km2");
    let aoi_coverage_pct: Option<f64> = row.get("aoi_coverage_pct");
    let item = map_imagery_item_row(row)?;
    Ok(CatalogSearchHit {
        item,
        overlap_area_km2,
        aoi_coverage_pct,
    })
}

fn map_imagery_item_row(row: sqlx::postgres::PgRow) -> Result<ImageryItem, CatalogError> {
    let sensor_str: String = row.get("sensor_type");
    let gran_str: String = row.get("geometry_granularity");
    let status_str: String = row.get("availability_status");
    let bbox_vec: Vec<f64> = row.get("bbox");
    let bbox = if bbox_vec.len() >= 4 {
        [bbox_vec[0], bbox_vec[1], bbox_vec[2], bbox_vec[3]]
    } else {
        [-180.0, -90.0, 180.0, 90.0]
    };
    let geometry_granularity = match gran_str.as_str() {
        "STRIP" => GeometryGranularity::Strip,
        "TILE" => GeometryGranularity::Tile,
        _ => GeometryGranularity::Scene,
    };

    Ok(ImageryItem {
        id: row.get("id"),
        stac_id: row.get("stac_id"),
        canonical_hash: row.get("canonical_hash"),
        satellite_id: row.get("satellite_id"),
        constellation: row.get("constellation"),
        sensor_type: SensorType::parse_db(&sensor_str)?,
        parent_strip_id: row.get("parent_strip_id"),
        geometry_granularity,
        product_level: row.get("product_level"),
        acquisition_time: row.get("acquisition_time"),
        start_datetime: row.get("start_datetime"),
        end_datetime: row.get("end_datetime"),
        footprint_geojson: row.get("footprint_geojson"),
        bbox,
        area_km2: row.get("area_km2"),
        gsd: row.get("gsd"),
        cloud_cover: row.get("cloud_cover"),
        off_nadir: row.get("off_nadir"),
        sun_elevation: row.get("sun_elevation"),
        incidence_angle: row.get("incidence_angle"),
        properties: row.get("properties"),
        availability_status: AvailabilityStatus::parse_db(&status_str)?,
        has_quicklook: row.get("has_quicklook"),
        is_visible: row.get("is_visible"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

fn map_model_dataset_row(row: sqlx::postgres::PgRow) -> ModelDataset {
    ModelDataset {
        dataset_id: row.get("dataset_id"),
        code: row.get("code"),
        name: row.get("name"),
        task_type: row.get("task_type"),
        aoi_geojson: row.get("aoi_geojson"),
        filter_criteria: row.get("filter_criteria"),
        patch_spec: row.get("patch_spec"),
        item_count: row.get("item_count"),
        is_frozen: row.get("is_frozen"),
        manifest_sha256: row.get("manifest_sha256"),
        created_at: row.get("created_at"),
        created_by: row.try_get("created_by").ok().flatten(),
        locked_by: row.try_get("locked_by").ok().flatten(),
        locked_at: row.try_get("locked_at").ok().flatten(),
        description: row.try_get("description").ok().flatten(),
        is_public: row.try_get("is_public").ok().unwrap_or(false),
        region_code: row.try_get("region_code").ok().flatten(),
        region_name: row.try_get("region_name").ok().flatten(),
        region_area_km2: row.try_get("region_area_km2").ok().flatten(),
        coverage_pct: row.try_get("coverage_pct").ok().flatten(),
        overlap_pct: row.try_get("overlap_pct").ok().flatten(),
        total_size_bytes: row.try_get("total_size_bytes").ok().unwrap_or(0),
        my_permission: row.try_get("my_permission").ok().flatten(),
        auto_pull_queued: 0,
        auto_pull_active: 0,
    }
}
