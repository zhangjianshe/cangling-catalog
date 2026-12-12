//! `catalog-ingest` — 本地归档影像探查、空间红线清洗、快视图提取与厂商编目接入适配层

use std::path::PathBuf;

use cangling_gdal_core::{DataSource, DatasetInfo, DatasetKind, GdalEngine};
use catalog_core::{
    AvailabilityStatus, CatalogError, GeometryGranularity, ImageryItem, SensorType,
    compute_canonical_hash,
};
use catalog_geo::NormalizedFootprint;
use catalog_tile::{OutputTileFormat, render_window_in_process};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestSceneMetadata {
    pub stac_id: String,
    pub satellite_id: String,
    pub constellation: String,
    pub sensor_type: SensorType,
    pub acquisition_time: DateTime<Utc>,
    pub gsd: f64,
    pub cloud_cover: Option<f64>,
    pub off_nadir: Option<f64>,
    pub product_level: Option<String>,
    /// WGS84 GeoJSON Polygon / MultiPolygon
    pub footprint_geojson: Value,
    pub properties: Value,
    pub availability_status: AvailabilityStatus,
}

/// 使用 `cangling-gdal-core` 进程内探查本地栅格数据集的原生坐标系与包络框。
pub async fn inspect_local_raster(path: PathBuf) -> Result<DatasetInfo, CatalogError> {
    tokio::task::spawn_blocking(move || {
        GdalEngine
            .inspect(
                &DataSource {
                    path,
                    layer: None,
                    encoding: None,
                },
                DatasetKind::Raster,
            )
            .map_err(|e| CatalogError::InvalidInput(format!("GDAL 数据集探查失败: {e}")))
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("探查线程异常退出: {e}")))?
}

/// 从本地栅格文件生成标准化 WebP 快视图（最长边有界缩放，内存 `/vsimem` 直出）。
pub async fn generate_webp_quicklook(
    raster_path: PathBuf,
    wgs84_bbox: [f64; 4],
    max_side_px: u32,
) -> Result<Vec<u8>, CatalogError> {
    let span_x = (wgs84_bbox[2] - wgs84_bbox[0]).abs().max(1e-6);
    let span_y = (wgs84_bbox[3] - wgs84_bbox[1]).abs().max(1e-6);
    let max_side = max_side_px.clamp(128, 2048);
    let (width, height) = if span_x >= span_y {
        let h = ((max_side as f64) * (span_y / span_x)).round() as u32;
        (max_side, h.max(64))
    } else {
        let w = ((max_side as f64) * (span_x / span_y)).round() as u32;
        (w.max(64), max_side)
    };

    tokio::task::spawn_blocking(move || {
        render_window_in_process(
            raster_path,
            "EPSG:4326",
            wgs84_bbox,
            width,
            height,
            OutputTileFormat::Webp,
        )
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("生成快视图线程异常退出: {e}")))?
}

/// 对输入元数据进行空间红线清洗（反子午线切分、坐标校验、椭球面积计算、同景指纹生成）并构造标准 `ImageryItem`。
pub fn normalize_scene_to_item(meta: IngestSceneMetadata) -> Result<ImageryItem, CatalogError> {
    if meta.gsd <= 0.0 || !meta.gsd.is_finite() {
        return Err(CatalogError::InvalidInput(format!(
            "分辨率 GSD 必须大于 0，实际收到: {}",
            meta.gsd
        )));
    }
    if let Some(cc) = meta.cloud_cover
        && !(0.0..=100.0).contains(&cc)
    {
        return Err(CatalogError::InvalidInput(format!(
            "云量必须在 [0, 100] 区间内，实际收到: {cc}"
        )));
    }

    let norm_fp = NormalizedFootprint::from_geojson(&meta.footprint_geojson)?;
    let [center_lon, center_lat] = norm_fp.center_lon_lat();
    let canonical_hash = compute_canonical_hash(
        &meta.satellite_id,
        meta.acquisition_time,
        center_lon,
        center_lat,
    );

    let now = Utc::now();
    let props = if meta.properties.is_object() {
        meta.properties
    } else {
        json!({})
    };

    Ok(ImageryItem {
        id: Uuid::new_v4(),
        stac_id: meta.stac_id.trim().to_string(),
        canonical_hash: Some(canonical_hash),
        satellite_id: meta.satellite_id.trim().to_ascii_uppercase(),
        constellation: meta.constellation.trim().to_ascii_uppercase(),
        sensor_type: meta.sensor_type,
        parent_strip_id: None,
        geometry_granularity: GeometryGranularity::Scene,
        product_level: meta.product_level,
        acquisition_time: meta.acquisition_time,
        start_datetime: None,
        end_datetime: None,
        footprint_geojson: norm_fp.to_geojson(),
        bbox: norm_fp.bbox,
        area_km2: norm_fp.area_km2,
        gsd: meta.gsd,
        cloud_cover: if meta.sensor_type == SensorType::Sar {
            None
        } else {
            meta.cloud_cover
        },
        off_nadir: meta.off_nadir,
        sun_elevation: None,
        incidence_angle: None,
        properties: props,
        availability_status: meta.availability_status,
        has_quicklook: false,
        is_visible: true,
        created_at: now,
        updated_at: now,
    })
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn sar_scene_clears_cloud_cover_and_splits_antimeridian() {
        let meta = IngestSceneMetadata {
            stac_id: "CAPELLA_10_TEST_001".into(),
            satellite_id: "capella-10".into(),
            constellation: "capella".into(),
            sensor_type: SensorType::Sar,
            acquisition_time: Utc.with_ymd_and_hms(2026, 8, 1, 12, 0, 0).unwrap(),
            gsd: 0.5,
            cloud_cover: Some(12.0),
            off_nadir: None,
            product_level: Some("GEC".into()),
            footprint_geojson: json!({
                "type": "Polygon",
                "coordinates": [[[179.8, 20.0], [-179.8, 20.0], [-179.8, 20.4], [179.8, 20.4], [179.8, 20.0]]]
            }),
            properties: json!({"sar:frequency_band": "X", "sar:polarizations": ["HH"]}),
            availability_status: AvailabilityStatus::RemoteCatalog,
        };

        let item = normalize_scene_to_item(meta).unwrap();
        assert_eq!(item.satellite_id, "CAPELLA-10");
        assert_eq!(item.cloud_cover, None);
        assert_eq!(item.footprint_geojson["type"], "MultiPolygon");
        assert_eq!(
            item.footprint_geojson["coordinates"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }
}
