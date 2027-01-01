use std::collections::HashMap;

use catalog_core::{
    AvailabilityStatus, CandidateWorkGridCell, CatalogError, CatalogSearchFilter, CatalogSearchHit,
    ConsoleUser, Constellation, CreateModelDatasetRequest, DailyIngestStatRow,
    DatasetAccessTokenView, DatasetActivityLog, DatasetAsset, DatasetCollaborator, DatasetGridCell,
    DatasetGridSpec, DatasetLabelClass, DatasetMosaicSceneEntry, DatasetPermissionSet,
    DatasetSampleFeature, DatasetWorkGridConfig, GeometryGranularity, GlobalSampleLabelCatalogItem,
    ImageryAsset, ImageryItem, ImageryOffering,
    IngestJob, IngestJobQueueSummary, IngestJobStatus, IngestStatsResponse, ModelDataset,
    ModelDatasetManifest, ModelDatasetManifestItem, NewDatasetSampleInput, RasterMeta,
    SampleProject, SampleProjectMember, SampleProjectPermissionSet, SampleProjectSourceInput,
    SampleProjectSourceView, Satellite,
    SatelliteTleRecord, SensorType, StorageBackendKind, SystemLogEntry, SystemLogPageResponse,
    SystemLogQueryFilter, UpdateDatasetSampleInput,
    UpdateModelDatasetRequest, UpdateSampleProjectInput, UpsertDatasetAssetInput,
    UpsertGlobalSampleLabelInput, CreateSampleProjectInput, UserDirectoryEntry,
    UserIssuedDatasetTokenView, UserPersonalTokenView, UserProfileView,
    default_label_classes_for_task_type, hex_encode, normalize_sample_task_type,
};
use catalog_geo::NormalizedFootprint;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Connection as _, PgPool, Postgres, QueryBuilder, Row, postgres::PgPoolOptions};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct DatabaseHealthInfo {
    pub database_name: String,
    pub postgres_version: String,
    pub postgis_version: Option<String>,
}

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

    pub async fn database_health_info(&self) -> Result<DatabaseHealthInfo, CatalogError> {
        let row = sqlx::query(
            "SELECT
                 current_database()::text AS database_name,
                 split_part(current_setting('server_version'), ' ', 1)::text AS postgres_version,
                 (SELECT extversion::text FROM pg_extension WHERE extname = 'postgis' LIMIT 1) AS postgis_version",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("数据库健康检查失败: {e}")))?;

        Ok(DatabaseHealthInfo {
            database_name: row.try_get("database_name").unwrap_or_default(),
            postgres_version: row.try_get("postgres_version").unwrap_or_default(),
            postgis_version: row.try_get("postgis_version").ok().flatten(),
        })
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

    /// 核心时空与多模态属性组合检索（支持同库 `cc_admin_region_subdivided` 切分求交与 AOI 真实椭球交集覆盖率计算）。
    pub async fn search_items(
        &self,
        filter: &CatalogSearchFilter,
    ) -> Result<Vec<CatalogSearchHit>, CatalogError> {
        enum SpatialMode {
            None,
            SubdividedRegion { region_id: i64, aoi_area_km2: f64 },
            GeoJson(String),
        }

        let mut spatial_mode = SpatialMode::None;
        if let Some(region_id) = filter.admin_region_id {
            let reg_row = sqlx::query(
                "SELECT has_boundary, area_km2, min_lon, min_lat, max_lon, max_lat
                 FROM cc_admin_regions
                 WHERE id = $1",
            )
            .bind(region_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("查询行政区划空间索引失败: {e}")))?;

            if let Some(r) = reg_row {
                let has_boundary: bool = r.get(0);
                let area_km2: f64 = r.get(1);
                if has_boundary {
                    spatial_mode = SpatialMode::SubdividedRegion {
                        region_id,
                        aoi_area_km2: area_km2,
                    };
                } else {
                    let mut west: f64 = r.get(2);
                    let mut south: f64 = r.get(3);
                    let mut east: f64 = r.get(4);
                    let mut north: f64 = r.get(5);
                    if (east - west).abs() < 1e-5 {
                        let cx = (west + east) * 0.5;
                        west = (cx - 0.005).clamp(-180.0, 180.0);
                        east = (cx + 0.005).clamp(-180.0, 180.0);
                    }
                    if (north - south).abs() < 1e-5 {
                        let cy = (south + north) * 0.5;
                        south = (cy - 0.005).clamp(-90.0, 90.0);
                        north = (cy + 0.005).clamp(-90.0, 90.0);
                    }
                    let ring = vec![
                        [west, south],
                        [east, south],
                        [east, north],
                        [west, north],
                        [west, south],
                    ];
                    let norm = NormalizedFootprint::from_exterior_ring(ring)?;
                    spatial_mode = SpatialMode::GeoJson(norm.to_geojson().to_string());
                }
            } else if filter.intersects.is_none() && filter.bbox.is_none() {
                return Err(CatalogError::NotFound(format!(
                    "未找到 PostGIS 行政区划记录 id={region_id}"
                )));
            }
        }

        if matches!(spatial_mode, SpatialMode::None) {
            if let Some(geom) = &filter.intersects {
                let norm = NormalizedFootprint::from_geojson(geom)?;
                spatial_mode = SpatialMode::GeoJson(norm.to_geojson().to_string());
            } else if let Some([west, south, east, north]) = filter.bbox {
                let ring = vec![
                    [west, south],
                    [east, south],
                    [east, north],
                    [west, north],
                    [west, south],
                ];
                let norm = NormalizedFootprint::from_exterior_ring(ring)?;
                spatial_mode = SpatialMode::GeoJson(norm.to_geojson().to_string());
            }
        }

        let mut qb: QueryBuilder<Postgres> = QueryBuilder::new("");
        if let SpatialMode::GeoJson(ref geojson) = spatial_mode {
            qb.push(
                "WITH raw_target AS (
                    SELECT ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON(",
            );
            qb.push_bind(geojson.clone());
            qb.push(
                "), 4326)) AS geom
                ), target AS (
                    SELECT geom, ST_Area(geom::geography) / 1e6 AS aoi_area_km2
                    FROM raw_target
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

        match spatial_mode {
            SpatialMode::SubdividedRegion {
                region_id,
                aoi_area_km2,
            } => {
                qb.push(
                    ", ROUND(ov.raw_overlap_km2::numeric, 2)::float8 AS overlap_area_km2,
                       LEAST(100.0, ROUND((ov.raw_overlap_km2 / NULLIF(",
                );
                qb.push_bind(aoi_area_km2);
                qb.push(
                    ", 0.0) * 100.0)::numeric, 2)::float8) AS aoi_coverage_pct
                     FROM cc_imagery_items i
                     CROSS JOIN LATERAL (
                         SELECT COALESCE(SUM(ST_Area(ST_Intersection(i.footprint, s2.geom)::geography)) / 1e6, 0.0) AS raw_overlap_km2
                         FROM cc_admin_region_subdivided s2
                         WHERE s2.region_id = ",
                );
                qb.push_bind(region_id);
                qb.push(
                    " AND ST_Intersects(i.footprint, s2.geom)
                     ) ov",
                );
            }
            SpatialMode::GeoJson(_) => {
                qb.push(
                    ", ROUND(ov.raw_overlap_km2::numeric, 2)::float8 AS overlap_area_km2,
                       LEAST(100.0, ROUND((ov.raw_overlap_km2 / NULLIF(t.aoi_area_km2, 0.0) * 100.0)::numeric, 2)::float8) AS aoi_coverage_pct
                     FROM cc_imagery_items i
                     CROSS JOIN target t
                     CROSS JOIN LATERAL (
                         SELECT ST_Area(ST_Intersection(i.footprint, t.geom)::geography) / 1e6 AS raw_overlap_km2
                     ) ov",
                );
            }
            SpatialMode::None => {
                qb.push(
                    ", NULL::float8 AS overlap_area_km2, NULL::float8 AS aoi_coverage_pct
                     FROM cc_imagery_items i",
                );
            }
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
        match spatial_mode {
            SpatialMode::SubdividedRegion { region_id, .. } => {
                // 严禁对 i.footprint 包裹转换函数，利用 ST_Subdivide 小切片直接命中 idx_cc_items_footprint_gist
                qb.push(
                    " AND EXISTS (
                        SELECT 1
                        FROM cc_admin_region_subdivided s
                        WHERE s.region_id = ",
                );
                qb.push_bind(region_id);
                qb.push(" AND ST_Intersects(i.footprint, s.geom))");
                qb.push(" ORDER BY aoi_coverage_pct DESC NULLS LAST, i.acquisition_time DESC");
            }
            SpatialMode::GeoJson(_) => {
                qb.push(" AND ST_Intersects(i.footprint, t.geom)");
                qb.push(" ORDER BY aoi_coverage_pct DESC NULLS LAST, i.acquisition_time DESC");
            }
            SpatialMode::None => {
                qb.push(" ORDER BY i.acquisition_time DESC");
            }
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

    /// 列出所有可见 `LOCAL_ARCHIVE` 影像及其主 COG 资产路径（优先 `analytic_cog`，回退 `visual_cog`），用于紧致有效景框自愈。
    pub async fn list_local_archive_items_with_primary_cog(
        &self,
    ) -> Result<Vec<(Uuid, DateTime<Utc>, String, f64, String)>, CatalogError> {
        let rows = sqlx::query(
            "SELECT i.id,
                    i.acquisition_time,
                    i.stac_id,
                    i.area_km2::float8 AS area_km2,
                    a.href AS cog_href
             FROM cc_imagery_items i
             CROSS JOIN LATERAL (
                 SELECT href
                 FROM cc_imagery_assets
                 WHERE item_id = i.id
                   AND item_acq_time = i.acquisition_time
                   AND asset_key IN ('analytic_cog', 'visual_cog')
                 ORDER BY CASE WHEN asset_key = 'analytic_cog' THEN 0 ELSE 1 END
                 LIMIT 1
             ) a
             WHERE i.is_visible = TRUE
               AND i.availability_status = 'LOCAL_ARCHIVE'
             ORDER BY i.acquisition_time DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询 LOCAL_ARCHIVE 景框待检列表失败: {e}")))?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push((
                r.get("id"),
                r.get("acquisition_time"),
                r.get("stac_id"),
                r.get("area_km2"),
                r.get("cog_href"),
            ));
        }
        Ok(out)
    }

    /// 更新指定影像的紧致有效覆盖多边形 `footprint`、`bbox` 与真实椭球平方公里面积 `area_km2`。
    pub async fn update_item_footprint_and_bbox(
        &self,
        item_id: Uuid,
        acq_time: DateTime<Utc>,
        footprint_geojson: &Value,
        bbox: [f64; 4],
    ) -> Result<f64, CatalogError> {
        let geojson_str = footprint_geojson.to_string();
        let row = sqlx::query(
            "UPDATE cc_imagery_items
             SET footprint = ST_Multi(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($3), 4326))),
                 bbox = $4,
                 area_km2 = ROUND((ST_Area(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($3), 4326))::geography) / 1e6)::numeric, 2),
                 updated_at = NOW()
             WHERE id = $1 AND acquisition_time = $2
             RETURNING area_km2::float8 AS area_km2",
        )
        .bind(item_id)
        .bind(acq_time)
        .bind(&geojson_str)
        .bind(bbox.as_slice())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新影像紧致有效景框失败: {e}")))?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像记录: {item_id}")))?;

        Ok(row.get("area_km2"))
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
                   AND (
                       (NOT COALESCE((review_context->>'data_queue')::boolean, (review_context->>'gf_queue')::boolean, FALSE)
                        AND status IN ('PENDING', 'UPLOADING', 'VERIFYING', 'NORMALIZING')
                        AND updated_at < NOW() - make_interval(secs => $1::double precision))
                       OR
                       (COALESCE((review_context->>'data_queue')::boolean, (review_context->>'gf_queue')::boolean, FALSE)
                        AND status = 'NORMALIZING'
                        AND lease_expires_at IS NOT NULL
                        AND lease_expires_at < NOW())
                   )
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
               AND NOT (
                   status = 'PENDING'
                   AND COALESCE((review_context->>'data_queue')::boolean, (review_context->>'gf_queue')::boolean, FALSE)
               )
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
            "progress_stage": format!("已由工作终端 {} 认领，准备启动 cangling-data 处理流水线", worker_id),
        });

        let row = sqlx::query(
            "WITH next_job AS (
                SELECT job_id
                FROM cc_ingest_jobs
                WHERE status = 'PENDING'
                  AND (
                      source_kind IN ('GF_PREPROC', 'DATA_PREPROC')
                      OR COALESCE(
                          (review_context->>'data_queue')::boolean,
                          (review_context->>'gf_queue')::boolean,
                          FALSE
                      )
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
        let row_opt = sqlx::query(
            "UPDATE cc_ingest_jobs
             SET status = $2,
                 target_item_id = COALESCE($3, target_item_id),
                 error_message = $4,
                 updated_at = NOW()
             WHERE job_id = $1
             RETURNING file_name, source_kind, target_item_id",
        )
        .bind(job_id)
        .bind(status.as_db_str())
        .bind(target_item_id)
        .bind(error_message)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新入库任务状态失败: {e}")))?;

        if let Some(r) = row_opt {
            let fname: String = r.get("file_name");
            let skind: String = r.get("source_kind");
            let final_item: Option<Uuid> = r.get("target_item_id");
            let st_str = status.as_db_str();
            let log_meta = match st_str {
                "COMPLETED" => Some((
                    "INFO",
                    "INGEST_COMPLETED",
                    format!("影像入库完成：{fname}（来源: {skind}）"),
                )),
                "FAILED" => Some((
                    "ERROR",
                    "INGEST_FAILED",
                    format!(
                        "影像入库失败：{fname} — {}",
                        error_message.unwrap_or("未知错误")
                    ),
                )),
                "REJECTED" => Some((
                    "WARN",
                    "INGEST_REJECTED",
                    format!(
                        "入库人工审核驳回：{fname} — {}",
                        error_message.unwrap_or("未提供原因")
                    ),
                )),
                _ => None,
            };
            if let Some((lvl, act, sum)) = log_meta {
                self.append_system_log_quiet(
                    "ingest",
                    lvl,
                    act,
                    "system",
                    Some(&job_id.to_string()),
                    &sum,
                    &json!({
                        "job_id": job_id,
                        "file_name": fname,
                        "source_kind": skind,
                        "status": st_str,
                        "target_item_id": final_item,
                        "error_message": error_message,
                    }),
                )
                .await;
            }
        }
        Ok(())
    }

    pub async fn mark_ingest_job_needs_review(
        &self,
        job_id: Uuid,
        reason: &str,
        review_context: &Value,
    ) -> Result<(), CatalogError> {
        let row_opt = sqlx::query(
            "UPDATE cc_ingest_jobs
             SET status = 'NEEDS_REVIEW',
                 error_message = $2,
                 review_context = $3,
                 updated_at = NOW()
             WHERE job_id = $1
             RETURNING file_name, source_kind",
        )
        .bind(job_id)
        .bind(reason)
        .bind(review_context)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("标记入库任务待人工审核失败: {e}")))?;

        if let Some(r) = row_opt {
            let fname: String = r.get("file_name");
            let skind: String = r.get("source_kind");
            self.append_system_log_quiet(
                "ingest",
                "WARN",
                "INGEST_NEEDS_REVIEW",
                "system",
                Some(&job_id.to_string()),
                &format!("影像入库待人工审核：{fname} — {reason}"),
                &json!({
                    "job_id": job_id,
                    "file_name": fname,
                    "source_kind": skind,
                    "reason": reason,
                }),
            )
            .await;
        }
        Ok(())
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
            "SELECT j.job_id, j.source_kind, j.source_ref, j.file_name, j.expected_bytes,
                    j.received_bytes, j.expected_sha256, j.staging_path, j.status,
                    CASE
                      WHEN j.target_item_id IS NOT NULL
                       AND EXISTS (
                           SELECT 1 FROM cc_imagery_items it
                           WHERE it.id = j.target_item_id AND it.is_visible = TRUE
                       )
                      THEN j.target_item_id
                      ELSE NULL
                    END AS target_item_id,
                    j.error_message, j.review_context, j.lease_expires_at,
                    j.created_at, j.updated_at
             FROM cc_ingest_jobs j",
        );

        match status_group.map(|s| s.trim().to_ascii_uppercase()) {
            Some(ref g) if g == "NEEDS_REVIEW" => {
                qb.push(" WHERE j.status = 'NEEDS_REVIEW'");
            }
            Some(ref g) if g == "RECEIVING" || g == "UPLOADING" => {
                qb.push(" WHERE j.status IN ('UPLOADING', 'VERIFYING')");
            }
            Some(ref g) if g == "QUEUED" => {
                qb.push(" WHERE j.status = 'PENDING'");
            }
            Some(ref g) if g == "ACTIVE" => {
                qb.push(" WHERE j.status IN ('PENDING', 'UPLOADING', 'VERIFYING', 'NORMALIZING')");
            }
            Some(ref g) if g == "PENDING" => {
                qb.push(" WHERE j.status IN ('PENDING', 'UPLOADING', 'VERIFYING')");
            }
            Some(ref g) if g == "NORMALIZING" || g == "PROCESSING" => {
                qb.push(" WHERE j.status = 'NORMALIZING'");
            }
            Some(ref g) if g == "COMPLETED" => {
                qb.push(
                    " WHERE j.status = 'COMPLETED'
                      AND (
                          j.target_item_id IS NULL
                          OR EXISTS (
                              SELECT 1 FROM cc_imagery_items it
                              WHERE it.id = j.target_item_id AND it.is_visible = TRUE
                          )
                      )",
                );
            }
            Some(ref g) if g == "FAILED" => {
                qb.push(" WHERE j.status IN ('FAILED', 'REJECTED')");
            }
            _ => {}
        }

        qb.push(" ORDER BY CASE WHEN j.status = 'NEEDS_REVIEW' THEN 0 WHEN j.status IN ('NORMALIZING', 'VERIFYING', 'UPLOADING', 'PENDING') THEN 1 ELSE 2 END, j.created_at DESC LIMIT ");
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
                COUNT(*) FILTER (WHERE status IN ('UPLOADING', 'VERIFYING')) AS receiving_count,
                COUNT(*) FILTER (WHERE status = 'PENDING') AS queued_count,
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
            receiving_count: sum_row.get("receiving_count"),
            queued_count: sum_row.get("queued_count"),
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
                      AND source_kind IN ('AUTO_WATCH_DIR', 'LOCAL_SCAN', 'SHARED_DIR_SCAN')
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
        let init_classes = req
            .label_classes
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| default_label_classes_for_task_type(req.task_type.trim()));
        let init_classes_json = serde_json::to_value(&init_classes)
            .map_err(|e| CatalogError::Internal(format!("序列化数据集默认类别字典失败: {e}")))?;
        sqlx::query(
            "UPDATE cc_model_datasets
             SET created_by = $2, description = $3, is_public = $4,
                 region_code = $5, region_name = $6, label_classes = $7
             WHERE dataset_id = $1",
        )
        .bind(dataset_id)
        .bind(created_by)
        .bind(description)
        .bind(req.is_public)
        .bind(region_code)
        .bind(region_name)
        .bind(init_classes_json)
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
                    md.label_classes,
                    (SELECT COUNT(*)::bigint FROM cc_dataset_samples ds WHERE ds.dataset_id = md.dataset_id) AS sample_count,
                    (SELECT COUNT(*)::bigint FROM cc_dataset_assets da WHERE da.dataset_id = md.dataset_id AND da.asset_category = 'INFERENCE') AS inference_count,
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
                    OR ($2 = 'appendable' AND $1::text IS NOT NULL AND (md.created_by = $1 OR md.is_public = TRUE OR substr(COALESCE(dc.permission, ''), 2, 1) = '1' OR dc.permission = 'write'))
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
             ORDER BY (dc.permission = '01') DESC, dc.created_at ASC",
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
        let canonical_perm = DatasetPermissionSet::parse_for_storage(permission)?.to_canonical_string();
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
            .bind(&canonical_perm)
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
        let canonical_perm = DatasetPermissionSet::parse_for_storage(permission)?.to_canonical_string();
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
        .bind(&canonical_perm)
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

    pub async fn update_dataset_access_token_permission(
        &self,
        dataset_id: Uuid,
        token_id: Uuid,
        permission: &str,
    ) -> Result<DatasetAccessTokenView, CatalogError> {
        let canonical_perm = DatasetPermissionSet::parse_for_storage(permission)?.to_canonical_string();
        let row = sqlx::query(
            "UPDATE cc_dataset_access_tokens
             SET permission = $3
             WHERE dataset_id = $1 AND token_id = $2
             RETURNING token_id, dataset_id, name, token_prefix, permission,
                       expires_at, last_used_at, created_by, created_at",
        )
        .bind(dataset_id)
        .bind(token_id)
        .bind(&canonical_perm)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新数据集 AccessToken 权限失败: {e}")))?
        .ok_or_else(|| CatalogError::NotFound("未找到对应的 AccessToken".into()))?;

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
                        md.label_classes,
                        (SELECT COUNT(*)::bigint FROM cc_dataset_samples ds WHERE ds.dataset_id = md.dataset_id) AS sample_count,
                        (SELECT COUNT(*)::bigint FROM cc_dataset_assets da WHERE da.dataset_id = md.dataset_id AND da.asset_category = 'INFERENCE') AS inference_count,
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
                        md.label_classes,
                        (SELECT COUNT(*)::bigint FROM cc_dataset_samples ds WHERE ds.dataset_id = md.dataset_id) AS sample_count,
                        (SELECT COUNT(*)::bigint FROM cc_dataset_assets da WHERE da.dataset_id = md.dataset_id AND da.asset_category = 'INFERENCE') AS inference_count,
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

        // 将非单图斑微操的重要数据集与样本网格里程碑同步镜像至全局系统日志表
        if !matches!(
            action_type,
            "ADD_SAMPLES"
                | "UPDATE_SAMPLE"
                | "REMOVE_SAMPLE"
                | "SPLIT_SAMPLES"
                | "MERGE_SAMPLES"
                | "BREAK_SAMPLES"
        ) {
            let ds_meta: Option<(String, String)> = sqlx::query_as(
                "SELECT code, name FROM cc_model_datasets WHERE dataset_id = $1",
            )
            .bind(dataset_id)
            .fetch_optional(&self.pool)
            .await
            .ok()
            .flatten();
            let (target_code, full_sum) = match ds_meta {
                Some((ref c, ref n)) => (c.clone(), format!("【{n}】{summary}")),
                None => (dataset_id.to_string(), summary.to_string()),
            };
            let sys_mod = if matches!(
                action_type,
                "UPDATE_CLASSES"
                    | "ACTIVATE_GRID"
                    | "ASSIGN_GRID"
                    | "REVIEW_GRID"
                    | "PROMOTE_INFERENCE"
                    | "CLEAR_SAMPLES"
            ) {
                "sample"
            } else {
                "dataset"
            };
            self.append_system_log_quiet(
                sys_mod,
                "INFO",
                &format!("DATASET_{action_type}"),
                actor,
                Some(&target_code),
                &full_sum,
                details,
            )
            .await;
        }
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

        // 若数据集内已有交互标注样本，将其确定性摘要一并纳入版本指纹
        let sample_digest_rows = sqlx::query(
            "SELECT sample_id, feature_kind, class_id, sample_split, ST_AsText(geom) AS wkt
             FROM cc_dataset_samples
             WHERE dataset_id = $1
             ORDER BY sample_id ASC",
        )
        .bind(ds.dataset_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集样本指纹失败: {e}")))?;

        if !sample_digest_rows.is_empty() {
            if let Ok(cls_str) = serde_json::to_string(&ds.label_classes) {
                digest_hasher.update(b"\n#classes:");
                digest_hasher.update(cls_str.as_bytes());
            }
            for sr in sample_digest_rows {
                let sid: Uuid = sr.get("sample_id");
                let kind: String = sr.get("feature_kind");
                let cid: i32 = sr.get("class_id");
                let split: String = sr.get("sample_split");
                let wkt: String = sr.get("wkt");
                digest_hasher.update(b"\n#sample:");
                digest_hasher.update(sid.as_bytes());
                digest_hasher.update(kind.as_bytes());
                digest_hasher.update(cid.to_le_bytes());
                digest_hasher.update(split.as_bytes());
                digest_hasher.update(wkt.as_bytes());
            }
        }

        let grid_digest_rows = sqlx::query(
            "SELECT grid_row, grid_col, status, sample_split
             FROM cc_dataset_grid_cells
             WHERE dataset_id = $1 AND status IN ('COMPLETED', 'APPROVED')
             ORDER BY grid_row ASC, grid_col ASC",
        )
        .bind(ds.dataset_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集已完成网格指纹失败: {e}")))?;

        for gr in grid_digest_rows {
            let r_idx: i32 = gr.get("grid_row");
            let c_idx: i32 = gr.get("grid_col");
            let st: String = gr.get("status");
            let sp: String = gr.get("sample_split");
            digest_hasher.update(b"\n#grid:");
            digest_hasher.update(r_idx.to_le_bytes());
            digest_hasher.update(c_idx.to_le_bytes());
            digest_hasher.update(st.as_bytes());
            digest_hasher.update(sp.as_bytes());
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
                i.sensor_type,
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
                sensor_type: r.try_get("sensor_type").ok(),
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
        exclude_item_ids: &[Uuid],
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
               AND NOT (i.id = ANY($5))
               AND ST_Intersects(i.footprint, te.geom_4326)
             ORDER BY di.sort_order ASC, COALESCE(ROUND(i.cloud_cover::numeric, 0), 0) ASC, i.acquisition_time DESC, i.id ASC
             LIMIT 16",
        )
        .bind(ds.dataset_id)
        .bind(z as i32)
        .bind(x as i32)
        .bind(y as i32)
        .bind(exclude_item_ids)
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
    let task_type: String = row.get("task_type");
    let mut label_classes: Vec<DatasetLabelClass> = row
        .try_get::<Value, _>("label_classes")
        .ok()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    if label_classes.is_empty() {
        label_classes = default_label_classes_for_task_type(&task_type);
    }
    ModelDataset {
        dataset_id: row.get("dataset_id"),
        code: row.get("code"),
        name: row.get("name"),
        task_type,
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
        label_classes,
        sample_count: row.try_get("sample_count").ok().unwrap_or(0),
        inference_count: row.try_get("inference_count").ok().unwrap_or(0),
    }
}

fn strip_geojson_z_coords(val: &Value) -> Value {
    match val {
        Value::Array(arr) => {
            if arr.len() >= 2 && arr.iter().all(Value::is_number) {
                Value::Array(vec![arr[0].clone(), arr[1].clone()])
            } else {
                Value::Array(arr.iter().map(strip_geojson_z_coords).collect())
            }
        }
        other => other.clone(),
    }
}

fn validate_wgs84_coord_array(val: &Value) -> Result<(), CatalogError> {
    let arr = val
        .as_array()
        .ok_or_else(|| CatalogError::InvalidInput("GeoJSON coordinates 必须为数组".into()))?;
    if arr.is_empty() {
        return Err(CatalogError::InvalidInput(
            "GeoJSON coordinates 不能为空".into(),
        ));
    }
    if arr[0].is_number() {
        if arr.len() < 2 {
            return Err(CatalogError::InvalidInput(
                "GeoJSON 坐标点至少包含 [lon, lat]".into(),
            ));
        }
        let lon = arr[0]
            .as_f64()
            .ok_or_else(|| CatalogError::InvalidInput("经度不是有效浮点数".into()))?;
        let lat = arr[1]
            .as_f64()
            .ok_or_else(|| CatalogError::InvalidInput("纬度不是有效浮点数".into()))?;
        if !lon.is_finite() || !(-180.0..=180.0).contains(&lon) {
            return Err(CatalogError::InvalidInput(format!(
                "样本经度超出 WGS84 [-180, 180] 范围: {lon}"
            )));
        }
        if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
            return Err(CatalogError::InvalidInput(format!(
                "样本纬度超出 WGS84 [-90, 90] 范围: {lat}"
            )));
        }
        Ok(())
    } else {
        for sub in arr {
            validate_wgs84_coord_array(sub)?;
        }
        Ok(())
    }
}

/// 校验并清洗交互样本 GeoJSON Geometry（统一 WGS84 `EPSG:4326` `[lon, lat]` 2D 坐标，多边形自动闭合与跨反子午线切分）。
pub fn normalize_sample_geometry_geojson(raw_geom: &Value) -> Result<String, CatalogError> {
    let geom_type = raw_geom
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| CatalogError::InvalidInput("样本 geometry 缺少 type 字段".into()))?;
    let raw_coords = raw_geom
        .get("coordinates")
        .ok_or_else(|| CatalogError::InvalidInput("样本 geometry 缺少 coordinates 字段".into()))?;
    let coords_2d = strip_geojson_z_coords(raw_coords);
    let cleaned_obj = json!({
        "type": geom_type,
        "coordinates": coords_2d,
    });
    match geom_type {
        "Polygon" | "MultiPolygon" => {
            let norm = NormalizedFootprint::from_geojson(&cleaned_obj)?;
            if geom_type == "Polygon" && !norm.crossed_antimeridian && norm.coordinates.len() == 1 {
                Ok(json!({
                    "type": "Polygon",
                    "coordinates": norm.coordinates[0],
                })
                .to_string())
            } else {
                Ok(norm.to_geojson().to_string())
            }
        }
        "Point" | "MultiPoint" | "LineString" | "MultiLineString" => {
            validate_wgs84_coord_array(&cleaned_obj["coordinates"])?;
            Ok(cleaned_obj.to_string())
        }
        other => Err(CatalogError::InvalidInput(format!(
            "不支持的样本空间几何类型: {other}"
        ))),
    }
}

fn map_dataset_sample_row(row: sqlx::postgres::PgRow) -> Result<DatasetSampleFeature, CatalogError> {
    let bbox_vec: Vec<f64> = row.get("bbox");
    let bbox = if bbox_vec.len() >= 4 {
        [bbox_vec[0], bbox_vec[1], bbox_vec[2], bbox_vec[3]]
    } else {
        [0.0, 0.0, 0.0, 0.0]
    };
    Ok(DatasetSampleFeature {
        sample_id: row.get("sample_id"),
        dataset_id: row.get("dataset_id"),
        project_id: row.try_get("project_id").ok().flatten(),
        source_id: row.try_get("source_id").ok().flatten(),
        feature_kind: row.get("feature_kind"),
        class_id: row.get("class_id"),
        class_name: row.get("class_name"),
        class_color: row.get("class_color"),
        sample_split: row.get("sample_split"),
        geometry: row.get("geometry"),
        bbox,
        area_m2: row.get("area_m2"),
        source_item_id: row.get("source_item_id"),
        notes: row.get("notes"),
        properties: row.get("properties"),
        created_by: row.get("created_by"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

fn map_dataset_asset_row(row: sqlx::postgres::PgRow) -> Result<DatasetAsset, CatalogError> {
    let bbox_opt: Option<Vec<f64>> = row.get("bbox");
    let bbox = bbox_opt.and_then(|v| {
        if v.len() >= 4 {
            Some([v[0], v[1], v[2], v[3]])
        } else {
            None
        }
    });
    let backend_str: String = row.get("storage_backend");
    let storage_backend = StorageBackendKind::parse_db(&backend_str)?;
    let rm_val: Value = row.get("raster_meta");
    let raster_meta: Option<RasterMeta> = if rm_val.is_object()
        && rm_val
            .as_object()
            .is_some_and(|m| m.contains_key("width") && m.contains_key("height"))
    {
        serde_json::from_value(rm_val).ok()
    } else {
        None
    };
    Ok(DatasetAsset {
        asset_id: row.get("asset_id"),
        dataset_id: row.get("dataset_id"),
        asset_category: row.get("asset_category"),
        asset_key: row.get("asset_key"),
        title: row.get("title"),
        data_format: row.get("data_format"),
        model_name: row.get("model_name"),
        source_item_id: row.get("source_item_id"),
        footprint_geojson: row.get("footprint_geojson"),
        bbox,
        area_km2: row.get("area_km2"),
        feature_count: row.get("feature_count"),
        storage_backend,
        href: row.get("href"),
        mime_type: row.get("mime_type"),
        file_size_bytes: row.get("file_size_bytes"),
        checksum_sha256: row.get("checksum_sha256"),
        raster_meta,
        extra_metadata: row.get("extra_metadata"),
        created_by: row.get("created_by"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

fn validate_and_normalize_label_classes(
    classes: &[DatasetLabelClass],
) -> Result<Vec<DatasetLabelClass>, CatalogError> {
    if classes.is_empty() {
        return Err(CatalogError::InvalidInput(
            "分类体系至少需保留 1 个类别".into(),
        ));
    }
    let mut normalized = Vec::with_capacity(classes.len());
    let mut seen_ids = std::collections::HashSet::new();
    for c in classes {
        if !(0..=254).contains(&c.id) {
            return Err(CatalogError::InvalidInput(format!(
                "类别 ID 必须位于 0..=254 区间（255 保留为 ignore_index），收到: {}",
                c.id
            )));
        }
        if !seen_ids.insert(c.id) {
            return Err(CatalogError::InvalidInput(format!(
                "类别 ID {} 重复",
                c.id
            )));
        }
        let name = c.name.trim();
        if name.is_empty() {
            return Err(CatalogError::InvalidInput("类别名称不能为空".into()));
        }
        let key = if c.key.trim().is_empty() {
            format!("class_{}", c.id)
        } else {
            c.key.trim().chars().take(48).collect()
        };
        let color = if c.color.trim().starts_with('#') && c.color.trim().len() >= 4 {
            c.color.trim().chars().take(16).collect()
        } else {
            "#2ecc71".to_string()
        };
        let icon = c
            .icon
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(16).collect());
        let category_group = c
            .category_group
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(32).collect());
        normalized.push(DatasetLabelClass {
            id: c.id,
            key,
            name: name.chars().take(64).collect(),
            color,
            icon,
            category_group,
        });
    }
    Ok(normalized)
}

impl CatalogRepository {
    /// 写入单条全局系统重要日志（`cc_system_logs`）。
    #[allow(clippy::too_many_arguments)]
    pub async fn append_system_log(
        &self,
        module: &str,
        level: &str,
        action: &str,
        actor: &str,
        target_id: Option<&str>,
        summary: &str,
        details: &Value,
    ) -> Result<(), CatalogError> {
        let valid_mod = match module.trim().to_ascii_lowercase().as_str() {
            "auth" => "auth",
            "ingest" => "ingest",
            "dataset" => "dataset",
            "sample" => "sample",
            _ => "system",
        };
        let valid_lvl = match level.trim().to_ascii_uppercase().as_str() {
            "ERROR" => "ERROR",
            "WARN" | "WARNING" => "WARN",
            _ => "INFO",
        };
        let clean_action: String = action.trim().chars().take(64).collect();
        let clean_actor: String = {
            let t = actor.trim();
            if t.is_empty() {
                "system".to_string()
            } else {
                t.chars().take(96).collect()
            }
        };
        let clean_target = target_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(128).collect::<String>());

        sqlx::query(
            "INSERT INTO cc_system_logs (module, level, action, actor, target_id, summary, details)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(valid_mod)
        .bind(valid_lvl)
        .bind(if clean_action.is_empty() { "EVENT" } else { &clean_action })
        .bind(&clean_actor)
        .bind(clean_target)
        .bind(summary.trim())
        .bind(details)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入系统日志失败: {e}")))?;
        Ok(())
    }

    /// 静默写入系统重要日志（失败仅记 tracing::warn，绝不阻塞主业务流程）。
    #[allow(clippy::too_many_arguments)]
    pub async fn append_system_log_quiet(
        &self,
        module: &str,
        level: &str,
        action: &str,
        actor: &str,
        target_id: Option<&str>,
        summary: &str,
        details: &Value,
    ) {
        if let Err(e) = self
            .append_system_log(module, level, action, actor, target_id, summary, details)
            .await
        {
            tracing::warn!("记录系统审计日志失败 ({module}/{action}): {e}");
        }
    }

    /// 按模块、日志级别与关键词执行服务端分页检索系统重要日志，并统计五大模块各自数量。
    pub async fn query_system_logs(
        &self,
        filter: &SystemLogQueryFilter,
    ) -> Result<SystemLogPageResponse, CatalogError> {
        let page_size = if filter.page_size <= 0 {
            20
        } else {
            filter.page_size.clamp(5, 100)
        };
        let mod_filter = filter
            .module
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .filter(|m| matches!(m.as_str(), "auth" | "ingest" | "dataset" | "sample" | "system"));
        let lvl_filter = filter
            .level
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_uppercase)
            .filter(|l| matches!(l.as_str(), "INFO" | "WARN" | "ERROR"));
        let kw_pattern = filter
            .q
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{s}%"));

        // 统计各模块在当前级别与关键词条件下的日志条数（便于顶部模块页签展示实时数字角标）
        let mut cnt_qb = QueryBuilder::<Postgres>::new(
            "SELECT module, COUNT(*)::bigint AS cnt FROM cc_system_logs WHERE 1=1",
        );
        if let Some(ref lvl) = lvl_filter {
            cnt_qb.push(" AND level = ").push_bind(lvl.clone());
        }
        if let Some(ref pat) = kw_pattern {
            cnt_qb
                .push(" AND (summary ILIKE ")
                .push_bind(pat.clone())
                .push(" OR actor ILIKE ")
                .push_bind(pat.clone())
                .push(" OR action ILIKE ")
                .push_bind(pat.clone())
                .push(" OR COALESCE(target_id, '') ILIKE ")
                .push_bind(pat.clone())
                .push(")");
        }
        cnt_qb.push(" GROUP BY module");
        let cnt_rows = cnt_qb
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("统计各模块系统日志数量失败: {e}")))?;

        let mut module_counts = std::collections::BTreeMap::new();
        for m in ["auth", "ingest", "dataset", "sample", "system"] {
            module_counts.insert(m.to_string(), 0);
        }
        let mut all_sum = 0_i64;
        for r in cnt_rows {
            let m: String = r.get("module");
            let c: i64 = r.get("cnt");
            all_sum += c;
            module_counts.insert(m, c);
        }
        module_counts.insert("all".to_string(), all_sum);

        let total = if let Some(ref mf) = mod_filter {
            *module_counts.get(mf).unwrap_or(&0)
        } else {
            all_sum
        };
        let total_pages = ((total + page_size - 1) / page_size).max(1);
        let page = filter.page.max(1).min(total_pages);
        let offset = (page - 1) * page_size;

        let mut list_qb = QueryBuilder::<Postgres>::new(
            "SELECT log_id, module, level, action, actor, target_id, summary, details, created_at
             FROM cc_system_logs WHERE 1=1",
        );
        if let Some(ref mf) = mod_filter {
            list_qb.push(" AND module = ").push_bind(mf.clone());
        }
        if let Some(ref lvl) = lvl_filter {
            list_qb.push(" AND level = ").push_bind(lvl.clone());
        }
        if let Some(ref pat) = kw_pattern {
            list_qb
                .push(" AND (summary ILIKE ")
                .push_bind(pat.clone())
                .push(" OR actor ILIKE ")
                .push_bind(pat.clone())
                .push(" OR action ILIKE ")
                .push_bind(pat.clone())
                .push(" OR COALESCE(target_id, '') ILIKE ")
                .push_bind(pat.clone())
                .push(")");
        }
        list_qb
            .push(" ORDER BY created_at DESC, log_id DESC LIMIT ")
            .push_bind(page_size)
            .push(" OFFSET ")
            .push_bind(offset);

        let rows = list_qb
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("分页查询系统重要日志失败: {e}")))?;

        let items = rows
            .into_iter()
            .map(|r| SystemLogEntry {
                log_id: r.get("log_id"),
                module: r.get("module"),
                level: r.get("level"),
                action: r.get("action"),
                actor: r.get("actor"),
                target_id: r.get("target_id"),
                summary: r.get("summary"),
                details: r.get("details"),
                created_at: r.get("created_at"),
            })
            .collect();

        Ok(SystemLogPageResponse {
            items,
            total,
            page,
            page_size,
            total_pages,
            module_counts,
        })
    }

    /// 读取全局预定义 `1..=254` 遥感样本分类字典（按 `class_id ASC` 排序）。
    pub async fn list_global_sample_label_catalog(
        &self,
    ) -> Result<Vec<GlobalSampleLabelCatalogItem>, CatalogError> {
        let rows = sqlx::query(
            "SELECT class_id, class_key, name, category_group, color, icon,
                    recommended_tasks, description, is_builtin, sort_order,
                    gb_dlbm, gb_cc
             FROM cc_sample_label_catalog
             ORDER BY class_id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询全局样本分类字典失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| GlobalSampleLabelCatalogItem {
                class_id: r.get("class_id"),
                class_key: r.get("class_key"),
                name: r.get("name"),
                category_group: r.get("category_group"),
                color: r.get("color"),
                icon: r.get("icon"),
                recommended_tasks: r.try_get("recommended_tasks").unwrap_or_default(),
                description: r.get("description"),
                is_builtin: r.get("is_builtin"),
                sort_order: r.get("sort_order"),
                gb_dlbm: r.try_get("gb_dlbm").unwrap_or(None),
                gb_cc: r.try_get("gb_cc").unwrap_or(None),
            })
            .collect())
    }

    /// 查询单条全局样本分类字典项。
    pub async fn get_global_sample_label_catalog_item(
        &self,
        class_id: i32,
    ) -> Result<Option<GlobalSampleLabelCatalogItem>, CatalogError> {
        let row = sqlx::query(
            "SELECT class_id, class_key, name, category_group, color, icon,
                    recommended_tasks, description, is_builtin, sort_order,
                    gb_dlbm, gb_cc
             FROM cc_sample_label_catalog
             WHERE class_id = $1",
        )
        .bind(class_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取全局样本分类项失败: {e}")))?;

        Ok(row.map(|r| GlobalSampleLabelCatalogItem {
            class_id: r.get("class_id"),
            class_key: r.get("class_key"),
            name: r.get("name"),
            category_group: r.get("category_group"),
            color: r.get("color"),
            icon: r.get("icon"),
            recommended_tasks: r.try_get("recommended_tasks").unwrap_or_default(),
            description: r.get("description"),
            is_builtin: r.get("is_builtin"),
            sort_order: r.get("sort_order"),
            gb_dlbm: r.try_get("gb_dlbm").unwrap_or(None),
            gb_cc: r.try_get("gb_cc").unwrap_or(None),
        }))
    }

    /// 新增或更新全局预定义样本分类字典项（`1..=254`）。
    pub async fn upsert_global_sample_label_catalog_item(
        &self,
        input: &UpsertGlobalSampleLabelInput,
    ) -> Result<GlobalSampleLabelCatalogItem, CatalogError> {
        if !(1..=254).contains(&input.class_id) {
            return Err(CatalogError::InvalidInput(format!(
                "全局类别编号须位于 1..=254（0 保留为背景，255 保留为忽略区），当前: {}",
                input.class_id
            )));
        }
        let name = input.name.trim();
        if name.is_empty() {
            return Err(CatalogError::InvalidInput("类别名称不能为空".into()));
        }
        let clean_name: String = name.chars().take(64).collect();
        let raw_key = input
            .class_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.chars()
                    .map(|ch| {
                        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                            ch.to_ascii_lowercase()
                        } else {
                            '_'
                        }
                    })
                    .take(48)
                    .collect::<String>()
            })
            .filter(|s| !s.trim_matches('_').is_empty())
            .unwrap_or_else(|| format!("class_{}", input.class_id));

        let valid_groups = [
            "agri_forest",
            "water_wetland",
            "building_facility",
            "energy_industry",
            "transport_target",
            "terrain_change",
            "custom",
        ];
        let default_group = if input.class_id >= 200 {
            "custom"
        } else if input.class_id >= 130 {
            "terrain_change"
        } else if input.class_id >= 90 {
            "transport_target"
        } else if input.class_id >= 70 {
            "energy_industry"
        } else if input.class_id >= 50 {
            "building_facility"
        } else if input.class_id >= 30 {
            "water_wetland"
        } else {
            "agri_forest"
        };
        let group = input
            .category_group
            .as_deref()
            .map(str::trim)
            .filter(|g| valid_groups.contains(g))
            .unwrap_or(default_group);

        let color = input
            .color
            .as_deref()
            .map(str::trim)
            .filter(|c| c.starts_with('#') && c.len() >= 4)
            .map(|c| c.chars().take(16).collect::<String>())
            .unwrap_or_else(|| "#ec4899".to_string());
        let icon = input
            .icon
            .as_deref()
            .map(str::trim)
            .map(|s| s.chars().take(16).collect::<String>())
            .unwrap_or_default();
        let tasks: Vec<String> = input
            .recommended_tasks
            .as_ref()
            .map(|list| {
                list.iter()
                    .map(|t| normalize_sample_task_type(t).to_string())
                    .collect()
            })
            .filter(|v: &Vec<String>| !v.is_empty())
            .unwrap_or_else(|| {
                vec![
                    "segmentation".into(),
                    "detection".into(),
                    "change_detection".into(),
                    "classification".into(),
                ]
            });
        let desc = input
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(200).collect::<String>());
        let sort_order = input.sort_order.unwrap_or(input.class_id);
        let gb_dlbm = input
            .gb_dlbm
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(16).collect::<String>());
        let gb_cc = input
            .gb_cc
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(16).collect::<String>());

        let row = sqlx::query(
            "INSERT INTO cc_sample_label_catalog (
                class_id, class_key, name, category_group, color, icon,
                recommended_tasks, description, is_builtin, sort_order, gb_dlbm, gb_cc, updated_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, FALSE, $9, $10, $11, NOW())
             ON CONFLICT (class_id) DO UPDATE SET
                class_key = EXCLUDED.class_key,
                name = EXCLUDED.name,
                category_group = EXCLUDED.category_group,
                color = EXCLUDED.color,
                icon = EXCLUDED.icon,
                recommended_tasks = EXCLUDED.recommended_tasks,
                description = COALESCE(EXCLUDED.description, cc_sample_label_catalog.description),
                sort_order = EXCLUDED.sort_order,
                gb_dlbm = COALESCE(EXCLUDED.gb_dlbm, cc_sample_label_catalog.gb_dlbm),
                gb_cc = COALESCE(EXCLUDED.gb_cc, cc_sample_label_catalog.gb_cc),
                updated_at = NOW()
             RETURNING class_id, class_key, name, category_group, color, icon,
                       recommended_tasks, description, is_builtin, sort_order, gb_dlbm, gb_cc",
        )
        .bind(input.class_id)
        .bind(&raw_key)
        .bind(&clean_name)
        .bind(group)
        .bind(&color)
        .bind(&icon)
        .bind(&tasks)
        .bind(desc)
        .bind(sort_order)
        .bind(gb_dlbm)
        .bind(gb_cc)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| {
            if e.to_string().contains("cc_sample_label_catalog_key_unique") {
                CatalogError::Conflict(format!(
                    "全局类别英文标识 '{raw_key}' 已被其他编号占用，请更换英文 Key"
                ))
            } else {
                CatalogError::Internal(format!("保存全局样本分类项失败: {e}"))
            }
        })?;

        Ok(GlobalSampleLabelCatalogItem {
            class_id: row.get("class_id"),
            class_key: row.get("class_key"),
            name: row.get("name"),
            category_group: row.get("category_group"),
            color: row.get("color"),
            icon: row.get("icon"),
            recommended_tasks: row.try_get("recommended_tasks").unwrap_or_default(),
            description: row.get("description"),
            is_builtin: row.get("is_builtin"),
            sort_order: row.get("sort_order"),
            gb_dlbm: row.try_get("gb_dlbm").unwrap_or(None),
            gb_cc: row.try_get("gb_cc").unwrap_or(None),
        })
    }

    /// 删除单条全局样本分类字典项。
    pub async fn delete_global_sample_label_catalog_item(
        &self,
        class_id: i32,
    ) -> Result<bool, CatalogError> {
        let res = sqlx::query("DELETE FROM cc_sample_label_catalog WHERE class_id = $1")
            .bind(class_id)
            .execute(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("删除全局样本分类项失败: {e}")))?;
        Ok(res.rows_affected() > 0)
    }

    /// 更新数据集分类体系色板字典（`cc_model_datasets.label_classes`），并同步刷新已有样本要素的类别名称与配色。
    pub async fn update_dataset_label_classes(
        &self,
        dataset_id: Uuid,
        classes: &[DatasetLabelClass],
    ) -> Result<Vec<DatasetLabelClass>, CatalogError> {
        let normalized = validate_and_normalize_label_classes(classes)?;

        let classes_json = serde_json::to_value(&normalized)
            .map_err(|e| CatalogError::Internal(format!("序列化类别字典失败: {e}")))?;

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启更新类别字典事务失败: {e}")))?;

        sqlx::query("UPDATE cc_model_datasets SET label_classes = $2 WHERE dataset_id = $1")
            .bind(dataset_id)
            .bind(&classes_json)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("更新数据集类别字典失败: {e}")))?;

        for cls in &normalized {
            sqlx::query(
                "UPDATE cc_dataset_samples
                 SET class_name = $3, class_color = $4
                 WHERE dataset_id = $1 AND class_id = $2 AND feature_kind = 'ANNOTATION'",
            )
            .bind(dataset_id)
            .bind(cls.id)
            .bind(&cls.name)
            .bind(&cls.color)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("同步样本类别名称与颜色失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交更新类别字典事务失败: {e}")))?;

        Ok(normalized)
    }

    /// 查询数据集下的交互标注样本列表（可选按样本工程 `project_id` 与 `bbox` 空间窗口过滤）。
    pub async fn list_dataset_samples(
        &self,
        dataset_id: Uuid,
        bbox_filter: Option<[f64; 4]>,
    ) -> Result<Vec<DatasetSampleFeature>, CatalogError> {
        self.list_dataset_samples_scoped(dataset_id, None, bbox_filter)
            .await
    }

    pub async fn list_dataset_samples_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        bbox_filter: Option<[f64; 4]>,
    ) -> Result<Vec<DatasetSampleFeature>, CatalogError> {
        self.list_dataset_samples_for_cell_or_bbox_scoped(
            dataset_id,
            project_id,
            None,
            None,
            bbox_filter,
        )
        .await
    }

    pub async fn count_dataset_annotations_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
    ) -> Result<i64, CatalogError> {
        sqlx::query_scalar(
            "SELECT COUNT(*)::bigint
             FROM cc_dataset_samples
             WHERE dataset_id = $1
               AND ($2::uuid IS NULL OR project_id = $2)
               AND ($3::uuid IS NULL OR source_id = $3)
               AND feature_kind = 'ANNOTATION'",
        )
        .bind(dataset_id)
        .bind(project_id)
        .bind(source_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("统计样本标注总数失败: {e}")))
    }

    pub async fn touch_dataset_grid_cell_updated_at(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        cell_id: Uuid,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE cc_dataset_grid_cells
             SET updated_at = NOW()
             WHERE dataset_id = $1
               AND cell_id = $2
               AND ($3::uuid IS NULL OR project_id = $3)",
        )
        .bind(dataset_id)
        .bind(cell_id)
        .bind(project_id)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新责任格最近操作时间失败: {e}")))?;
        Ok(())
    }

    pub async fn get_dataset_grid_cell_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        cell_id: Uuid,
    ) -> Result<Option<DatasetGridCell>, CatalogError> {
        let row = sqlx::query(
            "SELECT gc.cell_id, gc.dataset_id, gc.project_id, gc.source_id, gc.class_ids,
                    gc.quad_level, gc.grid_row, gc.grid_col, gc.cell_code,
                    gc.block_px, gc.core_bbox, gc.patch_bbox, gc.status, gc.sample_split,
                    gc.assignee, gc.assigned_by, gc.completed_by, gc.completed_at,
                    gc.reviewed_by, gc.reviewed_at, gc.notes, gc.estimated_targets,
                    gc.created_at,
                    GREATEST(gc.updated_at, COALESCE(ss.latest_sample_at, gc.updated_at)) AS updated_at,
                    GREATEST(
                        COALESCE(cardinality(gc.class_ids), 0)::bigint,
                        COALESCE(ss.sample_cnt, 0)::bigint
                    ) AS annotation_count
             FROM cc_dataset_grid_cells gc
             LEFT JOIN LATERAL (
                 SELECT COUNT(*)::bigint AS sample_cnt,
                        MAX(s.updated_at) AS latest_sample_at
                 FROM cc_dataset_samples s
                 WHERE s.dataset_id = gc.dataset_id
                   AND (gc.project_id IS NULL OR s.project_id = gc.project_id)
                   AND s.feature_kind = 'ANNOTATION'
                   AND ST_Intersects(s.geom, gc.core_geom)
             ) ss ON TRUE
             WHERE gc.dataset_id = $1
               AND gc.cell_id = $2
               AND ($3::uuid IS NULL OR gc.project_id = $3)",
        )
        .bind(dataset_id)
        .bind(cell_id)
        .bind(project_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询单个责任格详情失败: {e}")))?;

        row.map(map_dataset_grid_cell_row).transpose()
    }

    /// 按选中责任格（`cell_id`，基于含缓冲区的 `patch_bbox` 空间相交 `ST_Intersects` 命中 GiST 索引）或显式 `bbox_filter` 查询样本要素。
    pub async fn list_dataset_samples_for_cell_or_bbox_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        cell_id: Option<Uuid>,
        bbox_filter: Option<[f64; 4]>,
    ) -> Result<Vec<DatasetSampleFeature>, CatalogError> {
        let effective_bbox = if let Some(cid) = cell_id {
            let cell = self
                .get_dataset_grid_cell_scoped(dataset_id, project_id, cid)
                .await?
                .ok_or_else(|| CatalogError::NotFound(format!("未找到指定的责任格: {cid}")))?;
            let pb = cell.patch_bbox;
            let box4 = if pb[2] > pb[0] && pb[3] > pb[1] {
                pb
            } else {
                cell.core_bbox
            };
            Some(box4)
        } else {
            bbox_filter
        };

        let rows = if let Some([w, s, e, n]) = effective_bbox {
            sqlx::query(
                "SELECT sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                        sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                        area_m2::float8 AS area_m2, source_item_id, notes, properties,
                        created_by, created_at, updated_at
                 FROM cc_dataset_samples
                 WHERE dataset_id = $1
                   AND ($6::uuid IS NULL OR project_id = $6)
                   AND ($7::uuid IS NULL OR source_id = $7)
                   AND ST_Intersects(geom, ST_MakeEnvelope($2, $3, $4, $5, 4326))
                 ORDER BY created_at DESC, sample_id ASC",
            )
            .bind(dataset_id)
            .bind(w)
            .bind(s)
            .bind(e)
            .bind(n)
            .bind(project_id)
            .bind(source_id)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                        sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                        area_m2::float8 AS area_m2, source_item_id, notes, properties,
                        created_by, created_at, updated_at
                 FROM cc_dataset_samples
                 WHERE dataset_id = $1
                   AND ($2::uuid IS NULL OR project_id = $2)
                   AND ($3::uuid IS NULL OR source_id = $3)
                 ORDER BY created_at DESC, sample_id ASC",
            )
            .bind(dataset_id)
            .bind(project_id)
            .bind(source_id)
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| CatalogError::Internal(format!("查询数据集交互样本失败: {e}")))?;

        rows.into_iter().map(map_dataset_sample_row).collect()
    }

    pub async fn get_dataset_sample(
        &self,
        dataset_id: Uuid,
        sample_id: Uuid,
    ) -> Result<Option<DatasetSampleFeature>, CatalogError> {
        let row = sqlx::query(
            "SELECT sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                    sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                    area_m2::float8 AS area_m2, source_item_id, notes, properties,
                    created_by, created_at, updated_at
             FROM cc_dataset_samples
             WHERE dataset_id = $1 AND sample_id = $2",
        )
        .bind(dataset_id)
        .bind(sample_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询单条样本详情失败: {e}")))?;

        row.map(map_dataset_sample_row).transpose()
    }

    /// 批量或单条写入数据集交互样本（在 PostGIS 内完成 `ST_MakeValid` 几何修复及 `::geography` 椭球平方米面积计算）。
    pub async fn insert_dataset_samples_batch(
        &self,
        dataset_id: Uuid,
        classes: &[DatasetLabelClass],
        inputs: &[NewDatasetSampleInput],
        created_by: &str,
    ) -> Result<Vec<DatasetSampleFeature>, CatalogError> {
        self.insert_dataset_samples_batch_scoped(
            dataset_id, None, None, classes, inputs, created_by,
        )
        .await
    }

    pub async fn insert_dataset_samples_batch_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        classes: &[DatasetLabelClass],
        inputs: &[NewDatasetSampleInput],
        created_by: &str,
    ) -> Result<Vec<DatasetSampleFeature>, CatalogError> {
        let (inserted, _, _) = self
            .insert_dataset_samples_batch_scoped_full(
                dataset_id, project_id, source_id, classes, inputs, created_by, false, false,
            )
            .await?;
        Ok(inserted)
    }

    /// 批量或单条写入数据集标注样本，可选开启 `avoid_overlap`。
    #[allow(clippy::too_many_arguments)]
    pub async fn insert_dataset_samples_batch_scoped_opts(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        classes: &[DatasetLabelClass],
        inputs: &[NewDatasetSampleInput],
        created_by: &str,
        avoid_overlap: bool,
    ) -> Result<(Vec<DatasetSampleFeature>, usize), CatalogError> {
        let (inserted, _replaced, clipped_count) = self
            .insert_dataset_samples_batch_scoped_full(
                dataset_id,
                project_id,
                source_id,
                classes,
                inputs,
                created_by,
                avoid_overlap,
                false,
            )
            .await?;
        Ok((inserted, clipped_count))
    }

    /// 在已开启事务中，对新绘或编辑后的闭合多边形 `B` 与当前作用域内所有存在真实二维面积重叠（`>= 0.12 m²`）的已有 `ANNOTATION` 多边形 `A_i` 执行**相互平面拓扑分割（Planar Mutual Divide）**：
    /// - 每个原多边形 `A_i` 被拆散为 `A_i \ B` 的各个连通 `Polygon` 子对象（保留 `A_i` 原有类别与属性）；
    /// - 重叠交集区 `rem_B ∩ A_i` 被拆散为各个连通 `Polygon` 子对象（赋予新多边形 `B` 的类别与属性），并从 `rem_B` 中递减扣除以保证多邻接重叠时输出 100% 互不重叠；
    /// - 最终外侧剩余区 `B \ ∪A_i` 被拆散为各个连通 `Polygon` 子对象（赋予 `B` 的类别与属性）。
    /// - 若不存在任何真实二维面积重叠（例如仅共边磁吸贴合或完全分离），返回 `Ok(None)` 走常规快速写入路径。
    #[allow(clippy::too_many_arguments)]
    async fn try_planar_mutual_split_polygon_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        exclude_self_id: Option<Uuid>,
        class_id: i32,
        class_name: &str,
        class_color: &str,
        sample_split: &str,
        b_geom_geojson_str: &str,
        source_item_id: Option<Uuid>,
        notes: Option<&str>,
        properties: &Value,
        actor: &str,
    ) -> Result<Option<(Vec<DatasetSampleFeature>, Vec<DatasetSampleFeature>)>, CatalogError> {
        let is_poly: bool = sqlx::query_scalar(
            "SELECT GeometryType(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($1), 4326))) IN ('POLYGON', 'MULTIPOLYGON')",
        )
        .bind(b_geom_geojson_str)
        .fetch_one(&mut **tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("校验待分割多边形几何类型失败: {e}")))?;

        if !is_poly {
            return Ok(None);
        }

        let overlapping_neighbors = sqlx::query(
            "WITH b_src AS (
                SELECT ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($5), 4326)) AS bg
             )
             SELECT s.sample_id, s.dataset_id, s.project_id, s.source_id, s.feature_kind, s.class_id, s.class_name, s.class_color,
                    s.sample_split, ST_AsGeoJSON(s.geom)::jsonb AS geometry, s.bbox,
                    s.area_m2::float8 AS area_m2, s.source_item_id, s.notes, s.properties,
                    s.created_by, s.created_at, s.updated_at
             FROM cc_dataset_samples s
             CROSS JOIN b_src b
             WHERE s.dataset_id = $1
               AND ($2::uuid IS NULL OR s.project_id = $2)
               AND ($3::uuid IS NULL OR s.source_id = $3)
               AND ($4::uuid IS NULL OR s.sample_id <> $4)
               AND s.feature_kind = 'ANNOTATION'
               AND GeometryType(s.geom) IN ('POLYGON', 'MULTIPOLYGON')
               AND ST_Intersects(s.geom, b.bg)
               AND COALESCE(
                   ST_Area(
                       ST_CollectionExtract(
                           ST_MakeValid(ST_Intersection(ST_MakeValid(s.geom), b.bg)),
                           3
                       )::geography
                   ),
                   0.0
               ) >= 0.12
             ORDER BY s.created_at ASC, s.sample_id ASC
             FOR UPDATE OF s",
        )
        .bind(dataset_id)
        .bind(project_id)
        .bind(source_id)
        .bind(exclude_self_id)
        .bind(b_geom_geojson_str)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("检测重叠相邻多边形失败: {e}")))?;

        if overlapping_neighbors.is_empty() {
            return Ok(None);
        }

        let mut replaced_samples =
            Vec::with_capacity(overlapping_neighbors.len() + usize::from(exclude_self_id.is_some()));
        let mut created_samples = Vec::new();

        if let Some(self_id) = exclude_self_id {
            if let Some(self_row) = sqlx::query(
                "SELECT sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                        sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                        area_m2::float8 AS area_m2, source_item_id, notes, properties,
                        created_by, created_at, updated_at
                 FROM cc_dataset_samples
                 WHERE dataset_id = $1 AND sample_id = $2
                 FOR UPDATE",
            )
            .bind(dataset_id)
            .bind(self_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("锁定被编辑原多边形失败: {e}")))?
            {
                let orig_self = map_dataset_sample_row(self_row)?;
                sqlx::query(
                    "DELETE FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2",
                )
                .bind(dataset_id)
                .bind(self_id)
                .execute(&mut **tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("移除被分割的编辑原样本失败: {e}")))?;
                replaced_samples.push(orig_self);
            }
        }

        async fn insert_piece_polygons_in_tx(
            tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
            piece_geojsons: Vec<String>,
            dataset_id: Uuid,
            project_id: Option<Uuid>,
            source_id: Option<Uuid>,
            class_id: i32,
            class_name: &str,
            class_color: &str,
            sample_split: &str,
            source_item_id: Option<Uuid>,
            notes: Option<&str>,
            properties: &Value,
            actor: &str,
            out: &mut Vec<DatasetSampleFeature>,
        ) -> Result<(), CatalogError> {
            for piece_str in piece_geojsons {
                if piece_str.is_empty() {
                    continue;
                }
                let ins_row = sqlx::query(
                    "WITH raw_parsed AS (
                        SELECT ST_CollectionExtract(
                            ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($7), 4326)),
                            3
                        ) AS ug
                     ),
                     parsed AS (
                        SELECT CASE
                            WHEN GeometryType(ug) = 'MULTIPOLYGON' AND ST_NumGeometries(ug) = 1
                            THEN ST_GeometryN(ug, 1)
                            ELSE ug
                        END AS g
                        FROM raw_parsed
                     )
                     INSERT INTO cc_dataset_samples (
                        dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                        sample_split, geom, bbox, area_m2, source_item_id, notes, properties, created_by
                     )
                     SELECT
                        $1, $2, $3, 'ANNOTATION', $4, $5, $6,
                        $8, p.g,
                        ARRAY[ST_XMin(p.g)::float8, ST_YMin(p.g)::float8, ST_XMax(p.g)::float8, ST_YMax(p.g)::float8],
                        COALESCE(ST_Area(p.g::geography)::float8, 0.0),
                        $9, $10, $11, $12
                     FROM parsed p
                     WHERE p.g IS NOT NULL
                       AND NOT ST_IsEmpty(p.g)
                       AND COALESCE(ST_Area(p.g::geography), 0.0) >= 0.12
                     RETURNING sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                               sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                               area_m2::float8 AS area_m2, source_item_id, notes, properties,
                               created_by, created_at, updated_at",
                )
                .bind(dataset_id)
                .bind(project_id)
                .bind(source_id)
                .bind(class_id)
                .bind(class_name)
                .bind(class_color)
                .bind(&piece_str)
                .bind(sample_split)
                .bind(source_item_id)
                .bind(notes)
                .bind(properties)
                .bind(actor)
                .fetch_optional(&mut **tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("写入重叠自动分割子多边形失败: {e}")))?;

                if let Some(r) = ins_row {
                    out.push(map_dataset_sample_row(r)?);
                }
            }
            Ok(())
        }

        let mut rem_b_geojson: Option<String> = Some(b_geom_geojson_str.to_string());

        for cand_row in overlapping_neighbors {
            let orig_a = map_dataset_sample_row(cand_row)?;

            // 1. A_i \ B_full -> 保留原多边形 A_i 的类别与属性
            let a_minus_b_rows = sqlx::query(
                "WITH a_src AS (
                    SELECT geom FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2
                 ),
                 dumped AS (
                    SELECT (ST_Dump(
                        ST_CollectionExtract(
                            ST_MakeValid(
                                ST_Difference(
                                    ST_MakeValid(a.geom),
                                    ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($3), 4326))
                                )
                            ),
                            3
                        )
                    )).geom AS pg
                    FROM a_src a
                 )
                 SELECT ST_AsGeoJSON(ST_MakeValid(pg), 15)::text AS piece_geojson
                 FROM dumped
                 WHERE pg IS NOT NULL
                   AND NOT ST_IsEmpty(pg)
                   AND COALESCE(ST_Area(pg::geography), 0.0) >= 0.12",
            )
            .bind(dataset_id)
            .bind(orig_a.sample_id)
            .bind(b_geom_geojson_str)
            .fetch_all(&mut **tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("计算原图斑差集拆分失败: {e}")))?;

            let a_pieces: Vec<String> = a_minus_b_rows
                .into_iter()
                .filter_map(|r| r.try_get::<String, _>("piece_geojson").ok())
                .collect();

            // 2. rem_B ∩ A_i -> 作为独立重叠子多边形（赋予新多边形 B 的类别），并递减更新 rem_B = rem_B \ A_i
            let mut inter_pieces: Vec<String> = Vec::new();
            if let Some(ref cur_rem_str) = rem_b_geojson {
                let inter_rows = sqlx::query(
                    "WITH a_src AS (
                        SELECT geom FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2
                     ),
                     dumped AS (
                        SELECT (ST_Dump(
                            ST_CollectionExtract(
                                ST_MakeValid(
                                    ST_Intersection(
                                        ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($3), 4326)),
                                        ST_MakeValid(a.geom)
                                    )
                                ),
                                3
                            )
                        )).geom AS pg
                        FROM a_src a
                     )
                     SELECT ST_AsGeoJSON(ST_MakeValid(pg), 15)::text AS piece_geojson
                     FROM dumped
                     WHERE pg IS NOT NULL
                       AND NOT ST_IsEmpty(pg)
                       AND COALESCE(ST_Area(pg::geography), 0.0) >= 0.12",
                )
                .bind(dataset_id)
                .bind(orig_a.sample_id)
                .bind(cur_rem_str)
                .fetch_all(&mut **tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("计算重叠交集拆分失败: {e}")))?;

                inter_pieces = inter_rows
                    .into_iter()
                    .filter_map(|r| r.try_get::<String, _>("piece_geojson").ok())
                    .collect();

                let next_rem: Option<String> = sqlx::query_scalar(
                    "WITH a_src AS (
                        SELECT geom FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2
                     ),
                     diffed AS (
                        SELECT ST_CollectionExtract(
                            ST_MakeValid(
                                ST_Difference(
                                    ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($3), 4326)),
                                    ST_MakeValid(a.geom)
                                )
                            ),
                            3
                        ) AS g
                        FROM a_src a
                     )
                     SELECT ST_AsGeoJSON(g, 15)::text
                     FROM diffed
                     WHERE g IS NOT NULL
                       AND NOT ST_IsEmpty(g)
                       AND COALESCE(ST_Area(g::geography), 0.0) >= 0.12",
                )
                .bind(dataset_id)
                .bind(orig_a.sample_id)
                .bind(cur_rem_str)
                .fetch_optional(&mut **tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("递减新多边形外侧余量失败: {e}")))?
                .flatten();

                rem_b_geojson = next_rem;
            }

            // 移除已被拆分的原多边形 A_i
            sqlx::query("DELETE FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2")
                .bind(dataset_id)
                .bind(orig_a.sample_id)
                .execute(&mut **tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("删除被自动分割的原样本失败: {e}")))?;

            insert_piece_polygons_in_tx(
                tx,
                a_pieces,
                dataset_id,
                orig_a.project_id,
                orig_a.source_id,
                orig_a.class_id,
                &orig_a.class_name,
                &orig_a.class_color,
                &orig_a.sample_split,
                orig_a.source_item_id,
                orig_a.notes.as_deref(),
                &orig_a.properties,
                actor,
                &mut created_samples,
            )
            .await?;

            insert_piece_polygons_in_tx(
                tx,
                inter_pieces,
                dataset_id,
                project_id,
                source_id,
                class_id,
                class_name,
                class_color,
                sample_split,
                source_item_id,
                notes,
                properties,
                actor,
                &mut created_samples,
            )
            .await?;

            replaced_samples.push(orig_a);
        }

        // 3. B \ ∪A_i 外侧剩余各连通块 -> 作为独立子多边形（赋予新多边形 B 的类别）
        if let Some(ref final_rem_str) = rem_b_geojson {
            let rem_rows = sqlx::query(
                "WITH dumped AS (
                    SELECT (ST_Dump(
                        ST_CollectionExtract(
                            ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($1), 4326)),
                            3
                        )
                    )).geom AS pg
                 )
                 SELECT ST_AsGeoJSON(ST_MakeValid(pg), 15)::text AS piece_geojson
                 FROM dumped
                 WHERE pg IS NOT NULL
                   AND NOT ST_IsEmpty(pg)
                   AND COALESCE(ST_Area(pg::geography), 0.0) >= 0.12",
            )
            .bind(final_rem_str)
            .fetch_all(&mut **tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("拆散新多边形外侧余量失败: {e}")))?;

            let rem_pieces: Vec<String> = rem_rows
                .into_iter()
                .filter_map(|r| r.try_get::<String, _>("piece_geojson").ok())
                .collect();

            insert_piece_polygons_in_tx(
                tx,
                rem_pieces,
                dataset_id,
                project_id,
                source_id,
                class_id,
                class_name,
                class_color,
                sample_split,
                source_item_id,
                notes,
                properties,
                actor,
                &mut created_samples,
            )
            .await?;
        }

        Ok(Some((created_samples, replaced_samples)))
    }

    /// 批量或单条写入数据集标注样本，可选开启 `avoid_overlap`（单向避让裁边）或 `split_overlaps`（重叠多边形自动相互平面分割）。
    /// 返回 `(实际写入的新样本列表, 因相互平面分割被替换移除的原样本快照列表, 被自动拓扑裁边的图斑数)`。
    #[allow(clippy::too_many_arguments)]
    pub async fn insert_dataset_samples_batch_scoped_full(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        classes: &[DatasetLabelClass],
        inputs: &[NewDatasetSampleInput],
        created_by: &str,
        avoid_overlap: bool,
        split_overlaps: bool,
    ) -> Result<(Vec<DatasetSampleFeature>, Vec<DatasetSampleFeature>, usize), CatalogError> {
        if inputs.is_empty() {
            return Ok((Vec::new(), Vec::new(), 0));
        }
        if inputs.len() > 20_000 {
            return Err(CatalogError::InvalidInput(
                "单批导入交互样本数上限为 20,000 条（超大规模批量成果请作为解译资产导入）".into(),
            ));
        }

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启样本写入事务失败: {e}")))?;

        let mut inserted: Vec<DatasetSampleFeature> = Vec::with_capacity(inputs.len());
        let mut replaced_all: Vec<DatasetSampleFeature> = Vec::new();
        let mut clipped_count: usize = 0;
        let is_single = inputs.len() == 1;

        for item in inputs {
            let kind = match item.feature_kind.trim().to_ascii_uppercase().as_str() {
                "ROI_BOX" | "ROI" => "ROI_BOX",
                "" | "ANNOTATION" => "ANNOTATION",
                other => {
                    return Err(CatalogError::InvalidInput(format!(
                        "不支持的样本要素类型: {other}（仅允许 ANNOTATION 或 ROI_BOX）"
                    )));
                }
            };
            let split = match item.sample_split.trim().to_ascii_lowercase().as_str() {
                "" | "train" => "train",
                "val" | "valid" | "validation" => "val",
                "test" => "test",
                other => {
                    return Err(CatalogError::InvalidInput(format!(
                        "不支持的样本集划分: {other}（仅允许 train / val / test）"
                    )));
                }
            };
            let geom_json_str = normalize_sample_geometry_geojson(&item.geometry)?;

            let matched_cls = classes.iter().find(|c| c.id == item.class_id);
            let (class_id, class_name, class_color) = if kind == "ROI_BOX" {
                (0_i32, "采集样方框 (ROI)".to_string(), "#f59e0b".to_string())
            } else {
                let cid = item.class_id.clamp(0, 254);
                let cname = item
                    .class_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.chars().take(64).collect::<String>())
                    .or_else(|| matched_cls.map(|c| c.name.clone()))
                    .unwrap_or_else(|| format!("类别 {cid}"));
                let ccolor = item
                    .class_color
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| s.starts_with('#'))
                    .map(|s| s.chars().take(16).collect::<String>())
                    .or_else(|| matched_cls.map(|c| c.color.clone()))
                    .unwrap_or_else(|| "#2ecc71".to_string());
                (cid, cname, ccolor)
            };
            let notes = item
                .notes
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(500).collect::<String>());
            let props = item
                .properties
                .clone()
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({}));

            let do_avoid = avoid_overlap && kind == "ANNOTATION";
            let do_mutual_split = split_overlaps && !avoid_overlap && kind == "ANNOTATION";
            if do_mutual_split {
                if let Some((split_created, split_replaced)) =
                    Self::try_planar_mutual_split_polygon_in_tx(
                        &mut tx,
                        dataset_id,
                        project_id,
                        source_id,
                        None,
                        class_id,
                        &class_name,
                        &class_color,
                        split,
                        &geom_json_str,
                        item.source_item_id,
                        notes.as_deref(),
                        &props,
                        created_by,
                    )
                    .await?
                {
                    let rep_ids: std::collections::HashSet<Uuid> =
                        split_replaced.iter().map(|s| s.sample_id).collect();
                    inserted.retain(|s| !rep_ids.contains(&s.sample_id));
                    for r in split_replaced {
                        if !replaced_all.iter().any(|x| x.sample_id == r.sample_id) {
                            replaced_all.push(r);
                        }
                    }
                    inserted.extend(split_created);
                    continue;
                }
            }
            let row_opt = sqlx::query(
                "WITH raw_in AS (
                    SELECT ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($7), 4326)) AS vg
                 ),
                 parsed AS (
                    SELECT CASE
                        WHEN GeometryType(vg) = 'GEOMETRYCOLLECTION' THEN
                            CASE
                                WHEN NOT ST_IsEmpty(ST_CollectionExtract(vg, 3)) THEN ST_CollectionExtract(vg, 3)
                                WHEN NOT ST_IsEmpty(ST_CollectionExtract(vg, 2)) THEN ST_CollectionExtract(vg, 2)
                                ELSE ST_CollectionExtract(vg, 1)
                            END
                        ELSE vg
                    END AS g
                    FROM raw_in
                 ),
                 neighbors AS (
                    SELECT ST_UnaryUnion(ST_Collect(ST_MakeValid(s2.geom))) AS ng
                    FROM cc_dataset_samples s2, parsed p
                    WHERE $14::bool
                      AND GeometryType(p.g) IN ('POLYGON', 'MULTIPOLYGON')
                      AND s2.dataset_id = $1
                      AND ($12::uuid IS NULL OR s2.project_id = $12)
                      AND ($13::uuid IS NULL OR s2.source_id = $13)
                      AND s2.feature_kind = 'ANNOTATION'
                      AND GeometryType(s2.geom) IN ('POLYGON', 'MULTIPOLYGON')
                      AND ST_Intersects(s2.geom, p.g)
                 ),
                 diffed AS (
                    SELECT
                        p.g AS orig_g,
                        CASE
                            WHEN $14::bool
                                 AND GeometryType(p.g) IN ('POLYGON', 'MULTIPOLYGON')
                                 AND nb.ng IS NOT NULL
                                 AND NOT ST_IsEmpty(nb.ng)
                            THEN ST_CollectionExtract(
                                     ST_MakeValid(ST_Difference(p.g, nb.ng)),
                                     3
                                 )
                            ELSE p.g
                        END AS raw_g,
                        (
                            $14::bool
                            AND GeometryType(p.g) IN ('POLYGON', 'MULTIPOLYGON')
                            AND nb.ng IS NOT NULL
                            AND NOT ST_IsEmpty(nb.ng)
                        ) AS touched_neighbor
                    FROM parsed p
                    CROSS JOIN neighbors nb
                 ),
                 filtered_poly AS (
                    SELECT
                        d.orig_g,
                        d.touched_neighbor,
                        CASE
                            WHEN d.touched_neighbor AND d.raw_g IS NOT NULL AND NOT ST_IsEmpty(d.raw_g)
                            THEN (
                                SELECT ST_CollectionExtract(ST_MakeValid(ST_UnaryUnion(ST_Collect(dp.geom))), 3)
                                FROM ST_Dump(d.raw_g) AS dp
                                WHERE COALESCE(ST_Area(dp.geom::geography), 0.0) >= 0.12
                            )
                            ELSE d.raw_g
                        END AS clean_g
                    FROM diffed d
                 ),
                 norm AS (
                    SELECT
                        CASE
                            WHEN GeometryType(clean_g) = 'MULTIPOLYGON' AND ST_NumGeometries(clean_g) = 1
                            THEN ST_GeometryN(clean_g, 1)
                            ELSE clean_g
                        END AS g,
                        (
                            touched_neighbor
                            AND clean_g IS NOT NULL
                            AND NOT ST_IsEmpty(clean_g)
                            AND (COALESCE(ST_Area(orig_g::geography), 0.0) - COALESCE(ST_Area(clean_g::geography), 0.0)) > 0.02
                        ) AS was_clipped
                    FROM filtered_poly
                    WHERE clean_g IS NOT NULL
                      AND NOT ST_IsEmpty(clean_g)
                      AND (
                          GeometryType(orig_g) NOT IN ('POLYGON', 'MULTIPOLYGON')
                          OR COALESCE(ST_Area(clean_g::geography), 0.0) >= 0.12
                      )
                 )
                 INSERT INTO cc_dataset_samples (
                    dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                    sample_split, geom, bbox, area_m2, source_item_id, notes, properties, created_by
                 )
                 SELECT
                    $1, $12, $13, $2, $3, $4, $5,
                    $6, n.g,
                    ARRAY[ST_XMin(n.g)::float8, ST_YMin(n.g)::float8, ST_XMax(n.g)::float8, ST_YMax(n.g)::float8],
                    COALESCE(ST_Area(n.g::geography)::float8, 0.0),
                    $8, $9, $10, $11
                 FROM norm n
                 RETURNING sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                           sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                           area_m2::float8 AS area_m2, source_item_id, notes, properties,
                           created_by, created_at, updated_at,
                           (SELECT was_clipped FROM norm LIMIT 1) AS was_clipped",
            )
            .bind(dataset_id)
            .bind(kind)
            .bind(class_id)
            .bind(&class_name)
            .bind(&class_color)
            .bind(split)
            .bind(&geom_json_str)
            .bind(item.source_item_id)
            .bind(notes)
            .bind(props)
            .bind(created_by)
            .bind(project_id)
            .bind(source_id)
            .bind(do_avoid)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入数据集样本要素失败: {e}")))?;

            if let Some(row) = row_opt {
                let was_clipped: bool = row.try_get("was_clipped").unwrap_or(false);
                if was_clipped {
                    clipped_count += 1;
                }
                inserted.push(map_dataset_sample_row(row)?);
            } else if is_single {
                return Err(CatalogError::InvalidInput(
                    "新绘多边形完全位于已有图斑内部（防重叠已开启）；如需镂空请使用「挖洞」工具，或临时关闭「防重叠」".into(),
                ));
            }
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交样本写入事务失败: {e}")))?;

        Ok((inserted, replaced_all, clipped_count))
    }

    /// 更新单条交互样本（支持在 `split_overlaps == Some(true)` 且编辑后多边形与其他图斑重叠时，自动相互平面分割为多个无重叠子多边形）。
    /// 返回 `(最终生效/新生成的样本列表, 若触发相互平面分割则被替换移除的旧样本快照列表)`。
    pub async fn update_dataset_sample_with_split(
        &self,
        dataset_id: Uuid,
        sample_id: Uuid,
        classes: &[DatasetLabelClass],
        req: &UpdateDatasetSampleInput,
        actor: &str,
    ) -> Result<(Vec<DatasetSampleFeature>, Vec<DatasetSampleFeature>), CatalogError> {
        let do_avoid = req.avoid_overlap.unwrap_or(false);
        let do_split = req.split_overlaps.unwrap_or(false) && !do_avoid;

        if do_split && req.geometry.is_some() {
            let existing = self
                .get_dataset_sample(dataset_id, sample_id)
                .await?
                .ok_or_else(|| CatalogError::NotFound(format!("未找到样本要素: {sample_id}")))?;

            let kind = req
                .feature_kind
                .as_deref()
                .map(|k| k.trim().to_ascii_uppercase())
                .unwrap_or_else(|| existing.feature_kind.clone());
            if kind == "ANNOTATION" {
                let raw_geom = req.geometry.as_ref().expect("checked is_some");
                let geom_json_str = normalize_sample_geometry_geojson(raw_geom)?;
                let split_val = match req
                    .sample_split
                    .as_deref()
                    .map(|s| s.trim().to_ascii_lowercase())
                    .as_deref()
                {
                    Some("train") => "train".to_string(),
                    Some("val" | "valid" | "validation") => "val".to_string(),
                    Some("test") => "test".to_string(),
                    Some(other) => {
                        return Err(CatalogError::InvalidInput(format!(
                            "不支持的样本集划分: {other}"
                        )));
                    }
                    None => existing.sample_split.clone(),
                };
                let cid = req.class_id.unwrap_or(existing.class_id).clamp(0, 254);
                let matched = classes.iter().find(|c| c.id == cid);
                let cname = req
                    .class_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.chars().take(64).collect::<String>())
                    .or_else(|| {
                        if req.class_id.is_some() {
                            matched.map(|c| c.name.clone())
                        } else {
                            Some(existing.class_name.clone())
                        }
                    })
                    .unwrap_or_else(|| format!("类别 {cid}"));
                let ccolor = req
                    .class_color
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| s.starts_with('#'))
                    .map(|s| s.chars().take(16).collect::<String>())
                    .or_else(|| {
                        if req.class_id.is_some() {
                            matched.map(|c| c.color.clone())
                        } else {
                            Some(existing.class_color.clone())
                        }
                    })
                    .unwrap_or_else(|| "#2ecc71".to_string());
                let notes = match &req.notes {
                    Some(s) if s.trim().is_empty() => None,
                    Some(s) => Some(s.trim().chars().take(500).collect::<String>()),
                    None => existing.notes.clone(),
                };
                let props = req
                    .properties
                    .clone()
                    .filter(Value::is_object)
                    .unwrap_or_else(|| existing.properties.clone());

                let mut tx = self
                    .pool
                    .begin()
                    .await
                    .map_err(|e| CatalogError::Internal(format!("开启样本编辑分割事务失败: {e}")))?;

                if let Some((created_samples, replaced_samples)) =
                    Self::try_planar_mutual_split_polygon_in_tx(
                        &mut tx,
                        dataset_id,
                        existing.project_id,
                        existing.source_id,
                        Some(sample_id),
                        cid,
                        &cname,
                        &ccolor,
                        &split_val,
                        &geom_json_str,
                        existing.source_item_id,
                        notes.as_deref(),
                        &props,
                        actor,
                    )
                    .await?
                {
                    tx.commit().await.map_err(|e| {
                        CatalogError::Internal(format!("提交样本编辑分割事务失败: {e}"))
                    })?;
                    return Ok((created_samples, replaced_samples));
                }
            }
        }

        let updated = self
            .update_dataset_sample(dataset_id, sample_id, classes, req)
            .await?;
        Ok((vec![updated], Vec::new()))
    }

    /// 更新单条交互样本（支持地图顶点拖拽微调几何、修改类别、切换划分或更新备注）。
    pub async fn update_dataset_sample(
        &self,
        dataset_id: Uuid,
        sample_id: Uuid,
        classes: &[DatasetLabelClass],
        req: &UpdateDatasetSampleInput,
    ) -> Result<DatasetSampleFeature, CatalogError> {
        let existing = self
            .get_dataset_sample(dataset_id, sample_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到样本要素: {sample_id}")))?;

        let kind = if let Some(ref k) = req.feature_kind {
            match k.trim().to_ascii_uppercase().as_str() {
                "ROI_BOX" | "ROI" => "ROI_BOX".to_string(),
                "ANNOTATION" => "ANNOTATION".to_string(),
                other => {
                    return Err(CatalogError::InvalidInput(format!(
                        "不支持的样本要素类型: {other}"
                    )));
                }
            }
        } else {
            existing.feature_kind.clone()
        };

        let split = if let Some(ref sp) = req.sample_split {
            match sp.trim().to_ascii_lowercase().as_str() {
                "train" => "train".to_string(),
                "val" | "valid" | "validation" => "val".to_string(),
                "test" => "test".to_string(),
                other => {
                    return Err(CatalogError::InvalidInput(format!(
                        "不支持的样本集划分: {other}"
                    )));
                }
            }
        } else {
            existing.sample_split.clone()
        };

        let (class_id, class_name, class_color) = if kind == "ROI_BOX" {
            (0_i32, "采集样方框 (ROI)".to_string(), "#f59e0b".to_string())
        } else {
            let cid = req.class_id.unwrap_or(existing.class_id).clamp(0, 254);
            let matched = classes.iter().find(|c| c.id == cid);
            let cname = req
                .class_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(64).collect::<String>())
                .or_else(|| {
                    if req.class_id.is_some() {
                        matched.map(|c| c.name.clone())
                    } else {
                        Some(existing.class_name.clone())
                    }
                })
                .unwrap_or_else(|| format!("类别 {cid}"));
            let ccolor = req
                .class_color
                .as_deref()
                .map(str::trim)
                .filter(|s| s.starts_with('#'))
                .map(|s| s.chars().take(16).collect::<String>())
                .or_else(|| {
                    if req.class_id.is_some() {
                        matched.map(|c| c.color.clone())
                    } else {
                        Some(existing.class_color.clone())
                    }
                })
                .unwrap_or_else(|| "#2ecc71".to_string());
            (cid, cname, ccolor)
        };

        let notes = match &req.notes {
            Some(s) if s.trim().is_empty() => None,
            Some(s) => Some(s.trim().chars().take(500).collect::<String>()),
            None => existing.notes.clone(),
        };
        let props = req
            .properties
            .clone()
            .filter(Value::is_object)
            .unwrap_or(existing.properties);

        let row = if let Some(ref raw_geom) = req.geometry {
            let geom_json_str = normalize_sample_geometry_geojson(raw_geom)?;
            let do_avoid = req.avoid_overlap.unwrap_or(false) && kind == "ANNOTATION";
            sqlx::query(
                "WITH raw_in AS (
                    SELECT ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($8), 4326)) AS vg
                 ),
                 parsed AS (
                    SELECT CASE
                        WHEN GeometryType(vg) = 'GEOMETRYCOLLECTION' THEN
                            CASE
                                WHEN NOT ST_IsEmpty(ST_CollectionExtract(vg, 3)) THEN ST_CollectionExtract(vg, 3)
                                WHEN NOT ST_IsEmpty(ST_CollectionExtract(vg, 2)) THEN ST_CollectionExtract(vg, 2)
                                ELSE ST_CollectionExtract(vg, 1)
                            END
                        ELSE vg
                    END AS g
                    FROM raw_in
                 ),
                 neighbors AS (
                    SELECT ST_UnaryUnion(ST_Collect(ST_MakeValid(s2.geom))) AS ng
                    FROM cc_dataset_samples s2, parsed p
                    WHERE $11::bool
                      AND GeometryType(p.g) IN ('POLYGON', 'MULTIPOLYGON')
                      AND s2.dataset_id = $1
                      AND s2.sample_id <> $2
                      AND ($12::uuid IS NULL OR s2.project_id = $12)
                      AND ($13::uuid IS NULL OR s2.source_id = $13)
                      AND s2.feature_kind = 'ANNOTATION'
                      AND GeometryType(s2.geom) IN ('POLYGON', 'MULTIPOLYGON')
                      AND ST_Intersects(s2.geom, p.g)
                 ),
                 diffed AS (
                    SELECT
                        p.g AS orig_g,
                        CASE
                            WHEN $11::bool
                                 AND GeometryType(p.g) IN ('POLYGON', 'MULTIPOLYGON')
                                 AND nb.ng IS NOT NULL
                                 AND NOT ST_IsEmpty(nb.ng)
                            THEN ST_CollectionExtract(
                                     ST_MakeValid(ST_Difference(p.g, nb.ng)),
                                     3
                                 )
                            ELSE p.g
                        END AS raw_g,
                        (
                            $11::bool
                            AND GeometryType(p.g) IN ('POLYGON', 'MULTIPOLYGON')
                            AND nb.ng IS NOT NULL
                            AND NOT ST_IsEmpty(nb.ng)
                        ) AS touched_neighbor
                    FROM parsed p
                    CROSS JOIN neighbors nb
                 ),
                 filtered_poly AS (
                    SELECT
                        d.orig_g,
                        CASE
                            WHEN d.touched_neighbor AND d.raw_g IS NOT NULL AND NOT ST_IsEmpty(d.raw_g)
                            THEN (
                                SELECT ST_CollectionExtract(ST_MakeValid(ST_UnaryUnion(ST_Collect(dp.geom))), 3)
                                FROM ST_Dump(d.raw_g) AS dp
                                WHERE COALESCE(ST_Area(dp.geom::geography), 0.0) >= 0.12
                            )
                            ELSE d.raw_g
                        END AS clean_g
                    FROM diffed d
                 ),
                 norm AS (
                    SELECT CASE
                        WHEN GeometryType(clean_g) = 'MULTIPOLYGON' AND ST_NumGeometries(clean_g) = 1
                        THEN ST_GeometryN(clean_g, 1)
                        ELSE clean_g
                    END AS g
                    FROM filtered_poly
                    WHERE clean_g IS NOT NULL
                      AND NOT ST_IsEmpty(clean_g)
                      AND (
                          GeometryType(orig_g) NOT IN ('POLYGON', 'MULTIPOLYGON')
                          OR COALESCE(ST_Area(clean_g::geography), 0.0) >= 0.12
                      )
                 )
                 UPDATE cc_dataset_samples s
                 SET feature_kind = $3,
                     class_id = $4,
                     class_name = $5,
                     class_color = $6,
                     sample_split = $7,
                     geom = n.g,
                     bbox = ARRAY[ST_XMin(n.g)::float8, ST_YMin(n.g)::float8, ST_XMax(n.g)::float8, ST_YMax(n.g)::float8],
                     area_m2 = COALESCE(ST_Area(n.g::geography)::float8, 0.0),
                     notes = $9,
                     properties = $10,
                     updated_at = NOW()
                 FROM norm n
                 WHERE s.dataset_id = $1 AND s.sample_id = $2
                 RETURNING s.sample_id, s.dataset_id, s.project_id, s.source_id, s.feature_kind, s.class_id, s.class_name, s.class_color,
                           s.sample_split, ST_AsGeoJSON(s.geom)::jsonb AS geometry, s.bbox,
                           s.area_m2::float8 AS area_m2, s.source_item_id, s.notes, s.properties,
                           s.created_by, s.created_at, s.updated_at",
            )
            .bind(dataset_id)
            .bind(sample_id)
            .bind(&kind)
            .bind(class_id)
            .bind(&class_name)
            .bind(&class_color)
            .bind(&split)
            .bind(&geom_json_str)
            .bind(notes)
            .bind(props)
            .bind(do_avoid)
            .bind(existing.project_id)
            .bind(existing.source_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("更新数据集样本要素失败: {e}")))?
            .ok_or_else(|| {
                CatalogError::InvalidInput(
                    "修改后的多边形完全与相邻图斑重叠（防重叠已开启），已取消此次越界修改".into(),
                )
            })?
        } else {
            sqlx::query(
                "UPDATE cc_dataset_samples
                 SET feature_kind = $3,
                     class_id = $4,
                     class_name = $5,
                     class_color = $6,
                     sample_split = $7,
                     notes = $8,
                     properties = $9,
                     updated_at = NOW()
                 WHERE dataset_id = $1 AND sample_id = $2
                 RETURNING sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                           sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                           area_m2::float8 AS area_m2, source_item_id, notes, properties,
                           created_by, created_at, updated_at",
            )
            .bind(dataset_id)
            .bind(sample_id)
            .bind(&kind)
            .bind(class_id)
            .bind(&class_name)
            .bind(&class_color)
            .bind(&split)
            .bind(notes)
            .bind(props)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("更新数据集样本要素失败: {e}")))?
        };

        map_dataset_sample_row(row)
    }

    pub async fn delete_dataset_sample(
        &self,
        dataset_id: Uuid,
        sample_id: Uuid,
    ) -> Result<(), CatalogError> {
        let res = sqlx::query(
            "DELETE FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2",
        )
        .bind(dataset_id)
        .bind(sample_id)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("删除单条样本要素失败: {e}")))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::NotFound("样本要素不存在或已被删除".into()));
        }
        Ok(())
    }

    pub async fn clear_dataset_samples(&self, dataset_id: Uuid) -> Result<u64, CatalogError> {
        self.clear_dataset_samples_scoped(dataset_id, None).await
    }

    pub async fn clear_dataset_samples_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
    ) -> Result<u64, CatalogError> {
        let res = sqlx::query(
            "DELETE FROM cc_dataset_samples
             WHERE dataset_id = $1 AND ($2::uuid IS NULL OR project_id = $2)",
        )
        .bind(dataset_id)
        .bind(project_id)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("清空数据集样本失败: {e}")))?;
        Ok(res.rows_affected())
    }

    /// 基于 PostGIS 椭球地理坐标系（`::geography`）对道路/沟渠中心折线执行精确米宽缓冲并写入样本要素。
    pub async fn insert_road_buffer_dataset_sample(
        &self,
        dataset_id: Uuid,
        classes: &[DatasetLabelClass],
        line_geojson: &Value,
        width_m: f64,
        class_id: i32,
        sample_split: &str,
        created_by: &str,
    ) -> Result<DatasetSampleFeature, CatalogError> {
        self.insert_road_buffer_dataset_sample_scoped(
            dataset_id,
            None,
            None,
            classes,
            line_geojson,
            width_m,
            class_id,
            sample_split,
            created_by,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn insert_road_buffer_dataset_sample_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        classes: &[DatasetLabelClass],
        line_geojson: &Value,
        width_m: f64,
        class_id: i32,
        sample_split: &str,
        created_by: &str,
    ) -> Result<DatasetSampleFeature, CatalogError> {
        self.insert_road_buffer_dataset_sample_scoped_opts(
            dataset_id,
            project_id,
            source_id,
            classes,
            line_geojson,
            width_m,
            class_id,
            sample_split,
            created_by,
            false,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn insert_road_buffer_dataset_sample_scoped_opts(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        classes: &[DatasetLabelClass],
        line_geojson: &Value,
        width_m: f64,
        class_id: i32,
        sample_split: &str,
        created_by: &str,
        avoid_overlap: bool,
    ) -> Result<DatasetSampleFeature, CatalogError> {
        let (created_list, _replaced_list) = self
            .insert_road_buffer_dataset_sample_scoped_full(
                dataset_id,
                project_id,
                source_id,
                classes,
                line_geojson,
                width_m,
                class_id,
                sample_split,
                created_by,
                avoid_overlap,
                false,
            )
            .await?;
        created_list
            .into_iter()
            .next()
            .ok_or_else(|| CatalogError::Internal("未生成有效的道路缓冲样本".into()))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn insert_road_buffer_dataset_sample_scoped_full(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        classes: &[DatasetLabelClass],
        line_geojson: &Value,
        width_m: f64,
        class_id: i32,
        sample_split: &str,
        created_by: &str,
        avoid_overlap: bool,
        split_overlaps: bool,
    ) -> Result<(Vec<DatasetSampleFeature>, Vec<DatasetSampleFeature>), CatalogError> {
        if !width_m.is_finite() || !(0.3..=300.0).contains(&width_m) {
            return Err(CatalogError::InvalidInput(
                "道路/线状地物缓冲宽度须在 0.3 ~ 300.0 米之间".into(),
            ));
        }
        let gtype = line_geojson
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("");
        if gtype != "LineString" && gtype != "MultiLineString" {
            return Err(CatalogError::InvalidInput(
                "道路中心线缓冲须传入 GeoJSON LineString 或 MultiLineString".into(),
            ));
        }
        let line_json_str = normalize_sample_geometry_geojson(line_geojson)?;
        let split = match sample_split.trim().to_ascii_lowercase().as_str() {
            "" | "train" => "train",
            "val" | "valid" | "validation" => "val",
            "test" => "test",
            other => {
                return Err(CatalogError::InvalidInput(format!(
                    "不支持的样本集划分: {other}"
                )));
            }
        };
        let cid = class_id.clamp(0, 254);
        let matched = classes.iter().find(|c| c.id == cid);
        let cname = matched
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("类别 {cid}"));
        let ccolor = matched
            .map(|c| c.color.clone())
            .unwrap_or_else(|| "#2ecc71".to_string());
        let half_width_m = width_m * 0.5;
        let props = json!({
            "cangling:tool": "road_buffer",
            "cangling:road_width_m": (width_m * 100.0).round() / 100.0,
        });

        if split_overlaps && !avoid_overlap {
            let mut tx = self
                .pool
                .begin()
                .await
                .map_err(|e| CatalogError::Internal(format!("开启道路缓冲分割事务失败: {e}")))?;

            let buffered_geojson_opt: Option<String> = sqlx::query_scalar(
                "WITH line_src AS (
                    SELECT ST_SetSRID(ST_GeomFromGeoJSON($1), 4326) AS lg
                 ),
                 buffered AS (
                    SELECT ST_CollectionExtract(
                        ST_MakeValid(
                            ST_Buffer(lg::geography, $2::float8, 'endcap=flat join=round quad_segs=6')::geometry
                        ),
                        3
                    ) AS raw_pg
                    FROM line_src
                 )
                 SELECT ST_AsGeoJSON(
                    CASE
                        WHEN GeometryType(raw_pg) = 'MULTIPOLYGON' AND ST_NumGeometries(raw_pg) = 1
                        THEN ST_GeometryN(raw_pg, 1)
                        ELSE raw_pg
                    END
                 )::text
                 FROM buffered
                 WHERE raw_pg IS NOT NULL
                   AND NOT ST_IsEmpty(raw_pg)
                   AND COALESCE(ST_Area(raw_pg::geography), 0.0) >= 0.12",
            )
            .bind(&line_json_str)
            .bind(half_width_m)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("生成道路缓冲几何失败: {e}")))?
            .flatten();

            if let Some(ref b_poly_str) = buffered_geojson_opt {
                if let Some((created_samples, replaced_samples)) =
                    Self::try_planar_mutual_split_polygon_in_tx(
                        &mut tx,
                        dataset_id,
                        project_id,
                        source_id,
                        None,
                        cid,
                        &cname,
                        &ccolor,
                        split,
                        b_poly_str,
                        None,
                        None,
                        &props,
                        created_by,
                    )
                    .await?
                {
                    tx.commit().await.map_err(|e| {
                        CatalogError::Internal(format!("提交道路缓冲分割事务失败: {e}"))
                    })?;
                    return Ok((created_samples, replaced_samples));
                }
            }
        }

        let row = sqlx::query(
            "WITH line_src AS (
                SELECT ST_SetSRID(ST_GeomFromGeoJSON($7), 4326) AS lg
             ),
             buffered AS (
                SELECT ST_CollectionExtract(
                    ST_MakeValid(
                        ST_Buffer(lg::geography, $8::float8, 'endcap=flat join=round quad_segs=6')::geometry
                    ),
                    3
                ) AS raw_pg
                FROM line_src
             ),
             neighbors AS (
                SELECT ST_UnaryUnion(ST_Collect(ST_MakeValid(s2.geom))) AS ng
                FROM cc_dataset_samples s2, buffered b
                WHERE $12::bool
                  AND b.raw_pg IS NOT NULL
                  AND NOT ST_IsEmpty(b.raw_pg)
                  AND s2.dataset_id = $1
                  AND ($10::uuid IS NULL OR s2.project_id = $10)
                  AND ($11::uuid IS NULL OR s2.source_id = $11)
                  AND s2.feature_kind = 'ANNOTATION'
                  AND GeometryType(s2.geom) IN ('POLYGON', 'MULTIPOLYGON')
                  AND ST_Intersects(s2.geom, b.raw_pg)
             ),
             diffed AS (
                SELECT CASE
                    WHEN $12::bool AND nb.ng IS NOT NULL AND NOT ST_IsEmpty(nb.ng)
                    THEN (
                        SELECT ST_CollectionExtract(ST_MakeValid(ST_UnaryUnion(ST_Collect(dp.geom))), 3)
                        FROM ST_Dump(
                            ST_CollectionExtract(ST_MakeValid(ST_Difference(b.raw_pg, nb.ng)), 3)
                        ) AS dp
                        WHERE COALESCE(ST_Area(dp.geom::geography), 0.0) >= 0.12
                    )
                    ELSE b.raw_pg
                END AS clean_pg
                FROM buffered b
                CROSS JOIN neighbors nb
             ),
             norm AS (
                SELECT CASE
                    WHEN GeometryType(clean_pg) = 'MULTIPOLYGON' AND ST_NumGeometries(clean_pg) = 1
                    THEN ST_GeometryN(clean_pg, 1)
                    ELSE clean_pg
                END AS pg
                FROM diffed
                WHERE clean_pg IS NOT NULL
                  AND NOT ST_IsEmpty(clean_pg)
                  AND COALESCE(ST_Area(clean_pg::geography), 0.0) >= 0.12
             )
             INSERT INTO cc_dataset_samples (
                dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                sample_split, geom, bbox, area_m2, properties, created_by
             )
             SELECT
                $1, $10, $11, 'ANNOTATION', $2, $3, $4,
                $5, n.pg,
                ARRAY[ST_XMin(n.pg)::float8, ST_YMin(n.pg)::float8, ST_XMax(n.pg)::float8, ST_YMax(n.pg)::float8],
                COALESCE(ST_Area(n.pg::geography)::float8, 0.0),
                $6, $9
             FROM norm n
             RETURNING sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                       sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                       area_m2::float8 AS area_m2, source_item_id, notes, properties,
                       created_by, created_at, updated_at",
        )
        .bind(dataset_id)
        .bind(cid)
        .bind(&cname)
        .bind(&ccolor)
        .bind(split)
        .bind(props)
        .bind(&line_json_str)
        .bind(half_width_m)
        .bind(created_by)
        .bind(project_id)
        .bind(source_id)
        .bind(avoid_overlap)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("PostGIS 椭球道路缓冲生成失败: {e}")))?
        .ok_or_else(|| {
            CatalogError::InvalidInput(
                if avoid_overlap {
                    "道路缓冲区域完全位于已有图斑内部（防重叠已开启），或中心线过短".into()
                } else {
                    "中心线长度过短或几何退化，无法生成有效缓冲多边形".into()
                },
            )
        })?;

        Ok((vec![map_dataset_sample_row(row)?], Vec::new()))
    }

    /// 使用切分刀折线（`LineString`）对相交的样本多边形执行 PostGIS `ST_Split` 零缝隙一刀切分。
    /// 返回 `(被替换的原始样本列表, 新生成的子多边形样本列表)`。
    pub async fn split_dataset_samples_by_line(
        &self,
        dataset_id: Uuid,
        blade_geojson: &Value,
        target_sample_ids: Option<&[Uuid]>,
        actor: &str,
    ) -> Result<(Vec<DatasetSampleFeature>, Vec<DatasetSampleFeature>), CatalogError> {
        self.split_dataset_samples_by_line_scoped(
            dataset_id,
            None,
            blade_geojson,
            target_sample_ids,
            actor,
        )
        .await
    }

    pub async fn split_dataset_samples_by_line_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        blade_geojson: &Value,
        target_sample_ids: Option<&[Uuid]>,
        actor: &str,
    ) -> Result<(Vec<DatasetSampleFeature>, Vec<DatasetSampleFeature>), CatalogError> {
        let gtype = blade_geojson
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("");
        if gtype != "LineString" {
            return Err(CatalogError::InvalidInput(
                "一刀切分须传入 GeoJSON LineString 切分折线".into(),
            ));
        }
        let blade_str = normalize_sample_geometry_geojson(blade_geojson)?;

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启样本切分事务失败: {e}")))?;

        let candidates = if let Some(ids) = target_sample_ids.filter(|s| !s.is_empty()) {
            sqlx::query(
                "SELECT sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                        sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                        area_m2::float8 AS area_m2, source_item_id, notes, properties,
                        created_by, created_at, updated_at
                 FROM cc_dataset_samples
                 WHERE dataset_id = $1
                   AND ($4::uuid IS NULL OR project_id = $4)
                   AND sample_id = ANY($3)
                   AND feature_kind = 'ANNOTATION'
                   AND GeometryType(geom) IN ('POLYGON', 'MULTIPOLYGON')
                   AND ST_Intersects(geom, ST_SetSRID(ST_GeomFromGeoJSON($2), 4326))
                 FOR UPDATE",
            )
            .bind(dataset_id)
            .bind(&blade_str)
            .bind(ids)
            .bind(project_id)
            .fetch_all(&mut *tx)
            .await
        } else {
            sqlx::query(
                "SELECT sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                        sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                        area_m2::float8 AS area_m2, source_item_id, notes, properties,
                        created_by, created_at, updated_at
                 FROM cc_dataset_samples
                 WHERE dataset_id = $1
                   AND ($3::uuid IS NULL OR project_id = $3)
                   AND feature_kind = 'ANNOTATION'
                   AND GeometryType(geom) IN ('POLYGON', 'MULTIPOLYGON')
                   AND ST_Intersects(geom, ST_SetSRID(ST_GeomFromGeoJSON($2), 4326))
                 FOR UPDATE",
            )
            .bind(dataset_id)
            .bind(&blade_str)
            .bind(project_id)
            .fetch_all(&mut *tx)
            .await
        }
        .map_err(|e| CatalogError::Internal(format!("查询待切分样本失败: {e}")))?;

        if candidates.is_empty() {
            return Err(CatalogError::InvalidInput(
                "切分折线未穿过任何已有样本多边形".into(),
            ));
        }

        let mut replaced_originals = Vec::new();
        let mut created_parts = Vec::new();

        for cand_row in candidates {
            let orig = map_dataset_sample_row(cand_row)?;
            let part_rows = sqlx::query(
                "WITH target AS (
                    SELECT geom FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2
                 ),
                 dumped AS (
                    SELECT (ST_Dump(
                        ST_CollectionExtract(
                            ST_MakeValid(
                                ST_Split(
                                    ST_MakeValid(t.geom),
                                    ST_SetSRID(ST_GeomFromGeoJSON($3), 4326)
                                )
                            ),
                            3
                        )
                    )).geom AS pg
                    FROM target t
                 )
                 SELECT ST_AsGeoJSON(ST_MakeValid(pg), 15)::text AS part_json
                 FROM dumped
                 WHERE pg IS NOT NULL
                   AND NOT ST_IsEmpty(pg)
                   AND COALESCE(ST_Area(pg::geography), 0.0) >= 0.05
                 ORDER BY ST_XMin(pg) ASC, ST_YMax(pg) DESC",
            )
            .bind(dataset_id)
            .bind(orig.sample_id)
            .bind(&blade_str)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("执行 ST_Split 多边形切分失败: {e}")))?;

            if part_rows.len() < 2 {
                continue;
            }

            sqlx::query("DELETE FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2")
                .bind(dataset_id)
                .bind(orig.sample_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("替换被切分原样本失败: {e}")))?;

            for pr in part_rows {
                let part_json: String = pr.get("part_json");
                let ins_row = sqlx::query(
                    "WITH raw_parsed AS (
                        SELECT ST_CollectionExtract(
                            ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($7), 4326)),
                            3
                        ) AS ug
                     ),
                     parsed AS (
                        SELECT CASE
                            WHEN GeometryType(ug) = 'MULTIPOLYGON' AND ST_NumGeometries(ug) = 1
                            THEN ST_GeometryN(ug, 1)
                            ELSE ug
                        END AS g
                        FROM raw_parsed
                     )
                     INSERT INTO cc_dataset_samples (
                        dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                        sample_split, geom, bbox, area_m2, source_item_id, notes, properties, created_by
                     )
                     SELECT
                        $1, $12, $13, $2, $3, $4, $5,
                        $6, p.g,
                        ARRAY[ST_XMin(p.g)::float8, ST_YMin(p.g)::float8, ST_XMax(p.g)::float8, ST_YMax(p.g)::float8],
                        COALESCE(ST_Area(p.g::geography)::float8, 0.0),
                        $8, $9, $10, $11
                     FROM parsed p
                     RETURNING sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                               sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                               area_m2::float8 AS area_m2, source_item_id, notes, properties,
                               created_by, created_at, updated_at",
                )
                .bind(dataset_id)
                .bind(&orig.feature_kind)
                .bind(orig.class_id)
                .bind(&orig.class_name)
                .bind(&orig.class_color)
                .bind(&orig.sample_split)
                .bind(&part_json)
                .bind(orig.source_item_id)
                .bind(&orig.notes)
                .bind(&orig.properties)
                .bind(actor)
                .bind(orig.project_id.or(project_id))
                .bind(orig.source_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("写入切分子图斑失败: {e}")))?;

                created_parts.push(map_dataset_sample_row(ins_row)?);
            }
            replaced_originals.push(orig);
        }

        if replaced_originals.is_empty() {
            return Err(CatalogError::InvalidInput(
                "切分折线须完整贯穿目标图斑的两侧边界（起点与终点落在多边形外或边界上）方可一刀切分"
                    .into(),
            ));
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交样本切分事务失败: {e}")))?;

        Ok((replaced_originals, created_parts))
    }

    /// 使用擦除多边形执行 PostGIS `ST_Difference` 镂空挖洞（`Hole`）或边缘擦除裁剪。
    /// 返回 `(变更前的原始样本快照, 裁剪后更新的样本列表, 被完全擦除删除的样本 ID 列表)`。
    pub async fn erase_dataset_samples_by_polygon(
        &self,
        dataset_id: Uuid,
        eraser_geojson: &Value,
        target_sample_ids: Option<&[Uuid]>,
    ) -> Result<
        (
            Vec<DatasetSampleFeature>,
            Vec<DatasetSampleFeature>,
            Vec<Uuid>,
        ),
        CatalogError,
    > {
        self.erase_dataset_samples_by_polygon_scoped(
            dataset_id,
            None,
            eraser_geojson,
            target_sample_ids,
        )
        .await
    }

    pub async fn erase_dataset_samples_by_polygon_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        eraser_geojson: &Value,
        target_sample_ids: Option<&[Uuid]>,
    ) -> Result<
        (
            Vec<DatasetSampleFeature>,
            Vec<DatasetSampleFeature>,
            Vec<Uuid>,
        ),
        CatalogError,
    > {
        let gtype = eraser_geojson
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("");
        if gtype != "Polygon" && gtype != "MultiPolygon" {
            return Err(CatalogError::InvalidInput(
                "挖洞/擦除须传入闭合的 GeoJSON Polygon 或 MultiPolygon".into(),
            ));
        }
        let eraser_str = normalize_sample_geometry_geojson(eraser_geojson)?;

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启样本挖洞擦除事务失败: {e}")))?;

        let candidates = if let Some(ids) = target_sample_ids.filter(|s| !s.is_empty()) {
            sqlx::query(
                "SELECT sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                        sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                        area_m2::float8 AS area_m2, source_item_id, notes, properties,
                        created_by, created_at, updated_at
                 FROM cc_dataset_samples
                 WHERE dataset_id = $1
                   AND ($4::uuid IS NULL OR project_id = $4)
                   AND sample_id = ANY($3)
                   AND feature_kind = 'ANNOTATION'
                   AND GeometryType(geom) IN ('POLYGON', 'MULTIPOLYGON')
                   AND ST_Intersects(geom, ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($2), 4326)))
                 FOR UPDATE",
            )
            .bind(dataset_id)
            .bind(&eraser_str)
            .bind(ids)
            .bind(project_id)
            .fetch_all(&mut *tx)
            .await
        } else {
            sqlx::query(
                "SELECT sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                        sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                        area_m2::float8 AS area_m2, source_item_id, notes, properties,
                        created_by, created_at, updated_at
                 FROM cc_dataset_samples
                 WHERE dataset_id = $1
                   AND ($3::uuid IS NULL OR project_id = $3)
                   AND feature_kind = 'ANNOTATION'
                   AND GeometryType(geom) IN ('POLYGON', 'MULTIPOLYGON')
                   AND ST_Intersects(geom, ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($2), 4326)))
                 FOR UPDATE",
            )
            .bind(dataset_id)
            .bind(&eraser_str)
            .bind(project_id)
            .fetch_all(&mut *tx)
            .await
        }
        .map_err(|e| CatalogError::Internal(format!("查询待挖洞/擦除样本失败: {e}")))?;

        if candidates.is_empty() {
            return Err(CatalogError::InvalidInput(
                "挖洞/擦除区域未与任何已有样本图斑相交".into(),
            ));
        }

        let mut before_snapshots = Vec::new();
        let mut updated_samples = Vec::new();
        let mut deleted_ids = Vec::new();

        for cand_row in candidates {
            let orig = map_dataset_sample_row(cand_row)?;
            let diff_opt = sqlx::query(
                "WITH target AS (
                    SELECT geom FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2
                 ),
                 diffed AS (
                    SELECT ST_CollectionExtract(
                        ST_MakeValid(
                            ST_Difference(
                                ST_MakeValid(t.geom),
                                ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($3), 4326))
                            )
                        ),
                        3
                    ) AS raw_pg
                    FROM target t
                 ),
                 norm AS (
                    SELECT CASE
                        WHEN ST_NumGeometries(raw_pg) = 1 THEN ST_GeometryN(raw_pg, 1)
                        ELSE raw_pg
                    END AS pg
                    FROM diffed
                    WHERE raw_pg IS NOT NULL
                      AND NOT ST_IsEmpty(raw_pg)
                      AND COALESCE(ST_Area(raw_pg::geography), 0.0) >= 0.05
                 )
                 UPDATE cc_dataset_samples s
                 SET geom = n.pg,
                     bbox = ARRAY[ST_XMin(n.pg)::float8, ST_YMin(n.pg)::float8, ST_XMax(n.pg)::float8, ST_YMax(n.pg)::float8],
                     area_m2 = COALESCE(ST_Area(n.pg::geography)::float8, 0.0),
                     updated_at = NOW()
                 FROM norm n
                 WHERE s.dataset_id = $1 AND s.sample_id = $2
                 RETURNING s.sample_id, s.dataset_id, s.project_id, s.source_id, s.feature_kind, s.class_id, s.class_name, s.class_color,
                           s.sample_split, ST_AsGeoJSON(s.geom)::jsonb AS geometry, s.bbox,
                           s.area_m2::float8 AS area_m2, s.source_item_id, s.notes, s.properties,
                           s.created_by, s.created_at, s.updated_at",
            )
            .bind(dataset_id)
            .bind(orig.sample_id)
            .bind(&eraser_str)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("执行 ST_Difference 样本挖洞/擦除失败: {e}")))?;

            if let Some(upd_row) = diff_opt {
                updated_samples.push(map_dataset_sample_row(upd_row)?);
            } else {
                sqlx::query(
                    "DELETE FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2",
                )
                .bind(dataset_id)
                .bind(orig.sample_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("移除完全擦除的样本失败: {e}")))?;
                deleted_ids.push(orig.sample_id);
            }
            before_snapshots.push(orig);
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交样本挖洞擦除事务失败: {e}")))?;

        Ok((before_snapshots, updated_samples, deleted_ids))
    }

    /// 批量自动修齐当前样本工程/采区（或指定责任格 `bbox_filter` 范围内）已存在的重叠多边形。
    pub async fn resolve_dataset_sample_overlaps_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        target_sample_ids: Option<&[Uuid]>,
        bbox_filter: Option<[f64; 4]>,
    ) -> Result<
        (
            Vec<DatasetSampleFeature>,
            Vec<DatasetSampleFeature>,
            Vec<Uuid>,
        ),
        CatalogError,
    > {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启样本拓扑去重事务失败: {e}")))?;

        let (has_bbox, bw, bs, be, bn) = match bbox_filter {
            Some([w, s, e, n]) => (true, w, s, e, n),
            None => (false, 0.0, 0.0, 0.0, 0.0),
        };

        let overlapping_rows = sqlx::query(
            "SELECT s.sample_id, s.dataset_id, s.project_id, s.source_id, s.feature_kind, s.class_id, s.class_name, s.class_color,
                    s.sample_split, ST_AsGeoJSON(s.geom)::jsonb AS geometry, s.bbox,
                    s.area_m2::float8 AS area_m2, s.source_item_id, s.notes, s.properties,
                    s.created_by, s.created_at, s.updated_at
             FROM cc_dataset_samples s
             WHERE s.dataset_id = $1
               AND ($2::uuid IS NULL OR s.project_id = $2)
               AND ($3::uuid IS NULL OR s.source_id = $3)
               AND ($4::uuid[] IS NULL OR s.sample_id = ANY($4))
               AND (NOT $5::bool OR ST_Intersects(s.geom, ST_MakeEnvelope($6, $7, $8, $9, 4326)))
               AND s.feature_kind = 'ANNOTATION'
               AND GeometryType(s.geom) IN ('POLYGON', 'MULTIPOLYGON')
               AND EXISTS (
                   SELECT 1
                   FROM cc_dataset_samples o
                   WHERE o.dataset_id = $1
                     AND ($2::uuid IS NULL OR o.project_id = $2)
                     AND ($3::uuid IS NULL OR o.source_id = $3)
                     AND o.sample_id <> s.sample_id
                     AND o.feature_kind = 'ANNOTATION'
                     AND GeometryType(o.geom) IN ('POLYGON', 'MULTIPOLYGON')
                     AND (o.created_at < s.created_at OR (o.created_at = s.created_at AND o.sample_id < s.sample_id))
                     AND ST_Intersects(s.geom, o.geom)
                     AND ST_Relate(ST_MakeValid(s.geom), ST_MakeValid(o.geom), '2********')
               )
             ORDER BY s.created_at ASC, s.sample_id ASC
             FOR UPDATE",
        )
        .bind(dataset_id)
        .bind(project_id)
        .bind(source_id)
        .bind(target_sample_ids.filter(|ids| !ids.is_empty()))
        .bind(has_bbox)
        .bind(bw)
        .bind(bs)
        .bind(be)
        .bind(bn)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询重叠多边形样本失败: {e}")))?;

        if overlapping_rows.is_empty() {
            tx.commit().await.ok();
            return Ok((Vec::new(), Vec::new(), Vec::new()));
        }

        let mut before_snapshots = Vec::with_capacity(overlapping_rows.len());
        let mut updated_samples = Vec::new();
        let mut deleted_ids = Vec::new();

        for cand_row in overlapping_rows {
            let orig = map_dataset_sample_row(cand_row)?;
            let diff_opt = sqlx::query(
                "WITH target AS (
                    SELECT geom, created_at, sample_id
                    FROM cc_dataset_samples
                    WHERE dataset_id = $1 AND sample_id = $2
                 ),
                 earlier AS (
                    SELECT ST_UnaryUnion(ST_Collect(ST_MakeValid(o.geom))) AS eg
                    FROM cc_dataset_samples o, target t
                    WHERE o.dataset_id = $1
                      AND ($3::uuid IS NULL OR o.project_id = $3)
                      AND ($4::uuid IS NULL OR o.source_id = $4)
                      AND o.sample_id <> t.sample_id
                      AND o.feature_kind = 'ANNOTATION'
                      AND GeometryType(o.geom) IN ('POLYGON', 'MULTIPOLYGON')
                      AND (o.created_at < t.created_at OR (o.created_at = t.created_at AND o.sample_id < t.sample_id))
                      AND ST_Intersects(t.geom, o.geom)
                 ),
                 diffed AS (
                    SELECT ST_CollectionExtract(
                        ST_MakeValid(ST_Difference(ST_MakeValid(t.geom), e.eg)),
                        3
                    ) AS raw_pg
                    FROM target t
                    CROSS JOIN earlier e
                    WHERE e.eg IS NOT NULL AND NOT ST_IsEmpty(e.eg)
                 ),
                 filtered AS (
                    SELECT (
                        SELECT ST_CollectionExtract(ST_MakeValid(ST_UnaryUnion(ST_Collect(dp.geom))), 3)
                        FROM ST_Dump(d.raw_pg) AS dp
                        WHERE COALESCE(ST_Area(dp.geom::geography), 0.0) >= 0.12
                    ) AS clean_pg
                    FROM diffed d
                    WHERE d.raw_pg IS NOT NULL AND NOT ST_IsEmpty(d.raw_pg)
                 ),
                 norm AS (
                    SELECT CASE
                        WHEN GeometryType(clean_pg) = 'MULTIPOLYGON' AND ST_NumGeometries(clean_pg) = 1
                        THEN ST_GeometryN(clean_pg, 1)
                        ELSE clean_pg
                    END AS pg
                    FROM filtered
                    WHERE clean_pg IS NOT NULL
                      AND NOT ST_IsEmpty(clean_pg)
                      AND COALESCE(ST_Area(clean_pg::geography), 0.0) >= 0.12
                 )
                 UPDATE cc_dataset_samples s
                 SET geom = n.pg,
                     bbox = ARRAY[ST_XMin(n.pg)::float8, ST_YMin(n.pg)::float8, ST_XMax(n.pg)::float8, ST_YMax(n.pg)::float8],
                     area_m2 = COALESCE(ST_Area(n.pg::geography)::float8, 0.0),
                     updated_at = NOW()
                 FROM norm n
                 WHERE s.dataset_id = $1 AND s.sample_id = $2
                 RETURNING s.sample_id, s.dataset_id, s.project_id, s.source_id, s.feature_kind, s.class_id, s.class_name, s.class_color,
                           s.sample_split, ST_AsGeoJSON(s.geom)::jsonb AS geometry, s.bbox,
                           s.area_m2::float8 AS area_m2, s.source_item_id, s.notes, s.properties,
                           s.created_by, s.created_at, s.updated_at",
            )
            .bind(dataset_id)
            .bind(orig.sample_id)
            .bind(project_id)
            .bind(source_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("执行重叠多边形拓扑裁齐失败: {e}")))?;

            if let Some(upd_row) = diff_opt {
                updated_samples.push(map_dataset_sample_row(upd_row)?);
            } else {
                sqlx::query(
                    "DELETE FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2",
                )
                .bind(dataset_id)
                .bind(orig.sample_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("移除完全被覆盖的重叠样本失败: {e}")))?;
                deleted_ids.push(orig.sample_id);
            }
            before_snapshots.push(orig);
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交样本拓扑去重事务失败: {e}")))?;

        Ok((before_snapshots, updated_samples, deleted_ids))
    }

    /// 使用多选中最后选中的多边形（`cutter_sample_id`）对其余已选多边形（`target_sample_ids`）执行 PostGIS `ST_Difference` + `ST_Dump` 切割分割：
    /// - 若切割对象贯穿目标多边形，自动将断开的各连通块拆分为独立 `Polygon` 样本对象；
    /// - `keep_cutter == false`（`Break` 不保留自己）：切割完成后一并删除 `cutter_sample_id`（并将原始切割对象放入 `replaced_samples` 供 `Ctrl+Z` 完整恢复）；
    /// - `keep_cutter == true`（`Break All` 保留自己）：切割其余已选多边形后保留 `cutter_sample_id` 自身完整不变。
    #[allow(clippy::too_many_arguments)]
    pub async fn break_dataset_samples_by_cutter_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        target_sample_ids: &[Uuid],
        cutter_sample_id: Uuid,
        keep_cutter: bool,
        actor: &str,
    ) -> Result<(Vec<DatasetSampleFeature>, Vec<DatasetSampleFeature>), CatalogError> {
        let clean_targets: Vec<Uuid> = target_sample_ids
            .iter()
            .copied()
            .filter(|id| *id != cutter_sample_id)
            .collect();
        if clean_targets.is_empty() {
            return Err(CatalogError::InvalidInput(
                "请先按住 Shift 点选至少 2 个多边形对象（最后点选的对象将作为切割刀）".into(),
            ));
        }

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启样本 Break 分割事务失败: {e}")))?;

        let cutter_row = sqlx::query(
            "SELECT sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                    sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                    area_m2::float8 AS area_m2, source_item_id, notes, properties,
                    created_by, created_at, updated_at,
                    GeometryType(geom) IN ('POLYGON', 'MULTIPOLYGON') AS is_poly
             FROM cc_dataset_samples
             WHERE dataset_id = $1
               AND sample_id = $2
               AND ($3::uuid IS NULL OR project_id = $3)
               AND ($4::uuid IS NULL OR source_id = $4)
             FOR UPDATE",
        )
        .bind(dataset_id)
        .bind(cutter_sample_id)
        .bind(project_id)
        .bind(source_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询最后选中的切割多边形失败: {e}")))?
        .ok_or_else(|| CatalogError::NotFound("未找到最后选中的切割对象".into()))?;

        let cutter_is_poly: bool = cutter_row.try_get("is_poly").unwrap_or(false);
        if !cutter_is_poly {
            return Err(CatalogError::InvalidInput(
                "最后选中的切割对象须为闭合多边形 (Polygon / MultiPolygon)".into(),
            ));
        }
        let cutter_sample = map_dataset_sample_row(cutter_row)?;

        let overlapping_targets = sqlx::query(
            "SELECT s.sample_id, s.dataset_id, s.project_id, s.source_id, s.feature_kind, s.class_id, s.class_name, s.class_color,
                    s.sample_split, ST_AsGeoJSON(s.geom)::jsonb AS geometry, s.bbox,
                    s.area_m2::float8 AS area_m2, s.source_item_id, s.notes, s.properties,
                    s.created_by, s.created_at, s.updated_at
             FROM cc_dataset_samples s
             JOIN cc_dataset_samples c
               ON c.dataset_id = $1 AND c.sample_id = $2
             WHERE s.dataset_id = $1
               AND ($3::uuid IS NULL OR s.project_id = $3)
               AND ($4::uuid IS NULL OR s.source_id = $4)
               AND s.sample_id = ANY($5)
               AND s.sample_id <> $2
               AND s.feature_kind = 'ANNOTATION'
               AND GeometryType(s.geom) IN ('POLYGON', 'MULTIPOLYGON')
               AND ST_Intersects(s.geom, c.geom)
               AND ST_Relate(ST_MakeValid(s.geom), ST_MakeValid(c.geom), '2********')
             ORDER BY s.created_at ASC, s.sample_id ASC
             FOR UPDATE OF s",
        )
        .bind(dataset_id)
        .bind(cutter_sample_id)
        .bind(project_id)
        .bind(source_id)
        .bind(&clean_targets)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询待分割目标多边形失败: {e}")))?;

        if overlapping_targets.is_empty() {
            return Err(CatalogError::InvalidInput(
                "最后选中的对象与其他已选对象之间无重叠区域，无法执行 Break 分割".into(),
            ));
        }

        let mut replaced_samples = Vec::with_capacity(overlapping_targets.len() + 1);
        let mut created_samples = Vec::new();

        for cand_row in overlapping_targets {
            let orig = map_dataset_sample_row(cand_row)?;

            // 计算 target \ cutter 并通过 ST_Dump 拆散为各个连通的单 Polygon 分块（滤除 < 0.12 m² 极微碎屑）
            let pieces_rows = sqlx::query(
                "WITH target AS (
                    SELECT geom FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2
                 ),
                 cutter AS (
                    SELECT geom FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $3
                 ),
                 dumped AS (
                    SELECT (ST_Dump(
                        ST_CollectionExtract(
                            ST_MakeValid(
                                ST_Difference(ST_MakeValid(t.geom), ST_MakeValid(c.geom))
                            ),
                            3
                        )
                    )).geom AS pg
                    FROM target t
                    CROSS JOIN cutter c
                 )
                 SELECT ST_AsGeoJSON(ST_MakeValid(pg), 15)::text AS piece_geojson
                 FROM dumped
                 WHERE pg IS NOT NULL
                   AND NOT ST_IsEmpty(pg)
                   AND COALESCE(ST_Area(pg::geography), 0.0) >= 0.12",
            )
            .bind(dataset_id)
            .bind(orig.sample_id)
            .bind(cutter_sample_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("执行 Break 多边形差集拆分失败: {e}")))?;

            sqlx::query(
                "DELETE FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2",
            )
            .bind(dataset_id)
            .bind(orig.sample_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("移除被分割原始多边形失败: {e}")))?;

            for pr in pieces_rows {
                let piece_str: String = pr.try_get("piece_geojson").unwrap_or_default();
                if piece_str.is_empty() {
                    continue;
                }
                let ins_row = sqlx::query(
                    "WITH raw_parsed AS (
                        SELECT ST_CollectionExtract(
                            ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($7), 4326)),
                            3
                        ) AS ug
                     ),
                     parsed AS (
                        SELECT CASE
                            WHEN GeometryType(ug) = 'MULTIPOLYGON' AND ST_NumGeometries(ug) = 1
                            THEN ST_GeometryN(ug, 1)
                            ELSE ug
                        END AS g
                        FROM raw_parsed
                     )
                     INSERT INTO cc_dataset_samples (
                        dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                        sample_split, geom, bbox, area_m2, source_item_id, notes, properties, created_by
                     )
                     SELECT
                        $1, $2, $3, $4, $5, $6, $8,
                        $9, p.g,
                        ARRAY[ST_XMin(p.g)::float8, ST_YMin(p.g)::float8, ST_XMax(p.g)::float8, ST_YMax(p.g)::float8],
                        COALESCE(ST_Area(p.g::geography)::float8, 0.0),
                        $10, $11, $12, $13
                     FROM parsed p
                     RETURNING sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                               sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                               area_m2::float8 AS area_m2, source_item_id, notes, properties,
                               created_by, created_at, updated_at",
                )
                .bind(dataset_id)
                .bind(orig.project_id)
                .bind(orig.source_id)
                .bind(&orig.feature_kind)
                .bind(orig.class_id)
                .bind(&orig.class_name)
                .bind(&piece_str)
                .bind(&orig.class_color)
                .bind(&orig.sample_split)
                .bind(orig.source_item_id)
                .bind(&orig.notes)
                .bind(&orig.properties)
                .bind(actor)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("写入分割子多边形失败: {e}")))?;

                created_samples.push(map_dataset_sample_row(ins_row)?);
            }

            replaced_samples.push(orig);
        }

        if !keep_cutter {
            sqlx::query(
                "DELETE FROM cc_dataset_samples WHERE dataset_id = $1 AND sample_id = $2",
            )
            .bind(dataset_id)
            .bind(cutter_sample_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("移除末选切割多边形失败: {e}")))?;
            replaced_samples.push(cutter_sample);
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交样本 Break 分割事务失败: {e}")))?;

        Ok((replaced_samples, created_samples))
    }

    /// 将多选的多个多边形样本（`sample_ids`，`>= 2` 个）执行 PostGIS `ST_UnaryUnion` 拓扑合并为一个整体多边形样本：
    /// - 相邻共边或相交的多边形会自动消融内部公共边线，融合为单个外轮廓无重缝的 `Polygon`；
    /// - 若多选的多个多边形在空间上互不相连，则合并为一个合法的 `MultiPolygon`；
    /// - 默认继承最后一个点选对象（`sample_ids.last()`）的类别、数据集划分与属性（或使用显式传入的 `explicit_class_id`）；
    /// - 返回 `(被合并移除的原多边形快照列表, 合并生成的新样本对象)` 供前端 `Ctrl+Z` 一键撤销。
    #[allow(clippy::too_many_arguments)]
    pub async fn merge_dataset_samples_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        sample_ids: &[Uuid],
        explicit_class_id: Option<i32>,
        classes: &[DatasetLabelClass],
        actor: &str,
    ) -> Result<(Vec<DatasetSampleFeature>, DatasetSampleFeature), CatalogError> {
        let mut ordered_ids: Vec<Uuid> = Vec::with_capacity(sample_ids.len());
        for &id in sample_ids {
            if !ordered_ids.contains(&id) {
                ordered_ids.push(id);
            }
        }
        if ordered_ids.len() < 2 {
            return Err(CatalogError::InvalidInput(
                "请先按住 Shift 点选至少 2 个多边形对象后再执行合并".into(),
            ));
        }

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启多边形合并事务失败: {e}")))?;

        let rows = sqlx::query(
            "SELECT sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                    sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                    area_m2::float8 AS area_m2, source_item_id, notes, properties,
                    created_by, created_at, updated_at
             FROM cc_dataset_samples
             WHERE dataset_id = $1
               AND ($2::uuid IS NULL OR project_id = $2)
               AND ($3::uuid IS NULL OR source_id = $3)
               AND sample_id = ANY($4)
               AND feature_kind = 'ANNOTATION'
               AND GeometryType(geom) IN ('POLYGON', 'MULTIPOLYGON')
             FOR UPDATE",
        )
        .bind(dataset_id)
        .bind(project_id)
        .bind(source_id)
        .bind(&ordered_ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询待合并多边形样本失败: {e}")))?;

        let mut replaced_samples = Vec::with_capacity(rows.len());
        for r in rows {
            replaced_samples.push(map_dataset_sample_row(r)?);
        }
        if replaced_samples.len() < 2 {
            return Err(CatalogError::InvalidInput(
                "选中的有效闭合多边形不足 2 个，无法合并".into(),
            ));
        }

        let tpl = ordered_ids
            .iter()
            .rev()
            .find_map(|id| replaced_samples.iter().find(|s| s.sample_id == *id))
            .unwrap_or(&replaced_samples[replaced_samples.len() - 1])
            .clone();

        let (cid, cname, ccolor) = if let Some(raw_cid) = explicit_class_id {
            let clean_cid = raw_cid.clamp(0, 254);
            let matched = classes.iter().find(|c| c.id == clean_cid);
            (
                clean_cid,
                matched
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| format!("类别 {clean_cid}")),
                matched
                    .map(|c| c.color.clone())
                    .unwrap_or_else(|| "#2ecc71".to_string()),
            )
        } else {
            (tpl.class_id, tpl.class_name.clone(), tpl.class_color.clone())
        };

        let found_ids: Vec<Uuid> = replaced_samples.iter().map(|s| s.sample_id).collect();
        let ins_row = sqlx::query(
            "WITH deleted_old AS (
                DELETE FROM cc_dataset_samples
                WHERE dataset_id = $1
                  AND sample_id = ANY($7)
                RETURNING geom
             ),
             unioned AS (
                SELECT ST_CollectionExtract(
                    ST_MakeValid(
                        ST_Buffer(
                            ST_CollectionExtract(
                                ST_MakeValid(
                                    ST_UnaryUnion(ST_Collect(ST_MakeValid(geom)))
                                ),
                                3
                            ),
                            0.0
                        )
                    ),
                    3
                ) AS ug
                FROM deleted_old
             ),
             norm AS (
                SELECT CASE
                    WHEN GeometryType(ug) = 'MULTIPOLYGON' AND ST_NumGeometries(ug) = 1
                    THEN ST_GeometryN(ug, 1)
                    ELSE ug
                END AS g
                FROM unioned
                WHERE ug IS NOT NULL
                  AND NOT ST_IsEmpty(ug)
                  AND COALESCE(ST_Area(ug::geography), 0.0) >= 0.12
             )
             INSERT INTO cc_dataset_samples (
                dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                sample_split, geom, bbox, area_m2, source_item_id, notes, properties, created_by
             )
             SELECT
                $1, $2, $3, 'ANNOTATION', $4, $5, $6,
                $8, n.g,
                ARRAY[ST_XMin(n.g)::float8, ST_YMin(n.g)::float8, ST_XMax(n.g)::float8, ST_YMax(n.g)::float8],
                COALESCE(ST_Area(n.g::geography)::float8, 0.0),
                $9, $10, $11, $12
             FROM norm n
             RETURNING sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                       sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                       area_m2::float8 AS area_m2, source_item_id, notes, properties,
                       created_by, created_at, updated_at",
        )
        .bind(dataset_id)
        .bind(tpl.project_id.or(project_id))
        .bind(tpl.source_id.or(source_id))
        .bind(cid)
        .bind(&cname)
        .bind(&ccolor)
        .bind(&found_ids)
        .bind(&tpl.sample_split)
        .bind(tpl.source_item_id)
        .bind(&tpl.notes)
        .bind(&tpl.properties)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("执行多边形 ST_UnaryUnion 合并写入失败: {e}")))?
        .ok_or_else(|| CatalogError::InvalidInput("合并后的多边形几何为空或退化".into()))?;

        let merged_sample = map_dataset_sample_row(ins_row)?;

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交多边形合并事务失败: {e}")))?;

        Ok((replaced_samples, merged_sample))
    }

    /// 批量统一修改多个已选样本对象的样本类型（`class_id` / `class_name` / `class_color`），
    /// 返回 `(变更前各样本的原 (sample_id, class_id) 列表, 更新后的完整样本对象列表)` 供前端 `Ctrl+Z` 精确撤销。
    pub async fn batch_update_dataset_samples_class_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        sample_ids: &[Uuid],
        class_id: i32,
        classes: &[DatasetLabelClass],
    ) -> Result<(Vec<(Uuid, i32)>, Vec<DatasetSampleFeature>), CatalogError> {
        let mut clean_ids: Vec<Uuid> = Vec::with_capacity(sample_ids.len());
        for &id in sample_ids {
            if !clean_ids.contains(&id) {
                clean_ids.push(id);
            }
        }
        if clean_ids.is_empty() {
            return Err(CatalogError::InvalidInput("请先选择至少 1 个样本对象".into()));
        }

        let cid = class_id.clamp(0, 254);
        let matched = classes.iter().find(|c| c.id == cid);
        let cname = matched
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("类别 {cid}"));
        let ccolor = matched
            .map(|c| c.color.clone())
            .unwrap_or_else(|| "#2ecc71".to_string());

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启批量修改样本类型事务失败: {e}")))?;

        let prev_rows = sqlx::query(
            "SELECT sample_id, class_id
             FROM cc_dataset_samples
             WHERE dataset_id = $1
               AND ($2::uuid IS NULL OR project_id = $2)
               AND ($3::uuid IS NULL OR source_id = $3)
               AND sample_id = ANY($4)
               AND feature_kind = 'ANNOTATION'
             FOR UPDATE",
        )
        .bind(dataset_id)
        .bind(project_id)
        .bind(source_id)
        .bind(&clean_ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("锁定待修改类型的样本对象失败: {e}")))?;

        if prev_rows.is_empty() {
            return Err(CatalogError::NotFound("未找到待修改类型的选中样本对象".into()));
        }

        let previous: Vec<(Uuid, i32)> = prev_rows
            .into_iter()
            .map(|r| (r.get("sample_id"), r.get("class_id")))
            .collect();

        let updated_rows = sqlx::query(
            "UPDATE cc_dataset_samples
             SET class_id = $5,
                 class_name = $6,
                 class_color = $7,
                 updated_at = NOW()
             WHERE dataset_id = $1
               AND ($2::uuid IS NULL OR project_id = $2)
               AND ($3::uuid IS NULL OR source_id = $3)
               AND sample_id = ANY($4)
               AND feature_kind = 'ANNOTATION'
             RETURNING sample_id, dataset_id, project_id, source_id, feature_kind, class_id, class_name, class_color,
                       sample_split, ST_AsGeoJSON(geom)::jsonb AS geometry, bbox,
                       area_m2::float8 AS area_m2, source_item_id, notes, properties,
                       created_by, created_at, updated_at",
        )
        .bind(dataset_id)
        .bind(project_id)
        .bind(source_id)
        .bind(&clean_ids)
        .bind(cid)
        .bind(&cname)
        .bind(&ccolor)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("批量更新样本类型失败: {e}")))?;

        let mut updated_samples = Vec::with_capacity(updated_rows.len());
        for r in updated_rows {
            updated_samples.push(map_dataset_sample_row(r)?);
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交批量修改样本类型事务失败: {e}")))?;

        Ok((previous, updated_samples))
    }

    /// 列出数据集下的解译成果及样本归档资产。
    pub async fn list_dataset_assets(
        &self,
        dataset_id: Uuid,
        category_filter: Option<&str>,
    ) -> Result<Vec<DatasetAsset>, CatalogError> {
        let cat = category_filter
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_uppercase);
        let rows = sqlx::query(
            "SELECT asset_id, dataset_id, asset_category, asset_key, title, data_format,
                    model_name, source_item_id,
                    CASE WHEN footprint IS NOT NULL THEN ST_AsGeoJSON(footprint)::jsonb ELSE NULL END AS footprint_geojson,
                    bbox, area_km2::float8 AS area_km2, feature_count,
                    storage_backend, href, mime_type, file_size_bytes, checksum_sha256,
                    raster_meta, extra_metadata, created_by, created_at, updated_at
             FROM cc_dataset_assets
             WHERE dataset_id = $1
               AND ($2::text IS NULL OR asset_category = $2)
             ORDER BY created_at DESC, asset_id ASC",
        )
        .bind(dataset_id)
        .bind(cat)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集业务资产列表失败: {e}")))?;

        rows.into_iter().map(map_dataset_asset_row).collect()
    }

    pub async fn get_dataset_asset(
        &self,
        dataset_id: Uuid,
        asset_id: Uuid,
    ) -> Result<Option<DatasetAsset>, CatalogError> {
        let row = sqlx::query(
            "SELECT asset_id, dataset_id, asset_category, asset_key, title, data_format,
                    model_name, source_item_id,
                    CASE WHEN footprint IS NOT NULL THEN ST_AsGeoJSON(footprint)::jsonb ELSE NULL END AS footprint_geojson,
                    bbox, area_km2::float8 AS area_km2, feature_count,
                    storage_backend, href, mime_type, file_size_bytes, checksum_sha256,
                    raster_meta, extra_metadata, created_by, created_at, updated_at
             FROM cc_dataset_assets
             WHERE dataset_id = $1 AND asset_id = $2",
        )
        .bind(dataset_id)
        .bind(asset_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集业务资产详情失败: {e}")))?;

        row.map(map_dataset_asset_row).transpose()
    }

    /// 幂等写入或按 `(dataset_id, asset_key)` 更新数据集解译成果资产；若覆盖旧记录，返回被替换的旧 `href` 供调用方回收物理文件。
    pub async fn upsert_dataset_asset(
        &self,
        input: &UpsertDatasetAssetInput,
    ) -> Result<(DatasetAsset, Option<String>), CatalogError> {
        let category = match input.asset_category.trim().to_ascii_uppercase().as_str() {
            "" | "INFERENCE" => "INFERENCE",
            "SAMPLE_ARCHIVE" => "SAMPLE_ARCHIVE",
            other => {
                return Err(CatalogError::InvalidInput(format!(
                    "不支持的数据集资产大类: {other}"
                )));
            }
        };
        let data_format = match input.data_format.trim().to_ascii_uppercase().as_str() {
            "VECTOR" => "VECTOR",
            "RASTER_MASK" => "RASTER_MASK",
            "ARCHIVE" => "ARCHIVE",
            other => {
                return Err(CatalogError::InvalidInput(format!(
                    "不支持的数据集资产格式: {other}"
                )));
            }
        };
        let asset_key = input.asset_key.trim();
        if asset_key.is_empty()
            || !asset_key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return Err(CatalogError::InvalidInput(
                "资产标识 asset_key 仅允许字母、数字、连字符、下划线与点号".into(),
            ));
        }
        let title = input.title.trim();
        if title.is_empty() {
            return Err(CatalogError::InvalidInput("资产标题 title 不能为空".into()));
        }

        let norm_fp = if let Some(ref raw_fp) = input.footprint_geojson {
            let cleaned = strip_geojson_z_coords(raw_fp);
            Some(NormalizedFootprint::from_geojson(&cleaned)?)
        } else if let Some([w, s, e, n]) = input.bbox {
            Some(NormalizedFootprint::from_exterior_ring(vec![
                [w, s],
                [e, s],
                [e, n],
                [w, n],
                [w, s],
            ])?)
        } else {
            None
        };

        let fp_geojson_str = norm_fp.as_ref().map(|fp| fp.to_geojson().to_string());
        let bbox_slice = input
            .bbox
            .or_else(|| norm_fp.as_ref().map(|fp| fp.bbox))
            .map(|b| b.to_vec());
        let raster_meta_json = input
            .raster_meta
            .as_ref()
            .and_then(|rm| serde_json::to_value(rm).ok())
            .unwrap_or_else(|| json!({}));
        let extra_json = if input.extra_metadata.is_object() {
            input.extra_metadata.clone()
        } else {
            json!({})
        };

        let old_href: Option<String> = sqlx::query_scalar(
            "SELECT href FROM cc_dataset_assets WHERE dataset_id = $1 AND asset_key = $2",
        )
        .bind(input.dataset_id)
        .bind(asset_key)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询旧版同名数据集资产失败: {e}")))?;

        let row = sqlx::query(
            "WITH fp AS (
                SELECT CASE
                    WHEN $9::text IS NOT NULL THEN ST_Multi(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($9), 4326)))
                    ELSE NULL
                END AS g
             )
             INSERT INTO cc_dataset_assets (
                asset_id, dataset_id, asset_category, asset_key, title, data_format,
                model_name, source_item_id, footprint, bbox, area_km2, feature_count,
                storage_backend, href, mime_type, file_size_bytes, checksum_sha256,
                raster_meta, extra_metadata, created_by
             )
             SELECT
                $1, $2, $3, $4, $5, $6,
                $7, $8, fp.g, $10,
                CASE WHEN fp.g IS NOT NULL THEN (ST_Area(fp.g::geography) / 1000000.0)::float8 ELSE NULL END,
                $11,
                $12, $13, $14, $15, $16,
                $17, $18, $19
             FROM fp
             ON CONFLICT (dataset_id, asset_key) DO UPDATE SET
                title = EXCLUDED.title,
                asset_category = EXCLUDED.asset_category,
                data_format = EXCLUDED.data_format,
                model_name = EXCLUDED.model_name,
                source_item_id = EXCLUDED.source_item_id,
                footprint = EXCLUDED.footprint,
                bbox = EXCLUDED.bbox,
                area_km2 = EXCLUDED.area_km2,
                feature_count = EXCLUDED.feature_count,
                storage_backend = EXCLUDED.storage_backend,
                href = EXCLUDED.href,
                mime_type = EXCLUDED.mime_type,
                file_size_bytes = EXCLUDED.file_size_bytes,
                checksum_sha256 = EXCLUDED.checksum_sha256,
                raster_meta = EXCLUDED.raster_meta,
                extra_metadata = EXCLUDED.extra_metadata,
                created_by = EXCLUDED.created_by,
                updated_at = NOW()
             RETURNING asset_id, dataset_id, asset_category, asset_key, title, data_format,
                       model_name, source_item_id,
                       CASE WHEN footprint IS NOT NULL THEN ST_AsGeoJSON(footprint)::jsonb ELSE NULL END AS footprint_geojson,
                       bbox, area_km2::float8 AS area_km2, feature_count,
                       storage_backend, href, mime_type, file_size_bytes, checksum_sha256,
                       raster_meta, extra_metadata, created_by, created_at, updated_at",
        )
        .bind(input.asset_id)
        .bind(input.dataset_id)
        .bind(category)
        .bind(asset_key)
        .bind(&title.chars().take(128).collect::<String>())
        .bind(data_format)
        .bind(input.model_name.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .bind(input.source_item_id)
        .bind(fp_geojson_str)
        .bind(bbox_slice)
        .bind(input.feature_count)
        .bind(input.storage_backend.as_db_str())
        .bind(&input.href)
        .bind(&input.mime_type)
        .bind(input.file_size_bytes)
        .bind(&input.checksum_sha256)
        .bind(raster_meta_json)
        .bind(extra_json)
        .bind(input.created_by.as_deref())
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入数据集业务资产失败: {e}")))?;

        let saved = map_dataset_asset_row(row)?;
        let stale_href = old_href.filter(|h| h != &saved.href);
        Ok((saved, stale_href))
    }

    pub async fn delete_dataset_asset(
        &self,
        dataset_id: Uuid,
        asset_id: Uuid,
    ) -> Result<DatasetAsset, CatalogError> {
        let row = sqlx::query(
            "DELETE FROM cc_dataset_assets
             WHERE dataset_id = $1 AND asset_id = $2
             RETURNING asset_id, dataset_id, asset_category, asset_key, title, data_format,
                       model_name, source_item_id,
                       CASE WHEN footprint IS NOT NULL THEN ST_AsGeoJSON(footprint)::jsonb ELSE NULL END AS footprint_geojson,
                       bbox, area_km2::float8 AS area_km2, feature_count,
                       storage_backend, href, mime_type, file_size_bytes, checksum_sha256,
                       raster_meta, extra_metadata, created_by, created_at, updated_at",
        )
        .bind(dataset_id)
        .bind(asset_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("删除数据集业务资产失败: {e}")))?
        .ok_or_else(|| CatalogError::NotFound("数据集资产不存在或已被删除".into()))?;

        map_dataset_asset_row(row)
    }

    /// 读取或更新数据集的作业责任格划分策略（`cc_model_datasets.grid_config`）。
    pub async fn get_dataset_work_grid_config(
        &self,
        dataset_id: Uuid,
    ) -> Result<DatasetWorkGridConfig, CatalogError> {
        let raw: Option<Value> = sqlx::query_scalar(
            "SELECT grid_config FROM cc_model_datasets WHERE dataset_id = $1",
        )
        .bind(dataset_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取数据集网格配置失败: {e}")))?;

        let cfg = raw
            .and_then(|v| {
                if v.as_object().is_some_and(|m| !m.is_empty()) {
                    serde_json::from_value::<DatasetWorkGridConfig>(v).ok()
                } else {
                    None
                }
            })
            .unwrap_or_default()
            .sanitized();
        Ok(cfg)
    }

    pub async fn update_dataset_work_grid_config(
        &self,
        dataset_id: Uuid,
        cfg: &DatasetWorkGridConfig,
    ) -> Result<DatasetWorkGridConfig, CatalogError> {
        let clean = cfg.sanitized();
        let val = serde_json::to_value(&clean)
            .map_err(|e| CatalogError::Internal(format!("序列化网格配置失败: {e}")))?;
        sqlx::query("UPDATE cc_model_datasets SET grid_config = $2 WHERE dataset_id = $1")
            .bind(dataset_id)
            .bind(val)
            .execute(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("保存数据集网格配置失败: {e}")))?;
        Ok(clean)
    }

    /// 推导数据集作业责任网格规格（与模型导出切片尺寸解耦）：
    /// - 固定模式下根节点采用 `grid_config.block_px`（默认 `4096 px`，如 `0.65m` 下约 `2.66 km`）；
    /// - 四叉树自适应模式下根节点采用 `grid_config.max_block_px`（默认 `8192 px`），在密集区向下递归细分至 `min_block_px`（默认 `1024 px`）。
    pub async fn compute_dataset_grid_spec(
        &self,
        code_or_id: &str,
    ) -> Result<(ModelDataset, Option<DatasetGridSpec>), CatalogError> {
        self.compute_dataset_grid_spec_with_override(code_or_id, None)
            .await
    }

    pub async fn compute_dataset_grid_spec_with_override(
        &self,
        code_or_id: &str,
        cfg_override: Option<&DatasetWorkGridConfig>,
    ) -> Result<(ModelDataset, Option<DatasetGridSpec>), CatalogError> {
        self.compute_dataset_grid_spec_full(code_or_id, cfg_override, None, None, None)
            .await
    }

    pub async fn compute_dataset_grid_spec_full(
        &self,
        code_or_id: &str,
        cfg_override: Option<&DatasetWorkGridConfig>,
        target_gsd_override: Option<f64>,
        tile_size_override: Option<u32>,
        overlap_override: Option<u32>,
    ) -> Result<(ModelDataset, Option<DatasetGridSpec>), CatalogError> {
        let (ds, local_cog_bbox, full_bbox, scenes) =
            self.list_dataset_mosaic_scenes(code_or_id).await?;
        let grid_config = match cfg_override {
            Some(c) => c.sanitized(),
            None => self.get_dataset_work_grid_config(ds.dataset_id).await?,
        };

        let aoi_bbox: Option<[f64; 4]> = sqlx::query(
            "SELECT ST_XMin(aoi_geom)::float8 AS w, ST_YMin(aoi_geom)::float8 AS s,
                    ST_XMax(aoi_geom)::float8 AS e, ST_YMax(aoi_geom)::float8 AS n
             FROM cc_model_datasets
             WHERE dataset_id = $1 AND aoi_geom IS NOT NULL",
        )
        .bind(ds.dataset_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集区划范围失败: {e}")))?
        .and_then(|r| {
            let w: Option<f64> = r.try_get("w").ok().flatten();
            let s: Option<f64> = r.try_get("s").ok().flatten();
            let e: Option<f64> = r.try_get("e").ok().flatten();
            let n: Option<f64> = r.try_get("n").ok().flatten();
            match (w, s, e, n) {
                (Some(w), Some(s), Some(e), Some(n)) if w < e && s < n && (e - w) <= 180.0 => {
                    Some([w, s, e, n])
                }
                _ => None,
            }
        });

        let merged_aoi_and_cog = match (aoi_bbox, local_cog_bbox) {
            (Some([aw, as_, ae, an]), Some([lw, ls, le, ln]))
                if (ae.max(le) - aw.min(lw)) <= 180.0 =>
            {
                Some([aw.min(lw), as_.min(ls), ae.max(le), an.max(ln)])
            }
            (Some(a), _) => Some(a),
            (None, Some(l)) => Some(l),
            (None, None) => None,
        };
        let Some(extent) = merged_aoi_and_cog.or(full_bbox) else {
            return Ok((ds, None));
        };
        let [west, south, east, north] = extent;
        if (east - west) <= 1e-7 || (north - south) <= 1e-7 || (east - west) > 180.0 {
            return Ok((ds, None));
        }

        let tile_size = tile_size_override
            .map(u64::from)
            .or_else(|| ds.patch_spec.get("tile_size").and_then(Value::as_u64))
            .unwrap_or(512)
            .clamp(128, 2048) as u32;
        let max_overlap = tile_size / 2;
        let overlap_raw = overlap_override
            .map(u64::from)
            .or_else(|| ds.patch_spec.get("overlap").and_then(Value::as_u64))
            .unwrap_or(64)
            .min(u64::from(max_overlap)) as u32;
        let pad_px = overlap_raw / 2;
        let overlap = pad_px * 2;

        let root_block_px = if grid_config.grid_mode == "quadtree" {
            grid_config.max_block_px
        } else {
            grid_config.block_px
        };

        let min_local_gsd = scenes
            .iter()
            .filter(|s| s.has_local_cog && s.gsd.is_finite() && s.gsd > 0.0)
            .map(|s| s.gsd)
            .fold(f64::INFINITY, f64::min);
        let min_any_gsd = scenes
            .iter()
            .filter(|s| s.gsd.is_finite() && s.gsd > 0.0)
            .map(|s| s.gsd)
            .fold(f64::INFINITY, f64::min);
        let mut gsd_m = if let Some(forced_gsd) = target_gsd_override.filter(|g| g.is_finite() && *g > 0.0) {
            forced_gsd
        } else if min_local_gsd.is_finite() {
            min_local_gsd
        } else if min_any_gsd.is_finite() {
            min_any_gsd
        } else {
            1.0
        }
        .clamp(0.05, 500.0);

        let mid_lat = 0.5 * (south + north);
        let meters_per_deg_lat = 111_132.0_f64;
        let meters_per_deg_lon = (111_320.0 * mid_lat.to_radians().cos()).max(1_000.0);

        let span_ew_m = (east - west) * meters_per_deg_lon;
        let span_ns_m = (north - south) * meters_per_deg_lat;
        let max_side_m = span_ew_m.max(span_ns_m);
        if max_side_m / ((root_block_px as f64) * gsd_m) > 2_000.0 {
            gsd_m = (max_side_m / (2_000.0 * (root_block_px as f64))).max(gsd_m);
        }

        let core_span_m = (root_block_px as f64) * gsd_m;
        let patch_span_m = ((root_block_px + 2 * pad_px) as f64) * gsd_m;
        let core_lon_step = core_span_m / meters_per_deg_lon;
        let core_lat_step = core_span_m / meters_per_deg_lat;
        let pad_lon = ((pad_px as f64) * gsd_m) / meters_per_deg_lon;
        let pad_lat = ((pad_px as f64) * gsd_m) / meters_per_deg_lat;

        let total_cols = ((east - west) / core_lon_step).ceil().clamp(1.0, 2_500.0) as i32;
        let total_rows = ((north - south) / core_lat_step).ceil().clamp(1.0, 2_500.0) as i32;
        let total_virtual_cells = i64::from(total_rows) * i64::from(total_cols);
        let origin_west = if total_cols == 1 && core_lon_step > (east - west) {
            0.5 * (west + east - core_lon_step)
        } else {
            west
        };
        let origin_north = if total_rows == 1 && core_lat_step > (north - south) {
            0.5 * (north + south + core_lat_step)
        } else {
            north
        };

        Ok((
            ds,
            Some(DatasetGridSpec {
                grid_config,
                tile_size,
                overlap,
                pad_px,
                core_px: root_block_px,
                gsd_m: (gsd_m * 1000.0).round() / 1000.0,
                core_span_m: (core_span_m * 100.0).round() / 100.0,
                patch_span_m: (patch_span_m * 100.0).round() / 100.0,
                extent_bbox: extent,
                origin_west,
                origin_north,
                core_lon_step,
                core_lat_step,
                pad_lon,
                pad_lat,
                total_rows,
                total_cols,
                total_virtual_cells,
            }),
        ))
    }

    /// 列出数据集已激活的全部网格标注任务格（支持按样本工程 `project_id` 隔离，含 `class_ids` 场景分类标签）。
    pub async fn list_dataset_grid_cells(
        &self,
        dataset_id: Uuid,
    ) -> Result<Vec<DatasetGridCell>, CatalogError> {
        self.list_dataset_grid_cells_scoped(dataset_id, None).await
    }

    pub async fn list_dataset_grid_cells_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
    ) -> Result<Vec<DatasetGridCell>, CatalogError> {
        let rows = sqlx::query(
            "SELECT gc.cell_id, gc.dataset_id, gc.project_id, gc.source_id, gc.class_ids,
                    gc.quad_level, gc.grid_row, gc.grid_col, gc.cell_code,
                    gc.block_px, gc.core_bbox, gc.patch_bbox, gc.status, gc.sample_split,
                    gc.assignee, gc.assigned_by, gc.completed_by, gc.completed_at,
                    gc.reviewed_by, gc.reviewed_at, gc.notes, gc.estimated_targets,
                    gc.created_at,
                    GREATEST(gc.updated_at, COALESCE(ss.latest_sample_at, gc.updated_at)) AS updated_at,
                    GREATEST(
                        COALESCE(cardinality(gc.class_ids), 0)::bigint,
                        COALESCE(ss.sample_cnt, 0)::bigint
                    ) AS annotation_count
             FROM cc_dataset_grid_cells gc
             LEFT JOIN LATERAL (
                 SELECT COUNT(*)::bigint AS sample_cnt,
                        MAX(s.updated_at) AS latest_sample_at
                 FROM cc_dataset_samples s
                 WHERE s.dataset_id = gc.dataset_id
                   AND (gc.project_id IS NULL OR s.project_id = gc.project_id)
                   AND s.feature_kind = 'ANNOTATION'
                   AND ST_Intersects(s.geom, gc.core_geom)
             ) ss ON TRUE
             WHERE gc.dataset_id = $1
               AND ($2::uuid IS NULL OR gc.project_id = $2)
             ORDER BY GREATEST(gc.updated_at, COALESCE(ss.latest_sample_at, gc.updated_at)) DESC,
                      gc.created_at DESC,
                      gc.quad_level ASC,
                      gc.grid_row ASC,
                      gc.grid_col ASC",
        )
        .bind(dataset_id)
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集规则网格任务列表失败: {e}")))?;

        rows.into_iter().map(map_dataset_grid_cell_row).collect()
    }

    /// 列出样本工程下所有已挂载底图采区的全部已激活责任格（附带所属 `source_id`、`dataset_code` 与 `source_name`）。
    pub async fn list_sample_project_grid_cells(
        &self,
        project_id: Uuid,
    ) -> Result<Vec<DatasetGridCell>, CatalogError> {
        let rows = sqlx::query(
            "SELECT gc.cell_id, gc.dataset_id, gc.project_id,
                    COALESCE(src.source_id, gc.source_id) AS source_id,
                    md.code AS dataset_code,
                    NULLIF(BTRIM(COALESCE(NULLIF(BTRIM(src.source_name), ''), md.name)), '') AS source_name,
                    gc.class_ids,
                    gc.quad_level, gc.grid_row, gc.grid_col, gc.cell_code,
                    gc.block_px, gc.core_bbox, gc.patch_bbox, gc.status, gc.sample_split,
                    gc.assignee, gc.assigned_by, gc.completed_by, gc.completed_at,
                    gc.reviewed_by, gc.reviewed_at, gc.notes, gc.estimated_targets,
                    gc.created_at,
                    GREATEST(gc.updated_at, COALESCE(ss.latest_sample_at, gc.updated_at)) AS updated_at,
                    GREATEST(
                        COALESCE(cardinality(gc.class_ids), 0)::bigint,
                        COALESCE(ss.sample_cnt, 0)::bigint
                    ) AS annotation_count
             FROM cc_dataset_grid_cells gc
             LEFT JOIN cc_model_datasets md ON md.dataset_id = gc.dataset_id
             LEFT JOIN LATERAL (
                 SELECT ps.source_id, ps.source_name, ps.sort_order
                 FROM cc_sample_project_sources ps
                 WHERE ps.project_id = gc.project_id
                   AND (
                       (gc.source_id IS NOT NULL AND ps.source_id = gc.source_id)
                       OR (gc.source_id IS NULL AND ps.dataset_id = gc.dataset_id)
                   )
                 ORDER BY CASE WHEN ps.source_id = gc.source_id THEN 0 ELSE 1 END,
                          ps.sort_order ASC
                 LIMIT 1
             ) src ON TRUE
             LEFT JOIN LATERAL (
                 SELECT COUNT(*)::bigint AS sample_cnt,
                        MAX(s.updated_at) AS latest_sample_at
                 FROM cc_dataset_samples s
                 WHERE s.dataset_id = gc.dataset_id
                   AND (gc.project_id IS NULL OR s.project_id = gc.project_id)
                   AND s.feature_kind = 'ANNOTATION'
                   AND ST_Intersects(s.geom, gc.core_geom)
             ) ss ON TRUE
             WHERE gc.project_id = $1
             ORDER BY GREATEST(gc.updated_at, COALESCE(ss.latest_sample_at, gc.updated_at)) DESC,
                      COALESCE(src.sort_order, 999999) ASC,
                      gc.created_at DESC,
                      gc.quad_level ASC,
                      gc.grid_row ASC,
                      gc.grid_col ASC",
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询样本工程全采区责任格列表失败: {e}")))?;

        rows.into_iter().map(map_dataset_grid_cell_row).collect()
    }
    /// 在数据集有效影像与行政区划交集范围内筛选尚未与同工程已激活格重叠的根节点行列号 `(grid_row, grid_col)`。
    pub async fn filter_valid_coverage_grid_coords(
        &self,
        dataset_id: Uuid,
        spec: &DatasetGridSpec,
    ) -> Result<Vec<(i32, i32)>, CatalogError> {
        self.filter_valid_coverage_grid_coords_scoped(dataset_id, None, spec)
            .await
    }

    pub async fn filter_valid_coverage_grid_coords_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        spec: &DatasetGridSpec,
    ) -> Result<Vec<(i32, i32)>, CatalogError> {
        let rows = sqlx::query(
            "WITH ds AS (
                SELECT aoi_geom FROM cc_model_datasets WHERE dataset_id = $1
             ),
             cov AS (
                SELECT ST_Union(i.footprint) AS img_geom
                FROM cc_model_dataset_items di
                JOIN cc_imagery_items i ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
                WHERE di.dataset_id = $1
                  AND EXISTS (
                      SELECT 1 FROM cc_imagery_assets ia
                      WHERE ia.item_id = i.id
                        AND ia.storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')
                        AND ia.asset_key IN ('visual_cog', 'analytic_cog', 'raw_archive')
                  )
             )
             SELECT r.r_idx::int4 AS grid_row, c.c_idx::int4 AS grid_col
             FROM generate_series(0, $2 - 1) AS r(r_idx)
             CROSS JOIN generate_series(0, $3 - 1) AS c(c_idx)
             CROSS JOIN ds
             CROSS JOIN cov
             CROSS JOIN LATERAL (
                 SELECT ST_MakeEnvelope(
                     $4 + c.c_idx * $6,
                     $5 - (r.r_idx + 1) * $7,
                     $4 + (c.c_idx + 1) * $6,
                     $5 - r.r_idx * $7,
                     4326
                 ) AS cell_env
             ) ce
             WHERE NOT EXISTS (
                 SELECT 1 FROM cc_dataset_grid_cells ex
                 WHERE ex.dataset_id = $1
                   AND COALESCE(ex.project_id, '00000000-0000-0000-0000-000000000000'::uuid)
                       = COALESCE($8::uuid, '00000000-0000-0000-0000-000000000000'::uuid)
                   AND ST_Intersects(
                       ex.core_geom,
                       ST_MakeEnvelope(
                           $4 + c.c_idx * $6 + 1e-7,
                           $5 - (r.r_idx + 1) * $7 + 1e-7,
                           $4 + (c.c_idx + 1) * $6 - 1e-7,
                           $5 - r.r_idx * $7 - 1e-7,
                           4326
                       )
                   )
             )
               AND (
                   ds.aoi_geom IS NULL
                   OR ST_Intersects(ds.aoi_geom, ce.cell_env)
               )
               AND (
                   cov.img_geom IS NULL
                   OR (
                       ST_Intersects(cov.img_geom, ce.cell_env)
                       AND ST_Area(ST_Intersection(cov.img_geom, ce.cell_env))
                           >= LEAST(($6 * $7) * 0.15, ST_Area(cov.img_geom) * 0.50)
                   )
               )
             ORDER BY r.r_idx ASC, c.c_idx ASC
             LIMIT 25000",
        )
        .bind(dataset_id)
        .bind(spec.total_rows)
        .bind(spec.total_cols)
        .bind(spec.origin_west)
        .bind(spec.origin_north)
        .bind(spec.core_lon_step)
        .bind(spec.core_lat_step)
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("空间筛选有效覆盖网格失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| (r.get("grid_row"), r.get("grid_col")))
            .collect())
    }

    /// 幂等写入一批大尺度固定格或四叉树自适应格（按样本工程 `project_id` 隔离，自动跳过与同工程已有激活格空间重叠的单元）。
    pub async fn upsert_dataset_work_grid_cells(
        &self,
        dataset_id: Uuid,
        candidates: &[CandidateWorkGridCell],
        assigned_by: &str,
    ) -> Result<Vec<DatasetGridCell>, CatalogError> {
        self.upsert_dataset_work_grid_cells_scoped(dataset_id, None, None, candidates, assigned_by)
            .await
    }

    pub async fn upsert_dataset_work_grid_cells_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        candidates: &[CandidateWorkGridCell],
        assigned_by: &str,
    ) -> Result<Vec<DatasetGridCell>, CatalogError> {
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        if candidates.len() > 500 {
            return Err(CatalogError::InvalidInput(
                "单次最多激活 500 个责任格任务单元".into(),
            ));
        }

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启网格派单事务失败: {e}")))?;

        let mut out = Vec::with_capacity(candidates.len());
        for cand in candidates {
            let [cw, cs, ce, cn] = cand.core_bbox;
            if ce - cw <= 1e-8 || cn - cs <= 1e-8 {
                continue;
            }
            let overlaps: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1 FROM cc_dataset_grid_cells ex
                    WHERE ex.dataset_id = $1
                      AND COALESCE(ex.project_id, '00000000-0000-0000-0000-000000000000'::uuid)
                          = COALESCE($7::uuid, '00000000-0000-0000-0000-000000000000'::uuid)
                      AND ex.cell_code <> $2
                      AND ST_Intersects(
                          ex.core_geom,
                          ST_MakeEnvelope($3, $4, $5, $6, 4326)
                      )
                )",
            )
            .bind(dataset_id)
            .bind(&cand.cell_code)
            .bind(cw + 1e-7)
            .bind(cs + 1e-7)
            .bind(ce - 1e-7)
            .bind(cn - 1e-7)
            .bind(project_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("检测责任格空间重叠失败: {e}")))?;
            if overlaps {
                continue;
            }

            let split = match cand.sample_split.trim().to_ascii_lowercase().as_str() {
                "val" | "valid" | "validation" => "val",
                "test" => "test",
                _ => "train",
            };
            let assignee_clean = cand
                .assignee
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let db_row = sqlx::query(
                "INSERT INTO cc_dataset_grid_cells (
                    dataset_id, project_id, source_id, quad_level, grid_row, grid_col, cell_code, block_px,
                    core_bbox, patch_bbox, core_geom,
                    status, sample_split, assignee, assigned_by, estimated_targets
                 ) VALUES (
                    $1, $17, $18, $2, $3, $4, $5, $6,
                    $7, $8, ST_MakeEnvelope($9, $10, $11, $12, 4326),
                    'PENDING', $13, $14, $15, $16
                 )
                 ON CONFLICT (COALESCE(project_id, '00000000-0000-0000-0000-000000000000'::uuid), dataset_id, cell_code) DO UPDATE SET
                    source_id = COALESCE(EXCLUDED.source_id, cc_dataset_grid_cells.source_id),
                    block_px = EXCLUDED.block_px,
                    core_bbox = EXCLUDED.core_bbox,
                    patch_bbox = EXCLUDED.patch_bbox,
                    core_geom = EXCLUDED.core_geom,
                    estimated_targets = COALESCE(EXCLUDED.estimated_targets, cc_dataset_grid_cells.estimated_targets),
                    assignee = COALESCE(EXCLUDED.assignee, cc_dataset_grid_cells.assignee),
                    assigned_by = EXCLUDED.assigned_by,
                    updated_at = NOW()
                 RETURNING cell_id, dataset_id, project_id, source_id, class_ids, quad_level, grid_row, grid_col, cell_code, block_px,
                           core_bbox, patch_bbox, status, sample_split,
                           assignee, assigned_by, completed_by, completed_at,
                           reviewed_by, reviewed_at, notes, estimated_targets, created_at, updated_at,
                           COALESCE(cardinality(class_ids), 0)::bigint AS annotation_count",
            )
            .bind(dataset_id)
            .bind(cand.quad_level)
            .bind(cand.grid_row)
            .bind(cand.grid_col)
            .bind(&cand.cell_code)
            .bind(cand.block_px as i32)
            .bind(cand.core_bbox.to_vec())
            .bind(cand.patch_bbox.to_vec())
            .bind(cw)
            .bind(cs)
            .bind(ce)
            .bind(cn)
            .bind(split)
            .bind(assignee_clean)
            .bind(assigned_by)
            .bind(cand.estimated_targets)
            .bind(project_id)
            .bind(source_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入网格任务单元失败: {e}")))?;

            out.push(map_dataset_grid_cell_row(db_row)?);
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交网格派单事务失败: {e}")))?;

        Ok(out)
    }

    /// 批量更新网格任务单元（支持指派责任人、认领、状态流转、样本集划分及 `classification` 场景分类格级标签 `class_ids`）。
    #[allow(clippy::too_many_arguments)]
    pub async fn update_dataset_grid_cells(
        &self,
        dataset_id: Uuid,
        cell_ids: &[Uuid],
        next_status: Option<&str>,
        next_assignee: Option<Option<&str>>,
        next_split: Option<&str>,
        actor: &str,
        can_manage_all: bool,
    ) -> Result<Vec<DatasetGridCell>, CatalogError> {
        self.update_dataset_grid_cells_scoped(
            dataset_id,
            None,
            cell_ids,
            next_status,
            next_assignee,
            next_split,
            None,
            actor,
            can_manage_all,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_dataset_grid_cells_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        cell_ids: &[Uuid],
        next_status: Option<&str>,
        next_assignee: Option<Option<&str>>,
        next_split: Option<&str>,
        next_class_ids: Option<&[i32]>,
        actor: &str,
        can_manage_all: bool,
    ) -> Result<Vec<DatasetGridCell>, CatalogError> {
        if cell_ids.is_empty() {
            return Ok(Vec::new());
        }
        let status_norm = match next_status {
            Some(raw) => {
                let up = raw.trim().to_ascii_uppercase();
                if !matches!(
                    up.as_str(),
                    "PENDING" | "IN_PROGRESS" | "COMPLETED" | "APPROVED"
                ) {
                    return Err(CatalogError::InvalidInput(format!(
                        "不支持的网格任务状态: {raw}"
                    )));
                }
                if up == "APPROVED" && !can_manage_all {
                    return Err(CatalogError::Forbidden(
                        "仅数据集创建人、管理员或具备「样本审核」权限的成员可执行质检通过 (APPROVED)".into(),
                    ));
                }
                Some(up)
            }
            None => None,
        };
        let split_norm = match next_split {
            Some(raw) => {
                let low = raw.trim().to_ascii_lowercase();
                if !matches!(low.as_str(), "train" | "val" | "test") {
                    return Err(CatalogError::InvalidInput(format!(
                        "不支持的网格样本集划分: {raw}"
                    )));
                }
                Some(low)
            }
            None => None,
        };
        let clean_class_ids: Option<Vec<i32>> = next_class_ids.map(|arr| {
            let mut v = Vec::new();
            for &id in arr {
                let cid = id.clamp(0, 254);
                if !v.contains(&cid) {
                    v.push(cid);
                }
            }
            v
        });

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启更新网格任务事务失败: {e}")))?;

        let mut updated = Vec::with_capacity(cell_ids.len());
        for cid in cell_ids {
            let cur = sqlx::query(
                "SELECT dataset_id, assignee, status, sample_split, class_ids FROM cc_dataset_grid_cells
                 WHERE (($3::uuid IS NOT NULL AND project_id = $3) OR dataset_id = $1)
                   AND cell_id = $2
                 FOR UPDATE",
            )
            .bind(dataset_id)
            .bind(cid)
            .bind(project_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("锁定查询网格任务失败: {e}")))?;

            let Some(cur_row) = cur else { continue };
            let cell_dataset_id: Uuid = cur_row.get("dataset_id");
            let cur_assignee: Option<String> = cur_row.get("assignee");
            let cur_status: String = cur_row.get("status");
            let cur_split: String = cur_row.get("sample_split");
            let cur_class_ids: Vec<i32> = cur_row.try_get("class_ids").unwrap_or_default();

            if !can_manage_all {
                if let Some(ref owner) = cur_assignee
                    && owner != actor
                {
                    return Err(CatalogError::Forbidden(format!(
                        "该网格任务已指派给 {owner}，仅本人、数据集创建人或管理员可操作"
                    )));
                }
                if let Some(Some(target_user)) = next_assignee
                    && target_user != actor
                {
                    return Err(CatalogError::Forbidden(
                        "协作者仅可认领未指派的网格给自己，转派他人需创建人或管理员操作".into(),
                    ));
                }
            }

            let final_class_ids = clean_class_ids.clone().unwrap_or(cur_class_ids);
            let final_status = match status_norm.clone() {
                Some(st) => st,
                None => {
                    if clean_class_ids.is_some() {
                        if !final_class_ids.is_empty() {
                            if cur_status == "APPROVED" {
                                "APPROVED".to_string()
                            } else {
                                "COMPLETED".to_string()
                            }
                        } else {
                            "PENDING".to_string()
                        }
                    } else {
                        cur_status
                    }
                }
            };

            let final_assignee: Option<String> = match next_assignee {
                Some(Some(u)) if !u.trim().is_empty() => Some(u.trim().to_string()),
                Some(_) => None,
                None => cur_assignee.or_else(|| {
                    if final_status == "IN_PROGRESS" || final_status == "COMPLETED" {
                        Some(actor.to_string())
                    } else {
                        None
                    }
                }),
            };
            let final_split = split_norm.clone().unwrap_or(cur_split);

            let row = sqlx::query(
                "UPDATE cc_dataset_grid_cells gc
                 SET assignee = $3,
                     status = $4,
                     sample_split = $5,
                     class_ids = $7,
                     completed_by = CASE
                         WHEN $4 IN ('COMPLETED', 'APPROVED') THEN COALESCE(gc.completed_by, $6)
                         WHEN $4 IN ('PENDING', 'IN_PROGRESS') THEN NULL
                         ELSE gc.completed_by
                     END,
                     completed_at = CASE
                         WHEN $4 IN ('COMPLETED', 'APPROVED') THEN COALESCE(gc.completed_at, NOW())
                         WHEN $4 IN ('PENDING', 'IN_PROGRESS') THEN NULL
                         ELSE gc.completed_at
                     END,
                     reviewed_by = CASE
                         WHEN $4 = 'APPROVED' THEN $6
                         ELSE NULL
                     END,
                     reviewed_at = CASE
                         WHEN $4 = 'APPROVED' THEN NOW()
                         ELSE NULL
                     END,
                     updated_at = NOW()
                 WHERE gc.dataset_id = $1 AND gc.cell_id = $2
                 RETURNING gc.cell_id, gc.dataset_id, gc.project_id, gc.source_id,
                           (SELECT md.code FROM cc_model_datasets md WHERE md.dataset_id = gc.dataset_id) AS dataset_code,
                           gc.class_ids,
                           gc.quad_level, gc.grid_row, gc.grid_col, gc.cell_code,
                           gc.block_px, gc.core_bbox, gc.patch_bbox, gc.status, gc.sample_split,
                           gc.assignee, gc.assigned_by, gc.completed_by, gc.completed_at,
                           gc.reviewed_by, gc.reviewed_at, gc.notes, gc.estimated_targets, gc.created_at, gc.updated_at,
                           GREATEST(
                               COALESCE(cardinality(gc.class_ids), 0)::bigint,
                               (
                                   SELECT COUNT(*)::bigint
                                   FROM cc_dataset_samples s
                                   WHERE s.dataset_id = gc.dataset_id
                                     AND (gc.project_id IS NULL OR s.project_id = gc.project_id)
                                     AND s.feature_kind = 'ANNOTATION'
                                     AND ST_Intersects(s.geom, gc.core_geom)
                               )
                           ) AS annotation_count",
            )
            .bind(cell_dataset_id)
            .bind(cid)
            .bind(final_assignee)
            .bind(&final_status)
            .bind(&final_split)
            .bind(actor)
            .bind(&final_class_ids)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("更新网格任务状态失败: {e}")))?;

            updated.push(map_dataset_grid_cell_row(row)?);
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交更新网格任务事务失败: {e}")))?;

        Ok(updated)
    }

    pub async fn assign_unassigned_grid_cells_evenly_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        source_id: Option<Uuid>,
        assignees: &[String],
        actor: &str,
    ) -> Result<Vec<DatasetGridCell>, CatalogError> {
        let clean_users: Vec<String> = {
            let mut out = Vec::new();
            for raw in assignees {
                let u = raw.trim();
                if !u.is_empty() && !out.iter().any(|x: &String| x == u) {
                    out.push(u.to_string());
                }
            }
            out
        };
        if clean_users.is_empty() {
            return Err(CatalogError::InvalidInput(
                "请至少选择一位参与分配的作业人员".into(),
            ));
        }

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启责任格平均分配事务失败: {e}")))?;

        let unassigned_rows = sqlx::query(
            "SELECT gc.cell_id, gc.dataset_id
             FROM cc_dataset_grid_cells gc
             LEFT JOIN LATERAL (
                 SELECT ps.sort_order
                 FROM cc_sample_project_sources ps
                 WHERE ps.project_id = gc.project_id
                   AND (
                       (gc.source_id IS NOT NULL AND ps.source_id = gc.source_id)
                       OR (gc.source_id IS NULL AND ps.dataset_id = gc.dataset_id)
                   )
                 ORDER BY CASE WHEN ps.source_id = gc.source_id THEN 0 ELSE 1 END,
                          ps.sort_order ASC
                 LIMIT 1
             ) src ON TRUE
             WHERE (($2::uuid IS NOT NULL AND gc.project_id = $2) OR gc.dataset_id = $1)
               AND ($3::uuid IS NULL OR gc.source_id = $3 OR gc.source_id IS NULL)
               AND (gc.assignee IS NULL OR BTRIM(gc.assignee) = '')
             ORDER BY COALESCE(src.sort_order, 999999) ASC,
                      gc.quad_level ASC, gc.grid_row ASC, gc.grid_col ASC, gc.cell_code ASC
             FOR UPDATE OF gc",
        )
        .bind(dataset_id)
        .bind(project_id)
        .bind(source_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询待分配未指派责任格失败: {e}")))?;

        if unassigned_rows.is_empty() {
            tx.commit().await.ok();
            return Ok(Vec::new());
        }

        let n = unassigned_rows.len();
        let k = clean_users.len();
        let mut updated = Vec::with_capacity(n);

        for (idx, r) in unassigned_rows.into_iter().enumerate() {
            let cid: Uuid = r.get("cell_id");
            let cell_dataset_id: Uuid = r.get("dataset_id");
            let target_user = &clean_users[(idx * k) / n];
            let row = sqlx::query(
                "UPDATE cc_dataset_grid_cells gc
                 SET assignee = $3,
                     assigned_by = $4,
                     updated_at = NOW()
                 WHERE gc.dataset_id = $1 AND gc.cell_id = $2
                 RETURNING gc.cell_id, gc.dataset_id, gc.project_id, gc.source_id,
                           (SELECT md.code FROM cc_model_datasets md WHERE md.dataset_id = gc.dataset_id) AS dataset_code,
                           gc.class_ids,
                           gc.quad_level, gc.grid_row, gc.grid_col, gc.cell_code,
                           gc.block_px, gc.core_bbox, gc.patch_bbox, gc.status, gc.sample_split,
                           gc.assignee, gc.assigned_by, gc.completed_by, gc.completed_at,
                           gc.reviewed_by, gc.reviewed_at, gc.notes, gc.estimated_targets, gc.created_at, gc.updated_at,
                           GREATEST(
                               COALESCE(cardinality(gc.class_ids), 0)::bigint,
                               (
                                   SELECT COUNT(*)::bigint
                                   FROM cc_dataset_samples s
                                   WHERE s.dataset_id = gc.dataset_id
                                     AND (gc.project_id IS NULL OR s.project_id = gc.project_id)
                                     AND s.feature_kind = 'ANNOTATION'
                                     AND ST_Intersects(s.geom, gc.core_geom)
                               )
                           ) AS annotation_count",
            )
            .bind(cell_dataset_id)
            .bind(cid)
            .bind(target_user)
            .bind(actor)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("分配责任格作业人失败: {e}")))?;

            updated.push(map_dataset_grid_cell_row(row)?);
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交责任格平均分配事务失败: {e}")))?;

        Ok(updated)
    }

    pub async fn delete_dataset_grid_cells(
        &self,
        dataset_id: Uuid,
        cell_ids: Option<&[Uuid]>,
    ) -> Result<u64, CatalogError> {
        self.delete_dataset_grid_cells_scoped(dataset_id, None, cell_ids)
            .await
    }

    pub async fn delete_dataset_grid_cells_scoped(
        &self,
        dataset_id: Uuid,
        project_id: Option<Uuid>,
        cell_ids: Option<&[Uuid]>,
    ) -> Result<u64, CatalogError> {
        let res = if let Some(ids) = cell_ids {
            sqlx::query(
                "DELETE FROM cc_dataset_grid_cells
                 WHERE dataset_id = $1
                   AND ($3::uuid IS NULL OR project_id = $3)
                   AND cell_id = ANY($2)",
            )
            .bind(dataset_id)
            .bind(ids)
            .bind(project_id)
            .execute(&self.pool)
            .await
        } else {
            sqlx::query(
                "DELETE FROM cc_dataset_grid_cells
                 WHERE dataset_id = $1
                   AND ($2::uuid IS NULL OR project_id = $2)",
            )
            .bind(dataset_id)
            .bind(project_id)
            .execute(&self.pool)
            .await
        }
        .map_err(|e| CatalogError::Internal(format!("移除数据集网格任务失败: {e}")))?;

        Ok(res.rows_affected())
    }

    // ---------------- 独立样本工程（cc_sample_projects + cc_sample_project_sources）M:N 仓储方法 ----------------

    async fn load_sample_project_sources_batch(
        &self,
        project_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<SampleProjectSourceView>>, CatalogError> {
        if project_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = sqlx::query(
            "SELECT src.source_id, src.project_id, src.source_name,
                    src.dataset_id, d1.code AS dataset_code, d1.name AS dataset_name,
                    src.compare_dataset_id, d2.code AS compare_dataset_code, d2.name AS compare_dataset_name,
                    src.sort_order, src.created_at,
                    (
                        SELECT COUNT(*)::bigint FROM cc_dataset_grid_cells g
                        WHERE g.project_id = src.project_id AND g.dataset_id = src.dataset_id
                    ) AS active_cell_count,
                    (
                        SELECT COUNT(*)::bigint FROM cc_dataset_grid_cells g
                        WHERE g.project_id = src.project_id AND g.dataset_id = src.dataset_id
                          AND g.status IN ('COMPLETED', 'APPROVED')
                    ) AS completed_cell_count,
                    (
                        SELECT COUNT(*)::bigint FROM cc_dataset_samples s
                        WHERE s.project_id = src.project_id AND s.dataset_id = src.dataset_id
                          AND s.feature_kind = 'ANNOTATION'
                    ) AS sample_count
             FROM cc_sample_project_sources src
             JOIN cc_model_datasets d1 ON d1.dataset_id = src.dataset_id
             LEFT JOIN cc_model_datasets d2 ON d2.dataset_id = src.compare_dataset_id
             WHERE src.project_id = ANY($1)
             ORDER BY src.sort_order ASC, src.created_at ASC",
        )
        .bind(project_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询样本工程挂载采区列表失败: {e}")))?;

        let mut map: HashMap<Uuid, Vec<SampleProjectSourceView>> = HashMap::new();
        for r in rows {
            let pid: Uuid = r.get("project_id");
            let view = SampleProjectSourceView {
                source_id: r.get("source_id"),
                project_id: pid,
                source_name: r.get("source_name"),
                dataset_id: r.get("dataset_id"),
                dataset_code: r.get("dataset_code"),
                dataset_name: r.get("dataset_name"),
                compare_dataset_id: r.get("compare_dataset_id"),
                compare_dataset_code: r.get("compare_dataset_code"),
                compare_dataset_name: r.get("compare_dataset_name"),
                sort_order: r.get("sort_order"),
                active_cell_count: r.try_get("active_cell_count").unwrap_or(0),
                completed_cell_count: r.try_get("completed_cell_count").unwrap_or(0),
                sample_count: r.try_get("sample_count").unwrap_or(0),
                created_at: r.get("created_at"),
            };
            map.entry(pid).or_default().push(view);
        }
        Ok(map)
    }

    pub async fn list_sample_projects(
        &self,
        dataset_filter: Option<Uuid>,
        task_type_filter: Option<&str>,
        viewer_username: Option<&str>,
        is_admin: bool,
    ) -> Result<Vec<SampleProject>, CatalogError> {
        let task_norm = task_type_filter
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(normalize_sample_task_type);
        let viewer = viewer_username.map(str::trim).filter(|s| !s.is_empty());

        let rows = sqlx::query(
            "SELECT p.project_id, p.code, p.name, p.description, p.task_type,
                    p.label_classes, p.target_gsd_m, p.default_patch_size, p.default_overlap,
                    p.grid_config, p.is_public, p.is_frozen, p.created_by,
                    p.created_at, p.updated_at,
                    (SELECT COUNT(*)::bigint FROM cc_dataset_samples s WHERE s.project_id = p.project_id AND s.feature_kind = 'ANNOTATION') AS total_sample_count,
                    (SELECT COUNT(*)::bigint FROM cc_dataset_grid_cells g WHERE g.project_id = p.project_id) AS total_cell_count,
                    (SELECT COUNT(*)::bigint FROM cc_dataset_grid_cells g WHERE g.project_id = p.project_id AND g.status IN ('COMPLETED', 'APPROVED')) AS completed_cell_count
             FROM cc_sample_projects p
             WHERE ($1::uuid IS NULL OR EXISTS (
                 SELECT 1 FROM cc_sample_project_sources s
                 WHERE s.project_id = p.project_id
                   AND (s.dataset_id = $1 OR s.compare_dataset_id = $1)
             ))
               AND ($2::text IS NULL OR p.task_type = $2)
               AND (
                   $3::bool = TRUE
                   OR (
                       $4::text IS NOT NULL
                       AND (
                           p.created_by = $4
                           OR EXISTS (
                               SELECT 1 FROM cc_sample_project_members pm
                               WHERE pm.project_id = p.project_id AND pm.username = $4
                           )
                       )
                   )
               )
             ORDER BY p.updated_at DESC, p.created_at DESC",
        )
        .bind(dataset_filter)
        .bind(task_norm)
        .bind(is_admin)
        .bind(viewer)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询样本工程列表失败: {e}")))?;

        let pids: Vec<Uuid> = rows.iter().map(|r| r.get("project_id")).collect();
        let mut src_map = self.load_sample_project_sources_batch(&pids).await?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let mut proj = map_sample_project_row(r)?;
            proj.sources = src_map.remove(&proj.project_id).unwrap_or_default();
            out.push(proj);
        }
        Ok(out)
    }

    pub async fn get_sample_project(
        &self,
        code_or_id: &str,
    ) -> Result<Option<SampleProject>, CatalogError> {
        let trimmed = code_or_id.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let parsed_uuid = Uuid::parse_str(trimmed).ok();
        let row = sqlx::query(
            "SELECT p.project_id, p.code, p.name, p.description, p.task_type,
                    p.label_classes, p.target_gsd_m, p.default_patch_size, p.default_overlap,
                    p.grid_config, p.is_public, p.is_frozen, p.created_by,
                    p.created_at, p.updated_at,
                    (SELECT COUNT(*)::bigint FROM cc_dataset_samples s WHERE s.project_id = p.project_id AND s.feature_kind = 'ANNOTATION') AS total_sample_count,
                    (SELECT COUNT(*)::bigint FROM cc_dataset_grid_cells g WHERE g.project_id = p.project_id) AS total_cell_count,
                    (SELECT COUNT(*)::bigint FROM cc_dataset_grid_cells g WHERE g.project_id = p.project_id AND g.status IN ('COMPLETED', 'APPROVED')) AS completed_cell_count
             FROM cc_sample_projects p
             WHERE ($1::uuid IS NOT NULL AND p.project_id = $1) OR p.code = $2
             LIMIT 1",
        )
        .bind(parsed_uuid)
        .bind(trimmed)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询样本工程详情失败: {e}")))?;

        let Some(r) = row else {
            return Ok(None);
        };
        let mut proj = map_sample_project_row(r)?;
        let mut src_map = self
            .load_sample_project_sources_batch(&[proj.project_id])
            .await?;
        proj.sources = src_map.remove(&proj.project_id).unwrap_or_default();
        Ok(Some(proj))
    }

    pub async fn get_sample_project_member_permission(
        &self,
        project_id: Uuid,
        username: &str,
    ) -> Result<Option<String>, CatalogError> {
        sqlx::query_scalar(
            "SELECT permission FROM cc_sample_project_members
             WHERE project_id = $1 AND username = $2",
        )
        .bind(project_id)
        .bind(username.trim())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询样本工程作业人员权限失败: {e}")))
    }

    pub async fn user_has_readonly_via_sample_project(
        &self,
        dataset_id: Uuid,
        username: &str,
    ) -> Result<bool, CatalogError> {
        let hit: Option<bool> = sqlx::query_scalar(
            "SELECT TRUE
             FROM cc_sample_project_sources s
             JOIN cc_sample_projects p ON p.project_id = s.project_id
             WHERE (s.dataset_id = $1 OR s.compare_dataset_id = $1)
               AND (
                   p.created_by = $2
                   OR EXISTS (
                       SELECT 1 FROM cc_sample_project_members pm
                       WHERE pm.project_id = p.project_id AND pm.username = $2
                   )
               )
             LIMIT 1",
        )
        .bind(dataset_id)
        .bind(username.trim())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("检查样本工程关联底图读取权限失败: {e}")))?;
        Ok(hit.unwrap_or(false))
    }

    pub async fn list_sample_project_members(
        &self,
        project_id: Uuid,
    ) -> Result<Vec<SampleProjectMember>, CatalogError> {
        let rows = sqlx::query(
            "SELECT pm.username, u.display_name, u.auth_source, u.email,
                    pm.permission, pm.added_by, pm.created_at, pm.updated_at
             FROM cc_sample_project_members pm
             JOIN cc_admin_users u ON u.username = pm.username
             WHERE pm.project_id = $1
             ORDER BY pm.created_at ASC, pm.username ASC",
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询样本工程作业人员列表失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| SampleProjectMember {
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

    pub async fn upsert_sample_project_members(
        &self,
        project_id: Uuid,
        owner_username: Option<&str>,
        usernames: &[String],
        permission: &str,
        added_by: &str,
    ) -> Result<Vec<SampleProjectMember>, CatalogError> {
        let canonical_perm =
            SampleProjectPermissionSet::parse_for_storage(permission)?.to_canonical_string();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启样本工程人员更新事务失败: {e}")))?;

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
            .map_err(|e| CatalogError::Internal(format!("校验作业人员账号存在性失败: {e}")))?;
            if exists.is_none() {
                return Err(CatalogError::NotFound(format!(
                    "用户 '{uname}' 不存在或已被停用"
                )));
            }
            sqlx::query(
                "INSERT INTO cc_sample_project_members (project_id, username, permission, added_by, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, NOW(), NOW())
                 ON CONFLICT (project_id, username) DO UPDATE
                   SET permission = EXCLUDED.permission,
                       updated_at = NOW()",
            )
            .bind(project_id)
            .bind(uname)
            .bind(&canonical_perm)
            .bind(added_by)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("保存样本工程作业人员失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交样本工程人员更新事务失败: {e}")))?;
        self.list_sample_project_members(project_id).await
    }

    pub async fn remove_sample_project_member(
        &self,
        project_id: Uuid,
        username: &str,
    ) -> Result<(), CatalogError> {
        let res = sqlx::query(
            "DELETE FROM cc_sample_project_members WHERE project_id = $1 AND username = $2",
        )
        .bind(project_id)
        .bind(username.trim())
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("移除样本工程作业人员失败: {e}")))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::NotFound("该作业人员不在当前样本工程中".into()));
        }
        Ok(())
    }

    async fn resolve_source_inputs(
        &self,
        task_type: &str,
        sources: &[SampleProjectSourceInput],
    ) -> Result<Vec<(Option<String>, ModelDataset, Option<ModelDataset>)>, CatalogError> {
        if sources.is_empty() {
            return Err(CatalogError::InvalidInput(
                "样本工程至少需关联 1 个底图数据集采区".into(),
            ));
        }
        let mut resolved = Vec::with_capacity(sources.len());
        for (idx, s) in sources.iter().enumerate() {
            let ds1 = self
                .get_model_dataset(s.dataset_code_or_id.trim())
                .await?
                .ok_or_else(|| {
                    CatalogError::NotFound(format!(
                        "第 {} 个采区未找到底图数据集: {}",
                        idx + 1,
                        s.dataset_code_or_id
                    ))
                })?;
            let ds2 = if let Some(ref cmp_raw) = s
                .compare_dataset_code_or_id
                .as_ref()
                .map(|x| x.trim())
                .filter(|x| !x.is_empty())
            {
                let found = self.get_model_dataset(cmp_raw).await?.ok_or_else(|| {
                    CatalogError::NotFound(format!(
                        "第 {} 个采区未找到后期对比数据集 (T2): {cmp_raw}",
                        idx + 1
                    ))
                })?;
                if found.dataset_id == ds1.dataset_id {
                    return Err(CatalogError::InvalidInput(
                        "变化检测采区的前期基准数据集 (T1) 与后期监测数据集 (T2) 不能为同一个数据集"
                            .into(),
                    ));
                }
                Some(found)
            } else {
                if task_type == "change_detection" {
                    return Err(CatalogError::InvalidInput(
                        "变化检测任务 (change_detection) 每个采区均需绑定「前期基准数据集 (T1)」与「后期监测数据集 (T2)」"
                            .into(),
                    ));
                }
                None
            };
            let sname = s
                .source_name
                .as_deref()
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(|x| x.chars().take(150).collect::<String>())
                .or_else(|| {
                    if let Some(ref d2) = ds2 {
                        Some(format!("{} → {}", ds1.name, d2.name))
                    } else {
                        Some(ds1.name.clone())
                    }
                });
            resolved.push((sname, ds1, ds2));
        }
        Ok(resolved)
    }

    pub async fn create_sample_project(
        &self,
        input: &CreateSampleProjectInput,
        actor: &str,
    ) -> Result<SampleProject, CatalogError> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(CatalogError::InvalidInput("样本工程名称不能为空".into()));
        }
        let task_type = normalize_sample_task_type(&input.task_type);
        let code = if let Some(raw_code) = input
            .code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let clean: String = raw_code
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c.to_ascii_lowercase()
                    } else {
                        '-'
                    }
                })
                .take(88)
                .collect();
            if clean.trim_matches('-').is_empty() {
                format!("sp-{}-{}", task_type, &Uuid::new_v4().simple().to_string()[..8])
            } else {
                clean.trim_matches('-').to_string()
            }
        } else {
            format!("sp-{}-{}", task_type, &Uuid::new_v4().simple().to_string()[..8])
        };

        let classes = match &input.label_classes {
            Some(c) if !c.is_empty() => validate_and_normalize_label_classes(c)?,
            _ => default_label_classes_for_task_type(task_type),
        };
        let classes_json = serde_json::to_value(&classes)
            .map_err(|e| CatalogError::Internal(format!("序列化类别体系失败: {e}")))?;

        let patch_size = input.default_patch_size.unwrap_or(512).clamp(128, 2048);
        let overlap = if task_type == "classification" {
            input.default_overlap.unwrap_or(0).min(patch_size / 2)
        } else {
            input.default_overlap.unwrap_or(64).min(patch_size / 2)
        };
        let default_grid_cfg = if task_type == "classification" {
            DatasetWorkGridConfig {
                grid_mode: "fixed".into(),
                block_px: patch_size,
                min_block_px: patch_size,
                max_block_px: (patch_size * 4).min(8192),
                target_objects_per_cell: 16,
            }
        } else {
            DatasetWorkGridConfig::default()
        };
        let grid_cfg = input
            .grid_config
            .as_ref()
            .unwrap_or(&default_grid_cfg)
            .sanitized();
        let grid_json = serde_json::to_value(&grid_cfg)
            .map_err(|e| CatalogError::Internal(format!("序列化工程网格配置失败: {e}")))?;
        let target_gsd_m = input
            .target_gsd_m
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.clamp(0.05, 500.0));
        let desc = input
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(1000).collect::<String>());

        let resolved_sources = self.resolve_source_inputs(task_type, &input.sources).await?;

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启创建样本工程事务失败: {e}")))?;

        let proj_id: Uuid = sqlx::query_scalar(
            "INSERT INTO cc_sample_projects (
                code, name, description, task_type, label_classes,
                target_gsd_m, default_patch_size, default_overlap, grid_config,
                is_public, is_frozen, created_by
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, FALSE, $11)
             RETURNING project_id",
        )
        .bind(&code)
        .bind(&name.chars().take(180).collect::<String>())
        .bind(desc)
        .bind(task_type)
        .bind(&classes_json)
        .bind(target_gsd_m)
        .bind(patch_size as i32)
        .bind(overlap as i32)
        .bind(&grid_json)
        .bind(input.is_public)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| {
            if e.to_string().contains("cc_sample_projects_code_unique") {
                CatalogError::Conflict(format!("样本工程编码 '{code}' 已存在，请更换其他编码"))
            } else {
                CatalogError::Internal(format!("创建样本工程记录失败: {e}"))
            }
        })?;

        for (idx, (sname, ds1, ds2)) in resolved_sources.into_iter().enumerate() {
            sqlx::query(
                "INSERT INTO cc_sample_project_sources (
                    project_id, source_name, dataset_id, compare_dataset_id, sort_order
                 ) VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (project_id, dataset_id, COALESCE(compare_dataset_id, '00000000-0000-0000-0000-000000000000'::uuid))
                 DO UPDATE SET source_name = EXCLUDED.source_name, sort_order = EXCLUDED.sort_order",
            )
            .bind(proj_id)
            .bind(sname)
            .bind(ds1.dataset_id)
            .bind(ds2.map(|d| d.dataset_id))
            .bind(idx as i32)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("挂载样本工程采区失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交创建样本工程事务失败: {e}")))?;

        self.get_sample_project(&proj_id.to_string())
            .await?
            .ok_or_else(|| CatalogError::Internal("创建后未能读取样本工程详情".into()))
    }

    pub async fn update_sample_project(
        &self,
        code_or_id: &str,
        input: &UpdateSampleProjectInput,
    ) -> Result<SampleProject, CatalogError> {
        let existing = self
            .get_sample_project(code_or_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {code_or_id}")))?;

        let next_name = match &input.name {
            Some(n) => {
                let t = n.trim();
                if t.is_empty() {
                    return Err(CatalogError::InvalidInput("样本工程名称不能为空".into()));
                }
                t.chars().take(180).collect::<String>()
            }
            None => existing.name.clone(),
        };
        let next_desc = match &input.description {
            Some(d) if d.trim().is_empty() => None,
            Some(d) => Some(d.trim().chars().take(1000).collect::<String>()),
            None => existing.description.clone(),
        };
        let next_task = input
            .task_type
            .as_deref()
            .map(normalize_sample_task_type)
            .unwrap_or(existing.task_type.as_str())
            .to_string();
        let next_classes = match &input.label_classes {
            Some(c) => validate_and_normalize_label_classes(c)?,
            None => existing.label_classes.clone(),
        };
        let classes_json = serde_json::to_value(&next_classes)
            .map_err(|e| CatalogError::Internal(format!("序列化类别字典失败: {e}")))?;
        let next_gsd = match input.target_gsd_m {
            Some(v) if v.is_finite() && v > 0.0 => Some(v.clamp(0.05, 500.0)),
            Some(_) => None,
            None => existing.target_gsd_m,
        };
        let next_patch_size = input
            .default_patch_size
            .unwrap_or(existing.default_patch_size)
            .clamp(128, 2048);
        let next_overlap = input
            .default_overlap
            .unwrap_or(existing.default_overlap)
            .min(next_patch_size / 2);
        let next_grid = input
            .grid_config
            .as_ref()
            .unwrap_or(&existing.grid_config)
            .sanitized();
        let grid_json = serde_json::to_value(&next_grid)
            .map_err(|e| CatalogError::Internal(format!("序列化工程网格配置失败: {e}")))?;
        let next_public = input.is_public.unwrap_or(existing.is_public);
        let next_frozen = input.is_frozen.unwrap_or(existing.is_frozen);

        let resolved_sources = if let Some(ref srcs) = input.sources {
            Some(self.resolve_source_inputs(&next_task, srcs).await?)
        } else {
            None
        };

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启更新样本工程事务失败: {e}")))?;

        sqlx::query(
            "UPDATE cc_sample_projects
             SET name = $2,
                 description = $3,
                 task_type = $4,
                 label_classes = $5,
                 target_gsd_m = $6,
                 default_patch_size = $7,
                 default_overlap = $8,
                 grid_config = $9,
                 is_public = $10,
                 is_frozen = $11,
                 updated_at = NOW()
             WHERE project_id = $1",
        )
        .bind(existing.project_id)
        .bind(&next_name)
        .bind(next_desc)
        .bind(&next_task)
        .bind(&classes_json)
        .bind(next_gsd)
        .bind(next_patch_size as i32)
        .bind(next_overlap as i32)
        .bind(&grid_json)
        .bind(next_public)
        .bind(next_frozen)
        .execute(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新样本工程失败: {e}")))?;

        if input.label_classes.is_some() {
            for cls in &next_classes {
                sqlx::query(
                    "UPDATE cc_dataset_samples
                     SET class_name = $3, class_color = $4
                     WHERE project_id = $1 AND class_id = $2 AND feature_kind = 'ANNOTATION'",
                )
                .bind(existing.project_id)
                .bind(cls.id)
                .bind(&cls.name)
                .bind(&cls.color)
                .execute(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("同步工程样本类别名称与颜色失败: {e}")))?;
            }
        }

        if let Some(srcs) = resolved_sources {
            let mut kept_source_ids = Vec::with_capacity(srcs.len());
            for (idx, (sname, ds1, ds2)) in srcs.into_iter().enumerate() {
                let sid: Uuid = sqlx::query_scalar(
                    "INSERT INTO cc_sample_project_sources (
                        project_id, source_name, dataset_id, compare_dataset_id, sort_order
                     ) VALUES ($1, $2, $3, $4, $5)
                     ON CONFLICT (project_id, dataset_id, COALESCE(compare_dataset_id, '00000000-0000-0000-0000-000000000000'::uuid))
                     DO UPDATE SET source_name = EXCLUDED.source_name, sort_order = EXCLUDED.sort_order
                     RETURNING source_id",
                )
                .bind(existing.project_id)
                .bind(sname)
                .bind(ds1.dataset_id)
                .bind(ds2.map(|d| d.dataset_id))
                .bind(idx as i32)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("更新样本工程采区失败: {e}")))?;
                kept_source_ids.push(sid);
            }
            sqlx::query(
                "DELETE FROM cc_sample_project_sources
                 WHERE project_id = $1 AND NOT (source_id = ANY($2))",
            )
            .bind(existing.project_id)
            .bind(&kept_source_ids)
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("清理已移除的样本工程采区失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交更新样本工程事务失败: {e}")))?;

        self.get_sample_project(&existing.project_id.to_string())
            .await?
            .ok_or_else(|| CatalogError::Internal("更新后未能读取样本工程详情".into()))
    }

    pub async fn delete_sample_project(
        &self,
        code_or_id: &str,
    ) -> Result<SampleProject, CatalogError> {
        let existing = self
            .get_sample_project(code_or_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {code_or_id}")))?;
        sqlx::query("DELETE FROM cc_sample_projects WHERE project_id = $1")
            .bind(existing.project_id)
            .execute(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("删除样本工程失败: {e}")))?;
        Ok(existing)
    }
}

fn map_sample_project_row(row: sqlx::postgres::PgRow) -> Result<SampleProject, CatalogError> {
    let classes_val: Value = row.get("label_classes");
    let task_type: String = row.get("task_type");
    let label_classes: Vec<DatasetLabelClass> = serde_json::from_value(classes_val)
        .ok()
        .filter(|v: &Vec<DatasetLabelClass>| !v.is_empty())
        .unwrap_or_else(|| default_label_classes_for_task_type(&task_type));
    let grid_val: Value = row.get("grid_config");
    let grid_config = if grid_val.as_object().is_some_and(|m| !m.is_empty()) {
        serde_json::from_value::<DatasetWorkGridConfig>(grid_val)
            .unwrap_or_default()
            .sanitized()
    } else {
        DatasetWorkGridConfig::default()
    };
    Ok(SampleProject {
        project_id: row.get("project_id"),
        code: row.get("code"),
        name: row.get("name"),
        description: row.get("description"),
        task_type,
        label_classes,
        target_gsd_m: row.try_get("target_gsd_m").ok().flatten(),
        default_patch_size: row.try_get::<i32, _>("default_patch_size").unwrap_or(512).max(128)
            as u32,
        default_overlap: row.try_get::<i32, _>("default_overlap").unwrap_or(64).max(0) as u32,
        grid_config,
        is_public: row.get("is_public"),
        is_frozen: row.get("is_frozen"),
        created_by: row.get("created_by"),
        sources: Vec::new(),
        total_sample_count: row.try_get("total_sample_count").unwrap_or(0),
        total_cell_count: row.try_get("total_cell_count").unwrap_or(0),
        completed_cell_count: row.try_get("completed_cell_count").unwrap_or(0),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

fn map_dataset_grid_cell_row(
    row: sqlx::postgres::PgRow,
) -> Result<DatasetGridCell, CatalogError> {
    let cb: Vec<f64> = row.get("core_bbox");
    let pb: Vec<f64> = row.get("patch_bbox");
    let core_bbox = if cb.len() >= 4 {
        [cb[0], cb[1], cb[2], cb[3]]
    } else {
        [0.0, 0.0, 0.0, 0.0]
    };
    let patch_bbox = if pb.len() >= 4 {
        [pb[0], pb[1], pb[2], pb[3]]
    } else {
        core_bbox
    };
    Ok(DatasetGridCell {
        cell_id: row.get("cell_id"),
        dataset_id: row.get("dataset_id"),
        project_id: row.try_get("project_id").ok().flatten(),
        source_id: row.try_get("source_id").ok().flatten(),
        dataset_code: row.try_get::<Option<String>, _>("dataset_code").ok().flatten(),
        source_name: row.try_get::<Option<String>, _>("source_name").ok().flatten(),
        class_ids: row.try_get::<Vec<i32>, _>("class_ids").unwrap_or_default(),
        quad_level: row.try_get("quad_level").unwrap_or(0),
        grid_row: row.get("grid_row"),
        grid_col: row.get("grid_col"),
        cell_code: row.get("cell_code"),
        block_px: row.try_get::<i32, _>("block_px").unwrap_or(4096).max(256) as u32,
        core_bbox,
        patch_bbox,
        status: row.get("status"),
        sample_split: row.get("sample_split"),
        assignee: row.get("assignee"),
        assigned_by: row.get("assigned_by"),
        completed_by: row.get("completed_by"),
        completed_at: row.get("completed_at"),
        reviewed_by: row.get("reviewed_by"),
        reviewed_at: row.get("reviewed_at"),
        notes: row.get("notes"),
        estimated_targets: row.try_get("estimated_targets").ok().flatten(),
        annotation_count: row.try_get("annotation_count").ok().unwrap_or(0),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}
