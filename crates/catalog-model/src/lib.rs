//! `catalog-model` — 面向 AI 模型训练采样与 `cangling-daemon` 多算力推理流水线的数据供给层

use catalog_core::{CatalogError, ImageryAsset};
use catalog_storage::PosixStorage;
use catalog_tile::{CatalogTileService, OutputTileFormat, RasterStyleSpec};
use serde::{Deserialize, Serialize};

/// 与 `cangling-daemon` (`cangling-protocol::RasterSource`) 字段 1:1 严格对齐的推理输入描述。
/// 元数据必须来自入库时 `cangling-gdal-core` 的真实测量结果，绝不猜测 CRS 或分辨率。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DaemonRasterSource {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub bands: u32,
    pub crs: String,
    pub geotransform: [f64; 6],
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelPatchQuery {
    /// `min_x,min_y,max_x,max_y`
    pub bbox: String,
    #[serde(default = "default_crs")]
    pub crs: String,
    #[serde(default = "default_patch_size")]
    pub width: u32,
    #[serde(default = "default_patch_size")]
    pub height: u32,
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default)]
    pub bands: Option<String>,
    #[serde(default)]
    pub stretch: Option<String>,
}

fn default_crs() -> String {
    "EPSG:4326".into()
}

fn default_patch_size() -> u32 {
    512
}

fn default_format() -> String {
    "png".into()
}

impl ModelPatchQuery {
    pub fn parse_bbox(&self) -> Result<[f64; 4], CatalogError> {
        let parts: Vec<&str> = self.bbox.split(',').collect();
        if parts.len() != 4 {
            return Err(CatalogError::InvalidInput(
                "bbox 参数必须为 'min_x,min_y,max_x,max_y' 四段数值".into(),
            ));
        }
        let mut out = [0.0_f64; 4];
        for (idx, raw) in parts.iter().enumerate() {
            out[idx] = raw
                .trim()
                .parse::<f64>()
                .map_err(|_| CatalogError::InvalidInput(format!("bbox 数值非法: {raw}")))?;
        }
        if out[0] >= out[2] || out[1] >= out[3] {
            return Err(CatalogError::InvalidInput(
                "bbox 必须满足 min_x < max_x 且 min_y < max_y".into(),
            ));
        }
        Ok(out)
    }

    pub fn validate_dimensions(&self) -> Result<(u32, u32), CatalogError> {
        if !(16..=4096).contains(&self.width) || !(16..=4096).contains(&self.height) {
            return Err(CatalogError::InvalidInput(format!(
                "模型切片宽高须在 [16, 4096] 像素范围内，收到 {}x{}",
                self.width, self.height
            )));
        }
        Ok((self.width, self.height))
    }
}

/// 从已归档的物理栅格资产导出供 `cangling-daemon`（昇腾/海光/NVIDIA 推理节点）直接挂载的 `DaemonRasterSource`。
pub fn export_daemon_raster_source(
    asset: &ImageryAsset,
    storage: &PosixStorage,
) -> Result<DaemonRasterSource, CatalogError> {
    if !asset.storage_backend.is_managed() {
        return Err(CatalogError::InvalidInput(format!(
            "当前资产位于 {:?}，尚未归档至受管存储（本地目录或内部 S3），无法直接导出给 cangling-daemon",
            asset.storage_backend
        )));
    }
    let meta = asset.raster_meta.as_ref().ok_or_else(|| {
        CatalogError::Conflict(
            "资产缺少实测 raster_meta（width/height/crs/geotransform），禁止猜测推理几何参数"
                .into(),
        )
    })?;
    let resolved_path = storage.resolve_gdal_dataset_path(&asset.href)?;

    Ok(DaemonRasterSource {
        path: resolved_path.to_string_lossy().into_owned(),
        width: meta.width,
        height: meta.height,
        bands: meta.bands,
        crs: meta.crs.clone(),
        geotransform: meta.geotransform,
    })
}

/// 免整景下载，按需在线流式裁切模型训练/推理样本块（Patch / Chip）。
pub async fn extract_model_patch(
    tile_service: &CatalogTileService,
    storage: &PosixStorage,
    asset: &ImageryAsset,
    query: &ModelPatchQuery,
) -> Result<(Vec<u8>, OutputTileFormat), CatalogError> {
    let bbox = query.parse_bbox()?;
    let (w, h) = query.validate_dimensions()?;
    let fmt = OutputTileFormat::parse_ext(&query.format)?;
    let style = RasterStyleSpec::parse(query.bands.as_deref(), query.stretch.as_deref())?;
    let raster_path = storage.resolve_gdal_dataset_path(&asset.href)?;

    let bytes = tile_service
        .render_styled_bbox_window(raster_path, query.crs.clone(), bbox, (w, h), fmt, style)
        .await?;
    Ok((bytes, fmt))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_patch_query_bounds_and_size() {
        let q = ModelPatchQuery {
            bbox: "113.5,34.6,113.8,34.9".into(),
            crs: "EPSG:4326".into(),
            width: 512,
            height: 512,
            format: "webp".into(),
            bands: None,
            stretch: None,
        };
        assert_eq!(q.parse_bbox().unwrap(), [113.5, 34.6, 113.8, 34.9]);
        assert_eq!(q.validate_dimensions().unwrap(), (512, 512));

        let bad = ModelPatchQuery {
            bbox: "114.0,34.6,113.8,34.9".into(),
            crs: "EPSG:4326".into(),
            width: 8192,
            height: 512,
            format: "png".into(),
            bands: None,
            stretch: None,
        };
        assert!(bad.parse_bbox().is_err());
        assert!(bad.validate_dimensions().is_err());
    }
}
