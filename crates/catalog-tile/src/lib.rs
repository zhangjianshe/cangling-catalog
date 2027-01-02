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
use catalog_core::{
    CatalogError, DatasetLabelClass, DatasetSampleFeature, RasterMeta, hex_encode,
};
use catalog_geo::{xyz_tile_bounds_3857, xyz_tile_bounds_4326};
use gdal::{
    Dataset, DriverManager, GeoTransformEx as _, Metadata as _,
    raster::{Buffer, ColorInterpretation, GdalDataType, RasterCreationOptions, ResampleAlg},
    spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef},
    vsi::{get_vsi_mem_file_bytes_owned, unlink_mem_file},
};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub mod analytics;
pub mod builtin_extract;
pub mod cloud_mask;
pub mod ml_assist;

pub use analytics::{
    BandHistogramStats, BandProbeSample, CogStructureProfile, RasterAnalyticsReport,
    RasterPointProbe, RasterTransectReport, SarCalibrationHint, TransectSamplePoint,
    compute_raster_analytics_stats, probe_raster_point, sample_raster_transect,
};
pub use builtin_extract::{
    BuiltinExtractRequest, BuiltinExtractResult, extract_cell_features_builtin_from_png,
};
pub use ml_assist::{
    FeatureStack, ImageryModality, KMeansClusterSummary, KMeansConfig, KMeansResult,
    RfClassSummary, RfPredictResult, RfTrainConfig, TrainedRfModel, extract_cell_feature_stack,
    extract_rgb_buffer_feature_stack, predict_with_random_forest,
    rasterize_training_labels_on_grid, run_kmeans_clustering, train_random_forest,
};

type PercentileMap = HashMap<(PathBuf, usize), [f32; 2]>;
type SarStatsMap = HashMap<(PathBuf, usize), SarBandStats>;
static NEXT_VSI_SEQ: AtomicU64 = AtomicU64::new(1);
static BAND_PERCENTILE_CACHE: OnceLock<RwLock<PercentileMap>> = OnceLock::new();
static SAR_STATS_CACHE: OnceLock<RwLock<SarStatsMap>> = OnceLock::new();

#[derive(Debug, Clone, Copy)]
struct SarBandStats {
    is_linear_skewed: bool,
    p003: f32,
    p008: f32,
    p015: f32,
    p250: f32,
    p920: f32,
    p996: f32,
    p999: f32,
}

#[derive(Debug, Clone, Copy)]
struct BandStretchSpec {
    range: [f32; 2],
    gamma: f32,
    log_domain: bool,
    is_uint8_identity: bool,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleBandColormap {
    /// 雷达高对比灰度（微 S 曲线增强建筑边缘、跑道与岸线层次）
    RadarGray,
    /// `Inferno` 目标热力色带（黑紫 -> 洋红 -> 橙黄 -> 亮白，凸显舰船/飞机/储罐强散射目标）
    Inferno,
    /// `Cividis` 蓝黄感知均匀科学色带（深蓝 -> 灰青 -> 暖黄，色盲友好且适合水陆/农林分割）
    Cividis,
    /// 水体青蓝反相色带（低回波镜面水面呈亮青蓝色，高回波陆地/桥梁/舰船呈深灰至银白）
    WaterCyan,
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
    /// 单波段（特别是 SAR 雷达影像）感知均匀伪彩色 / 高对比灰度映射
    SingleBandColormap {
        cmap: SingleBandColormap,
        band: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum StretchMode {
    /// 智能默认：8-bit `UInt8` 保持原值直出；单波段重度右偏 16-bit/Float SAR 自动启用对数分贝均衡，多波段启用 2%–98% 分位数无缝拉伸
    #[default]
    Default,
    /// 强制整景 2%–98% 分位数线性+微伽马拉伸（跨相邻瓦片零接缝）
    AutoPercentile,
    /// Sentinel-2 L2A 地表反射率物理量拉伸 (`100..3000`, `gamma=1.18`，跨不同景镶嵌色彩完全一致)
    Sentinel2Reflectance,
    /// SAR 对数分贝均衡拉伸（自动识别线性振幅/功率与分贝量化数据，兼顾暗部道路岸线与强散射高光）
    SarLogDb,
    /// SAR 强散射目标高反差拉伸（压制海杂波/低回波背景，凸显舰船、飞机、储罐与车辆）
    SarTarget,
    /// SAR 水体与岸线增强拉伸（聚焦中低回波动态范围，突出内陆水网、洪涝淹没边界与养殖区）
    SarWater,
    /// 自定义线性区间与伽马拉伸 `minmax:min,max[,gamma]`
    MinMax { min: f32, max: f32, gamma: f32 },
    /// 自定义对数域区间与伽马拉伸 `logminmax:min,max[,gamma]`（输入为原始正值振幅/功率，内部按 `ln(v)` 对数空间线性归一化）
    LogMinMax { min: f32, max: f32, gamma: f32 },
    /// 不做拉伸，直接按 `0..255` 截断
    None,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RasterStyleSpec {
    pub bands: BandSelection,
    pub stretch: StretchMode,
    /// 多景数据集镶嵌时是否启用软羽化云/云影穿透补洞融合（单景默认 `false`）
    pub decloud: bool,
}

impl RasterStyleSpec {
    pub fn parse(bands_raw: Option<&str>, stretch_raw: Option<&str>) -> Result<Self, CatalogError> {
        Self::parse_with_decloud(bands_raw, stretch_raw, None)
    }

    pub fn parse_with_decloud(
        bands_raw: Option<&str>,
        stretch_raw: Option<&str>,
        decloud_raw: Option<&str>,
    ) -> Result<Self, CatalogError> {
        let bands = match bands_raw.map(str::trim).filter(|s| !s.is_empty()) {
            None => BandSelection::AutoRgb,
            Some(s) => parse_band_selection(s)?,
        };
        let stretch = match stretch_raw.map(str::trim).filter(|s| !s.is_empty()) {
            None => StretchMode::Default,
            Some(s) => parse_stretch_mode(s)?,
        };
        let decloud = decloud_raw
            .map(str::trim)
            .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"));
        Ok(Self {
            bands,
            stretch,
            decloud,
        })
    }

    pub fn is_default(&self) -> bool {
        matches!(self.bands, BandSelection::AutoRgb)
            && matches!(self.stretch, StretchMode::Default)
            && !self.decloud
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
            BandSelection::SingleBandColormap { cmap, band } => {
                let k = match cmap {
                    SingleBandColormap::RadarGray => "sar_gray",
                    SingleBandColormap::Inferno => "sar_inferno",
                    SingleBandColormap::Cividis => "sar_cividis",
                    SingleBandColormap::WaterCyan => "sar_water",
                };
                format!("{k}:{band}")
            }
        };
        let s_part = match self.stretch {
            StretchMode::Default => "default".to_string(),
            StretchMode::AutoPercentile => "auto".to_string(),
            StretchMode::Sentinel2Reflectance => "s2".to_string(),
            StretchMode::SarLogDb => "sar".to_string(),
            StretchMode::SarTarget => "sar_target".to_string(),
            StretchMode::SarWater => "sar_water".to_string(),
            StretchMode::MinMax { min, max, gamma } => {
                format!("minmax:{min:.2},{max:.2},{gamma:.2}")
            }
            StretchMode::LogMinMax { min, max, gamma } => {
                format!("logminmax:{min:.4},{max:.4},{gamma:.2}")
            }
            StretchMode::None => "none".to_string(),
        };
        if self.decloud {
            format!("bands={b_part}&stretch={s_part}&decloud=1")
        } else {
            format!("bands={b_part}&stretch={s_part}")
        }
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
    for (prefix, cmap) in [
        ("sar_gray", SingleBandColormap::RadarGray),
        ("radar_gray", SingleBandColormap::RadarGray),
        ("sar_inferno", SingleBandColormap::Inferno),
        ("inferno", SingleBandColormap::Inferno),
        ("sar_cividis", SingleBandColormap::Cividis),
        ("cividis", SingleBandColormap::Cividis),
        ("sar_water", SingleBandColormap::WaterCyan),
        ("water_cyan", SingleBandColormap::WaterCyan),
    ] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && (rest.is_empty() || rest.starts_with(':'))
        {
            let band = parse_optional_single_band(rest, 1)?;
            return Ok(BandSelection::SingleBandColormap { cmap, band });
        }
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

fn parse_optional_single_band(rest: &str, default_band: usize) -> Result<usize, CatalogError> {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return Ok(default_band);
    }
    let body = trimmed.strip_prefix(':').ok_or_else(|| {
        CatalogError::InvalidInput("单波段色表格式应为 'sar_inferno' 或 'sar_inferno:1'".into())
    })?;
    body.trim()
        .parse::<usize>()
        .ok()
        .filter(|v| *v >= 1 && *v <= 64)
        .ok_or_else(|| CatalogError::InvalidInput(format!("单波段色表波段号非法: '{body}'")))
}

fn parse_stretch_mode(raw: &str) -> Result<StretchMode, CatalogError> {
    let lower = raw.to_ascii_lowercase();
    match lower.as_str() {
        "default" => Ok(StretchMode::Default),
        "auto" | "percentile" => Ok(StretchMode::AutoPercentile),
        "s2" | "sentinel2" => Ok(StretchMode::Sentinel2Reflectance),
        "sar" | "sar_db" | "sar_log" => Ok(StretchMode::SarLogDb),
        "sar_target" | "sar_ship" => Ok(StretchMode::SarTarget),
        "sar_water" | "sar_flood" => Ok(StretchMode::SarWater),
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
            } else if let Some(body) = lower.strip_prefix("logminmax:") {
                let parts: Vec<f32> = body
                    .split(',')
                    .map(|p| {
                        p.trim()
                            .parse::<f32>()
                            .ok()
                            .filter(|v| v.is_finite() && *v > 0.0)
                            .ok_or_else(|| {
                                CatalogError::InvalidInput(format!(
                                    "logminmax 拉伸数值须为正实数: {p}"
                                ))
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                match parts.as_slice() {
                    [min, max] if *max > *min => Ok(StretchMode::LogMinMax {
                        min: *min,
                        max: *max,
                        gamma: 1.0,
                    }),
                    [min, max, gamma] if *max > *min && *gamma > 0.1 && *gamma <= 4.0 => {
                        Ok(StretchMode::LogMinMax {
                            min: *min,
                            max: *max,
                            gamma: *gamma,
                        })
                    }
                    _ => Err(CatalogError::InvalidInput(
                        "logminmax 格式须为 'logminmax:min,max[,gamma]' 且满足 0 < min < max".into(),
                    )),
                }
            } else {
                Err(CatalogError::InvalidInput(format!(
                    "不支持的 stretch 模式 '{raw}'（可选: auto | s2 | sar | sar_target | sar_water | minmax:min,max | logminmax:min,max | none）"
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

    /// 针对内嵌 ImageBot 三维地球的全球底图、高程 DEM、地名与行政区瓦片提供服务端本地磁盘 Read-Through 持久化缓存。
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
                "仅允许缓存 ImageBot 三维地球官方底图与高程服务域名资源".into(),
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

    if style.decloud && !ordered_paths.is_empty() {
        let mut dc_canvas = DecloudMosaicCanvas::new(total_px);
        for path in ordered_paths {
            if dc_canvas.saturated_px >= total_px {
                break;
            }
            composite_single_scene_decloud(
                path,
                &dst_srs,
                bbox,
                width as usize,
                height as usize,
                style,
                &mut dc_canvas,
            )?;
        }
        filled_px = dc_canvas.finalize_into_rgba(&mut rgba_canvas);
    } else {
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

fn is_scl_cloud_alpha_band(rb: &gdal::raster::RasterBand) -> bool {
    rb.color_interpretation() == ColorInterpretation::AlphaBand
        && rb
            .description()
            .map(|d| d.to_ascii_uppercase().contains("SCL"))
            .unwrap_or(false)
}

fn read_alpha_window_u8(
    ab: &gdal::raster::RasterBand,
    chosen_ov: Option<usize>,
    level_w: usize,
    level_h: usize,
    src_w: usize,
    src_h: usize,
    scale_x: f64,
    scale_y: f64,
    win_x0: isize,
    win_y0: isize,
    win_x1: isize,
    win_y1: isize,
    win_w: usize,
    win_h: usize,
    resample: ResampleAlg,
) -> Option<Vec<u8>> {
    if let Some(ov_idx) = chosen_ov
        && let Ok(ov_ab) = ab.overview(ov_idx)
        && ov_ab.size() == (level_w, level_h)
    {
        if ov_ab.band_type() == GdalDataType::UInt16 {
            ov_ab
                .read_as::<u16>((win_x0, win_y0), (win_w, win_h), (win_w, win_h), None)
                .ok()
                .map(|b| {
                    b.into_shape_and_vec()
                        .1
                        .into_iter()
                        .map(|v| (v >> 8) as u8)
                        .collect()
                })
        } else {
            ov_ab
                .read_as::<u8>((win_x0, win_y0), (win_w, win_h), (win_w, win_h), None)
                .ok()
                .map(|b| b.into_shape_and_vec().1)
        }
    } else {
        let fx0 = ((win_x0 as f64) / scale_x).floor() as isize;
        let fy0 = ((win_y0 as f64) / scale_y).floor() as isize;
        let fx1 = (((win_x1 as f64) / scale_x).ceil() as isize).clamp(fx0 + 1, src_w as isize);
        let fy1 = (((win_y1 as f64) / scale_y).ceil() as isize).clamp(fy0 + 1, src_h as isize);
        if ab.band_type() == GdalDataType::UInt16 {
            ab.read_as::<u16>(
                (fx0.max(0), fy0.max(0)),
                ((fx1 - fx0.max(0)) as usize, (fy1 - fy0.max(0)) as usize),
                (win_w, win_h),
                Some(resample),
            )
            .ok()
            .map(|b| {
                b.into_shape_and_vec()
                    .1
                    .into_iter()
                    .map(|v| (v >> 8) as u8)
                    .collect()
            })
        } else {
            ab.read_as::<u8>(
                (fx0.max(0), fy0.max(0)),
                ((fx1 - fx0.max(0)) as usize, (fy1 - fy0.max(0)) as usize),
                (win_w, win_h),
                Some(resample),
            )
            .ok()
            .map(|b| b.into_shape_and_vec().1)
        }
    }
}

struct LoadedBandWindow {
    buf: Vec<f32>,
    nodata: Option<f64>,
    is_uint8: bool,
    stretch_spec: BandStretchSpec,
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

        let stretch_spec = resolve_band_stretch(
            &ds,
            path,
            b_idx,
            usable_color_bands,
            is_uint8,
            &style.bands,
            style.stretch,
        )?;
        loaded_map.insert(
            b_idx,
            LoadedBandWindow {
                buf,
                nodata,
                is_uint8,
                stretch_spec,
            },
        );
    }

    // 单景查看 / 快视图 / 未开启去云融合时：仅对真正的幅外透明通道做裁剪；
    // 若第 5 波段是 Sentinel-2 SCL 云掩膜，保留云像素正常显示白色云层，避免单景出现黑洞/透明镂空（幅外无数据已由波段 NoData=0 剔除）。
    let alpha_buf: Option<Vec<u8>> = alpha_band_idx.and_then(|ab_idx| {
        let ab = ds.rasterband(ab_idx).ok()?;
        if is_scl_cloud_alpha_band(&ab) {
            return None;
        }
        read_alpha_window_u8(
            &ab,
            chosen_ov,
            level_w,
            level_h,
            src_w,
            src_h,
            scale_x,
            scale_y,
            win_x0,
            win_y0,
            win_x1,
            win_y1,
            win_w,
            win_h,
            ResampleAlg::NearestNeighbour,
        )
    });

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
                    rgba_canvas[dst_off] = apply_stretch(v_r, lw_r.stretch_spec);
                    rgba_canvas[dst_off + 1] = apply_stretch(v_g, lw_g.stretch_spec);
                    rgba_canvas[dst_off + 2] = apply_stretch(v_b, lw_b.stretch_spec);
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
                ResolvedBandPlan::Colormap { cmap, band } => {
                    let lw = loaded_map.get(&band).unwrap();
                    let Some(val) = sample_window_valid(lw, win_w, win_h, local_x, local_y) else {
                        continue;
                    };
                    if !lw.is_uint8 && val == 0.0 {
                        continue;
                    }
                    let norm = normalize_band_value(val, lw.stretch_spec);
                    let [r, g, b] = colormap_single_band(cmap, norm);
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

struct DecloudMosaicCanvas {
    acc_r: Vec<f32>,
    acc_g: Vec<f32>,
    acc_b: Vec<f32>,
    rem_transmittance: Vec<f32>,
    saturated_px: usize,
}

impl DecloudMosaicCanvas {
    fn new(total_px: usize) -> Self {
        Self {
            acc_r: vec![0.0; total_px],
            acc_g: vec![0.0; total_px],
            acc_b: vec![0.0; total_px],
            rem_transmittance: vec![1.0; total_px],
            saturated_px: 0,
        }
    }

    fn finalize_into_rgba(&self, rgba_canvas: &mut [u8]) -> usize {
        let total_px = self.rem_transmittance.len();
        let mut filled = 0_usize;
        for p_idx in 0..total_px {
            let cov = (1.0 - self.rem_transmittance[p_idx]).clamp(0.0, 1.0);
            let out_a = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
            if out_a == 0 {
                continue;
            }
            let dst_off = p_idx * 4;
            let inv_cov = 1.0 / cov.max(1e-5);
            rgba_canvas[dst_off] = (self.acc_r[p_idx] * inv_cov).round().clamp(0.0, 255.0) as u8;
            rgba_canvas[dst_off + 1] =
                (self.acc_g[p_idx] * inv_cov).round().clamp(0.0, 255.0) as u8;
            rgba_canvas[dst_off + 2] =
                (self.acc_b[p_idx] * inv_cov).round().clamp(0.0, 255.0) as u8;
            rgba_canvas[dst_off + 3] = out_a;
            filled += 1;
        }
        filled
    }
}

/// 单景或多景软羽化去云合成（优先由下层无云影像填补，无下层晴空覆盖处按余弦羽化透明剔除云层以透出底图）。
fn composite_single_scene_decloud(
    path: &Path,
    dst_srs: &SpatialRef,
    bbox: [f64; 4],
    out_w: usize,
    out_h: usize,
    style: &RasterStyleSpec,
    canvas: &mut DecloudMosaicCanvas,
) -> Result<(), CatalogError> {
    let ds = Dataset::open(path).map_err(|e| {
        CatalogError::Internal(format!("打开栅格资产 {} 失败: {e}", path.display()))
    })?;
    let (src_w, src_h) = ds.raster_size();
    let total_bands = ds.raster_count();
    if src_w == 0 || src_h == 0 || total_bands == 0 {
        return Ok(());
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
        return Ok(());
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
    if !min_col.is_finite()
        || max_col <= 0.0
        || min_col >= (src_w as f64)
        || max_row <= 0.0
        || min_row >= (src_h as f64)
    {
        return Ok(());
    }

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

        let stretch_spec = resolve_band_stretch(
            &ds,
            path,
            b_idx,
            usable_color_bands,
            is_uint8,
            &style.bands,
            style.stretch,
        )?;
        loaded_map.insert(
            b_idx,
            LoadedBandWindow {
                buf,
                nodata,
                is_uint8,
                stretch_spec,
            },
        );
    }

    let is_scl_alpha = alpha_band_idx
        .and_then(|ab_idx| ds.rasterband(ab_idx).ok())
        .is_some_and(|ab| is_scl_cloud_alpha_band(&ab));

    let (alpha_buf, scl_clear_buf): (Option<Vec<u8>>, Option<Vec<u8>>) =
        if let Some(ab_idx) = alpha_band_idx
            && let Ok(ab) = ds.rasterband(ab_idx)
        {
            if is_scl_alpha {
                (
                    None,
                    read_alpha_window_u8(
                        &ab,
                        chosen_ov,
                        level_w,
                        level_h,
                        src_w,
                        src_h,
                        scale_x,
                        scale_y,
                        win_x0,
                        win_y0,
                        win_x1,
                        win_y1,
                        win_w,
                        win_h,
                        ResampleAlg::Bilinear,
                    ),
                )
            } else {
                (
                    read_alpha_window_u8(
                        &ab,
                        chosen_ov,
                        level_w,
                        level_h,
                        src_w,
                        src_h,
                        scale_x,
                        scale_y,
                        win_x0,
                        win_y0,
                        win_x1,
                        win_y1,
                        win_w,
                        win_h,
                        ResampleAlg::NearestNeighbour,
                    ),
                    None,
                )
            }
        } else {
            (None, None)
        };

    let cloud_weight_buf = cloud_mask::load_or_build_cloud_mask_window(
        path, src_w, src_h, level_w, level_h, win_x0, win_y0, win_w, win_h,
    );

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
            let p_idx = py * out_w + px;
            if canvas.rem_transmittance[p_idx] <= 0.004 {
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
            let ix = (local_x.round() as isize).clamp(0, (win_w as isize) - 1) as usize;
            let iy = (local_y.round() as isize).clamp(0, (win_h as isize) - 1) as usize;

            if let Some(ref abuf) = alpha_buf
                && abuf[iy * win_w + ix] == 0
            {
                continue;
            }

            let rgb_opt: Option<[u8; 3]> = match resolved_plan {
                ResolvedBandPlan::Rgb([b_r, b_g, b_b]) => (|| {
                    let v_r =
                        sample_window_valid(loaded_map.get(&b_r)?, win_w, win_h, local_x, local_y)?;
                    let v_g =
                        sample_window_valid(loaded_map.get(&b_g)?, win_w, win_h, local_x, local_y)?;
                    let v_b =
                        sample_window_valid(loaded_map.get(&b_b)?, win_w, win_h, local_x, local_y)?;
                    let lw_r = loaded_map.get(&b_r)?;
                    if !lw_r.is_uint8 && v_r == 0.0 && v_g == 0.0 && v_b == 0.0 {
                        return None;
                    }
                    let lw_g = loaded_map.get(&b_g)?;
                    let lw_b = loaded_map.get(&b_b)?;
                    Some([
                        apply_stretch(v_r, lw_r.stretch_spec),
                        apply_stretch(v_g, lw_g.stretch_spec),
                        apply_stretch(v_b, lw_b.stretch_spec),
                    ])
                })(),
                ResolvedBandPlan::Index {
                    kind,
                    pos_band,
                    neg_band,
                } => (|| {
                    let lw_pos = loaded_map.get(&pos_band)?;
                    let lw_neg = loaded_map.get(&neg_band)?;
                    let vp = sample_window_valid(lw_pos, win_w, win_h, local_x, local_y)?;
                    let vn = sample_window_valid(lw_neg, win_w, win_h, local_x, local_y)?;
                    if !lw_pos.is_uint8 && vp == 0.0 && vn == 0.0 {
                        return None;
                    }
                    let denom = vp + vn;
                    if denom.abs() < 1e-6 {
                        return None;
                    }
                    let idx_val = ((vp - vn) / denom).clamp(-1.0, 1.0);
                    Some(match kind {
                        SpectralIndexKind::Ndvi => colormap_ndvi(idx_val),
                        SpectralIndexKind::Ndwi => colormap_ndwi(idx_val),
                    })
                })(),
                ResolvedBandPlan::Colormap { cmap, band } => (|| {
                    let lw = loaded_map.get(&band)?;
                    let val = sample_window_valid(lw, win_w, win_h, local_x, local_y)?;
                    if !lw.is_uint8 && val == 0.0 {
                        return None;
                    }
                    let norm = normalize_band_value(val, lw.stretch_spec);
                    Some(colormap_single_band(cmap, norm))
                })(),
            };

            let Some([r, g, b]) = rgb_opt else {
                continue;
            };

            // Swath-interior pixel is valid: clamp clear weight >= 2 so border overview rounding never loses swath edge
            let mut clear_w = cloud_weight_buf
                .as_ref()
                .map(|cb| cb[iy * win_w + ix].max(2))
                .unwrap_or(255);
            if let Some(ref sb) = scl_clear_buf {
                let scl_w = sb[iy * win_w + ix].max(4);
                clear_w = clear_w.min(scl_w);
            }

            let alpha_k = if clear_w >= 253 {
                1.0_f32
            } else if clear_w <= 16 {
                0.0_f32
            } else {
                ((clear_w - 16) as f32) / 237.0_f32
            };

            if alpha_k > 0.0 {
                let rem = canvas.rem_transmittance[p_idx];
                let contrib = rem * alpha_k;
                canvas.acc_r[p_idx] += contrib * (r as f32);
                canvas.acc_g[p_idx] += contrib * (g as f32);
                canvas.acc_b[p_idx] += contrib * (b as f32);
                let next_rem = (rem * (1.0 - alpha_k)).max(0.0);
                canvas.rem_transmittance[p_idx] = next_rem;
                if rem > 0.004 && next_rem <= 0.004 {
                    canvas.saturated_px += 1;
                }
            }
        }
    }

    Ok(())
}

#[derive(Debug, Clone, Copy)]
enum ResolvedBandPlan {
    Rgb([usize; 3]),
    Index {
        kind: SpectralIndexKind,
        pos_band: usize,
        neg_band: usize,
    },
    Colormap {
        cmap: SingleBandColormap,
        band: usize,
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
            Self::Colormap { band, .. } => {
                out.push(band);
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
        BandSelection::SingleBandColormap { cmap, band } => {
            let clamped_band = band.clamp(1, usable_color_bands.max(1));
            Ok(ResolvedBandPlan::Colormap {
                cmap,
                band: clamped_band,
            })
        }
    }
}

fn resolve_band_stretch(
    ds: &Dataset,
    path: &Path,
    band_idx: usize,
    usable_color_bands: usize,
    is_uint8: bool,
    bands_sel: &BandSelection,
    mode: StretchMode,
) -> Result<BandStretchSpec, CatalogError> {
    let is_sar_cmap = matches!(bands_sel, BandSelection::SingleBandColormap { .. });
    match mode {
        StretchMode::None => Ok(BandStretchSpec {
            range: [0.0, 255.0],
            gamma: 1.0,
            log_domain: false,
            is_uint8_identity: is_uint8,
        }),
        StretchMode::Default if is_uint8 && !is_sar_cmap => Ok(BandStretchSpec {
            range: [0.0, 255.0],
            gamma: 1.0,
            log_domain: false,
            is_uint8_identity: true,
        }),
        StretchMode::SarLogDb => {
            let st = get_or_compute_sar_band_stats(ds, path, band_idx, is_uint8)?;
            if st.is_linear_skewed {
                Ok(BandStretchSpec {
                    range: [st.p008, st.p996],
                    gamma: 1.62,
                    log_domain: true,
                    is_uint8_identity: false,
                })
            } else {
                Ok(BandStretchSpec {
                    range: [st.p015, st.p996],
                    gamma: 1.15,
                    log_domain: false,
                    is_uint8_identity: false,
                })
            }
        }
        StretchMode::SarTarget => {
            let st = get_or_compute_sar_band_stats(ds, path, band_idx, is_uint8)?;
            Ok(BandStretchSpec {
                range: [st.p250, st.p999],
                gamma: 0.90,
                log_domain: st.is_linear_skewed,
                is_uint8_identity: false,
            })
        }
        StretchMode::SarWater => {
            let st = get_or_compute_sar_band_stats(ds, path, band_idx, is_uint8)?;
            Ok(BandStretchSpec {
                range: [st.p003, st.p920],
                gamma: 1.28,
                log_domain: st.is_linear_skewed,
                is_uint8_identity: false,
            })
        }
        StretchMode::Default if is_sar_cmap || (usable_color_bands == 1 && !is_uint8) => {
            let st = get_or_compute_sar_band_stats(ds, path, band_idx, is_uint8)?;
            if st.is_linear_skewed {
                Ok(BandStretchSpec {
                    range: [st.p008, st.p996],
                    gamma: 1.62,
                    log_domain: true,
                    is_uint8_identity: false,
                })
            } else if is_sar_cmap {
                Ok(BandStretchSpec {
                    range: [st.p015, st.p996],
                    gamma: 1.15,
                    log_domain: false,
                    is_uint8_identity: false,
                })
            } else {
                let range = get_or_compute_scene_percentiles(ds, path, band_idx, is_uint8)?;
                Ok(BandStretchSpec {
                    range,
                    gamma: 1.12,
                    log_domain: false,
                    is_uint8_identity: false,
                })
            }
        }
        StretchMode::Default | StretchMode::AutoPercentile => {
            let range = get_or_compute_scene_percentiles(ds, path, band_idx, is_uint8)?;
            let gamma = if is_uint8 { 1.0 } else { 1.12 };
            Ok(BandStretchSpec {
                range,
                gamma,
                log_domain: false,
                is_uint8_identity: false,
            })
        }
        StretchMode::Sentinel2Reflectance => Ok(BandStretchSpec {
            range: [100.0, 3000.0],
            gamma: 1.18,
            log_domain: false,
            is_uint8_identity: false,
        }),
        StretchMode::MinMax { min, max, gamma } => Ok(BandStretchSpec {
            range: [min, max],
            gamma,
            log_domain: false,
            is_uint8_identity: false,
        }),
        StretchMode::LogMinMax { min, max, gamma } => {
            let lo = min.max(1e-7).ln();
            let hi = max.max(min.max(1e-7) * 1.0001).ln();
            Ok(BandStretchSpec {
                range: [lo, hi],
                gamma,
                log_domain: true,
                is_uint8_identity: false,
            })
        }
    }
}

/// 统计单波段 SAR 的线性偏态与分贝工作域分位数并缓存（自动区分线性振幅/功率如 Capella `UInt16` 与已分贝量化数据如 Sentinel-1 RTC）。
fn get_or_compute_sar_band_stats(
    ds: &Dataset,
    path: &Path,
    band_idx: usize,
    is_uint8: bool,
) -> Result<SarBandStats, CatalogError> {
    let cache = SAR_STATS_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    let key = (path.to_path_buf(), band_idx);
    if let Ok(guard) = cache.read()
        && let Some(&cached) = guard.get(&key)
    {
        return Ok(cached);
    }

    let rb = ds.rasterband(band_idx).map_err(|e| {
        CatalogError::Internal(format!("统计 SAR 分位数时读取波段 {band_idx} 失败: {e}"))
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
            .map_err(|e| CatalogError::Internal(format!("读取 SAR 概览图样本失败: {e}")))?
            .into_shape_and_vec()
            .1
    } else {
        let (bw, bh) = rb.size();
        let sw = bw.clamp(1, 256);
        let sh = bh.clamp(1, 256);
        rb.read_as::<f32>((0, 0), (bw, bh), (sw, sh), None)
            .map_err(|e| CatalogError::Internal(format!("采样 SAR 波段分位数失败: {e}")))?
            .into_shape_and_vec()
            .1
    };

    let mut valid: Vec<f32> = samples
        .into_iter()
        .filter(|&v| {
            if !v.is_finite() {
                return false;
            }
            if let Some(nd) = nodata
                && ((v as f64) - nd).abs() < 1e-5
            {
                return false;
            }
            if is_uint8 { v > 0.0 } else { v > 1e-7 }
        })
        .collect();

    let stats = if valid.is_empty() {
        let hi = if is_uint8 { 255.0 } else { 3000.0 };
        SarBandStats {
            is_linear_skewed: false,
            p003: 1.0,
            p008: 1.0,
            p015: 1.0,
            p250: hi * 0.25,
            p920: hi * 0.90,
            p996: hi,
            p999: hi,
        }
    } else {
        valid.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = valid.len();
        let pick = |permille: usize| -> f32 {
            let idx = ((n.saturating_sub(1)) * permille) / 1000;
            valid[idx.min(n - 1)]
        };
        let raw_p010 = pick(10);
        let raw_p500 = pick(500);
        let raw_p995 = pick(995);
        let span = (raw_p995 - raw_p010).max(1e-6);
        let skew_ratio = (raw_p500 - raw_p010) / span;
        let is_linear_skewed = !is_uint8 && raw_p010 > 0.0 && skew_ratio < 0.25;
        let xform = |v: f32| -> f32 {
            if is_linear_skewed {
                v.max(1e-7).ln()
            } else {
                v
            }
        };
        let ensure_hi = |lo: f32, hi: f32| -> f32 {
            if hi > lo + 1e-4 { hi } else { lo + 1e-2 }
        };
        let p003 = xform(pick(3));
        let p008 = xform(pick(8));
        let p015 = xform(pick(15));
        let p250 = xform(pick(250));
        let p920 = ensure_hi(p003, xform(pick(920)));
        let p996 = ensure_hi(p015, xform(pick(998)));
        let p999 = ensure_hi(p250, xform(pick(999)));
        SarBandStats {
            is_linear_skewed,
            p003,
            p008,
            p015,
            p250,
            p920,
            p996,
            p999,
        }
    };

    if let Ok(mut guard) = cache.write() {
        if guard.len() >= 4096 {
            guard.clear();
        }
        guard.insert(key, stats);
    }
    Ok(stats)
}

/// 从 COG 最顶层概览图（Overview）快速统计并缓存整景晴空地表 2%–98% 分位数区间，
/// 自动剔除厚云/云边亮斑对高分位的拉偏，避免含云多光谱影像（如 Sentinel-2 / 高分）晴空地面被压缩发黑。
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

    let (sw, sh, samples): (usize, usize, Vec<f32>) = if ov_count > 0
        && let Ok(coarsest) = rb.overview(ov_count - 1)
    {
        let (ow, oh) = coarsest.size();
        let sw = ow.clamp(1, 256);
        let sh = oh.clamp(1, 256);
        let vec = coarsest
            .read_as::<f32>((0, 0), (ow, oh), (sw, sh), None)
            .map_err(|e| CatalogError::Internal(format!("读取概览图分位数样本失败: {e}")))?
            .into_shape_and_vec()
            .1;
        (sw, sh, vec)
    } else {
        let (bw, bh) = rb.size();
        let sw = bw.clamp(1, 256);
        let sh = bh.clamp(1, 256);
        let vec = rb
            .read_as::<f32>((0, 0), (bw, bh), (sw, sh), None)
            .map_err(|e| CatalogError::Internal(format!("采样波段分位数失败: {e}")))?
            .into_shape_and_vec()
            .1;
        (sw, sh, vec)
    };

    let sample_len = samples.len();
    let mut clear_flags = vec![true; sample_len];

    if !is_uint8 && sample_len > 0 {
        let total_bands = ds.raster_count();
        let alpha_band_idx = (1..=total_bands).find(|&b| {
            ds.rasterband(b)
                .map(|b_ref| b_ref.color_interpretation() == ColorInterpretation::AlphaBand)
                .unwrap_or(false)
        });

        // 1) 若自带 Alpha / Sentinel-2 SCL 云掩膜波段，仅保留严格晴空核心像素参与拉伸统计
        if let Some(ab_idx) = alpha_band_idx
            && let Ok(ab) = ds.rasterband(ab_idx)
        {
            let full_alpha = if ab.band_type() == GdalDataType::UInt16 {
                65535.0_f32
            } else {
                255.0_f32
            };
            let alpha_samples = if ov_count > 0
                && let Ok(ab_ov) = ab.overview(ab.overview_count().unwrap_or(0).max(1) as usize - 1)
            {
                let (aow, aoh) = ab_ov.size();
                ab_ov.read_as::<f32>((0, 0), (aow, aoh), (sw, sh), None).ok()
            } else {
                let (abw, abh) = ab.size();
                ab.read_as::<f32>((0, 0), (abw, abh), (sw, sh), None).ok()
            };
            if let Some(ab_buf) = alpha_samples {
                let av = ab_buf.into_shape_and_vec().1;
                if av.len() == sample_len {
                    let thr = full_alpha * 0.96;
                    for i in 0..sample_len {
                        if av[i] < thr {
                            clear_flags[i] = false;
                        }
                    }
                }
            }
        }

        // 2) 若本地已存在伴生 `*_cloud_mask.tif`，进一步剔除云/云影像素
        if let Some(plan) = cloud_mask::resolve_cloud_mask_plan(path)
            && plan.local_mask_path.is_file()
            && let Ok(cm_ds) = Dataset::open(&plan.local_mask_path)
            && let Ok(cm_b) = cm_ds.rasterband(1)
        {
            let (cmw, cmh) = cm_ds.raster_size();
            if cmw > 0
                && cmh > 0
                && let Ok(cm_buf) = cm_b.read_as::<u8>((0, 0), (cmw, cmh), (sw, sh), None)
            {
                let cv = cm_buf.into_shape_and_vec().1;
                if cv.len() == sample_len {
                    for i in 0..sample_len {
                        if cv[i] < 230 {
                            clear_flags[i] = false;
                        }
                    }
                }
            }
        }

        // 3) 对无 SCL/伴生云掩膜的多波段 16-bit 影像，基于三可见光波段高亮无色差特征自动剔除厚白云像元
        let usable_color = match alpha_band_idx {
            Some(ab) if ab == total_bands => total_bands.saturating_sub(1),
            _ => total_bands,
        };
        if usable_color >= 3 {
            let read_small = |b_no: usize| -> Option<Vec<f32>> {
                let b = ds.rasterband(b_no).ok()?;
                let ov_c = b.overview_count().unwrap_or(0).max(0) as usize;
                if ov_c > 0
                    && let Ok(ov) = b.overview(ov_c - 1)
                {
                    let (ow, oh) = ov.size();
                    ov.read_as::<f32>((0, 0), (ow, oh), (sw, sh), None)
                        .ok()
                        .map(|buf| buf.into_shape_and_vec().1)
                } else {
                    let (bw, bh) = b.size();
                    b.read_as::<f32>((0, 0), (bw, bh), (sw, sh), None)
                        .ok()
                        .map(|buf| buf.into_shape_and_vec().1)
                }
            };
            if let (Some(c1), Some(c2), Some(c3)) = (read_small(1), read_small(2), read_small(3))
                && c1.len() == sample_len
                && c2.len() == sample_len
                && c3.len() == sample_len
            {
                let mut min_vis: Vec<f32> = Vec::with_capacity(sample_len);
                for i in 0..sample_len {
                    let mn = c1[i].min(c2[i]).min(c3[i]);
                    if mn.is_finite() && mn > 0.0 {
                        min_vis.push(mn);
                    }
                }
                if min_vis.len() >= 64 {
                    min_vis.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    let ground_ref = min_vis[(min_vis.len() * 35) / 100];
                    let cloud_min_thr = (ground_ref * 2.35).max(ground_ref + 450.0);
                    for i in 0..sample_len {
                        let mn = c1[i].min(c2[i]).min(c3[i]);
                        let mx = c1[i].max(c2[i]).max(c3[i]);
                        if mx > 0.0 && mn > cloud_min_thr && (mx - mn) < mx * 0.32 {
                            clear_flags[i] = false;
                        }
                    }
                }
            }
        }
    }

    let is_valid_px = |v: f32| -> bool {
        if !v.is_finite() {
            return false;
        }
        if let Some(nd) = nodata
            && ((v as f64) - nd).abs() < 1e-5
        {
            return false;
        }
        if !is_uint8 && v <= 0.0 {
            return false;
        }
        true
    };

    let mut all_valid: Vec<f32> = Vec::with_capacity(sample_len);
    let mut clear_valid: Vec<f32> = Vec::with_capacity(sample_len);
    for (i, &v) in samples.iter().enumerate() {
        if is_valid_px(v) {
            all_valid.push(v);
            if clear_flags[i] {
                clear_valid.push(v);
            }
        }
    }

    let mut valid = if !is_uint8 && clear_valid.len() >= (all_valid.len() / 12).max(48) {
        clear_valid
    } else {
        all_valid
    };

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
        let p50 = valid[(len * 50) / 100];
        let p88 = valid[(len * 88) / 100];
        let mut high = valid[((len * 98) / 100).min(len - 1)];
        // 抑制残余薄云/云晕长尾尖峰将 P98 顶高导致晴空地表整体发暗
        if !is_uint8 && p88 > low + 1e-3 {
            let tail_cap = low + (p88 - low) * 1.55;
            if high > tail_cap && high > p50 * 2.10 {
                high = tail_cap;
            }
        }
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
fn normalize_band_value(val: f32, spec: BandStretchSpec) -> f32 {
    if spec.is_uint8_identity {
        return (val / 255.0).clamp(0.0, 1.0);
    }
    let v = if spec.log_domain {
        val.max(1e-7).ln()
    } else {
        val
    };
    let span = (spec.range[1] - spec.range[0]).max(1e-5);
    let mut norm = ((v - spec.range[0]) / span).clamp(0.0, 1.0);
    if (spec.gamma - 1.0).abs() > 1e-3 {
        norm = norm.powf(1.0 / spec.gamma);
    }
    norm
}

#[inline]
fn apply_stretch(val: f32, spec: BandStretchSpec) -> u8 {
    if spec.is_uint8_identity {
        return val.round().clamp(0.0, 255.0) as u8;
    }
    let norm = normalize_band_value(val, spec);
    (norm * 254.0 + 1.0).round().clamp(1.0, 255.0) as u8
}

/// 单波段 SAR 感知均匀伪彩色 / 高对比雷达灰度色表映射（输入 `t` 已归一化至 `0.0..=1.0`）
fn colormap_single_band(cmap: SingleBandColormap, t: f32) -> [u8; 3] {
    let tc = t.clamp(0.0, 1.0);
    match cmap {
        SingleBandColormap::RadarGray => {
            let s_curve = tc * tc * (3.0 - 2.0 * tc);
            let mixed = (0.62 * tc + 0.38 * s_curve).clamp(0.0, 1.0);
            let g = (mixed * 254.0 + 1.0).round().clamp(1.0, 255.0) as u8;
            [g, g, g]
        }
        SingleBandColormap::Inferno => {
            const STOPS: &[(f32, [f32; 3])] = &[
                (0.00, [4.0, 3.0, 20.0]),
                (0.16, [44.0, 10.0, 92.0]),
                (0.33, [106.0, 23.0, 110.0]),
                (0.50, [168.0, 46.0, 95.0]),
                (0.68, [223.0, 83.0, 55.0]),
                (0.85, [248.0, 155.0, 24.0]),
                (1.00, [252.0, 255.0, 164.0]),
            ];
            interpolate_stops(tc, STOPS)
        }
        SingleBandColormap::Cividis => {
            const STOPS: &[(f32, [f32; 3])] = &[
                (0.00, [0.0, 32.0, 77.0]),
                (0.20, [43.0, 68.0, 110.0]),
                (0.40, [87.0, 105.0, 119.0]),
                (0.60, [132.0, 143.0, 120.0]),
                (0.80, [188.0, 168.0, 103.0]),
                (1.00, [255.0, 234.0, 70.0]),
            ];
            interpolate_stops(tc, STOPS)
        }
        SingleBandColormap::WaterCyan => {
            const STOPS: &[(f32, [f32; 3])] = &[
                (0.00, [18.0, 222.0, 254.0]),
                (0.18, [14.0, 134.0, 224.0]),
                (0.34, [34.0, 52.0, 74.0]),
                (0.58, [88.0, 96.0, 104.0]),
                (0.82, [168.0, 176.0, 184.0]),
                (1.00, [246.0, 249.0, 252.0]),
            ];
            interpolate_stops(tc, STOPS)
        }
    }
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
    let _ = unlink_mem_file(&vsi_path);
    Ok(bytes)
}

fn encode_gray_u8_png_via_gdal(
    gray: &[u8],
    width: usize,
    height: usize,
) -> Result<Vec<u8>, CatalogError> {
    let mem_drv = DriverManager::get_driver_by_name("MEM")
        .map_err(|e| CatalogError::Internal(format!("获取 GDAL MEM 驱动失败: {e}")))?;
    let mem_ds = mem_drv
        .create_with_band_type::<u8, _>("", width, height, 1)
        .map_err(|e| CatalogError::Internal(format!("创建单通道掩膜画布失败: {e}")))?;
    {
        let mut band = mem_ds
            .rasterband(1)
            .map_err(|e| CatalogError::Internal(format!("访问掩膜波段失败: {e}")))?;
        let _ = band.set_color_interpretation(ColorInterpretation::GrayIndex);
        let mut buf = Buffer::new((width, height), gray.to_vec());
        band.write((0, 0), (width, height), &mut buf)
            .map_err(|e| CatalogError::Internal(format!("写入单通道掩膜缓冲失败: {e}")))?;
    }
    let seq = NEXT_VSI_SEQ.fetch_add(1, Ordering::Relaxed);
    let vsi_path = format!("/vsimem/cangling_mask_{}_{seq}.png", std::process::id());
    let png_drv = DriverManager::get_driver_by_name("PNG")
        .map_err(|e| CatalogError::Internal(format!("获取 GDAL PNG 驱动失败: {e}")))?;
    let opts = RasterCreationOptions::default();
    let copied = mem_ds
        .create_copy(&png_drv, &vsi_path, &opts)
        .map_err(|e| CatalogError::Internal(format!("GDAL 编码无损掩膜 PNG 失败: {e}")))?;
    drop(copied);
    drop(mem_ds);
    let bytes = get_vsi_mem_file_bytes_owned(&vsi_path).map_err(|e| {
        let _ = unlink_mem_file(&vsi_path);
        CatalogError::Internal(format!("读取 /vsimem 掩膜 PNG 失败: {e}"))
    })?;
    let _ = unlink_mem_file(&vsi_path);
    Ok(bytes)
}

fn fill_polygon_rings_scanline(
    rings: &[serde_json::Value],
    bbox_wgs84: [f64; 4],
    width: usize,
    height: usize,
    fill_val: u8,
    canvas: &mut [u8],
) {
    let [west, south, east, north] = bbox_wgs84;
    let lon_span = (east - west).max(1e-12);
    let lat_span = (north - south).max(1e-12);
    let wf = width as f64;
    let hf = height as f64;

    let mut parsed_rings: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut min_py = height;
    let mut max_py = 0usize;

    for ring_val in rings {
        let Some(pts_arr) = ring_val.as_array() else {
            continue;
        };
        let mut pts = Vec::with_capacity(pts_arr.len());
        for pt in pts_arr {
            if let Some(arr) = pt.as_array()
                && arr.len() >= 2
                && let (Some(lon), Some(lat)) = (arr[0].as_f64(), arr[1].as_f64())
            {
                let px = (lon - west) / lon_span * wf;
                let py = (north - lat) / lat_span * hf;
                if py.is_finite() && px.is_finite() {
                    let y_floor = py.floor().max(0.0) as usize;
                    let y_ceil = py.ceil().max(0.0) as usize;
                    min_py = min_py.min(y_floor);
                    max_py = max_py.max(y_ceil.min(height));
                    pts.push((px, py));
                }
            }
        }
        if pts.len() >= 3 {
            if pts.first() != pts.last() {
                pts.push(pts[0]);
            }
            parsed_rings.push(pts);
        }
    }

    if parsed_rings.is_empty() || min_py >= height || max_py == 0 {
        return;
    }

    let y_start = min_py.min(height - 1);
    let y_end = max_py.min(height);
    let mut x_hits: Vec<f64> = Vec::new();

    for row in y_start..y_end {
        let y_center = row as f64 + 0.5;
        x_hits.clear();
        for ring in &parsed_rings {
            for edge in ring.windows(2) {
                let (x0, y0) = edge[0];
                let (x1, y1) = edge[1];
                if (y0 <= y_center && y1 > y_center) || (y1 <= y_center && y0 > y_center) {
                    let t = (y_center - y0) / (y1 - y0);
                    x_hits.push(x0 + t * (x1 - x0));
                }
            }
        }
        if x_hits.len() < 2 {
            continue;
        }
        x_hits.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let row_offset = row * width;
        for pair in x_hits.chunks_exact(2) {
            let x_left = (pair[0] - 0.0001).ceil().max(0.0) as usize;
            let x_right = (pair[1] + 0.0001).floor().max(0.0) as usize;
            if x_right >= x_left && x_left < width {
                let end_col = (x_right + 1).min(width);
                for col in x_left..end_col {
                    canvas[row_offset + col] = fill_val;
                }
            }
        }
    }
}

fn paint_sample_geometry_to_canvas(
    geom: &serde_json::Value,
    bbox_wgs84: [f64; 4],
    width: usize,
    height: usize,
    fill_val: u8,
    canvas: &mut [u8],
) {
    let Some(gtype) = geom.get("type").and_then(serde_json::Value::as_str) else {
        return;
    };
    let Some(coords) = geom.get("coordinates") else {
        return;
    };
    match gtype {
        "Polygon" => {
            if let Some(rings) = coords.as_array() {
                fill_polygon_rings_scanline(rings, bbox_wgs84, width, height, fill_val, canvas);
            }
        }
        "MultiPolygon" => {
            if let Some(polys) = coords.as_array() {
                for poly in polys {
                    if let Some(rings) = poly.as_array() {
                        fill_polygon_rings_scanline(
                            rings, bbox_wgs84, width, height, fill_val, canvas,
                        );
                    }
                }
            }
        }
        "Point" => {
            if let Some(arr) = coords.as_array()
                && arr.len() >= 2
                && let (Some(lon), Some(lat)) = (arr[0].as_f64(), arr[1].as_f64())
            {
                let [west, south, east, north] = bbox_wgs84;
                let cx = ((lon - west) / (east - west).max(1e-12) * width as f64).floor() as isize;
                let cy = ((north - lat) / (north - south).max(1e-12) * height as f64).floor() as isize;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let px = cx + dx;
                        let py = cy + dy;
                        if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height {
                            canvas[py as usize * width + px as usize] = fill_val;
                        }
                    }
                }
            }
        }
        "MultiPoint" => {
            if let Some(pts) = coords.as_array() {
                for pt in pts {
                    let sub = serde_json::json!({ "type": "Point", "coordinates": pt });
                    paint_sample_geometry_to_canvas(&sub, bbox_wgs84, width, height, fill_val, canvas);
                }
            }
        }
        _ => {}
    }
}

/// 将数据集交互标绘样本按指定 WGS84 窗口实时栅格化为单通道无损类别 ID PNG 掩膜：
/// - 若 `roi_ignore == true` 且样本集中包含 `ROI_BOX` 样方框，则框外未标注区域填充 `255` (`ignore_index`)，样方框内空白区域填充 `0`（可靠负样本背景）；
/// - 否则画布初始为 `0`，依次写入 `ANNOTATION` 要素对应的 `class_id (0..=254)`。
pub fn rasterize_samples_mask_png(
    samples: &[DatasetSampleFeature],
    bbox_wgs84: [f64; 4],
    width: u32,
    height: u32,
    roi_ignore: bool,
) -> Result<Vec<u8>, CatalogError> {
    let [west, south, east, north] = bbox_wgs84;
    if !(west.is_finite() && south.is_finite() && east.is_finite() && north.is_finite())
        || west >= east
        || south >= north
    {
        return Err(CatalogError::InvalidInput(
            "实时栅格化样本掩膜需要合法的 bbox [west, south, east, north]".into(),
        ));
    }
    let w = width.clamp(16, 4096) as usize;
    let h = height.clamp(16, 4096) as usize;

    let has_roi = samples.iter().any(|s| s.feature_kind == "ROI_BOX");
    let init_val = if roi_ignore && has_roi { 255_u8 } else { 0_u8 };
    let mut canvas = vec![init_val; w * h];

    if has_roi {
        for s in samples.iter().filter(|s| s.feature_kind == "ROI_BOX") {
            paint_sample_geometry_to_canvas(&s.geometry, bbox_wgs84, w, h, 0, &mut canvas);
        }
    }

    // 按创建时间正序绘制，后绘制的精细图斑覆盖先绘制的底层图斑
    let mut annotations: Vec<&DatasetSampleFeature> = samples
        .iter()
        .filter(|s| s.feature_kind != "ROI_BOX")
        .collect();
    annotations.sort_by_key(|s| s.created_at);
    for s in annotations {
        let cid = s.class_id.clamp(0, 254) as u8;
        paint_sample_geometry_to_canvas(&s.geometry, bbox_wgs84, w, h, cid, &mut canvas);
    }

    encode_gray_u8_png_via_gdal(&canvas, w, h)
}

/// 按规则网格标准切片窗口 `patch_bbox`（尺寸恒为 `tile_size × tile_size`，如 `512×512` 或 `1024×1024`）生成无损单通道类别掩膜 PNG：
/// - 画布初始填充 `255` (`ignore_index`)；
/// - 将所有已完成任务格（本格及相邻已完成邻居格）的 `core_bbox` 填充为 `0`（可靠负样本背景）；
/// - 将落入窗口内的 `ANNOTATION` 矢量样本绘制为对应 `class_id (1..=254)`（跨格边缘已完整勾绘的地物在缓冲环内保留真实类别，未标注的邻居缓冲环保持 `255`）。
pub fn rasterize_grid_patch_mask_png(
    completed_core_bboxes: &[[f64; 4]],
    samples: &[DatasetSampleFeature],
    patch_bbox: [f64; 4],
    tile_size: u32,
) -> Result<Vec<u8>, CatalogError> {
    let [west, south, east, north] = patch_bbox;
    if !(west.is_finite() && south.is_finite() && east.is_finite() && north.is_finite())
        || west >= east
        || south >= north
    {
        return Err(CatalogError::InvalidInput(
            "网格标准切片掩膜需要合法的 patch_bbox".into(),
        ));
    }
    let side = tile_size.clamp(64, 4096) as usize;
    let mut canvas = vec![255_u8; side * side];

    for &[cw, cs, ce, cn] in completed_core_bboxes {
        let ring = serde_json::json!([
            [[cw, cs], [ce, cs], [ce, cn], [cw, cn], [cw, cs]]
        ]);
        if let Some(rings) = ring.as_array() {
            fill_polygon_rings_scanline(rings, patch_bbox, side, side, 0, &mut canvas);
        }
    }

    let mut annotations: Vec<&DatasetSampleFeature> = samples
        .iter()
        .filter(|s| s.feature_kind == "ANNOTATION")
        .collect();
    annotations.sort_by_key(|s| s.created_at);
    for s in annotations {
        let cid = s.class_id.clamp(0, 254) as u8;
        paint_sample_geometry_to_canvas(&s.geometry, patch_bbox, side, side, cid, &mut canvas);
    }

    encode_gray_u8_png_via_gdal(&canvas, side, side)
}

/// 生成地块/实例边界三值分离掩膜 PNG（`boundaries/{split}/*.png`）：
/// - `255` (`ignore_index`)：尚未完成标注的责任格外部区域；
/// - `0`：已完成责任格内的可靠背景；
/// - `1`：实例多边形内部区域（Interior）；
/// - `2`：实例多边形边界环（Boundary，默认半径 1 像素即共边处约 2px 分界带，确保同类别共边耕地/大棚不发生连通域粘连）。
pub fn rasterize_grid_patch_boundary_mask_png(
    completed_core_bboxes: &[[f64; 4]],
    samples: &[DatasetSampleFeature],
    patch_bbox: [f64; 4],
    tile_size: u32,
) -> Result<Vec<u8>, CatalogError> {
    let [west, south, east, north] = patch_bbox;
    if !(west.is_finite() && south.is_finite() && east.is_finite() && north.is_finite())
        || west >= east
        || south >= north
    {
        return Err(CatalogError::InvalidInput(
            "网格边界掩膜需要合法的 patch_bbox".into(),
        ));
    }
    let side = tile_size.clamp(64, 4096) as usize;
    let mut canvas = vec![255_u8; side * side];

    for &[cw, cs, ce, cn] in completed_core_bboxes {
        let ring = serde_json::json!([[[cw, cs], [ce, cs], [ce, cn], [cw, cn], [cw, cs]]]);
        if let Some(rings) = ring.as_array() {
            fill_polygon_rings_scanline(rings, patch_bbox, side, side, 0, &mut canvas);
        }
    }

    let mut annotations: Vec<&DatasetSampleFeature> = samples
        .iter()
        .filter(|s| s.feature_kind == "ANNOTATION")
        .collect();
    annotations.sort_by_key(|s| s.created_at);

    let mut scratch = vec![0_u8; side * side];
    for s in annotations {
        scratch.fill(0);
        paint_sample_geometry_to_canvas(&s.geometry, patch_bbox, side, side, 1, &mut scratch);
        for y in 0..side {
            for x in 0..side {
                let idx = y * side + x;
                if scratch[idx] == 0 {
                    continue;
                }
                let mut is_edge = false;
                for dy in -1_isize..=1 {
                    for dx in -1_isize..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = x as isize + dx;
                        let ny = y as isize + dy;
                        if nx >= 0
                            && ny >= 0
                            && (nx as usize) < side
                            && (ny as usize) < side
                            && scratch[ny as usize * side + nx as usize] == 0
                        {
                            is_edge = true;
                            break;
                        }
                    }
                    if is_edge {
                        break;
                    }
                }
                if is_edge {
                    canvas[idx] = 2;
                } else if canvas[idx] != 2 {
                    canvas[idx] = 1;
                }
            }
        }
    }

    encode_gray_u8_png_via_gdal(&canvas, side, side)
}

/// 在缺乏全区 AI 预解译矢量时，基于数据集镶嵌影像低分缩略图（如 256×256）的局部梯度边缘能量，
/// 快速估算地物密集区分布点集（建筑物/大棚/道路密集区产生高频梯度点从而触发四叉树细分为小责任格，平坦农田/水体保持大责任格）。
pub fn estimate_mosaic_texture_density_points(
    ordered_paths: &[PathBuf],
    extent_bbox: [f64; 4],
) -> Vec<[f64; 2]> {
    if ordered_paths.is_empty() {
        return Vec::new();
    }
    const SIDE: u32 = 256;
    let style = RasterStyleSpec::default();
    let Ok(png_bytes) = render_mosaic_window_in_process(
        ordered_paths,
        "EPSG:4326",
        extent_bbox,
        SIDE,
        SIDE,
        OutputTileFormat::Png,
        &style,
    ) else {
        return Vec::new();
    };

    let seq = NEXT_VSI_SEQ.fetch_add(1, Ordering::Relaxed);
    let vsi_path = format!("/vsimem/cangling_dens_{}_{seq}.png", std::process::id());
    if gdal::vsi::create_mem_file(&vsi_path, png_bytes).is_err() {
        return Vec::new();
    }
    let res = (|| -> Option<Vec<[f64; 2]>> {
        let ds = Dataset::open(&vsi_path).ok()?;
        let w = SIDE as usize;
        let h = SIDE as usize;
        let r = ds.rasterband(1).ok()?.read_as::<u8>((0, 0), (w, h), (w, h), None).ok()?;
        let g = ds.rasterband(2).ok()?.read_as::<u8>((0, 0), (w, h), (w, h), None).ok()?;
        let b = ds.rasterband(3).ok()?.read_as::<u8>((0, 0), (w, h), (w, h), None).ok()?;
        let a_opt = ds
            .rasterband(4)
            .ok()
            .and_then(|ab| ab.read_as::<u8>((0, 0), (w, h), (w, h), None).ok());
        let rd = r.data();
        let gd = g.data();
        let bd = b.data();

        let mut lum = vec![0.0_f32; w * h];
        let mut valid = vec![false; w * h];
        for i in 0..(w * h) {
            let av = a_opt.as_ref().map(|ab| ab.data()[i]).unwrap_or(255);
            if av > 16 {
                valid[i] = true;
                lum[i] = 0.299 * f32::from(rd[i]) + 0.587 * f32::from(gd[i]) + 0.114 * f32::from(bd[i]);
            }
        }

        let [west, south, east, north] = extent_bbox;
        let mut pts = Vec::new();
        for y in 1..(h - 1) {
            for x in 1..(w - 1) {
                let idx = y * w + x;
                if !(valid[idx] && valid[idx - 1] && valid[idx + 1] && valid[idx - w] && valid[idx + w]) {
                    continue;
                }
                let gx = (lum[idx + 1] - lum[idx - 1]).abs();
                let gy = (lum[idx + w] - lum[idx - w]).abs();
                let mag = gx + gy;
                // 仅在显著地物纹理边缘处按能量强度生成 1..=3 个代表点
                if mag >= 34.0 {
                    let lon = west + ((x as f64 + 0.5) / w as f64) * (east - west);
                    let lat = north - ((y as f64 + 0.5) / h as f64) * (north - south);
                    let mult = if mag >= 85.0 {
                        3
                    } else if mag >= 56.0 {
                        2
                    } else {
                        1
                    };
                    for _ in 0..mult {
                        pts.push([lon, lat]);
                    }
                }
            }
        }
        Some(pts)
    })();
    let _ = unlink_mem_file(&vsi_path);
    res.unwrap_or_default()
}

/// 使用 GDAL 探测栅格解译掩膜（COG / GeoTIFF / PNG）的几何尺寸与地理包络框（若有空间参考则自动换算至 WGS84）。
pub fn probe_raster_mask_metadata(
    gdal_path: &Path,
) -> Result<(RasterMeta, Option<[f64; 4]>), CatalogError> {
    let ds = Dataset::open(gdal_path).map_err(|e| {
        CatalogError::InvalidInput(format!(
            "GDAL 无法打开栅格掩膜文件 {}: {e}",
            gdal_path.display()
        ))
    })?;
    let (w, h) = ds.raster_size();
    let bands = ds.raster_count() as u32;
    let gt = ds.geo_transform().unwrap_or([0.0, 1.0, 0.0, 0.0, 0.0, -1.0]);
    let srs_opt = ds.spatial_ref().ok();
    let crs_str = srs_opt
        .as_ref()
        .and_then(|s| {
            s.auth_name()
                .zip(s.auth_code().ok())
                .map(|(n, c)| format!("{n}:{c}"))
                .or_else(|| s.to_proj4().ok())
        })
        .unwrap_or_else(|| "UNREFERENCED".to_string());

    let mut bbox_4326: Option<[f64; 4]> = None;
    if ds.geo_transform().is_ok()
        && let Some(mut src_srs) = srs_opt
    {
        src_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        if let Ok(mut dst_4326) = SpatialRef::from_epsg(4326) {
            dst_4326.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
            if let Ok(ct) = CoordTransform::new(&src_srs, &dst_4326) {
                let corners_px = [
                    (0.0, 0.0),
                    (w as f64, 0.0),
                    (w as f64, h as f64),
                    (0.0, h as f64),
                ];
                let mut xs = Vec::with_capacity(4);
                let mut ys = Vec::with_capacity(4);
                for (px, py) in corners_px {
                    let (gx, gy) = gt.apply(px, py);
                    xs.push(gx);
                    ys.push(gy);
                }
                let mut zs = [0.0; 4];
                if ct.transform_coords(&mut xs, &mut ys, &mut zs).is_ok() {
                    let min_lon = xs.iter().copied().fold(f64::INFINITY, f64::min);
                    let max_lon = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    let min_lat = ys.iter().copied().fold(f64::INFINITY, f64::min);
                    let max_lat = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    if min_lon.is_finite()
                        && max_lon.is_finite()
                        && min_lat.is_finite()
                        && max_lat.is_finite()
                        && min_lon < max_lon
                        && min_lat < max_lat
                        && min_lon >= -180.5
                        && max_lon <= 180.5
                    {
                        bbox_4326 = Some([
                            min_lon.clamp(-180.0, 180.0),
                            min_lat.clamp(-90.0, 90.0),
                            max_lon.clamp(-180.0, 180.0),
                            max_lat.clamp(-90.0, 90.0),
                        ]);
                    }
                }
            }
        }
    }

    Ok((
        RasterMeta {
            width: w as u32,
            height: h as u32,
            bands,
            crs: crs_str,
            geotransform: gt,
        },
        bbox_4326,
    ))
}

fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some([r, g, b])
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&s[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&s[2..3], 16).ok()? * 17;
        Some([r, g, b])
    } else {
        None
    }
}

fn fallback_class_color(class_id: u8) -> [u8; 3] {
    const PALETTE: &[[u8; 3]] = &[
        [46, 204, 113],
        [59, 130, 246],
        [245, 158, 11],
        [239, 68, 68],
        [6, 182, 212],
        [139, 92, 246],
        [236, 72, 153],
        [20, 184, 166],
    ];
    PALETTE[(class_id as usize).saturating_sub(1) % PALETTE.len()]
}

/// 渲染数据集栅格解译掩膜资产（无损单通道类别 ID PNG / ZSTD COG 或已着色 RGBA 掩膜）的 256×256 透明叠加瓦片。
pub fn render_raster_mask_xyz_tile(
    gdal_path: &Path,
    fallback_bbox_wgs84: Option<[f64; 4]>,
    classes: &[DatasetLabelClass],
    coord: XyzTileCoord,
    format: OutputTileFormat,
) -> Result<Vec<u8>, CatalogError> {
    const TILE_SIZE: usize = 256;
    let mut rgba = vec![0_u8; TILE_SIZE * TILE_SIZE * 4];

    let ds = match Dataset::open(gdal_path) {
        Ok(d) => d,
        Err(_) => return encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format),
    };
    let (ds_w, ds_h) = ds.raster_size();
    let band_count = ds.raster_count();
    if ds_w == 0 || ds_h == 0 || band_count == 0 {
        return encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format);
    }

    // 构建类别 ID -> RGB 查找表
    let mut lut = [[0_u8; 4]; 256];
    for cid in 1..=254_u8 {
        let rgb = classes
            .iter()
            .find(|c| c.id == i32::from(cid))
            .and_then(|c| parse_hex_rgb(&c.color))
            .unwrap_or_else(|| fallback_class_color(cid));
        lut[cid as usize] = [rgb[0], rgb[1], rgb[2], 188];
    }
    // 兼容 OpenCV / Python 二值分割输出 (0=背景, 255=前景目标)：若波段未将 255 声明为 NoData，则映射为首类别配色
    let band1 = ds
        .rasterband(1)
        .map_err(|e| CatalogError::Internal(format!("读取掩膜首波段失败: {e}")))?;
    let nodata_u8 = band1.no_data_value().map(|v| v.round() as i32);
    if nodata_u8 != Some(255) {
        let primary_rgb = classes
            .iter()
            .find(|c| c.id > 0)
            .and_then(|c| parse_hex_rgb(&c.color))
            .unwrap_or([46, 204, 113]);
        lut[255] = [primary_rgb[0], primary_rgb[1], primary_rgb[2], 188];
    }
    if let Some(nd) = nodata_u8
        && (0..=255).contains(&nd)
    {
        lut[nd as usize] = [0, 0, 0, 0];
    }

    let has_georef = ds.geo_transform().is_ok() && ds.spatial_ref().is_ok();
    let [tile_min_x, tile_min_y, tile_max_x, tile_max_y] =
        xyz_tile_bounds_3857(coord.z, coord.x, coord.y)?;
    let [tile_w, tile_s, tile_e, tile_n] = xyz_tile_bounds_4326(coord.z, coord.x, coord.y)?;

    // 计算每个输出瓦片像素中心对应的源栅格像素坐标 (col, row)
    let mut sample_coords: Vec<Option<(usize, usize)>> = vec![None; TILE_SIZE * TILE_SIZE];
    let mut min_col = ds_w;
    let mut max_col = 0usize;
    let mut min_row = ds_h;
    let mut max_row = 0usize;

    if has_georef {
        let gt = ds.geo_transform().unwrap();
        let Ok(inv_gt) = gt.invert() else {
            return encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format);
        };
        let mut src_srs = ds.spatial_ref().unwrap();
        src_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        let mut srs_3857 = SpatialRef::from_epsg(3857)
            .map_err(|e| CatalogError::Internal(format!("初始化 EPSG:3857 失败: {e}")))?;
        srs_3857.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        let Ok(ct) = CoordTransform::new(&srs_3857, &src_srs) else {
            return encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format);
        };

        let dx = (tile_max_x - tile_min_x) / TILE_SIZE as f64;
        let dy = (tile_max_y - tile_min_y) / TILE_SIZE as f64;
        let mut xs = Vec::with_capacity(TILE_SIZE * TILE_SIZE);
        let mut ys = Vec::with_capacity(TILE_SIZE * TILE_SIZE);
        for ty in 0..TILE_SIZE {
            let my = tile_max_y - (ty as f64 + 0.5) * dy;
            for tx in 0..TILE_SIZE {
                let mx = tile_min_x + (tx as f64 + 0.5) * dx;
                xs.push(mx);
                ys.push(my);
            }
        }
        let mut zs = vec![0.0; xs.len()];
        if ct.transform_coords(&mut xs, &mut ys, &mut zs).is_err() {
            return encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format);
        }
        for idx in 0..xs.len() {
            let (px, py) = inv_gt.apply(xs[idx], ys[idx]);
            if px >= 0.0 && py >= 0.0 && px < ds_w as f64 && py < ds_h as f64 {
                let c = px.floor() as usize;
                let r = py.floor() as usize;
                min_col = min_col.min(c);
                max_col = max_col.max(c);
                min_row = min_row.min(r);
                max_row = max_row.max(r);
                sample_coords[idx] = Some((c, r));
            }
        }
    } else if let Some([bw, bs, be, bn]) = fallback_bbox_wgs84 {
        if tile_e <= bw || tile_w >= be || tile_n <= bs || tile_s >= bn {
            return encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format);
        }
        let mut srs_3857 = SpatialRef::from_epsg(3857)
            .map_err(|e| CatalogError::Internal(format!("初始化 EPSG:3857 失败: {e}")))?;
        srs_3857.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        let mut srs_4326 = SpatialRef::from_epsg(4326)
            .map_err(|e| CatalogError::Internal(format!("初始化 EPSG:4326 失败: {e}")))?;
        srs_4326.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        let Ok(ct) = CoordTransform::new(&srs_3857, &srs_4326) else {
            return encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format);
        };
        let dx = (tile_max_x - tile_min_x) / TILE_SIZE as f64;
        let dy = (tile_max_y - tile_min_y) / TILE_SIZE as f64;
        let mut xs = Vec::with_capacity(TILE_SIZE * TILE_SIZE);
        let mut ys = Vec::with_capacity(TILE_SIZE * TILE_SIZE);
        for ty in 0..TILE_SIZE {
            let my = tile_max_y - (ty as f64 + 0.5) * dy;
            for tx in 0..TILE_SIZE {
                let mx = tile_min_x + (tx as f64 + 0.5) * dx;
                xs.push(mx);
                ys.push(my);
            }
        }
        let mut zs = vec![0.0; xs.len()];
        if ct.transform_coords(&mut xs, &mut ys, &mut zs).is_err() {
            return encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format);
        }
        let lon_span = (be - bw).max(1e-12);
        let lat_span = (bn - bs).max(1e-12);
        for idx in 0..xs.len() {
            let px = (xs[idx] - bw) / lon_span * ds_w as f64;
            let py = (bn - ys[idx]) / lat_span * ds_h as f64;
            if px >= 0.0 && py >= 0.0 && px < ds_w as f64 && py < ds_h as f64 {
                let c = px.floor() as usize;
                let r = py.floor() as usize;
                min_col = min_col.min(c);
                max_col = max_col.max(c);
                min_row = min_row.min(r);
                max_row = max_row.max(r);
                sample_coords[idx] = Some((c, r));
            }
        }
    } else {
        return encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format);
    }

    if min_col > max_col || min_row > max_row {
        return encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format);
    }

    let win_w = max_col - min_col + 1;
    let win_h = max_row - min_row + 1;
    // 读取窗口（若窗口过大则按最多 1024×1024 最邻近降采样读取以保护内存与延迟）
    let read_w = win_w.min(1024);
    let read_h = win_h.min(1024);

    if band_count >= 3 {
        let b1 = ds.rasterband(1).map_err(|e| CatalogError::Internal(e.to_string()))?;
        let b2 = ds.rasterband(2).map_err(|e| CatalogError::Internal(e.to_string()))?;
        let b3 = ds.rasterband(3).map_err(|e| CatalogError::Internal(e.to_string()))?;
        let r_buf = b1
            .read_as::<u8>((min_col as isize, min_row as isize), (win_w, win_h), (read_w, read_h), Some(ResampleAlg::NearestNeighbour))
            .map_err(|e| CatalogError::Internal(format!("读取 RGB 掩膜 R 波段失败: {e}")))?;
        let g_buf = b2
            .read_as::<u8>((min_col as isize, min_row as isize), (win_w, win_h), (read_w, read_h), Some(ResampleAlg::NearestNeighbour))
            .map_err(|e| CatalogError::Internal(format!("读取 RGB 掩膜 G 波段失败: {e}")))?;
        let b_buf = b3
            .read_as::<u8>((min_col as isize, min_row as isize), (win_w, win_h), (read_w, read_h), Some(ResampleAlg::NearestNeighbour))
            .map_err(|e| CatalogError::Internal(format!("读取 RGB 掩膜 B 波段失败: {e}")))?;
        let a_opt = if band_count >= 4 {
            ds.rasterband(4).ok().and_then(|b4| {
                b4.read_as::<u8>(
                    (min_col as isize, min_row as isize),
                    (win_w, win_h),
                    (read_w, read_h),
                    Some(ResampleAlg::NearestNeighbour),
                )
                .ok()
            })
        } else {
            None
        };
        let rd = r_buf.data();
        let gd = g_buf.data();
        let bd = b_buf.data();
        for (idx, sc) in sample_coords.iter().enumerate() {
            let Some((c, r)) = *sc else { continue };
            let lc = ((c - min_col) * read_w / win_w).min(read_w - 1);
            let lr = ((r - min_row) * read_h / win_h).min(read_h - 1);
            let bi = lr * read_w + lc;
            let rv = rd[bi];
            let gv = gd[bi];
            let bv = bd[bi];
            let av = a_opt
                .as_ref()
                .map(|ab| ab.data()[bi])
                .unwrap_or_else(|| if rv == 0 && gv == 0 && bv == 0 { 0 } else { 188 });
            if av > 0 {
                let off = idx * 4;
                rgba[off] = rv;
                rgba[off + 1] = gv;
                rgba[off + 2] = bv;
                rgba[off + 3] = av;
            }
        }
    } else {
        let buf = band1
            .read_as::<u8>(
                (min_col as isize, min_row as isize),
                (win_w, win_h),
                (read_w, read_h),
                Some(ResampleAlg::NearestNeighbour),
            )
            .map_err(|e| CatalogError::Internal(format!("读取单波段分类掩膜失败: {e}")))?;
        let data = buf.data();
        for (idx, sc) in sample_coords.iter().enumerate() {
            let Some((c, r)) = *sc else { continue };
            let lc = ((c - min_col) * read_w / win_w).min(read_w - 1);
            let lr = ((r - min_row) * read_h / win_h).min(read_h - 1);
            let val = data[lr * read_w + lc] as usize;
            let color = lut[val];
            if color[3] > 0 {
                let off = idx * 4;
                rgba[off..off + 4].copy_from_slice(&color);
            }
        }
    }

    encode_rgba_via_gdal(&rgba, TILE_SIZE, TILE_SIZE, format)
}

pub fn build_cache_item_key(item_prefix: &str, style_signature: &str) -> String {
    let sig = style_signature.trim();
    if sig.is_empty() || sig == "default" {
        format!("{item_prefix}_default")
    } else {
        let digest = Sha256::digest(format!("dcv2:{sig}").as_bytes());
        let short = &hex_encode(&digest)[..8];
        format!("{item_prefix}_{short}")
    }
}

/// 将多景镶嵌数据源在指定 WGS84 (`EPSG:4326`) 窗口内重投影并裁切为原生多波段 `UInt16` GeoTIFF 样本块（供 16-bit 多光谱模型训练使用）。
/// 返回 `(band_count, band_names)`。
pub fn render_raw_multiband_geotiff_patch(
    raster_paths: &[PathBuf],
    bbox_4326: [f64; 4],
    out_w: u32,
    out_h: u32,
    out_path: &Path,
) -> Result<(usize, Vec<String>), CatalogError> {
    if raster_paths.is_empty() {
        return Err(CatalogError::InvalidInput("多波段样本切片输入路径为空".into()));
    }
    let out_w_us = (out_w.clamp(16, 4096)) as usize;
    let out_h_us = (out_h.clamp(16, 4096)) as usize;
    let px_total = out_w_us * out_h_us;

    let mut dst_srs = SpatialRef::from_epsg(4326)
        .map_err(|e| CatalogError::Internal(format!("初始化 EPSG:4326 失败: {e}")))?;
    dst_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);

    // 探测首景有效波段数（剥离末尾 Alpha 透明通道）
    let first_ds = Dataset::open(&raster_paths[0])
        .map_err(|e| CatalogError::Internal(format!("打开栅格文件失败: {e}")))?;
    let first_total = first_ds.raster_count().max(1);
    let has_trailing_alpha = first_total > 1
        && first_ds
            .rasterband(first_total)
            .map(|rb| rb.color_interpretation() == ColorInterpretation::AlphaBand)
            .unwrap_or(false);
    let target_bands = if has_trailing_alpha {
        (first_total - 1).clamp(1, 16)
    } else {
        first_total.clamp(1, 16)
    };

    let mut band_names = Vec::with_capacity(target_bands);
    for b in 1..=target_bands {
        let desc = first_ds
            .rasterband(b)
            .ok()
            .and_then(|rb| rb.description().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("B{b}"));
        band_names.push(desc);
    }
    drop(first_ds);

    let mut accum: Vec<Vec<u16>> = (0..target_bands).map(|_| vec![0_u16; px_total]).collect();
    let mut filled = vec![false; px_total];
    let mut filled_count = 0usize;

    let span_x = bbox_4326[2] - bbox_4326[0];
    let span_y = bbox_4326[3] - bbox_4326[1];

    for rpath in raster_paths {
        if filled_count >= px_total {
            break;
        }
        let Ok(ds) = Dataset::open(rpath) else {
            continue;
        };
        let (src_w, src_h) = ds.raster_size();
        let ds_bands = ds.raster_count();
        if src_w == 0 || src_h == 0 || ds_bands == 0 {
            continue;
        }
        let Ok(gt) = ds.geo_transform() else {
            continue;
        };
        let Ok(inv_gt) = gt.invert() else {
            continue;
        };
        let Ok(mut src_srs) = ds.spatial_ref() else {
            continue;
        };
        src_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        let Ok(ct) = CoordTransform::new(&dst_srs, &src_srs) else {
            continue;
        };

        const STEP: usize = 16;
        let gx_nodes = out_w_us.div_ceil(STEP) + 1;
        let gy_nodes = out_h_us.div_ceil(STEP) + 1;
        let n_nodes = gx_nodes * gy_nodes;
        let mut xs = Vec::with_capacity(n_nodes);
        let mut ys = Vec::with_capacity(n_nodes);
        for gy in 0..gy_nodes {
            let py = (gy * STEP).min(out_h_us) as f64;
            let ty = bbox_4326[3] - (py / (out_h_us as f64)) * span_y;
            for gx in 0..gx_nodes {
                let px = (gx * STEP).min(out_w_us) as f64;
                let tx = bbox_4326[0] + (px / (out_w_us as f64)) * span_x;
                xs.push(tx);
                ys.push(ty);
            }
        }
        let mut zs = vec![0.0_f64; n_nodes];
        if ct.transform_coords(&mut xs, &mut ys, &mut zs).is_err() {
            continue;
        }
        let mut gcols = vec![f64::NAN; n_nodes];
        let mut grows = vec![f64::NAN; n_nodes];
        let mut min_c = f64::INFINITY;
        let mut max_c = f64::NEG_INFINITY;
        let mut min_r = f64::INFINITY;
        let mut max_r = f64::NEG_INFINITY;
        for i in 0..n_nodes {
            if xs[i].is_finite() && ys[i].is_finite() {
                let (c, r) = inv_gt.apply(xs[i], ys[i]);
                if c.is_finite() && r.is_finite() {
                    gcols[i] = c;
                    grows[i] = r;
                    min_c = min_c.min(c);
                    max_c = max_c.max(c);
                    min_r = min_r.min(r);
                    max_r = max_r.max(r);
                }
            }
        }
        if !min_c.is_finite()
            || max_c <= 0.0
            || min_c >= (src_w as f64)
            || max_r <= 0.0
            || min_r >= (src_h as f64)
        {
            continue;
        }

        let wx0 = (min_c.floor() as isize).clamp(0, (src_w as isize) - 1);
        let wy0 = (min_r.floor() as isize).clamp(0, (src_h as isize) - 1);
        let wx1 = (max_c.ceil() as isize + 1).clamp(wx0 + 1, src_w as isize);
        let wy1 = (max_r.ceil() as isize + 1).clamp(wy0 + 1, src_h as isize);
        let win_w = (wx1 - wx0) as usize;
        let win_h = (wy1 - wy0) as usize;
        let buf_w = win_w.min(out_w_us * 2).max(1);
        let buf_h = win_h.min(out_h_us * 2).max(1);

        let mut band_bufs: Vec<Vec<f32>> = Vec::with_capacity(target_bands);
        let mut read_ok = true;
        for b in 1..=target_bands {
            let src_b = b.min(ds_bands);
            match ds
                .rasterband(src_b)
                .and_then(|rb| rb.read_as::<f32>((wx0, wy0), (win_w, win_h), (buf_w, buf_h), None))
            {
                Ok(buf) => band_bufs.push(buf.into_shape_and_vec().1),
                Err(_) => {
                    read_ok = false;
                    break;
                }
            }
        }
        if !read_ok {
            continue;
        }

        let sx = (buf_w as f64) / (win_w as f64);
        let sy = (buf_h as f64) / (win_h as f64);

        for py in 0..out_h_us {
            let gy = py / STEP;
            let fy = ((py - gy * STEP) as f64) / (STEP.min(out_h_us - gy * STEP).max(1) as f64);
            for px in 0..out_w_us {
                let dst_idx = py * out_w_us + px;
                if filled[dst_idx] {
                    continue;
                }
                let gx = px / STEP;
                let fx =
                    ((px - gx * STEP) as f64) / (STEP.min(out_w_us - gx * STEP).max(1) as f64);
                let i00 = gy * gx_nodes + gx;
                let i10 = i00 + 1;
                let i01 = i00 + gx_nodes;
                let i11 = i01 + 1;
                let c = (1.0 - fx) * (1.0 - fy) * gcols[i00]
                    + fx * (1.0 - fy) * gcols[i10]
                    + (1.0 - fx) * fy * gcols[i01]
                    + fx * fy * gcols[i11];
                let r = (1.0 - fx) * (1.0 - fy) * grows[i00]
                    + fx * (1.0 - fy) * grows[i10]
                    + (1.0 - fx) * fy * grows[i01]
                    + fx * fy * grows[i11];
                if !c.is_finite()
                    || !r.is_finite()
                    || c < 0.0
                    || r < 0.0
                    || c >= (src_w as f64)
                    || r >= (src_h as f64)
                {
                    continue;
                }
                let bx = (((c - (wx0 as f64)) * sx).floor() as isize).clamp(0, (buf_w as isize) - 1)
                    as usize;
                let by = (((r - (wy0 as f64)) * sy).floor() as isize).clamp(0, (buf_h as isize) - 1)
                    as usize;
                let b_idx = by * buf_w + bx;

                let mut any_nonzero = false;
                for b_vec in &band_bufs {
                    let v = b_vec[b_idx];
                    if v.is_finite() && v > 0.0 {
                        any_nonzero = true;
                        break;
                    }
                }
                if !any_nonzero {
                    continue;
                }
                for b_zero in 0..target_bands {
                    let v = band_bufs[b_zero][b_idx];
                    let u16_v = if v.is_finite() && v > 0.0 {
                        // 若源为 0..1 归一化浮点 SAR 后向散射，线性缩放至 1..65535 保留动态范围
                        if v <= 2.0 && v.fract() != 0.0 {
                            (v * 10000.0).round().clamp(1.0, 65535.0) as u16
                        } else {
                            v.round().clamp(0.0, 65535.0) as u16
                        }
                    } else {
                        0_u16
                    };
                    accum[b_zero][dst_idx] = u16_v;
                }
                filled[dst_idx] = true;
                filled_count += 1;
            }
        }
    }

    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CatalogError::Internal(format!("创建样本切片目录失败: {e}")))?;
    }
    let gtiff = DriverManager::get_driver_by_name("GTiff")
        .map_err(|e| CatalogError::Internal(format!("获取 GTiff 驱动失败: {e}")))?;
    let opts = RasterCreationOptions::from_iter(["COMPRESS=DEFLATE", "TILED=YES"]);
    let mut out_ds = gtiff
        .create_with_band_type_with_options::<u16, _>(
            out_path,
            out_w_us,
            out_h_us,
            target_bands,
            &opts,
        )
        .map_err(|e| CatalogError::Internal(format!("创建多波段 GeoTIFF 样本文件失败: {e}")))?;
    let dx = span_x / (out_w_us as f64);
    let dy = span_y / (out_h_us as f64);
    out_ds
        .set_geo_transform(&[bbox_4326[0], dx, 0.0, bbox_4326[3], 0.0, -dy])
        .map_err(|e| CatalogError::Internal(format!("写入样本 GeoTransform 失败: {e}")))?;
    let _ = out_ds.set_spatial_ref(&dst_srs);

    for (b_zero, plane) in accum.into_iter().enumerate() {
        let mut rb = out_ds
            .rasterband(b_zero + 1)
            .map_err(|e| CatalogError::Internal(format!("获取输出波段失败: {e}")))?;
        let _ = rb.set_no_data_value(Some(0.0));
        let _ = rb.set_description(&band_names[b_zero]);
        let mut buf = Buffer::new((out_w_us, out_h_us), plane);
        rb.write((0, 0), (out_w_us, out_h_us), &mut buf)
            .map_err(|e| CatalogError::Internal(format!("写入样本多波段像素失败: {e}")))?;
    }
    out_ds
        .flush_cache()
        .map_err(|e| CatalogError::Internal(format!("刷盘多波段样本失败: {e}")))?;

    Ok((target_bands, band_names))
}

/// 将 16-bit / 多波段 GeoTIFF 样本切片（`*.tif`）自动按 2%~98% 分位数线性拉伸渲染为浏览器可直读的 8-bit RGB PNG。
pub fn render_tiff_patch_preview_png(file_path: &Path) -> Result<Vec<u8>, CatalogError> {
    let ds = Dataset::open(file_path)
        .map_err(|e| CatalogError::Internal(format!("打开 TIF 样本切片失败: {e}")))?;
    let (w, h) = ds.raster_size();
    let n_bands = ds.raster_count();
    if w == 0 || h == 0 || n_bands == 0 {
        return Err(CatalogError::InvalidInput("TIF 样本切片尺寸或波段为空".into()));
    }
    let band_indices: [usize; 3] = if n_bands >= 3 { [1, 2, 3] } else { [1, 1, 1] };
    let mut stretched_channels: Vec<Vec<u8>> = Vec::with_capacity(3);

    for (ci, &b_idx) in band_indices.iter().enumerate() {
        if ci > 0 && b_idx == band_indices[0] {
            let cloned = stretched_channels[0].clone();
            stretched_channels.push(cloned);
            continue;
        }
        let rb = ds
            .rasterband(b_idx)
            .map_err(|e| CatalogError::Internal(format!("读取样本切片波段 {b_idx} 失败: {e}")))?;
        let nodata = rb.no_data_value();
        let buf = rb
            .read_as::<f64>((0, 0), (w, h), (w, h), None)
            .map_err(|e| CatalogError::Internal(format!("解码样本切片像素失败: {e}")))?;
        let raw = buf.data();

        let mut samples: Vec<f64> = Vec::with_capacity(raw.len() / 4 + 1);
        let step = (raw.len() / 16_384).max(1);
        for (i, &v) in raw.iter().enumerate() {
            if i % step != 0 || !v.is_finite() {
                continue;
            }
            if let Some(nd) = nodata
                && (v - nd).abs() < 1e-6
            {
                continue;
            }
            if v == 0.0 {
                continue;
            }
            samples.push(v);
        }
        let (lo, hi) = if samples.len() >= 16 {
            samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let p02 = samples[(samples.len() * 2) / 100];
            let p98 = samples[(samples.len() * 98) / 100];
            if (p98 - p02).abs() > 1e-6 {
                (p02, p98)
            } else {
                (samples[0], samples[samples.len() - 1].max(samples[0] + 1.0))
            }
        } else {
            (0.0, 255.0)
        };
        let inv = 255.0 / (hi - lo).max(1e-6);
        let mut ch = Vec::with_capacity(raw.len());
        for &v in raw {
            if !v.is_finite()
                || v == 0.0
                || nodata.is_some_and(|nd| (v - nd).abs() < 1e-6)
            {
                ch.push(0);
            } else {
                let norm = ((v - lo) * inv).clamp(1.0, 255.0) as u8;
                ch.push(norm);
            }
        }
        stretched_channels.push(ch);
    }

    let mut rgb = image::RgbImage::new(w as u32, h as u32);
    let r_ch = &stretched_channels[0];
    let g_ch = &stretched_channels[1];
    let b_ch = &stretched_channels[2];
    for (idx, px) in rgb.pixels_mut().enumerate() {
        *px = image::Rgb([r_ch[idx], g_ch[idx], b_ch[idx]]);
    }
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(rgb)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| CatalogError::Internal(format!("编码 TIF 预览 PNG 失败: {e}")))?;
    Ok(out)
}

/// 将单通道类别索引掩膜 PNG 按 256 色查找表着色为透明 RGBA PNG（可选自动增强 1px 矢量级高亮轮廓线）。
pub fn colorize_sample_mask_png(
    raw_png_bytes: &[u8],
    color_lut: &[[u8; 4]; 256],
    draw_contour: bool,
) -> Result<Vec<u8>, CatalogError> {
    let luma = image::load_from_memory(raw_png_bytes)
        .map_err(|e| CatalogError::Internal(format!("解码掩膜 PNG 失败: {e}")))?
        .to_luma8();
    let (w, h) = luma.dimensions();
    let raw = luma.as_raw();
    let w_us = w as usize;
    let h_us = h as usize;
    let mut rgba = image::RgbaImage::new(w, h);

    for y in 0..h_us {
        let row_off = y * w_us;
        for x in 0..w_us {
            let v = raw[row_off + x];
            let mut col = color_lut[v as usize];
            if draw_contour && v > 0 && v != 255 && col[3] > 0 {
                let is_edge = (x > 0 && raw[row_off + x - 1] != v)
                    || (x + 1 < w_us && raw[row_off + x + 1] != v)
                    || (y > 0 && raw[(y - 1) * w_us + x] != v)
                    || (y + 1 < h_us && raw[(y + 1) * w_us + x] != v);
                if is_edge {
                    col[0] = col[0].saturating_add(42);
                    col[1] = col[1].saturating_add(42);
                    col[2] = col[2].saturating_add(42);
                    col[3] = 255;
                }
            }
            rgba.put_pixel(x as u32, y as u32, image::Rgba(col));
        }
    }

    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| CatalogError::Internal(format!("编码彩色掩膜 PNG 失败: {e}")))?;
    Ok(out)
}

/// 快速检测单通道掩膜 PNG 是否包含指定像素索引值（用于多类别语义分割按类别过滤切片）。
pub fn mask_png_contains_index(raw_png_bytes: &[u8], target_indices: &[u8]) -> bool {
    if target_indices.is_empty() {
        return false;
    }
    let Ok(img) = image::load_from_memory(raw_png_bytes) else {
        return false;
    };
    let luma = img.to_luma8();
    luma.as_raw().iter().any(|v| target_indices.contains(v))
}

pub fn empty_tile_bytes(format: OutputTileFormat) -> Result<Vec<u8>, CatalogError> {
    empty_tile_256(format)
}

fn extract_geojson_rings_4326(geom: &serde_json::Value, out: &mut Vec<Vec<[f64; 2]>>) {
    let Some(obj) = geom.as_object() else {
        return;
    };
    let gtype = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match gtype {
        "Feature" => {
            if let Some(g) = obj.get("geometry") {
                extract_geojson_rings_4326(g, out);
            }
        }
        "FeatureCollection" => {
            if let Some(arr) = obj.get("features").and_then(|v| v.as_array()) {
                for f in arr {
                    extract_geojson_rings_4326(f, out);
                }
            }
        }
        "GeometryCollection" => {
            if let Some(arr) = obj.get("geometries").and_then(|v| v.as_array()) {
                for g in arr {
                    extract_geojson_rings_4326(g, out);
                }
            }
        }
        "Polygon" => {
            if let Some(rings) = obj.get("coordinates").and_then(|v| v.as_array()) {
                for r in rings {
                    if let Some(pts) = r.as_array() {
                        let ring: Vec<[f64; 2]> = pts
                            .iter()
                            .filter_map(|p| {
                                let a = p.as_array()?;
                                Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
                            })
                            .collect();
                        if ring.len() >= 3 {
                            out.push(ring);
                        }
                    }
                }
            }
        }
        "MultiPolygon" => {
            if let Some(polys) = obj.get("coordinates").and_then(|v| v.as_array()) {
                for poly in polys {
                    if let Some(rings) = poly.as_array() {
                        for r in rings {
                            if let Some(pts) = r.as_array() {
                                let ring: Vec<[f64; 2]> = pts
                                    .iter()
                                    .filter_map(|p| {
                                        let a = p.as_array()?;
                                        Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
                                    })
                                    .collect();
                                if ring.len() >= 3 {
                                    out.push(ring);
                                }
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

pub fn tile_intersects_geojson_bbox(coord: XyzTileCoord, aoi_geojson: &serde_json::Value) -> bool {
    let mut rings = Vec::new();
    extract_geojson_rings_4326(aoi_geojson, &mut rings);
    if rings.is_empty() {
        return true;
    }
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for r in &rings {
        for p in r {
            min_x = min_x.min(p[0]);
            max_x = max_x.max(p[0]);
            min_y = min_y.min(p[1]);
            max_y = max_y.max(p[1]);
        }
    }
    let Ok(tb) = xyz_tile_bounds_4326(coord.z, coord.x, coord.y) else {
        return true;
    };
    !(tb[2] < min_x || tb[0] > max_x || tb[3] < min_y || tb[1] > max_y)
}

fn lonlat_to_mercator_xy(lon: f64, lat: f64) -> (f64, f64) {
    const ORIGIN_SHIFT: f64 = 20_037_508.342_789_244;
    let x = lon * ORIGIN_SHIFT / 180.0;
    let clamped_lat = lat.clamp(-85.051_128_78, 85.051_128_78);
    let y = ((90.0 + clamped_lat) * std::f64::consts::PI / 360.0)
        .tan()
        .ln()
        / (std::f64::consts::PI / 180.0)
        * ORIGIN_SHIFT
        / 180.0;
    (x, y)
}

/// 按行政区划 GeoJSON 多边形对 256×256 XYZ 瓦片执行像素级 Alpha 透明裁剪（仅保留区划内部像素）
pub fn clip_tile_bytes_to_geojson(
    bytes: &[u8],
    coord: XyzTileCoord,
    format: OutputTileFormat,
    aoi_geojson: &serde_json::Value,
) -> Result<Vec<u8>, CatalogError> {
    let mut rings_4326 = Vec::new();
    extract_geojson_rings_4326(aoi_geojson, &mut rings_4326);
    if rings_4326.is_empty() {
        return Ok(bytes.to_vec());
    }

    let tb = xyz_tile_bounds_3857(coord.z, coord.x, coord.y)?;
    let tile_w_m = (tb[2] - tb[0]).max(1e-6);
    let tile_h_m = (tb[3] - tb[1]).max(1e-6);

    let seq = NEXT_VSI_SEQ.fetch_add(1, Ordering::Relaxed);
    let ext = match format {
        OutputTileFormat::Webp => "webp",
        OutputTileFormat::Png => "png",
        OutputTileFormat::Jpeg => "jpg",
    };
    let mem_path = format!("/vsimem/clip_in_{seq}.{ext}");
    gdal::vsi::create_mem_file(&mem_path, bytes.to_vec())
        .map_err(|e| CatalogError::Internal(format!("写入内存裁剪瓦片失败: {e}")))?;

    let ds_res = Dataset::open(&mem_path);
    let ds = match ds_res {
        Ok(d) => d,
        Err(e) => {
            let _ = unlink_mem_file(&mem_path);
            return Err(CatalogError::Internal(format!("解码裁剪瓦片失败: {e}")));
        }
    };
    let (w, h) = ds.raster_size();
    let bands = ds.raster_count();
    let px_count = w * h;
    let r_buf = ds
        .rasterband(1)
        .and_then(|b| b.read_as::<u8>((0, 0), (w, h), (w, h), None))
        .map(|b| b.into_shape_and_vec().1)
        .unwrap_or_else(|_| vec![0u8; px_count]);
    let g_buf = if bands >= 2 {
        ds.rasterband(2)
            .and_then(|b| b.read_as::<u8>((0, 0), (w, h), (w, h), None))
            .map(|b| b.into_shape_and_vec().1)
            .unwrap_or_else(|_| r_buf.clone())
    } else {
        r_buf.clone()
    };
    let b_buf = if bands >= 3 {
        ds.rasterband(3)
            .and_then(|b| b.read_as::<u8>((0, 0), (w, h), (w, h), None))
            .map(|b| b.into_shape_and_vec().1)
            .unwrap_or_else(|_| r_buf.clone())
    } else {
        r_buf.clone()
    };
    let a_buf = if bands >= 4 {
        ds.rasterband(4)
            .and_then(|b| b.read_as::<u8>((0, 0), (w, h), (w, h), None))
            .map(|b| b.into_shape_and_vec().1)
            .unwrap_or_else(|_| vec![255u8; px_count])
    } else {
        vec![255u8; px_count]
    };
    drop(ds);
    let _ = unlink_mem_file(&mem_path);

    // 将 GeoJSON 环投影至瓦片像素坐标系 [0..w, 0..h]
    let rings_px: Vec<Vec<[f64; 2]>> = rings_4326
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|p| {
                    let (mx, my) = lonlat_to_mercator_xy(p[0], p[1]);
                    let px = (mx - tb[0]) / tile_w_m * (w as f64);
                    let py = (tb[3] - my) / tile_h_m * (h as f64);
                    [px, py]
                })
                .collect()
        })
        .collect();

    // 扫描线偶奇规则光栅化行政区划掩膜
    let mut mask = vec![false; px_count];
    let mut xs: Vec<f64> = Vec::with_capacity(32);
    for row in 0..h {
        let py = (row as f64) + 0.5;
        xs.clear();
        for ring in &rings_px {
            let n = ring.len();
            if n < 3 {
                continue;
            }
            for i in 0..n {
                let p1 = ring[i];
                let p2 = ring[(i + 1) % n];
                let y1 = p1[1];
                let y2 = p2[1];
                if (y1 <= py && y2 > py) || (y2 <= py && y1 > py) {
                    let t = (py - y1) / (y2 - y1);
                    xs.push(p1[0] + t * (p2[0] - p1[0]));
                }
            }
        }
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let row_off = row * w;
        for pair in xs.chunks_exact(2) {
            let x0 = (pair[0].ceil() as isize).clamp(0, w as isize) as usize;
            let x1 = (pair[1].floor() as isize + 1).clamp(0, w as isize) as usize;
            for col in x0..x1 {
                mask[row_off + col] = true;
            }
        }
    }

    let mut rgba = Vec::with_capacity(px_count * 4);
    let mut any_visible = false;
    for i in 0..px_count {
        if mask[i] && a_buf[i] > 0 {
            rgba.push(r_buf[i]);
            rgba.push(g_buf[i]);
            rgba.push(b_buf[i]);
            rgba.push(a_buf[i]);
            any_visible = true;
        } else {
            rgba.push(0);
            rgba.push(0);
            rgba.push(0);
            rgba.push(0);
        }
    }

    if !any_visible {
        return empty_tile_256(format);
    }
    encode_rgba_via_gdal(&rgba, w, h, format)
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

        let sar_inf = RasterStyleSpec::parse(Some("sar_inferno"), Some("sar")).unwrap();
        assert_eq!(
            sar_inf.canonical_signature(),
            "bands=sar_inferno:1&stretch=sar"
        );
        let sar_wat = RasterStyleSpec::parse(Some("sar_water:1"), Some("sar_water")).unwrap();
        assert_eq!(
            sar_wat.canonical_signature(),
            "bands=sar_water:1&stretch=sar_water"
        );
    }

    #[test]
    fn renders_16bit_skewed_sar_log_db_and_perceptual_colormaps() {
        let tmp = tempfile::tempdir().unwrap();
        let gtiff = DriverManager::get_driver_by_name("GTiff").unwrap();
        let sar_path = tmp.path().join("capella_skewed_16bit.tif");
        let mut ds = gtiff
            .create_with_band_type::<u16, _>(&sar_path, 64, 64, 1)
            .unwrap();
        ds.set_geo_transform(&[120.50, 0.001, 0.0, 31.30, 0.0, -0.001])
            .unwrap();
        let srs = SpatialRef::from_epsg(4326).unwrap();
        ds.set_spatial_ref(&srs).unwrap();

        // Simulate Capella linear amplitude skewness:
        // Left quarter = specular water (165), middle half = dark land/roads (220..280),
        // right strip = urban buildings (900), plus 8 extreme ship corner reflectors (8500).
        let mut pixels = vec![225_u16; 64 * 64];
        for r in 0..64 {
            for c in 0..64 {
                let idx = r * 64 + c;
                if c < 16 {
                    pixels[idx] = 165;
                } else if c < 52 {
                    pixels[idx] = 220 + ((r % 30) as u16) * 2;
                } else {
                    pixels[idx] = 880;
                }
            }
        }
        for k in 0..32 {
            pixels[(k % 64) * 64 + 60 + (k / 16)] = 1800 + (k as u16) * 210;
        }
        let mut b1 = ds.rasterband(1).unwrap();
        let _ = b1.set_no_data_value(Some(0.0));
        let mut buf = gdal::raster::Buffer::new((64, 64), pixels);
        b1.write((0, 0), (64, 64), &mut buf).unwrap();
        drop(b1);
        ds.flush_cache().unwrap();
        drop(ds);

        let bbox = [120.50, 31.236, 120.564, 31.30];

        // 1) Default mode auto-detects skewed 1-band 16-bit SAR and preserves both mid-land & highlight gradation
        let def_png = render_mosaic_window_in_process(
            std::slice::from_ref(&sar_path),
            "EPSG:4326",
            bbox,
            64,
            64,
            OutputTileFormat::Png,
            &RasterStyleSpec::default(),
        )
        .unwrap();
        let def_out = tmp.path().join("sar_def.png");
        std::fs::write(&def_out, &def_png).unwrap();
        let def_ds = Dataset::open(&def_out).unwrap();
        let gray = def_ds
            .rasterband(1)
            .unwrap()
            .read_as::<u8>((0, 0), (64, 64), (64, 64), None)
            .unwrap()
            .into_shape_and_vec()
            .1;
        let water_g = gray[32 * 64 + 6];
        let land_g = gray[32 * 64 + 32];
        let urban_g = gray[32 * 64 + 56];
        let corner_g = gray[31 * 64 + 61];
        assert!(
            water_g < 25 && land_g >= 50 && urban_g > land_g + 40 && urban_g < 245 && corner_g >= 250,
            "unexpected SAR log-dB gradation: water={water_g}, land={land_g}, urban={urban_g}, corner={corner_g}"
        );

        // 2) WaterCyan colormap highlights low-return water in bright cyan (B > R + 120)
        let wat_style = RasterStyleSpec::parse(Some("sar_water"), Some("sar_water")).unwrap();
        let wat_png = render_mosaic_window_in_process(
            std::slice::from_ref(&sar_path),
            "EPSG:4326",
            bbox,
            64,
            64,
            OutputTileFormat::Png,
            &wat_style,
        )
        .unwrap();
        let wat_out = tmp.path().join("sar_wat.png");
        std::fs::write(&wat_out, &wat_png).unwrap();
        let wat_ds = Dataset::open(&wat_out).unwrap();
        let wr = wat_ds.rasterband(1).unwrap().read_as::<u8>((0, 0), (64, 64), (64, 64), None).unwrap().into_shape_and_vec().1;
        let wb = wat_ds.rasterband(3).unwrap().read_as::<u8>((0, 0), (64, 64), (64, 64), None).unwrap().into_shape_and_vec().1;
        assert!(
            wb[32 * 64 + 6] > wr[32 * 64 + 6] + 120,
            "water should render bright cyan-blue in sar_water mode"
        );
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

    #[test]
    fn decloud_mosaic_replaces_top_cloud_with_clear_underlay_and_preserves_non_overlapping_cloud() {
        let tmp = tempfile::tempdir().unwrap();
        let gtiff = DriverManager::get_driver_by_name("GTiff").unwrap();
        let srs = SpatialRef::from_epsg(4326).unwrap();

        // Top scene (`top.tif`): covers west..east `[117.00..117.16]`, pure white cloud `(250,250,250)` everywhere,
        // with companion `top_cloud_mask.tif` marking the center `[16..48, 16..48]` as thick cloud (`weight = 2`).
        let top_path = tmp.path().join("top.tif");
        let top_mask_path = tmp.path().join("top_cloud_mask.tif");
        // Bottom scene (`bot.tif`): covers only left half `[117.00..117.08]`, clear green farmland `(40, 180, 50)`,
        // with companion `bot_cloud_mask.tif` 100% clear (`weight = 255`).
        let bot_path = tmp.path().join("bot.tif");
        let bot_mask_path = tmp.path().join("bot_cloud_mask.tif");

        {
            let mut ds = gtiff.create_with_band_type::<u8, _>(&top_path, 64, 64, 3).unwrap();
            ds.set_geo_transform(&[117.00, 0.0025, 0.0, 37.36, 0.0, -0.0025]).unwrap();
            ds.set_spatial_ref(&srs).unwrap();
            for b in 1..=3 {
                let mut rb = ds.rasterband(b).unwrap();
                let mut buf = Buffer::new((64, 64), vec![250_u8; 64 * 64]);
                rb.write((0, 0), (64, 64), &mut buf).unwrap();
            }
            let mut mds = gtiff.create_with_band_type::<u8, _>(&top_mask_path, 64, 64, 1).unwrap();
            mds.set_geo_transform(&[117.00, 0.0025, 0.0, 37.36, 0.0, -0.0025]).unwrap();
            mds.set_spatial_ref(&srs).unwrap();
            // Whole top scene is cloudy (`weight = 2`)
            let mut mbuf = Buffer::new((64, 64), vec![2_u8; 64 * 64]);
            mds.rasterband(1).unwrap().write((0, 0), (64, 64), &mut mbuf).unwrap();
        }
        {
            let mut ds = gtiff.create_with_band_type::<u8, _>(&bot_path, 32, 64, 3).unwrap();
            ds.set_geo_transform(&[117.00, 0.0025, 0.0, 37.36, 0.0, -0.0025]).unwrap();
            ds.set_spatial_ref(&srs).unwrap();
            for (b, val) in [(1, 40_u8), (2, 180_u8), (3, 50_u8)] {
                let mut rb = ds.rasterband(b).unwrap();
                let mut buf = Buffer::new((32, 64), vec![val; 32 * 64]);
                rb.write((0, 0), (32, 64), &mut buf).unwrap();
            }
            let mut mds = gtiff.create_with_band_type::<u8, _>(&bot_mask_path, 32, 64, 1).unwrap();
            mds.set_geo_transform(&[117.00, 0.0025, 0.0, 37.36, 0.0, -0.0025]).unwrap();
            mds.set_spatial_ref(&srs).unwrap();
            let mut mbuf = Buffer::new((32, 64), vec![255_u8; 32 * 64]);
            mds.rasterband(1).unwrap().write((0, 0), (32, 64), &mut mbuf).unwrap();
        }

        let style_decloud =
            RasterStyleSpec::parse_with_decloud(None, None, Some("1")).unwrap();
        assert!(style_decloud.decloud);
        assert_eq!(
            style_decloud.canonical_signature(),
            "bands=auto&stretch=default&decloud=1"
        );

        let png = render_mosaic_window_in_process(
            &[top_path, bot_path],
            "EPSG:4326",
            [117.00, 37.20, 117.16, 37.36],
            64,
            64,
            OutputTileFormat::Png,
            &style_decloud,
        )
        .unwrap();

        let out_tmp = tmp.path().join("rendered.png");
        std::fs::write(&out_tmp, &png).unwrap();
        let out_ds = Dataset::open(&out_tmp).unwrap();
        let r = out_ds.rasterband(1).unwrap().read_as::<u8>((0, 0), (64, 64), (64, 64), None).unwrap().into_shape_and_vec().1;
        let g = out_ds.rasterband(2).unwrap().read_as::<u8>((0, 0), (64, 64), (64, 64), None).unwrap().into_shape_and_vec().1;
        let a = out_ds.rasterband(4).unwrap().read_as::<u8>((0, 0), (64, 64), (64, 64), None).unwrap().into_shape_and_vec().1;

        // Left half (`x = 12, y = 32`, overlapped by clear bottom scene): cloud replaced by green `(40, 180)`!
        assert_eq!(r[32 * 64 + 12], 40);
        assert_eq!(g[32 * 64 + 12], 180);
        assert_eq!(a[32 * 64 + 12], 255);

        // Right half (`x = 48, y = 32`, NO clear scene underneath): cloud is cleanly removed (`alpha = 0`) when decloud=1!
        assert_eq!(a[32 * 64 + 48], 0);
    }

    #[test]
    fn cloudy_sentinel2_scl_scene_renders_bright_clear_ground_without_black_holes() {
        let tmp = tempfile::tempdir().unwrap();
        let s2_path = tmp.path().join("s2_cloudy_scl.tif");
        let gtiff = DriverManager::get_driver_by_name("GTiff").unwrap();
        let mut srs = SpatialRef::from_epsg(4326).unwrap();
        srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);

        {
            let mut ds = gtiff.create_with_band_type::<u16, _>(&s2_path, 64, 64, 5).unwrap();
            ds.set_geo_transform(&[117.00, 0.0025, 0.0, 37.36, 0.0, -0.0025]).unwrap();
            ds.set_spatial_ref(&srs).unwrap();

            // Left 60% (`x < 38`) = clear winter farmland (`DN ~ 600..1600`);
            // Right 40% (`x >= 38`) = thick white cloud (`DN = 12500`) with Band 5 SCL Alpha = 0.
            for (b, desc, base_ground) in [
                (1, "Red (B04)", 1150_u16),
                (2, "Green (B03)", 960_u16),
                (3, "Blue (B02)", 680_u16),
                (4, "NIR (B08)", 2500_u16),
            ] {
                let mut pixels = vec![0_u16; 64 * 64];
                for y in 0..64 {
                    for x in 0..64 {
                        pixels[y * 64 + x] = if x < 38 {
                            base_ground + ((x * 12 + y * 5) as u16)
                        } else {
                            12_500
                        };
                    }
                }
                let mut rb = ds.rasterband(b).unwrap();
                rb.set_description(desc).unwrap();
                rb.set_no_data_value(Some(0.0)).unwrap();
                let mut buf = Buffer::new((64, 64), pixels);
                rb.write((0, 0), (64, 64), &mut buf).unwrap();
            }

            let mut scl_alpha = vec![65535_u16; 64 * 64];
            for y in 0..64 {
                for x in 38..64 {
                    scl_alpha[y * 64 + x] = 0;
                }
            }
            let mut ab = ds.rasterband(5).unwrap();
            ab.set_color_interpretation(ColorInterpretation::AlphaBand).unwrap();
            ab.set_description("Cloud mask from Sentinel-2 SCL (0 = cloud/shadow/nodata)").unwrap();
            let mut abuf = Buffer::new((64, 64), scl_alpha);
            ab.write((0, 0), (64, 64), &mut abuf).unwrap();
        }

        let png = render_window_in_process(
            s2_path,
            "EPSG:4326",
            [117.00, 37.20, 117.16, 37.36],
            64,
            64,
            OutputTileFormat::Png,
        )
        .unwrap();

        let out_tmp = tmp.path().join("s2_rendered.png");
        std::fs::write(&out_tmp, &png).unwrap();
        let out_ds = Dataset::open(&out_tmp).unwrap();
        let r = out_ds.rasterband(1).unwrap().read_as::<u8>((0, 0), (64, 64), (64, 64), None).unwrap().into_shape_and_vec().1;
        let a = out_ds.rasterband(4).unwrap().read_as::<u8>((0, 0), (64, 64), (64, 64), None).unwrap().into_shape_and_vec().1;

        // Clear ground (`x = 18, y = 32`) must be bright & clearly visible (`R >= 90`), NOT crushed black!
        assert!(
            r[32 * 64 + 18] >= 90,
            "expected clear ground R >= 90, got {}",
            r[32 * 64 + 18]
        );
        assert_eq!(a[32 * 64 + 18], 255);

        // Cloud region (`x = 50, y = 32`) in single-scene view must render as opaque white cloud (`255`), NOT black/transparent holes!
        assert!(r[32 * 64 + 50] >= 250);
        assert_eq!(a[32 * 64 + 50], 255);
    }

    #[test]
    fn rasterize_samples_mask_png_supports_roi_ignore_and_annotations() {
        let now = serde_json::from_value(serde_json::json!("2026-12-24T00:00:00Z")).unwrap();
        let ds_id = serde_json::from_value(serde_json::json!(
            "00000000-0000-0000-0000-000000000001"
        ))
        .unwrap();
        let roi_sample = DatasetSampleFeature {
            sample_id: serde_json::from_value(serde_json::json!(
                "00000000-0000-0000-0000-000000000010"
            ))
            .unwrap(),
            dataset_id: ds_id,
            project_id: None,
            source_id: None,
            feature_kind: "ROI_BOX".into(),
            class_id: 0,
            class_name: "ROI".into(),
            class_color: "#f59e0b".into(),
            sample_split: "train".into(),
            geometry: serde_json::json!({
                "type": "Polygon",
                "coordinates": [[[117.02, 37.22], [117.08, 37.22], [117.08, 37.28], [117.02, 37.28], [117.02, 37.22]]]
            }),
            bbox: [117.02, 37.22, 117.08, 37.28],
            area_m2: 1000.0,
            source_item_id: None,
            notes: None,
            properties: serde_json::json!({}),
            created_by: Some("admin".into()),
            created_at: now,
            updated_at: now,
        };
        let parcel_sample = DatasetSampleFeature {
            sample_id: serde_json::from_value(serde_json::json!(
                "00000000-0000-0000-0000-000000000011"
            ))
            .unwrap(),
            dataset_id: ds_id,
            project_id: None,
            source_id: None,
            feature_kind: "ANNOTATION".into(),
            class_id: 2,
            class_name: "设施大棚".into(),
            class_color: "#f59e0b".into(),
            sample_split: "train".into(),
            geometry: serde_json::json!({
                "type": "Polygon",
                "coordinates": [[[117.04, 37.24], [117.06, 37.24], [117.06, 37.26], [117.04, 37.26], [117.04, 37.24]]]
            }),
            bbox: [117.04, 37.24, 117.06, 37.26],
            area_m2: 200.0,
            source_item_id: None,
            notes: None,
            properties: serde_json::json!({}),
            created_by: Some("admin".into()),
            created_at: now,
            updated_at: now,
        };

        let png = rasterize_samples_mask_png(
            &[roi_sample, parcel_sample],
            [117.00, 37.20, 117.10, 37.30],
            100,
            100,
            true,
        )
        .unwrap();

        let tmp = tempfile::tempdir().unwrap();
        let mask_path = tmp.path().join("mask.png");
        std::fs::write(&mask_path, &png).unwrap();
        let ds = Dataset::open(&mask_path).unwrap();
        assert_eq!(ds.raster_count(), 1);
        let data = ds
            .rasterband(1)
            .unwrap()
            .read_as::<u8>((0, 0), (100, 100), (100, 100), None)
            .unwrap()
            .into_shape_and_vec()
            .1;
        // Outside ROI_BOX (top-left pixel 5,5 => lon=117.005, lat=37.295) => ignore_index 255
        assert_eq!(data[5 * 100 + 5], 255);
        // Inside ROI_BOX but outside ANNOTATION (pixel 25,75 => lon=117.025, lat=37.225) => reliable background 0
        assert_eq!(data[75 * 100 + 25], 0);
        // Inside ANNOTATION (center pixel 50,50 => lon=117.05, lat=37.25) => class_id 2
        assert_eq!(data[50 * 100 + 50], 2);
    }

    #[test]
    fn grid_patch_mask_keeps_exact_512_size_with_buffer_ignore_index() {
        let now = serde_json::from_value(serde_json::json!("2026-12-24T00:00:00Z")).unwrap();
        let ds_id = serde_json::from_value(serde_json::json!(
            "00000000-0000-0000-0000-000000000001"
        ))
        .unwrap();
        // tile_size = 512, overlap = 64 => pad_px = 32, core_px = 448
        // patch_bbox spans [0.0, 0.0, 0.512, 0.512], core_bbox spans [0.032, 0.032, 0.480, 0.480]
        let patch_bbox = [0.0, 0.0, 0.512, 0.512];
        let core_bbox = [0.032, 0.032, 0.480, 0.480];
        let parcel = DatasetSampleFeature {
            sample_id: serde_json::from_value(serde_json::json!(
                "00000000-0000-0000-0000-000000000022"
            ))
            .unwrap(),
            dataset_id: ds_id,
            project_id: None,
            source_id: None,
            feature_kind: "ANNOTATION".into(),
            class_id: 1,
            class_name: "耕地".into(),
            class_color: "#2ecc71".into(),
            sample_split: "train".into(),
            geometry: serde_json::json!({
                "type": "Polygon",
                "coordinates": [[[0.200, 0.200], [0.300, 0.200], [0.300, 0.300], [0.200, 0.300], [0.200, 0.200]]]
            }),
            bbox: [0.200, 0.200, 0.300, 0.300],
            area_m2: 1000.0,
            source_item_id: None,
            notes: None,
            properties: serde_json::json!({}),
            created_by: Some("admin".into()),
            created_at: now,
            updated_at: now,
        };

        let png = rasterize_grid_patch_mask_png(&[core_bbox], &[parcel], patch_bbox, 512).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("grid_512.png");
        std::fs::write(&p, &png).unwrap();
        let ds = Dataset::open(&p).unwrap();
        assert_eq!(ds.raster_size(), (512, 512));
        let data = ds
            .rasterband(1)
            .unwrap()
            .read_as::<u8>((0, 0), (512, 512), (512, 512), None)
            .unwrap()
            .into_shape_and_vec()
            .1;
        // Outer 32px buffer ring (e.g. x=10, y=10) belongs to uncompleted neighbor => 255
        assert_eq!(data[10 * 512 + 10], 255);
        // Inside 448x448 core background (e.g. x=60, y=60) => 0
        assert_eq!(data[60 * 512 + 60], 0);
        // Inside drawn parcel (x=256, y=256) => 1
        assert_eq!(data[256 * 512 + 256], 1);
    }
}
