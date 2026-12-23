//! `catalog-tile` — 自有 16-bit 多光谱动态波段重组拉伸、多景数据集动态镶嵌与 `cangling-tile` 缓存协同引擎
//!
//! - 完全独立于 `cangling-map`，100% 遵循 `unsafe_code = "deny"` 安全 Rust 约束；
//! - 支持 8-bit / 16-bit / Float32 多光谱遥感影像任意波段组合（真彩色、近红外假彩色 `4,1,2`、单波段灰度）、
//!   实时光谱指数伪彩（`ndvi:4,1`、`ndwi:2,4`）、整景分位数无缝辐射拉伸（`auto`、`s2`、`minmax`）
//!   以及面向版本化模型数据集的多景按云量/时相优先级实时透明合成镶嵌；
//! - 配置 `CanglingTileCacheConfig` 后自动对 `cangling-tile` 执行确定性样式键 Read-Through / Write-Back 缓存。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use catalog_core::{CatalogError, hex_encode};
use catalog_geo::xyz_tile_bounds_3857;
use gdal::{
    Dataset, DriverManager, GeoTransformEx as _,
    raster::{Buffer, ColorInterpretation, GdalDataType, RasterCreationOptions, ResampleAlg},
    spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef},
    vsi::{get_vsi_mem_file_bytes_owned, unlink_mem_file},
};
use serde::Serialize;
use sha2::{Digest, Sha256};

type PercentileMap = HashMap<(PathBuf, usize), [f32; 2]>;
static NEXT_VSI_SEQ: AtomicU64 = AtomicU64::new(1);
static BAND_PERCENTILE_CACHE: OnceLock<RwLock<PercentileMap>> = OnceLock::new();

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpectralIndexKind {
    /// 归一化植被指数 `(NIR - Red) / (NIR + Red)`
    Ndvi,
    /// 归一化水体指数 `(Green - NIR) / (Green + NIR)`
    Ndwi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BandSelection {
    /// 自动选取默认可视波段（>=3 波段取 `1,2,3`，单波段灰度扩展）
    #[default]
    AutoRgb,
    /// 显式 1-based 三通道波段组合（如 `[4, 1, 2]` 标准假彩色，或 `[4, 4, 4]` 单波段灰度）
    Rgb([usize; 3]),
    /// 实时归一化差值光谱指数伪彩渲染 `(pos - neg) / (pos + neg)`
    SpectralIndex {
        kind: SpectralIndexKind,
        pos_band: usize,
        neg_band: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum StretchMode {
    /// 智能默认：8-bit `UInt8` 保持原值直出；16-bit / Float 自动启用整景 2%–98% 分位数无缝拉伸
    #[default]
    Default,
    /// 强制整景 2%–98% 分位数线性+微伽马拉伸（跨相邻瓦片零接缝）
    AutoPercentile,
    /// Sentinel-2 L2A 地表反射率物理量拉伸 (`100..3000`, `gamma=1.18`，跨不同景镶嵌色彩完全一致)
    Sentinel2Reflectance,
    /// 自定义线性区间与伽马拉伸 `minmax:min,max[,gamma]`
    MinMax { min: f32, max: f32, gamma: f32 },
    /// 不做拉伸，直接按 `0..255` 截断
    None,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RasterStyleSpec {
    pub bands: BandSelection,
    pub stretch: StretchMode,
}

impl RasterStyleSpec {
    pub fn parse(bands_raw: Option<&str>, stretch_raw: Option<&str>) -> Result<Self, CatalogError> {
        let bands = match bands_raw.map(str::trim).filter(|s| !s.is_empty()) {
            None => BandSelection::AutoRgb,
            Some(s) => parse_band_selection(s)?,
        };
        let stretch = match stretch_raw.map(str::trim).filter(|s| !s.is_empty()) {
            None => StretchMode::Default,
            Some(s) => parse_stretch_mode(s)?,
        };
        Ok(Self { bands, stretch })
    }

    pub fn is_default(&self) -> bool {
        matches!(self.bands, BandSelection::AutoRgb) && matches!(self.stretch, StretchMode::Default)
    }

    /// 生成确定性样式签名，供 `cangling-tile` 构建缓存图层键。
    pub fn canonical_signature(&self) -> String {
        if self.is_default() {
            return "default".to_string();
        }
        let b_part = match self.bands {
            BandSelection::AutoRgb => "auto".to_string(),
            BandSelection::Rgb([r, g, b]) => format!("{r},{g},{b}"),
            BandSelection::SpectralIndex {
                kind,
                pos_band,
                neg_band,
            } => {
                let k = match kind {
                    SpectralIndexKind::Ndvi => "ndvi",
                    SpectralIndexKind::Ndwi => "ndwi",
                };
                format!("{k}:{pos_band},{neg_band}")
            }
        };
        let s_part = match self.stretch {
            StretchMode::Default => "default".to_string(),
            StretchMode::AutoPercentile => "auto".to_string(),
            StretchMode::Sentinel2Reflectance => "s2".to_string(),
            StretchMode::MinMax { min, max, gamma } => {
                format!("minmax:{min:.2},{max:.2},{gamma:.2}")
            }
            StretchMode::None => "none".to_string(),
        };
        format!("bands={b_part}&stretch={s_part}")
    }
}

fn parse_band_selection(raw: &str) -> Result<BandSelection, CatalogError> {
    let lower = raw.to_ascii_lowercase();
    if lower == "auto" || lower == "default" {
        return Ok(BandSelection::AutoRgb);
    }
    if let Some(rest) = lower.strip_prefix("ndvi") {
        let (pos, neg) = parse_index_pair(rest, 4, 1)?;
        return Ok(BandSelection::SpectralIndex {
            kind: SpectralIndexKind::Ndvi,
            pos_band: pos,
            neg_band: neg,
        });
    }
    if let Some(rest) = lower.strip_prefix("ndwi") {
        let (pos, neg) = parse_index_pair(rest, 2, 4)?;
        return Ok(BandSelection::SpectralIndex {
            kind: SpectralIndexKind::Ndwi,
            pos_band: pos,
            neg_band: neg,
        });
    }

    let nums: Vec<usize> = raw
        .split(',')
        .map(|p| {
            p.trim()
                .parse::<usize>()
                .ok()
                .filter(|v| *v >= 1 && *v <= 64)
                .ok_or_else(|| {
                    CatalogError::InvalidInput(format!("非法波段编号 '{p}'（须为 1..=64 正整数）"))
                })
        })
        .collect::<Result<Vec<_>, _>>()?;

    match nums.as_slice() {
        [b] => Ok(BandSelection::Rgb([*b, *b, *b])),
        [b1, b2] => Ok(BandSelection::Rgb([*b1, *b2, *b1])),
        [r, g, b] => Ok(BandSelection::Rgb([*r, *g, *b])),
        _ => Err(CatalogError::InvalidInput(
            "bands 参数须为 1~3 个波段号（如 '4,1,2' 或 '4'）或光谱指数（'ndvi:4,1' / 'ndwi:2,4'）"
                .into(),
        )),
    }
}

fn parse_index_pair(
    rest: &str,
    default_pos: usize,
    default_neg: usize,
) -> Result<(usize, usize), CatalogError> {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return Ok((default_pos, default_neg));
    }
    let body = trimmed.strip_prefix(':').ok_or_else(|| {
        CatalogError::InvalidInput("光谱指数格式应为 'ndvi:4,1' 或 'ndwi:2,4'".into())
    })?;
    let parts: Vec<&str> = body.split(',').collect();
    if parts.len() != 2 {
        return Err(CatalogError::InvalidInput(
            "光谱指数须指定两个波段号，如 'ndvi:4,1'".into(),
        ));
    }
    let pos = parts[0]
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|v| *v >= 1 && *v <= 64)
        .ok_or_else(|| CatalogError::InvalidInput("指数分子波段号非法".into()))?;
    let neg = parts[1]
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|v| *v >= 1 && *v <= 64)
        .ok_or_else(|| CatalogError::InvalidInput("指数分母波段号非法".into()))?;
    Ok((pos, neg))
}

fn parse_stretch_mode(raw: &str) -> Result<StretchMode, CatalogError> {
    let lower = raw.to_ascii_lowercase();
    match lower.as_str() {
        "default" => Ok(StretchMode::Default),
        "auto" | "percentile" => Ok(StretchMode::AutoPercentile),
        "s2" | "sentinel2" => Ok(StretchMode::Sentinel2Reflectance),
        "none" | "raw" => Ok(StretchMode::None),
        _ => {
            if let Some(body) = lower.strip_prefix("minmax:") {
                let parts: Vec<f32> = body
                    .split(',')
                    .map(|p| {
                        p.trim()
                            .parse::<f32>()
                            .ok()
                            .filter(|v| v.is_finite())
                            .ok_or_else(|| {
                                CatalogError::InvalidInput(format!("minmax 拉伸数值非法: {p}"))
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                match parts.as_slice() {
                    [min, max] if *max > *min => Ok(StretchMode::MinMax {
                        min: *min,
                        max: *max,
                        gamma: 1.0,
                    }),
                    [min, max, gamma] if *max > *min && *gamma > 0.1 && *gamma <= 4.0 => {
                        Ok(StretchMode::MinMax {
                            min: *min,
                            max: *max,
                            gamma: *gamma,
                        })
                    }
                    _ => Err(CatalogError::InvalidInput(
                        "minmax 格式须为 'minmax:min,max[,gamma]' 且满足 min < max".into(),
                    )),
                }
            } else {
                Err(CatalogError::InvalidInput(format!(
                    "不支持的 stretch 模式 '{raw}'（可选: auto | s2 | minmax:min,max | none）"
                )))
            }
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
    earth_http: reqwest::Client,
    remote_cache: Arc<RwLock<Option<CanglingTileCacheConfig>>>,
    earth_disk_cache_enabled: Arc<AtomicBool>,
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
        let earth_http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .user_agent("cangling-catalog/0.1 (EarthTileCache; +https://agri.cangling.cn)")
            .build()
            .unwrap_or_default();
        Self {
            http,
            earth_http,
            remote_cache: Arc::new(RwLock::new(remote_cache)),
            earth_disk_cache_enabled: Arc::new(AtomicBool::new(true)),
        }
    }

    pub fn remote_cache_snapshot(&self) -> Option<CanglingTileCacheConfig> {
        self.remote_cache.read().ok().and_then(|g| g.clone())
    }

    pub fn set_remote_cache(&self, next: Option<CanglingTileCacheConfig>) {
        if let Ok(mut guard) = self.remote_cache.write() {
            *guard = next;
        }
    }

    pub fn earth_disk_cache_enabled(&self) -> bool {
        self.earth_disk_cache_enabled.load(Ordering::Relaxed)
    }

    pub fn set_earth_disk_cache_enabled(&self, enabled: bool) {
        self.earth_disk_cache_enabled
            .store(enabled, Ordering::Relaxed);
    }

    /// 探测远程 `cangling-tile` 服务连通性（依次尝试 `/health` 与根路径，返回 HTTP 状态与耗时毫秒数）。
    pub async fn probe_remote_cache_service(
        &self,
        base_url: &str,
        database: &str,
        auth_token: Option<&str>,
    ) -> Result<(u16, u64), CatalogError> {
        let base = base_url.trim().trim_end_matches('/');
        if base.is_empty() || !(base.starts_with("http://") || base.starts_with("https://")) {
            return Err(CatalogError::InvalidInput(
                "cangling-tile 服务地址须以 http:// 或 https:// 开头".into(),
            ));
        }
        let start = std::time::Instant::now();
        let health_url = format!("{base}/health");
        let mut req = self.http.get(&health_url);
        if let Some(tok) = auth_token.map(str::trim).filter(|s| !s.is_empty()) {
            req = req.bearer_auth(tok);
        }
        match req.send().await {
            Ok(resp) if resp.status().as_u16() != 404 => {
                let code = resp.status().as_u16();
                let ms = start.elapsed().as_millis() as u64;
                if code >= 500 {
                    return Err(CatalogError::Internal(format!(
                        "cangling-tile 服务返回异常状态 HTTP {code}"
                    )));
                }
                Ok((code, ms))
            }
            Ok(_) => {
                // 回退探测瓦片只读路径（404 亦说明 HTTP 服务本身在线可达）
                let probe_tile = format!(
                    "{base}/tiles/{}/__probe__/0/0/0.webp",
                    if database.trim().is_empty() {
                        "catalog"
                    } else {
                        database.trim()
                    }
                );
                let resp2 = self.http.get(&probe_tile).send().await.map_err(|e| {
                    CatalogError::Internal(format!("连接 cangling-tile 服务失败 ({base}): {e}"))
                })?;
                let code = resp2.status().as_u16();
                let ms = start.elapsed().as_millis() as u64;
                if code >= 500 {
                    return Err(CatalogError::Internal(format!(
                        "cangling-tile 服务返回异常状态 HTTP {code}"
                    )));
                }
                Ok((code, ms))
            }
            Err(e) => Err(CatalogError::Internal(format!(
                "连接 cangling-tile 服务失败 ({base}): {e}"
            ))),
        }
    }

    /// 针对内嵌苍灵三维地球的全球底图、高程 DEM、地名与行政区瓦片提供服务端本地磁盘 Read-Through 持久化缓存。
    /// 严格白名单限制仅允许 `https://agri.cangling.cn:22002/` 与 `https://tile.openstreetmap.org/`，彻底杜绝 SSRF。
    pub async fn get_or_fetch_earth_resource(
        &self,
        data_root: &Path,
        upstream_url: &str,
    ) -> Result<(Vec<u8>, bool), CatalogError> {
        let url = upstream_url.trim();
        let allowed = url.starts_with("https://agri.cangling.cn:22002/")
            || url.starts_with("https://tile.openstreetmap.org/");
        if !allowed
            || url.len() > 512
            || url.contains("..")
            || url.contains('@')
            || url.chars().any(char::is_whitespace)
        {
            return Err(CatalogError::InvalidInput(
                "仅允许缓存苍灵三维地球官方底图与高程服务域名资源".into(),
            ));
        }

        let use_disk_cache = self.earth_disk_cache_enabled();
        let sha = hex_encode(&Sha256::digest(url.as_bytes()));
        let bucket_dir = data_root.join("earth_cache").join(&sha[..2]);
        let cache_file = bucket_dir.join(format!("{sha}.bin"));

        if use_disk_cache
            && let Ok(bytes) = tokio::fs::read(&cache_file).await
            && !bytes.is_empty()
        {
            return Ok((bytes, true));
        }

        let resp = self.earth_http.get(url).send().await.map_err(|e| {
            CatalogError::Internal(format!("拉取三维地球上游瓦片失败 ({url}): {e}"))
        })?;
        let status = resp.status();
        if status.as_u16() == 404 {
            return Err(CatalogError::NotFound(format!("上游地球瓦片不存在: {url}")));
        }
        if !status.is_success() {
            return Err(CatalogError::Internal(format!(
                "上游地球瓦片返回 HTTP {}: {url}",
                status.as_u16()
            )));
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| CatalogError::Internal(format!("读取三维地球上游瓦片响应体失败: {e}")))?;
        if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
            return Err(CatalogError::InvalidInput(
                "三维地球上游瓦片体积异常，拒绝写入缓存".into(),
            ));
        }
        let vec = bytes.to_vec();

        if use_disk_cache && tokio::fs::create_dir_all(&bucket_dir).await.is_ok() {
            let seq = NEXT_VSI_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp_path = bucket_dir.join(format!(".{sha}.{}.{seq}.tmp", std::process::id()));
            if tokio::fs::write(&tmp_path, &vec).await.is_ok() {
                let _ = tokio::fs::rename(&tmp_path, &cache_file).await;
            }
        }

        Ok((vec, false))
    }

    pub fn remote_cache_enabled(&self) -> bool {
        self.remote_cache_snapshot().is_some()
    }

    /// 渲染或从 `cangling-tile` 缓存穿透获取单景 XYZ 动态栅格瓦片（支持 16-bit 多光谱波段重组与拉伸）。
    pub async fn get_or_render_styled_xyz_tile(
        &self,
        item_key_prefix: &str,
        raster_path: PathBuf,
        coord: XyzTileCoord,
        format: OutputTileFormat,
        style: RasterStyleSpec,
    ) -> Result<Vec<u8>, CatalogError> {
        self.get_or_render_mosaic_xyz_tile(item_key_prefix, vec![raster_path], coord, format, style)
            .await
    }

    /// 兼容默认样式的快捷调用入口。
    pub async fn get_or_render_xyz_tile(
        &self,
        item_key_prefix: &str,
        raster_path: PathBuf,
        coord: XyzTileCoord,
        format: OutputTileFormat,
        style_signature: &str,
    ) -> Result<Vec<u8>, CatalogError> {
        let style = if style_signature.is_empty() || style_signature == "default" {
            RasterStyleSpec::default()
        } else {
            let mut bands = None;
            let mut stretch = None;
            for kv in style_signature.split('&') {
                if let Some((k, v)) = kv.split_once('=') {
                    match k {
                        "bands" => bands = Some(v),
                        "stretch" => stretch = Some(v),
                        _ => {}
                    }
                }
            }
            RasterStyleSpec::parse(bands, stretch)?
        };
        self.get_or_render_styled_xyz_tile(item_key_prefix, raster_path, coord, format, style)
            .await
    }

    /// 渲染或从 `cangling-tile` 缓存穿透获取多景数据集动态镶嵌 XYZ 瓦片。
    /// `ordered_raster_paths` 按优先级从高到低排列（云量最低 / 时相最新在最前），透明无数据区自动向下穿透补齐。
    pub async fn get_or_render_mosaic_xyz_tile(
        &self,
        cache_prefix: &str,
        ordered_raster_paths: Vec<PathBuf>,
        coord: XyzTileCoord,
        format: OutputTileFormat,
        style: RasterStyleSpec,
    ) -> Result<Vec<u8>, CatalogError> {
        let style_sig = style.canonical_signature();
        let cache_item_key = build_cache_item_key(cache_prefix, &style_sig);
        let XyzTileCoord { z, x, y } = coord;
        let bounds = xyz_tile_bounds_3857(z, x, y)?;

        if ordered_raster_paths.is_empty() {
            if let Some(cached) = try_get_cached_empty_tile_256(format) {
                return Ok(cached);
            }
            return tokio::task::spawn_blocking(move || empty_tile_256(format))
                .await
                .map_err(|e| CatalogError::Internal(format!("空瓦片编码线程异常终止: {e}")))?;
        }

        // 1. Read-Through: 尝试命中 cangling-tile 持久化缓存
        let remote_cfg = self.remote_cache_snapshot();
        if let Some(ref cfg) = remote_cfg {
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

        // 2. 进程内安全 Rust + GDAL 实时重投影、拉伸与多景透明镶嵌合成
        let rendered = tokio::task::spawn_blocking(move || {
            render_mosaic_window_in_process(
                &ordered_raster_paths,
                "EPSG:3857",
                bounds,
                256,
                256,
                format,
                &style,
            )
        })
        .await
        .map_err(|e| CatalogError::Internal(format!("瓦片渲染线程异常终止: {e}")))??;

        // 3. Write-Back: 异步写回 cangling-tile（仅当有实际栅格源参与且配置了写入 Token 时）
        if let Some(cfg) = remote_cfg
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

    /// 按任意目标坐标系、空间包围盒与波段拉伸参数实时裁切渲染（服务快视图、Keeper 地球贴图与 AI 模型 Patch 采样）。
    pub async fn render_styled_bbox_window(
        &self,
        raster_path: PathBuf,
        target_crs: String,
        bbox: [f64; 4],
        dims: (u32, u32),
        format: OutputTileFormat,
        style: RasterStyleSpec,
    ) -> Result<Vec<u8>, CatalogError> {
        let (width, height) = dims;
        tokio::task::spawn_blocking(move || {
            render_mosaic_window_in_process(
                &[raster_path],
                &target_crs,
                bbox,
                width,
                height,
                format,
                &style,
            )
        })
        .await
        .map_err(|e| CatalogError::Internal(format!("栅格窗口裁切线程异常终止: {e}")))?
    }

    pub async fn render_bbox_window(
        &self,
        raster_path: PathBuf,
        target_crs: String,
        bbox: [f64; 4],
        width: u32,
        height: u32,
        format: OutputTileFormat,
    ) -> Result<Vec<u8>, CatalogError> {
        self.render_styled_bbox_window(
            raster_path,
            target_crs,
            bbox,
            (width, height),
            format,
            RasterStyleSpec::default(),
        )
        .await
    }
}

/// 兼容单景默认样式渲染入口（16-bit 多光谱自动按整景 2%–98% 分位数无缝拉伸）。
pub fn render_window_in_process(
    raster_path: PathBuf,
    target_crs: &str,
    bbox: [f64; 4],
    width: u32,
    height: u32,
    format: OutputTileFormat,
) -> Result<Vec<u8>, CatalogError> {
    render_mosaic_window_in_process(
        &[raster_path],
        target_crs,
        bbox,
        width,
        height,
        format,
        &RasterStyleSpec::default(),
    )
}

/// 对有序多景（或单景）栅格执行进程内安全重投影、16-bit 辐射拉伸/光谱指数伪彩计算与透明通道叠加合成。
pub fn render_mosaic_window_in_process(
    ordered_paths: &[PathBuf],
    target_crs: &str,
    bbox: [f64; 4],
    width: u32,
    height: u32,
    format: OutputTileFormat,
    style: &RasterStyleSpec,
) -> Result<Vec<u8>, CatalogError> {
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(CatalogError::InvalidInput(format!(
            "渲染目标尺寸超出安全范围 (1..=4096): {width}x{height}"
        )));
    }
    let total_px = (width as usize) * (height as usize);
    let mut rgba_canvas = vec![0_u8; total_px * 4];
    let mut filled_px = 0_usize;

    let dst_srs = parse_spatial_ref(target_crs)?;

    for path in ordered_paths {
        if filled_px >= total_px {
            break;
        }
        let newly_filled = composite_single_scene_onto_canvas(
            path,
            &dst_srs,
            bbox,
            width as usize,
            height as usize,
            style,
            &mut rgba_canvas,
        )?;
        filled_px += newly_filled;
    }

    if filled_px == 0 && width == 256 && height == 256 {
        return empty_tile_256(format);
    }

    encode_rgba_via_gdal(&rgba_canvas, width as usize, height as usize, format)
}

fn empty_tile_256_slot(format: OutputTileFormat) -> &'static std::sync::OnceLock<Vec<u8>> {
    static EMPTY_WEBP: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    static EMPTY_PNG: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    static EMPTY_JPEG: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    match format {
        OutputTileFormat::Webp => &EMPTY_WEBP,
        OutputTileFormat::Png => &EMPTY_PNG,
        OutputTileFormat::Jpeg => &EMPTY_JPEG,
    }
}

fn try_get_cached_empty_tile_256(format: OutputTileFormat) -> Option<Vec<u8>> {
    empty_tile_256_slot(format).get().cloned()
}

fn empty_tile_256(format: OutputTileFormat) -> Result<Vec<u8>, CatalogError> {
    let slot = empty_tile_256_slot(format);
    if let Some(cached) = slot.get() {
        return Ok(cached.clone());
    }
    let zeros = vec![0_u8; 256 * 256 * 4];
    let encoded = encode_rgba_via_gdal(&zeros, 256, 256, format)?;
    let _ = slot.set(encoded.clone());
    Ok(encoded)
}

fn parse_spatial_ref(crs_def: &str) -> Result<SpatialRef, CatalogError> {
    let trimmed = crs_def.trim();
    let mut srs = if let Some(code_str) = trimmed
        .strip_prefix("EPSG:")
        .or_else(|| trimmed.strip_prefix("epsg:"))
        && let Ok(code) = code_str.parse::<u32>()
    {
        SpatialRef::from_epsg(code)
    } else {
        SpatialRef::from_definition(trimmed)
    }
    .map_err(|e| CatalogError::InvalidInput(format!("无法解析目标空间参考系 '{trimmed}': {e}")))?;
    srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    Ok(srs)
}

struct LoadedBandWindow {
    buf: Vec<f32>,
    nodata: Option<f64>,
    is_uint8: bool,
    stretch_range: [f32; 2],
    gamma: f32,
}

fn composite_single_scene_onto_canvas(
    path: &Path,
    dst_srs: &SpatialRef,
    bbox: [f64; 4],
    out_w: usize,
    out_h: usize,
    style: &RasterStyleSpec,
    rgba_canvas: &mut [u8],
) -> Result<usize, CatalogError> {
    let ds = Dataset::open(path).map_err(|e| {
        CatalogError::Internal(format!("打开栅格资产 {} 失败: {e}", path.display()))
    })?;
    let (src_w, src_h) = ds.raster_size();
    let total_bands = ds.raster_count();
    if src_w == 0 || src_h == 0 || total_bands == 0 {
        return Ok(0);
    }

    let src_gt = ds
        .geo_transform()
        .map_err(|e| CatalogError::Internal(format!("读取栅格仿射变换失败: {e}")))?;
    let inv_gt = src_gt
        .invert()
        .map_err(|e| CatalogError::Internal(format!("求逆栅格仿射变换失败: {e}")))?;

    let mut src_srs = ds
        .spatial_ref()
        .map_err(|e| CatalogError::Internal(format!("读取栅格 CRS 失败: {e}")))?;
    src_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);

    let ct = CoordTransform::new(dst_srs, &src_srs)
        .map_err(|e| CatalogError::Internal(format!("初始化坐标重投影转换器失败: {e}")))?;

    // 1. 构建稀疏控制网格（步长 16px，256x256 瓦片仅需 17x17=289 个点重投影，亚毫米级双线性精度）
    const GRID_STEP: usize = 16;
    let gx_nodes = out_w.div_ceil(GRID_STEP) + 1;
    let gy_nodes = out_h.div_ceil(GRID_STEP) + 1;
    let node_count = gx_nodes * gy_nodes;

    let mut xs = Vec::with_capacity(node_count);
    let mut ys = Vec::with_capacity(node_count);
    let span_x = bbox[2] - bbox[0];
    let span_y = bbox[3] - bbox[1];

    for gy in 0..gy_nodes {
        let py = (gy * GRID_STEP).min(out_h) as f64;
        // 地图画布顶行对应 max_y (北)，底行对应 min_y (南)
        let ty = bbox[3] - (py / (out_h as f64)) * span_y;
        for gx in 0..gx_nodes {
            let px = (gx * GRID_STEP).min(out_w) as f64;
            let tx = bbox[0] + (px / (out_w as f64)) * span_x;
            xs.push(tx);
            ys.push(ty);
        }
    }
    let mut zs = vec![0.0_f64; node_count];
    if ct.transform_coords(&mut xs, &mut ys, &mut zs).is_err() {
        return Ok(0);
    }

    let mut grid_cols = vec![f64::NAN; node_count];
    let mut grid_rows = vec![f64::NAN; node_count];
    let mut min_col = f64::INFINITY;
    let mut max_col = f64::NEG_INFINITY;
    let mut min_row = f64::INFINITY;
    let mut max_row = f64::NEG_INFINITY;

    for i in 0..node_count {
        if xs[i].is_finite() && ys[i].is_finite() {
            let (col, row) = inv_gt.apply(xs[i], ys[i]);
            if col.is_finite() && row.is_finite() {
                grid_cols[i] = col;
                grid_rows[i] = row;
                min_col = min_col.min(col);
                max_col = max_col.max(col);
                min_row = min_row.min(row);
                max_row = max_row.max(row);
            }
        }
    }

    // 快速空间不相交剔除（0 磁盘 I/O）
    if !min_col.is_finite()
        || max_col <= 0.0
        || min_col >= (src_w as f64)
        || max_row <= 0.0
        || min_row >= (src_h as f64)
    {
        return Ok(0);
    }

    // 2. 检测源数据集是否自带 Alpha 透明通道，并解析所需读取的波段列表
    let alpha_band_idx = (1..=total_bands).find(|&b| {
        ds.rasterband(b)
            .map(|rb| rb.color_interpretation() == ColorInterpretation::AlphaBand)
            .unwrap_or(false)
    });
    let usable_color_bands = match alpha_band_idx {
        Some(ab) if ab == total_bands => total_bands.saturating_sub(1).max(1),
        _ => total_bands,
    };

    let mut tagged_r = None;
    let mut tagged_g = None;
    let mut tagged_b = None;
    for b in 1..=usable_color_bands {
        if let Ok(rb) = ds.rasterband(b) {
            match rb.color_interpretation() {
                ColorInterpretation::RedBand if tagged_r.is_none() => tagged_r = Some(b),
                ColorInterpretation::GreenBand if tagged_g.is_none() => tagged_g = Some(b),
                ColorInterpretation::BlueBand if tagged_b.is_none() => tagged_b = Some(b),
                _ => {}
            }
        }
    }
    let detected_rgb = match (tagged_r, tagged_g, tagged_b) {
        (Some(r), Some(g), Some(b)) => Some([r, g, b]),
        _ => None,
    };

    let resolved_plan =
        resolve_band_plan(&style.bands, usable_color_bands, total_bands, detected_rgb)?;
    let required_bands = resolved_plan.unique_bands();

    // 3. 自动匹配最优 COG 金字塔层级（Overview），大幅降低小比例尺浏览读取量
    let full_span_x = (max_col.min(src_w as f64) - min_col.max(0.0)).max(1.0);
    let full_span_y = (max_row.min(src_h as f64) - min_row.max(0.0)).max(1.0);
    let target_decimation = (full_span_x / (out_w as f64)).min(full_span_y / (out_h as f64));

    let band1 = ds
        .rasterband(required_bands[0])
        .map_err(|e| CatalogError::Internal(format!("读取主波段失败: {e}")))?;
    let ov_count = band1.overview_count().unwrap_or(0).max(0) as usize;
    let mut chosen_ov: Option<usize> = None;
    let mut chosen_factor = 1.0_f64;
    let mut level_w = src_w;
    let mut level_h = src_h;

    if target_decimation > 1.8 && ov_count > 0 {
        for idx in 0..ov_count {
            if let Ok(ov) = band1.overview(idx) {
                let (ow, oh) = ov.size();
                if ow > 0 && oh > 0 {
                    let factor = ((src_w as f64) / (ow as f64)).min((src_h as f64) / (oh as f64));
                    if factor <= target_decimation * 1.15 && factor > chosen_factor {
                        chosen_factor = factor;
                        chosen_ov = Some(idx);
                        level_w = ow;
                        level_h = oh;
                    }
                }
            }
        }
    }

    let scale_x = (level_w as f64) / (src_w as f64);
    let scale_y = (level_h as f64) / (src_h as f64);

    let win_x0 = ((min_col * scale_x).floor() as isize - 2).clamp(0, (level_w as isize) - 1);
    let win_y0 = ((min_row * scale_y).floor() as isize - 2).clamp(0, (level_h as isize) - 1);
    let win_x1 = ((max_col * scale_x).ceil() as isize + 2).clamp(win_x0 + 1, level_w as isize);
    let win_y1 = ((max_row * scale_y).ceil() as isize + 2).clamp(win_y0 + 1, level_h as isize);
    let win_w = (win_x1 - win_x0) as usize;
    let win_h = (win_y1 - win_y0) as usize;

    // 4. 仅读取命中窗口的必要波段，并计算/命中整景无缝拉伸区间
    let mut loaded_map: HashMap<usize, LoadedBandWindow> =
        HashMap::with_capacity(required_bands.len());
    for &b_idx in &required_bands {
        let rb = ds
            .rasterband(b_idx)
            .map_err(|e| CatalogError::Internal(format!("读取波段 {b_idx} 失败: {e}")))?;
        let is_uint8 = rb.band_type() == GdalDataType::UInt8;
        let nodata = rb.no_data_value();

        let buf = if let Some(ov_idx) = chosen_ov
            && let Ok(ov_band) = rb.overview(ov_idx)
            && ov_band.size() == (level_w, level_h)
        {
            ov_band
                .read_as::<f32>((win_x0, win_y0), (win_w, win_h), (win_w, win_h), None)
                .map_err(|e| CatalogError::Internal(format!("读取金字塔波段窗口失败: {e}")))?
                .into_shape_and_vec()
                .1
        } else {
            // 若该波段无同尺寸金字塔则由 GDAL 直接从原分辨率重采样至同一窗口尺寸
            let fx0 = ((win_x0 as f64) / scale_x).floor() as isize;
            let fy0 = ((win_y0 as f64) / scale_y).floor() as isize;
            let fx1 = (((win_x1 as f64) / scale_x).ceil() as isize).clamp(fx0 + 1, src_w as isize);
            let fy1 = (((win_y1 as f64) / scale_y).ceil() as isize).clamp(fy0 + 1, src_h as isize);
            rb.read_as::<f32>(
                (fx0.max(0), fy0.max(0)),
                ((fx1 - fx0.max(0)) as usize, (fy1 - fy0.max(0)) as usize),
                (win_w, win_h),
                None,
            )
            .map_err(|e| CatalogError::Internal(format!("读取原始波段窗口失败: {e}")))?
            .into_shape_and_vec()
            .1
        };

        let (stretch_range, gamma) =
            resolve_band_stretch(&ds, path, b_idx, is_uint8, style.stretch)?;
        loaded_map.insert(
            b_idx,
            LoadedBandWindow {
                buf,
                nodata,
                is_uint8,
                stretch_range,
                gamma,
            },
        );
    }

    let alpha_buf: Option<Vec<u8>> = if let Some(ab_idx) = alpha_band_idx {
        if let Ok(ab) = ds.rasterband(ab_idx) {
            if let Some(ov_idx) = chosen_ov
                && let Ok(ov_ab) = ab.overview(ov_idx)
                && ov_ab.size() == (level_w, level_h)
            {
                ov_ab
                    .read_as::<u8>((win_x0, win_y0), (win_w, win_h), (win_w, win_h), None)
                    .ok()
                    .map(|b| b.into_shape_and_vec().1)
            } else {
                // 无同尺寸金字塔时直接从原分辨率按最邻近重采样到同一窗口（云掩膜等离散 Alpha 不可插值）
                let fx0 = ((win_x0 as f64) / scale_x).floor() as isize;
                let fy0 = ((win_y0 as f64) / scale_y).floor() as isize;
                let fx1 =
                    (((win_x1 as f64) / scale_x).ceil() as isize).clamp(fx0 + 1, src_w as isize);
                let fy1 =
                    (((win_y1 as f64) / scale_y).ceil() as isize).clamp(fy0 + 1, src_h as isize);
                ab.read_as::<u8>(
                    (fx0.max(0), fy0.max(0)),
                    ((fx1 - fx0.max(0)) as usize, (fy1 - fy0.max(0)) as usize),
                    (win_w, win_h),
                    Some(ResampleAlg::NearestNeighbour),
                )
                .ok()
                .map(|b| b.into_shape_and_vec().1)
            }
        } else {
            None
        }
    } else {
        None
    };

    // 5. 逐像素重投影采样、无黑边双线性插值、辐射拉伸与透明合成
    let mut newly_filled = 0_usize;
    let src_wf = src_w as f64;
    let src_hf = src_h as f64;

    for py in 0..out_h {
        let cy = py / GRID_STEP;
        let y_start = cy * GRID_STEP;
        let y_end = ((cy + 1) * GRID_STEP).min(out_h);
        let ty = if y_end > y_start {
            ((py as f64 + 0.5) - (y_start as f64)) / ((y_end - y_start) as f64)
        } else {
            0.0
        };

        for px in 0..out_w {
            let dst_off = (py * out_w + px) * 4;
            if rgba_canvas[dst_off + 3] != 0 {
                // 更高优先级的低云量/新时相景已填充该像素
                continue;
            }

            let cx = px / GRID_STEP;
            let x_start = cx * GRID_STEP;
            let x_end = ((cx + 1) * GRID_STEP).min(out_w);
            let tx = if x_end > x_start {
                ((px as f64 + 0.5) - (x_start as f64)) / ((x_end - x_start) as f64)
            } else {
                0.0
            };

            let i00 = cy * gx_nodes + cx;
            let i10 = i00 + 1;
            let i01 = (cy + 1) * gx_nodes + cx;
            let i11 = i01 + 1;

            let full_col = bilerp(
                grid_cols[i00],
                grid_cols[i10],
                grid_cols[i01],
                grid_cols[i11],
                tx,
                ty,
            );
            let full_row = bilerp(
                grid_rows[i00],
                grid_rows[i10],
                grid_rows[i01],
                grid_rows[i11],
                tx,
                ty,
            );

            if !full_col.is_finite()
                || !full_row.is_finite()
                || full_col < 0.0
                || full_col >= src_wf
                || full_row < 0.0
                || full_row >= src_hf
            {
                continue;
            }

            let local_x = full_col * scale_x - (win_x0 as f64) - 0.5;
            let local_y = full_row * scale_y - (win_y0 as f64) - 0.5;

            if let Some(ref abuf) = alpha_buf {
                let ix = (local_x.round() as isize).clamp(0, (win_w as isize) - 1) as usize;
                let iy = (local_y.round() as isize).clamp(0, (win_h as isize) - 1) as usize;
                if abuf[iy * win_w + ix] == 0 {
                    continue;
                }
            }

            match resolved_plan {
                ResolvedBandPlan::Rgb([b_r, b_g, b_b]) => {
                    let Some(v_r) = sample_window_valid(
                        loaded_map.get(&b_r).unwrap(),
                        win_w,
                        win_h,
                        local_x,
                        local_y,
                    ) else {
                        continue;
                    };
                    let Some(v_g) = sample_window_valid(
                        loaded_map.get(&b_g).unwrap(),
                        win_w,
                        win_h,
                        local_x,
                        local_y,
                    ) else {
                        continue;
                    };
                    let Some(v_b) = sample_window_valid(
                        loaded_map.get(&b_b).unwrap(),
                        win_w,
                        win_h,
                        local_x,
                        local_y,
                    ) else {
                        continue;
                    };

                    // 对 16-bit 多光谱条带，若未显式写 NoData 标签但三通道全为 0（卫星条带外黑边填充），自动置为透明
                    let lw_r = loaded_map.get(&b_r).unwrap();
                    if !lw_r.is_uint8 && v_r == 0.0 && v_g == 0.0 && v_b == 0.0 {
                        continue;
                    }

                    let lw_g = loaded_map.get(&b_g).unwrap();
                    let lw_b = loaded_map.get(&b_b).unwrap();
                    rgba_canvas[dst_off] =
                        apply_stretch(v_r, lw_r.stretch_range, lw_r.gamma, lw_r.is_uint8);
                    rgba_canvas[dst_off + 1] =
                        apply_stretch(v_g, lw_g.stretch_range, lw_g.gamma, lw_g.is_uint8);
                    rgba_canvas[dst_off + 2] =
                        apply_stretch(v_b, lw_b.stretch_range, lw_b.gamma, lw_b.is_uint8);
                    rgba_canvas[dst_off + 3] = 255;
                    newly_filled += 1;
                }
                ResolvedBandPlan::Index {
                    kind,
                    pos_band,
                    neg_band,
                } => {
                    let lw_pos = loaded_map.get(&pos_band).unwrap();
                    let lw_neg = loaded_map.get(&neg_band).unwrap();
                    let Some(vp) = sample_window_valid(lw_pos, win_w, win_h, local_x, local_y)
                    else {
                        continue;
                    };
                    let Some(vn) = sample_window_valid(lw_neg, win_w, win_h, local_x, local_y)
                    else {
                        continue;
                    };
                    if !lw_pos.is_uint8 && vp == 0.0 && vn == 0.0 {
                        continue;
                    }
                    let denom = vp + vn;
                    if denom.abs() < 1e-6 {
                        continue;
                    }
                    let idx_val = ((vp - vn) / denom).clamp(-1.0, 1.0);
                    let [r, g, b] = match kind {
                        SpectralIndexKind::Ndvi => colormap_ndvi(idx_val),
                        SpectralIndexKind::Ndwi => colormap_ndwi(idx_val),
                    };
                    rgba_canvas[dst_off] = r;
                    rgba_canvas[dst_off + 1] = g;
                    rgba_canvas[dst_off + 2] = b;
                    rgba_canvas[dst_off + 3] = 255;
                    newly_filled += 1;
                }
            }
        }
    }

    Ok(newly_filled)
}

#[derive(Debug, Clone, Copy)]
enum ResolvedBandPlan {
    Rgb([usize; 3]),
    Index {
        kind: SpectralIndexKind,
        pos_band: usize,
        neg_band: usize,
    },
}

impl ResolvedBandPlan {
    fn unique_bands(self) -> Vec<usize> {
        let mut out = Vec::with_capacity(3);
        match self {
            Self::Rgb(arr) => {
                for b in arr {
                    if !out.contains(&b) {
                        out.push(b);
                    }
                }
            }
            Self::Index {
                pos_band, neg_band, ..
            } => {
                out.push(pos_band);
                if neg_band != pos_band {
                    out.push(neg_band);
                }
            }
        }
        out
    }
}

fn resolve_band_plan(
    sel: &BandSelection,
    usable_color_bands: usize,
    total_bands: usize,
    detected_rgb: Option<[usize; 3]>,
) -> Result<ResolvedBandPlan, CatalogError> {
    match *sel {
        BandSelection::AutoRgb => {
            if let Some(rgb) = detected_rgb {
                return Ok(ResolvedBandPlan::Rgb(rgb));
            }
            let plan = match usable_color_bands {
                0 | 1 => [1, 1, 1],
                2 => [1, 2, 1],
                _ => [1, 2, 3],
            };
            Ok(ResolvedBandPlan::Rgb(plan))
        }
        BandSelection::Rgb([r, g, b]) => {
            for idx in [r, g, b] {
                if idx < 1 || idx > total_bands {
                    return Err(CatalogError::InvalidInput(format!(
                        "请求的波段号 {idx} 超出该影像实际总波段数 ({total_bands})"
                    )));
                }
            }
            Ok(ResolvedBandPlan::Rgb([r, g, b]))
        }
        BandSelection::SpectralIndex {
            kind,
            pos_band,
            neg_band,
        } => {
            for idx in [pos_band, neg_band] {
                if idx < 1 || idx > total_bands {
                    return Err(CatalogError::InvalidInput(format!(
                        "光谱指数请求的波段号 {idx} 超出该影像实际总波段数 ({total_bands})"
                    )));
                }
            }
            Ok(ResolvedBandPlan::Index {
                kind,
                pos_band,
                neg_band,
            })
        }
    }
}

fn resolve_band_stretch(
    ds: &Dataset,
    path: &Path,
    band_idx: usize,
    is_uint8: bool,
    mode: StretchMode,
) -> Result<([f32; 2], f32), CatalogError> {
    match mode {
        StretchMode::None => Ok(([0.0, 255.0], 1.0)),
        StretchMode::Default if is_uint8 => Ok(([0.0, 255.0], 1.0)),
        StretchMode::Default | StretchMode::AutoPercentile => {
            let range = get_or_compute_scene_percentiles(ds, path, band_idx, is_uint8)?;
            let gamma = if is_uint8 { 1.0 } else { 1.12 };
            Ok((range, gamma))
        }
        StretchMode::Sentinel2Reflectance => Ok(([100.0, 3000.0], 1.18)),
        StretchMode::MinMax { min, max, gamma } => Ok(([min, max], gamma)),
    }
}

/// 从 COG 最顶层概览图（Overview）快速统计并缓存整景 2%–98% 分位数区间，确保跨瓦片零色差接缝。
fn get_or_compute_scene_percentiles(
    ds: &Dataset,
    path: &Path,
    band_idx: usize,
    is_uint8: bool,
) -> Result<[f32; 2], CatalogError> {
    let cache = BAND_PERCENTILE_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    let key = (path.to_path_buf(), band_idx);
    if let Ok(guard) = cache.read()
        && let Some(&cached) = guard.get(&key)
    {
        return Ok(cached);
    }

    let rb = ds.rasterband(band_idx).map_err(|e| {
        CatalogError::Internal(format!("统计分位数时读取波段 {band_idx} 失败: {e}"))
    })?;
    let nodata = rb.no_data_value();
    let ov_count = rb.overview_count().unwrap_or(0).max(0) as usize;

    let samples: Vec<f32> = if ov_count > 0
        && let Ok(coarsest) = rb.overview(ov_count - 1)
    {
        let (ow, oh) = coarsest.size();
        let sw = ow.clamp(1, 256);
        let sh = oh.clamp(1, 256);
        coarsest
            .read_as::<f32>((0, 0), (ow, oh), (sw, sh), None)
            .map_err(|e| CatalogError::Internal(format!("读取概览图分位数样本失败: {e}")))?
            .into_shape_and_vec()
            .1
    } else {
        let (bw, bh) = rb.size();
        let sw = bw.clamp(1, 256);
        let sh = bh.clamp(1, 256);
        rb.read_as::<f32>((0, 0), (bw, bh), (sw, sh), None)
            .map_err(|e| CatalogError::Internal(format!("采样波段分位数失败: {e}")))?
            .into_shape_and_vec()
            .1
    };

    let mut valid: Vec<f32> = samples
        .into_iter()
        .filter(|v| {
            if !v.is_finite() {
                return false;
            }
            if let Some(nd) = nodata
                && ((*v as f64) - nd).abs() < 1e-5
            {
                return false;
            }
            if !is_uint8 && *v <= 0.0 {
                return false;
            }
            true
        })
        .collect();

    let range = if valid.is_empty() {
        if is_uint8 {
            [0.0, 255.0]
        } else {
            [0.0, 3000.0]
        }
    } else {
        valid.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let len = valid.len();
        let low = valid[(len * 2) / 100];
        let high = valid[((len * 98) / 100).min(len - 1)];
        if high > low + 1e-4 {
            [low, high]
        } else {
            let min_v = valid[0];
            let max_v = valid[len - 1];
            if max_v > min_v + 1e-4 {
                [min_v, max_v]
            } else {
                [min_v, min_v + 1.0]
            }
        }
    };

    if let Ok(mut guard) = cache.write() {
        if guard.len() >= 4096 {
            guard.clear();
        }
        guard.insert(key, range);
    }

    Ok(range)
}

#[inline]
fn bilerp(v00: f64, v10: f64, v01: f64, v11: f64, tx: f64, ty: f64) -> f64 {
    let top = v00 + (v10 - v00) * tx;
    let bot = v01 + (v11 - v01) * tx;
    top + (bot - top) * ty
}

#[inline]
fn is_valid_sample(v: f32, nodata: Option<f64>) -> bool {
    if !v.is_finite() {
        return false;
    }
    if let Some(nd) = nodata
        && ((v as f64) - nd).abs() < 1e-5
    {
        return false;
    }
    true
}

/// 无黑边有效邻域双线性插值：仅对 `2x2` 核中的非 NoData 有效像素赋权归一化，消除倾斜条带边缘黑边伪影。
#[inline]
fn sample_window_valid(
    lw: &LoadedBandWindow,
    win_w: usize,
    win_h: usize,
    lx: f64,
    ly: f64,
) -> Option<f32> {
    let x0 = lx.floor() as isize;
    let y0 = ly.floor() as isize;
    let fx = (lx - (x0 as f64)) as f32;
    let fy = (ly - (y0 as f64)) as f32;

    let weights = [
        (x0, y0, (1.0 - fx) * (1.0 - fy)),
        (x0 + 1, y0, fx * (1.0 - fy)),
        (x0, y0 + 1, (1.0 - fx) * fy),
        (x0 + 1, y0 + 1, fx * fy),
    ];

    let mut sum_val = 0.0_f32;
    let mut sum_w = 0.0_f32;
    for (ix, iy, w) in weights {
        if w <= 0.0 || ix < 0 || iy < 0 || (ix as usize) >= win_w || (iy as usize) >= win_h {
            continue;
        }
        let v = lw.buf[(iy as usize) * win_w + (ix as usize)];
        if is_valid_sample(v, lw.nodata) {
            sum_val += v * w;
            sum_w += w;
        }
    }

    if sum_w > 0.05 {
        Some(sum_val / sum_w)
    } else {
        None
    }
}

#[inline]
fn apply_stretch(val: f32, range: [f32; 2], gamma: f32, is_uint8_identity: bool) -> u8 {
    if is_uint8_identity && (range[0] - 0.0).abs() < 1e-4 && (range[1] - 255.0).abs() < 1e-4 {
        return val.round().clamp(0.0, 255.0) as u8;
    }
    let span = (range[1] - range[0]).max(1e-5);
    let mut norm = ((val - range[0]) / span).clamp(0.0, 1.0);
    if (gamma - 1.0).abs() > 1e-3 {
        norm = norm.powf(1.0 / gamma);
    }
    (norm * 254.0 + 1.0).round().clamp(1.0, 255.0) as u8
}

/// 标准植被指数色带：水体深蓝 -> 裸土浅褐 -> 草地嫩绿 -> 茂密农作物/森林深翠绿
fn colormap_ndvi(v: f32) -> [u8; 3] {
    const STOPS: &[(f32, [f32; 3])] = &[
        (-0.20, [20.0, 75.0, 165.0]),
        (0.02, [196.0, 174.0, 136.0]),
        (0.22, [166.0, 217.0, 106.0]),
        (0.50, [38.0, 158.0, 66.0]),
        (0.82, [6.0, 86.0, 36.0]),
    ];
    interpolate_stops(v, STOPS)
}

/// 标准水体指数色带：陆地暗灰褐 -> 湿润岸线 -> 浅水青蓝 -> 深水宝蓝
fn colormap_ndwi(v: f32) -> [u8; 3] {
    const STOPS: &[(f32, [f32; 3])] = &[
        (-0.35, [54.0, 52.0, 46.0]),
        (-0.05, [128.0, 138.0, 132.0]),
        (0.10, [48.0, 198.0, 226.0]),
        (0.45, [12.0, 86.0, 214.0]),
    ];
    interpolate_stops(v, STOPS)
}

fn interpolate_stops(v: f32, stops: &[(f32, [f32; 3])]) -> [u8; 3] {
    if v <= stops[0].0 {
        let c = stops[0].1;
        return [c[0] as u8, c[1] as u8, c[2] as u8];
    }
    for win in stops.windows(2) {
        let (x0, c0) = win[0];
        let (x1, c1) = win[1];
        if v <= x1 {
            let t = ((v - x0) / (x1 - x0)).clamp(0.0, 1.0);
            return [
                (c0[0] + (c1[0] - c0[0]) * t).round() as u8,
                (c0[1] + (c1[1] - c0[1]) * t).round() as u8,
                (c0[2] + (c1[2] - c0[2]) * t).round() as u8,
            ];
        }
    }
    let last = stops[stops.len() - 1].1;
    [last[0] as u8, last[1] as u8, last[2] as u8]
}

fn encode_rgba_via_gdal(
    rgba: &[u8],
    width: usize,
    height: usize,
    format: OutputTileFormat,
) -> Result<Vec<u8>, CatalogError> {
    let mem_drv = DriverManager::get_driver_by_name("MEM")
        .map_err(|e| CatalogError::Internal(format!("获取 GDAL MEM 驱动失败: {e}")))?;

    let px_count = width * height;
    let is_jpeg = format == OutputTileFormat::Jpeg;
    let band_count = if is_jpeg { 3 } else { 4 };

    let mem_ds = mem_drv
        .create_with_band_type::<u8, _>("", width, height, band_count)
        .map_err(|e| CatalogError::Internal(format!("创建内存栅格画布失败: {e}")))?;

    let mut r_plane = Vec::with_capacity(px_count);
    let mut g_plane = Vec::with_capacity(px_count);
    let mut b_plane = Vec::with_capacity(px_count);
    let mut a_plane = if is_jpeg {
        Vec::new()
    } else {
        Vec::with_capacity(px_count)
    };

    for &[r, g, b, a] in rgba.as_chunks::<4>().0 {
        r_plane.push(r);
        g_plane.push(g);
        b_plane.push(b);
        if !is_jpeg {
            a_plane.push(a);
        }
    }

    let planes: Vec<(usize, ColorInterpretation, Vec<u8>)> = if is_jpeg {
        vec![
            (1, ColorInterpretation::RedBand, r_plane),
            (2, ColorInterpretation::GreenBand, g_plane),
            (3, ColorInterpretation::BlueBand, b_plane),
        ]
    } else {
        vec![
            (1, ColorInterpretation::RedBand, r_plane),
            (2, ColorInterpretation::GreenBand, g_plane),
            (3, ColorInterpretation::BlueBand, b_plane),
            (4, ColorInterpretation::AlphaBand, a_plane),
        ]
    };

    for (idx, interp, vec_data) in planes {
        let mut band = mem_ds
            .rasterband(idx)
            .map_err(|e| CatalogError::Internal(format!("访问内存波段 {idx} 失败: {e}")))?;
        let _ = band.set_color_interpretation(interp);
        let mut buf = Buffer::new((width, height), vec_data);
        band.write((0, 0), (width, height), &mut buf)
            .map_err(|e| CatalogError::Internal(format!("写入内存波段 {idx} 失败: {e}")))?;
    }

    let seq = NEXT_VSI_SEQ.fetch_add(1, Ordering::Relaxed);
    let vsi_path = format!(
        "/vsimem/cangling_tile_{}_{seq}.{}",
        std::process::id(),
        format.ext()
    );

    let (drv_name, opts): (&str, Vec<&str>) = match format {
        OutputTileFormat::Webp => ("WEBP", vec!["QUALITY=82"]),
        OutputTileFormat::Png => ("PNG", vec![]),
        OutputTileFormat::Jpeg => ("JPEG", vec!["QUALITY=85"]),
    };
    let out_drv = DriverManager::get_driver_by_name(drv_name)
        .map_err(|e| CatalogError::Internal(format!("获取 GDAL {drv_name} 驱动失败: {e}")))?;
    let creation_opts = RasterCreationOptions::from_iter(opts);

    let copied = mem_ds
        .create_copy(&out_drv, &vsi_path, &creation_opts)
        .map_err(|e| CatalogError::Internal(format!("GDAL 编码 {drv_name} 失败: {e}")))?;
    drop(copied);
    drop(mem_ds);

    let bytes = get_vsi_mem_file_bytes_owned(&vsi_path).map_err(|e| {
        let _ = unlink_mem_file(&vsi_path);
        CatalogError::Internal(format!("读取 /vsimem 编码字节流失败: {e}"))
    })?;
    Ok(bytes)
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
    fn deterministic_cache_item_key_generation_and_style_parsing() {
        assert_eq!(build_cache_item_key("scene1", "default"), "scene1_default");
        let spec = RasterStyleSpec::parse(Some("4,1,2"), Some("s2")).unwrap();
        assert_eq!(spec.canonical_signature(), "bands=4,1,2&stretch=s2");
        let k1 = build_cache_item_key("scene1", &spec.canonical_signature());
        let k2 = build_cache_item_key("scene1", "bands=4,1,2&stretch=s2");
        assert_eq!(k1, k2);
        assert_eq!(k1.len(), "scene1_".len() + 8);

        let ndvi = RasterStyleSpec::parse(Some("ndvi:4,1"), None).unwrap();
        assert_eq!(ndvi.canonical_signature(), "bands=ndvi:4,1&stretch=default");
    }

    #[test]
    fn renders_16bit_4band_false_color_ndvi_and_cross_zone_mosaic() {
        let tmp = tempfile::tempdir().unwrap();
        let gtiff = DriverManager::get_driver_by_name("GTiff").unwrap();

        // 构造两景相邻的 16-bit 4波段 (R, G, B, NIR) GeoTIFF：植被高 NIR (2800)，低 Red (350)
        let p_west = tmp.path().join("west_16bit.tif");
        let p_east = tmp.path().join("east_16bit.tif");

        for (idx, path) in [(0_usize, &p_west), (1_usize, &p_east)] {
            let mut ds = gtiff
                .create_with_band_type::<u16, _>(path, 64, 64, 4)
                .unwrap();
            let lon0 = 113.80 + (idx as f64) * 0.05;
            ds.set_geo_transform(&[lon0, 0.001, 0.0, 34.80, 0.0, -0.001])
                .unwrap();
            let srs = SpatialRef::from_epsg(4326).unwrap();
            ds.set_spatial_ref(&srs).unwrap();

            // Band 1=Red(350..550), Band 2=Green(600..800), Band 3=Blue(300..450), Band 4=NIR(2400..3100)
            let bases = [350_u16, 600, 300, 2400];
            for (b_zero, &base) in bases.iter().enumerate() {
                let mut band = ds.rasterband(b_zero + 1).unwrap();
                let _ = band.set_no_data_value(Some(0.0));
                let vals: Vec<u16> = (0..(64 * 64))
                    .map(|i| base + ((i * 7 + idx * 50) % 600) as u16)
                    .collect();
                let mut buf = Buffer::new((64, 64), vals);
                band.write((0, 0), (64, 64), &mut buf).unwrap();
            }
            ds.flush_cache().unwrap();
        }

        // 1. 标准近红外假彩色 (bands=4,1,2 & stretch=s2) -> 红通道来自高反射率 NIR，应显著高于蓝绿通道
        let fc_style = RasterStyleSpec::parse(Some("4,1,2"), Some("s2")).unwrap();
        let webp_bytes = render_mosaic_window_in_process(
            std::slice::from_ref(&p_west),
            "EPSG:4326",
            [113.80, 34.74, 113.86, 34.80],
            128,
            128,
            OutputTileFormat::Webp,
            &fc_style,
        )
        .unwrap();
        assert!(webp_bytes.starts_with(b"RIFF") && &webp_bytes[8..12] == b"WEBP");

        // 2. NDVI 植被指数伪彩 + 双景跨接缝动态镶嵌 (覆盖 113.80..113.91)
        let ndvi_style = RasterStyleSpec::parse(Some("ndvi:4,1"), None).unwrap();
        let mosaic_png = render_mosaic_window_in_process(
            &[p_west, p_east],
            "EPSG:4326",
            [113.80, 34.74, 113.91, 34.80],
            128,
            128,
            OutputTileFormat::Png,
            &ndvi_style,
        )
        .unwrap();
        assert!(mosaic_png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(mosaic_png.len() > 200);
    }
}
