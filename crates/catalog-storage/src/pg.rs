use catalog_core::{
    AvailabilityStatus, CatalogError, CatalogSearchFilter, CatalogSearchHit, Constellation,
    GeometryGranularity, ImageryAsset, ImageryItem, IngestJob, IngestJobStatus, RasterMeta,
    Satellite, SensorType, StorageBackendKind,
};
use catalog_geo::NormalizedFootprint;
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgPool, Postgres, QueryBuilder, Row, postgres::PgPoolOptions};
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

    /// 执行 `migrations/` 下的版本化 SQL 迁移（建表、分区、索引与星座字典初始化）。
    pub async fn migrate(&self) -> Result<(), CatalogError> {
        sqlx::migrate!("../../migrations")
            .run(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("执行数据库迁移失败: {e}")))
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
             FROM constellations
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
                    bands_spec, status
             FROM satellites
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
                 FROM imagery_items i CROSS JOIN target t",
            );
        } else {
            qb.push(
                ", NULL::float8 AS overlap_area_km2, NULL::float8 AS aoi_coverage_pct
                 FROM imagery_items i",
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
                 FROM imagery_items i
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
                 FROM imagery_items i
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
             FROM imagery_assets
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
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启入库事务失败: {e}")))?;

        let existing_id: Option<(Uuid, DateTime<Utc>)> =
            if let Some(ref chash) = item.canonical_hash {
                sqlx::query_as(
                "SELECT id, acquisition_time FROM imagery_items WHERE canonical_hash = $1 LIMIT 1",
            )
            .bind(chash)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("查询同景物理指纹失败: {e}")))?
            } else {
                None
            };

        let (final_id, final_acq_time) = if let Some((eid, eacq)) = existing_id {
            if item.availability_status == AvailabilityStatus::LocalArchive || item.has_quicklook {
                sqlx::query(
                    "UPDATE imagery_items
                     SET availability_status = CASE
                             WHEN $3 = 'LOCAL_ARCHIVE' THEN 'LOCAL_ARCHIVE'
                             ELSE availability_status
                         END,
                         has_quicklook = (has_quicklook OR $4),
                         updated_at = NOW()
                     WHERE id = $1 AND acquisition_time = $2",
                )
                .bind(eid)
                .bind(eacq)
                .bind(item.availability_status.as_db_str())
                .bind(item.has_quicklook)
                .execute(&mut *tx)
                .await
                .map_err(|e| CatalogError::Internal(format!("升级同景归档状态失败: {e}")))?;
            }
            (eid, eacq)
        } else {
            let geojson_str = item.footprint_geojson.to_string();
            let bbox_slice = item.bbox.as_slice();
            sqlx::query(
                "INSERT INTO imagery_items (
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
            .map_err(|e| CatalogError::Internal(format!("写入 imagery_items 失败: {e}")))?;
            (item.id, item.acquisition_time)
        };

        for a in assets {
            let rm_json = a
                .raster_meta
                .as_ref()
                .and_then(|rm| serde_json::to_value(rm).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            sqlx::query(
                "INSERT INTO imagery_assets (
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
                    extra_metadata = EXCLUDED.extra_metadata",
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
            .map_err(|e| CatalogError::Internal(format!("幂等更新 imagery_assets 失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交入库事务失败: {e}")))?;

        Ok(final_id)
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
            "SELECT item_id FROM imagery_assets WHERE LOWER(checksum_sha256) = $1 LIMIT 1",
        )
        .bind(normalized)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("按 SHA-256 查重失败: {e}")))
    }

    pub async fn create_ingest_job(&self, job: &IngestJob) -> Result<(), CatalogError> {
        sqlx::query(
            "INSERT INTO ingest_jobs (
                job_id, source_kind, source_ref, file_name, expected_bytes,
                received_bytes, expected_sha256, staging_path, status,
                target_item_id, error_message, lease_expires_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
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
        .bind(job.lease_expires_at)
        .execute(&self.pool)
        .await
        .map(|_| ())
        .map_err(|e| CatalogError::Internal(format!("创建 ingest_jobs 记录失败: {e}")))
    }

    pub async fn get_ingest_job(&self, job_id: Uuid) -> Result<Option<IngestJob>, CatalogError> {
        let row = sqlx::query(
            "SELECT job_id, source_kind, source_ref, file_name, expected_bytes,
                    received_bytes, expected_sha256, staging_path, status,
                    target_item_id, error_message, lease_expires_at, created_at, updated_at
             FROM ingest_jobs
             WHERE job_id = $1",
        )
        .bind(job_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询 ingest_jobs 失败: {e}")))?;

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
                lease_expires_at: r.get("lease_expires_at"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
        })
        .transpose()
    }

    pub async fn update_ingest_job_offset(
        &self,
        job_id: Uuid,
        received_bytes: i64,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE ingest_jobs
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

    pub async fn update_ingest_job_status(
        &self,
        job_id: Uuid,
        status: IngestJobStatus,
        target_item_id: Option<Uuid>,
        error_message: Option<&str>,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE ingest_jobs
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
                FROM imagery_items i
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
