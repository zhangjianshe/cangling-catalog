//! `catalog-tile` — 自有动态栅格预览瓦片引擎与可选 `cangling-tile` 缓存协同层
//!
//! - 完全独立于 `cangling-map`，直接调用 Git 依赖 `cangling-gdal-core` 在进程内 `/vsimem` 渲染瓦片；
//! - 当配置了 `CanglingTileCacheConfig` 时，自动对 `cangling-tile` 执行 Read-Through / Write-Back 缓存。

use std::{io::Cursor, path::PathBuf, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use cangling_gdal_core::{
    BoundingBox, DataSource, GdalEngine, ImageFormat as GdalImageFormat, RasterRenderRequest,
    Resampling,
};
use catalog_core::{CatalogError, hex_encode};
use catalog_geo::xyz_tile_bounds_3857;
use image::ImageFormat as RustImageFormat;
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XyzTileCoord {
    pub z: u32,
    pub x: u32,
    pub y: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputTileFormat {
    Png,
    Jpeg,
    Webp,
}

impl OutputTileFormat {
    pub fn parse_ext(ext: &str) -> Result<Self, CatalogError> {
        match ext
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "png" => Ok(Self::Png),
            "jpg" | "jpeg" => Ok(Self::Jpeg),
            "webp" => Ok(Self::Webp),
            other => Err(CatalogError::InvalidInput(format!(
                "不支持的瓦片图像格式: {other}"
            ))),
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CanglingTileCacheConfig {
    pub base_url: String,
    pub database: String,
    pub auth_token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CatalogTileService {
    http: reqwest::Client,
    remote_cache: Option<CanglingTileCacheConfig>,
}

#[derive(Serialize)]
struct BatchPutPayload<'a> {
    database: &'a str,
    item: &'a str,
    format: &'a str,
    tiles: Vec<BatchTileEntry>,
}

#[derive(Serialize)]
struct BatchTileEntry {
    z: u32,
    x: u32,
    y: u32,
    data: String,
}

impl CatalogTileService {
    pub fn new(remote_cache: Option<CanglingTileCacheConfig>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap_or_default();
        Self { http, remote_cache }
    }

    pub fn remote_cache_enabled(&self) -> bool {
        self.remote_cache.is_some()
    }

    /// 渲染或从 `cangling-tile` 缓存穿透获取单景 XYZ 动态栅格瓦片。
    pub async fn get_or_render_xyz_tile(
        &self,
        item_key_prefix: &str,
        raster_path: PathBuf,
        coord: XyzTileCoord,
        format: OutputTileFormat,
        style_signature: &str,
    ) -> Result<Vec<u8>, CatalogError> {
        let cache_item_key = build_cache_item_key(item_key_prefix, style_signature);
        let XyzTileCoord { z, x, y } = coord;

        // 1. Read-Through: 若配置了 cangling-tile，先尝试命中持久化瓦片缓存
        if let Some(ref cfg) = self.remote_cache {
            let url = format!(
                "{}/tiles/{}/{}/{}/{}/{}.{}",
                cfg.base_url.trim_end_matches('/'),
                cfg.database,
                cache_item_key,
                z,
                x,
                y,
                format.ext()
            );
            match self.http.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(bytes) = resp.bytes().await {
                        return Ok(bytes.to_vec());
                    }
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!("读取 cangling-tile 缓存超时或失败，回退本地实时渲染: {err}");
                }
            }
        }

        // 2. 本地进程内 GDAL `/vsimem` 实时渲染（在 blocking 线程池执行，绝不阻塞 Tokio reactor）
        let bounds = xyz_tile_bounds_3857(z, x, y)?;
        let rendered = tokio::task::spawn_blocking(move || {
            render_window_in_process(raster_path, "EPSG:3857", bounds, 256, 256, format)
        })
        .await
        .map_err(|e| CatalogError::Internal(format!("瓦片渲染线程异常终止: {e}")))??;

        // 3. Write-Back: 异步写回 cangling-tile（仅在配置了写入 Token 时触发）
        if let Some(cfg) = self.remote_cache.clone()
            && let Some(token) = cfg.auth_token.clone().filter(|t| !t.trim().is_empty())
        {
            let http = self.http.clone();
            let payload_bytes = rendered.clone();
            tokio::spawn(async move {
                let url = format!("{}/api/v1/tiles/batch", cfg.base_url.trim_end_matches('/'));
                let body = BatchPutPayload {
                    database: &cfg.database,
                    item: &cache_item_key,
                    format: format.ext(),
                    tiles: vec![BatchTileEntry {
                        z,
                        x,
                        y,
                        data: BASE64.encode(payload_bytes),
                    }],
                };
                if let Err(err) = http.post(&url).bearer_auth(token).json(&body).send().await {
                    tracing::debug!("异步回写 cangling-tile 失败: {err}");
                }
            });
        }

        Ok(rendered)
    }

    /// 按任意目标坐标系与空间包围盒实时裁切渲染（同时服务快视图提取与 AI 模型 Patch 在线采样）。
    pub async fn render_bbox_window(
        &self,
        raster_path: PathBuf,
        target_crs: String,
        bbox: [f64; 4],
        width: u32,
        height: u32,
        format: OutputTileFormat,
    ) -> Result<Vec<u8>, CatalogError> {
        tokio::task::spawn_blocking(move || {
            render_window_in_process(raster_path, &target_crs, bbox, width, height, format)
        })
        .await
        .map_err(|e| CatalogError::Internal(format!("栅格窗口裁切线程异常终止: {e}")))?
    }
}

pub fn render_window_in_process(
    raster_path: PathBuf,
    target_crs: &str,
    bbox: [f64; 4],
    width: u32,
    height: u32,
    format: OutputTileFormat,
) -> Result<Vec<u8>, CatalogError> {
    let gdal_fmt = match format {
        OutputTileFormat::Jpeg => GdalImageFormat::Jpeg,
        OutputTileFormat::Png | OutputTileFormat::Webp => GdalImageFormat::Png,
    };

    let req = RasterRenderRequest {
        source: DataSource {
            path: raster_path,
            layer: None,
            encoding: None,
        },
        target_crs: target_crs.to_string(),
        bbox: BoundingBox {
            min_x: bbox[0],
            min_y: bbox[1],
            max_x: bbox[2],
            max_y: bbox[3],
        },
        width,
        height,
        resampling: Resampling::Bilinear,
        format: gdal_fmt,
        nodata: None,
    };

    let out = GdalEngine
        .render(&req)
        .map_err(|e| CatalogError::Internal(format!("GDAL 进程内渲染失败: {e}")))?;

    if format == OutputTileFormat::Webp {
        let decoded = image::load_from_memory_with_format(&out.bytes, RustImageFormat::Png)
            .map_err(|e| CatalogError::Internal(format!("解码中间 PNG 图像失败: {e}")))?;
        let mut cursor = Cursor::new(Vec::new());
        decoded
            .write_to(&mut cursor, RustImageFormat::WebP)
            .map_err(|e| CatalogError::Internal(format!("编码 WebP 瓦片失败: {e}")))?;
        Ok(cursor.into_inner())
    } else {
        Ok(out.bytes)
    }
}

pub fn build_cache_item_key(item_prefix: &str, style_signature: &str) -> String {
    let sig = style_signature.trim();
    if sig.is_empty() || sig == "default" {
        format!("{item_prefix}_default")
    } else {
        let digest = Sha256::digest(sig.as_bytes());
        let short = &hex_encode(&digest)[..8];
        format!("{item_prefix}_{short}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_cache_item_key_generation() {
        assert_eq!(build_cache_item_key("scene1", "default"), "scene1_default");
        let k1 = build_cache_item_key("scene1", "bands=4,3,2&stretch=auto");
        let k2 = build_cache_item_key("scene1", "bands=4,3,2&stretch=auto");
        assert_eq!(k1, k2);
        assert_eq!(k1.len(), "scene1_".len() + 8);
    }
}
