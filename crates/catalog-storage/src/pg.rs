use catalog_core::{
    AvailabilityStatus, CatalogError, CatalogSearchFilter, CatalogSearchHit, Constellation,
    CreateModelDatasetRequest, GeometryGranularity, ImageryAsset, ImageryItem, ImageryOffering,
    IngestJob, IngestJobStatus, ModelDataset, ModelDatasetManifest, ModelDatasetManifestItem,
    RasterMeta, Satellite, SensorType, StorageBackendKind, hex_encode,
};
use catalog_geo::NormalizedFootprint;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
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

    /// 幂等写入或更新外部渠道/商业编目映射（`UNIQUE (vendor_code, vendor_scene_id)`）。
    pub async fn upsert_offering(
        &self,
        offering: &ImageryOffering,
        vendor_raw: Option<&Value>,
    ) -> Result<Uuid, CatalogError> {
        let offering_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO imagery_offerings (
                offering_id, item_id, vendor_code, vendor_scene_id, vendor_catalog_raw,
                min_order_area_km2, min_order_width_km, unit_price_per_km2,
                currency, delivery_sla_hours, is_orderable, last_synced_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, NOW())
             ON CONFLICT (vendor_code, vendor_scene_id) DO UPDATE SET
                item_id = EXCLUDED.item_id,
                vendor_catalog_raw = COALESCE(EXCLUDED.vendor_catalog_raw, imagery_offerings.vendor_catalog_raw),
                unit_price_per_km2 = COALESCE(EXCLUDED.unit_price_per_km2, imagery_offerings.unit_price_per_km2),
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
        .map_err(|e| CatalogError::Internal(format!("写入渠道编目映射 imagery_offerings 失败: {e}")))?;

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
             FROM imagery_offerings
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
                    extra_metadata = EXCLUDED.extra_metadata
                WHERE imagery_assets.storage_backend NOT IN ('POSIX_SHARED', 'S3_INTERNAL')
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
            .map_err(|e| CatalogError::Internal(format!("幂等更新 imagery_assets 失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交入库事务失败: {e}")))?;

        Ok(final_id)
    }

    /// 将已存在的 `REMOTE_CATALOG` 编目条目原地升级为 `LOCAL_ARCHIVE`（保留原 `id`、`canonical_hash` 与 `imagery_offerings` 渠道记录）。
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
            "UPDATE imagery_items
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
        .map_err(|e| CatalogError::Internal(format!("原地升级 imagery_items 为 LOCAL_ARCHIVE 失败: {e}")))?;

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
                "INSERT INTO imagery_assets (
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
            "UPDATE imagery_items
             SET has_quicklook = TRUE, updated_at = NOW()
             WHERE id = $1 AND acquisition_time = $2",
        )
        .bind(item_id)
        .bind(item_acq_time)
        .execute(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("更新 has_quicklook 标记失败: {e}")))?;

        sqlx::query(
            "INSERT INTO imagery_assets (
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

    pub async fn list_recent_ingest_jobs(
        &self,
        limit: u32,
    ) -> Result<Vec<IngestJob>, CatalogError> {
        let clamped = i64::from(limit.clamp(1, 200));
        let rows = sqlx::query(
            "SELECT job_id, source_kind, source_ref, file_name, expected_bytes,
                    received_bytes, expected_sha256, staging_path, status,
                    target_item_id, error_message, lease_expires_at, created_at, updated_at
             FROM ingest_jobs
             ORDER BY created_at DESC
             LIMIT $1",
        )
        .bind(clamped)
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
                    lease_expires_at: r.get("lease_expires_at"),
                    created_at: r.get("created_at"),
                    updated_at: r.get("updated_at"),
                })
            })
            .collect()
    }

    /// 挂载或更新单景影像的衍生解译资产（如 `cangling-daemon` 推理产出的建筑物/耕地无损 PNG 掩膜或矢量成果）。
    pub async fn upsert_derived_asset(&self, asset: &ImageryAsset) -> Result<(), CatalogError> {
        let rm_json = asset
            .raster_meta
            .as_ref()
            .and_then(|rm| serde_json::to_value(rm).ok())
            .unwrap_or_else(|| json!({}));
        sqlx::query(
            "INSERT INTO imagery_assets (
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
            sqlx::query_scalar("SELECT dataset_id FROM model_datasets WHERE code = $1")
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
                "INSERT INTO model_datasets (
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
                "INSERT INTO model_datasets (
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
        .map_err(|e| CatalogError::Internal(format!("写入 model_datasets 失败: {e}")))?;

        for (item_id, acq_time) in &resolved_items {
            // 若该景下已有 derived_mask / labels 资产，自动关联为 label_asset_id
            let label_asset_id: Option<Uuid> = sqlx::query_scalar(
                "SELECT asset_id FROM imagery_assets
                 WHERE item_id = $1 AND (asset_role = 'labels' OR asset_key = 'derived_mask')
                 ORDER BY created_at DESC LIMIT 1",
            )
            .bind(item_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("查询关联标注资产失败: {e}")))?;

            sqlx::query(
                "INSERT INTO model_dataset_items (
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
            .map_err(|e| CatalogError::Internal(format!("写入 model_dataset_items 失败: {e}")))?;
        }

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交数据集事务失败: {e}")))?;

        if req.freeze {
            self.freeze_model_dataset(code).await
        } else {
            self.get_model_dataset(code)
                .await?
                .ok_or_else(|| CatalogError::Internal("创建后未能读取数据集".into()))
        }
    }

    pub async fn list_model_datasets(&self) -> Result<Vec<ModelDataset>, CatalogError> {
        let rows = sqlx::query(
            "SELECT dataset_id, code, name, task_type,
                    CASE WHEN aoi_geom IS NOT NULL THEN ST_AsGeoJSON(aoi_geom)::jsonb ELSE NULL END AS aoi_geojson,
                    filter_criteria, patch_spec, item_count, is_frozen, manifest_sha256, created_at
             FROM model_datasets
             ORDER BY created_at DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询模型数据集列表失败: {e}")))?;

        Ok(rows.into_iter().map(map_model_dataset_row).collect())
    }

    pub async fn get_model_dataset(
        &self,
        code_or_id: &str,
    ) -> Result<Option<ModelDataset>, CatalogError> {
        let row = if let Ok(uuid) = Uuid::parse_str(code_or_id) {
            sqlx::query(
                "SELECT dataset_id, code, name, task_type,
                        CASE WHEN aoi_geom IS NOT NULL THEN ST_AsGeoJSON(aoi_geom)::jsonb ELSE NULL END AS aoi_geojson,
                        filter_criteria, patch_spec, item_count, is_frozen, manifest_sha256, created_at
                 FROM model_datasets
                 WHERE dataset_id = $1",
            )
            .bind(uuid)
            .fetch_optional(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT dataset_id, code, name, task_type,
                        CASE WHEN aoi_geom IS NOT NULL THEN ST_AsGeoJSON(aoi_geom)::jsonb ELSE NULL END AS aoi_geojson,
                        filter_criteria, patch_spec, item_count, is_frozen, manifest_sha256, created_at
                 FROM model_datasets
                 WHERE code = $1",
            )
            .bind(code_or_id.trim())
            .fetch_optional(&self.pool)
            .await
        }
        .map_err(|e| CatalogError::Internal(format!("查询模型数据集详情失败: {e}")))?;

        Ok(row.map(map_model_dataset_row))
    }

    /// 冻结模型数据集并计算确定性 `manifest_sha256` 指纹，保障训练与评测 100% 可复现。
    pub async fn freeze_model_dataset(
        &self,
        code_or_id: &str,
    ) -> Result<ModelDataset, CatalogError> {
        let manifest = self.get_model_dataset_manifest(code_or_id).await?;
        sqlx::query(
            "UPDATE model_datasets
             SET is_frozen = TRUE, manifest_sha256 = $2
             WHERE dataset_id = $1",
        )
        .bind(manifest.dataset_id)
        .bind(&manifest.manifest_sha256)
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("冻结模型数据集失败: {e}")))?;

        self.get_model_dataset(&manifest.dataset_id.to_string())
            .await?
            .ok_or_else(|| CatalogError::NotFound("冻结后未找到数据集".into()))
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
                di.item_id, di.role,
                i.stac_id, i.satellite_id, i.acquisition_time,
                i.gsd::float8 AS gsd, i.bbox
             FROM model_dataset_items di
             JOIN imagery_items i ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
             WHERE di.dataset_id = $1
             ORDER BY i.acquisition_time ASC, di.item_id ASC",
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
            let data_sha = data_asset.and_then(|a| a.checksum_sha256.clone());
            let label_sha = label_asset.and_then(|a| a.checksum_sha256.clone());

            digest_hasher.update(b"\n");
            digest_hasher.update(item_id.as_bytes());
            digest_hasher.update(role.as_bytes());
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

        let computed_sha = ds
            .manifest_sha256
            .clone()
            .unwrap_or_else(|| hex_encode(&digest_hasher.finalize()));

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

    /// 查询版本化模型数据集的整体空间外接矩形 `[west, south, east, north]`（供前端地图镶嵌预览一键飞行定位）。
    pub async fn get_dataset_mosaic_extent(
        &self,
        code_or_id: &str,
    ) -> Result<(ModelDataset, Option<[f64; 4]>), CatalogError> {
        let ds = self
            .get_model_dataset(code_or_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到模型数据集: {code_or_id}")))?;

        let row = sqlx::query(
            "SELECT
                MIN(i.bbox[1]) AS min_lon,
                MIN(i.bbox[2]) AS min_lat,
                MAX(i.bbox[3]) AS max_lon,
                MAX(i.bbox[4]) AS max_lat
             FROM model_dataset_items di
             JOIN imagery_items i ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
             WHERE di.dataset_id = $1 AND i.is_visible = TRUE",
        )
        .bind(ds.dataset_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询数据集空间外接矩形失败: {e}")))?;

        let min_lon: Option<f64> = row.get("min_lon");
        let min_lat: Option<f64> = row.get("min_lat");
        let max_lon: Option<f64> = row.get("max_lon");
        let max_lat: Option<f64> = row.get("max_lat");
        let bbox = match (min_lon, min_lat, max_lon, max_lat) {
            (Some(w), Some(s), Some(e), Some(n)) => Some([w, s, e, n]),
            _ => None,
        };
        Ok((ds, bbox))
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
             FROM model_dataset_items di
             JOIN imagery_items i
               ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
             CROSS JOIN tile_env te
             JOIN LATERAL (
                SELECT ia.href
                FROM imagery_assets ia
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
             ORDER BY i.cloud_cover ASC NULLS LAST, i.acquisition_time DESC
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

        let rev8 = match ds.manifest_sha256 {
            Some(ref sha) if sha.len() >= 8 => sha[..8].to_string(),
            _ => hex_encode(&rev_hasher.finalize())[..8].to_string(),
        };
        let cache_prefix = format!("ds_{}_{rev8}", ds.dataset_id.simple());
        Ok((cache_prefix, hrefs))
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

    // ---------------- Web 控制台管理员账户与会话持久化 ----------------

    pub async fn get_admin_password_hash(
        &self,
        username: &str,
    ) -> Result<Option<String>, CatalogError> {
        sqlx::query_scalar::<_, String>("SELECT password_hash FROM admin_users WHERE username = $1")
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
            "INSERT INTO admin_users (username, password_hash, updated_at)
             VALUES ($1, $2, NOW())
             ON CONFLICT (username) DO UPDATE SET
                 password_hash = EXCLUDED.password_hash,
                 updated_at = NOW()",
        )
        .bind(username)
        .bind(password_hash)
        .execute(&mut *tx)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入管理员密码哈希失败: {e}")))?;

        sqlx::query("DELETE FROM admin_sessions WHERE username = $1")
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
        let _ = sqlx::query("DELETE FROM admin_sessions WHERE expires_at <= NOW()")
            .execute(&self.pool)
            .await;

        sqlx::query(
            "INSERT INTO admin_sessions (token, username, expires_at, last_seen_at)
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

    pub async fn validate_and_touch_admin_session(
        &self,
        token: &str,
        new_expires_at: DateTime<Utc>,
    ) -> Result<Option<String>, CatalogError> {
        let username = sqlx::query_scalar::<_, String>(
            "UPDATE admin_sessions
             SET last_seen_at = NOW(), expires_at = $2
             WHERE token = $1 AND expires_at > NOW()
             RETURNING username",
        )
        .bind(token)
        .bind(new_expires_at)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("校验管理员会话失败: {e}")))?;

        if username.is_none() {
            let _ =
                sqlx::query("DELETE FROM admin_sessions WHERE token = $1 AND expires_at <= NOW()")
                    .bind(token)
                    .execute(&self.pool)
                    .await;
        }
        Ok(username)
    }

    pub async fn delete_admin_session(&self, token: &str) -> Result<(), CatalogError> {
        sqlx::query("DELETE FROM admin_sessions WHERE token = $1")
            .bind(token)
            .execute(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("注销管理员会话失败: {e}")))?;
        Ok(())
    }

    pub async fn get_system_setting_bool(&self, key: &str) -> Result<Option<bool>, CatalogError> {
        let val: Option<Value> = sqlx::query_scalar(
            "SELECT setting_value FROM catalog_system_settings WHERE setting_key = $1",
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
        sqlx::query(
            "INSERT INTO catalog_system_settings (setting_key, setting_value, updated_at)
             VALUES ($1, $2, NOW())
             ON CONFLICT (setting_key) DO UPDATE
               SET setting_value = EXCLUDED.setting_value,
                   updated_at = NOW()",
        )
        .bind(key)
        .bind(serde_json::json!({ "enabled": enabled }))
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
    }
}
