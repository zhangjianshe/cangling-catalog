//! 高分系列原始影像 (`cangling-data`) GPU 预处理本地流式调用与多机分布式 Worker 结果归档适配层

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{OnceLock, RwLock};

use catalog_core::{
    AvailabilityStatus, CatalogError, GeometryGranularity, ImageryAsset, ImageryItem, RasterMeta,
    SensorType, StorageBackendKind, compute_canonical_hash,
};
use catalog_geo::NormalizedFootprint;
use catalog_storage::{CatalogRepository, PosixStorage, posix::compute_file_sha256};
use chrono::{DateTime, Utc};
use gdal::{Dataset, Metadata as _};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use uuid::Uuid;

use crate::{LocalRasterIngestOptions, PreparedArchiveBundle};

/// 修复 `cangling-data` 生成的 `accuracy_report.html` 中 `.ql-mid` Flex 容器未约束子图 `min-width: 0` 导致快视图向右溢出遮挡经度标签的排版缺陷，并统一品牌抬头为 `ImageBot Spatial Data Engine`。
pub fn normalize_accuracy_report_html_bytes(bytes: Vec<u8>) -> Vec<u8> {
    let Ok(mut html) = String::from_utf8(bytes) else {
        return Vec::new();
    };
    const PATCH_MARKER: &str = "/* cc-ql-layout-fix */";
    const CSS_FIX: &str = "\n    /* cc-ql-layout-fix */\n    .ql-frame { overflow: hidden; min-width: 0; box-sizing: border-box; }\n    .ql-mid { display: grid !important; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 8px; width: 100%; min-width: 0; }\n    .ql-img { width: 100% !important; max-width: 100% !important; max-height: 240px; height: auto; min-width: 0; object-fit: contain; display: block; margin: 0 auto; }\n    .ql-compass { white-space: nowrap; }\n";

    if !html.contains(PATCH_MARKER) {
        if let Some(idx) = html.find("</style>") {
            html.insert_str(idx, CSS_FIX);
        } else if let Some(idx) = html.find("</head>") {
            let block = format!("  <style>{CSS_FIX}  </style>\n");
            html.insert_str(idx, &block);
        }
    }
    if html.contains("Cangling Spatial Data Engine") {
        html = html.replace("Cangling Spatial Data Engine", "ImageBot Spatial Data Engine");
    }
    html.into_bytes()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GfDispatchMode {
    /// 编目节点本机直接拉起 `cangling-data run --json-progress` 执行预处理
    Local,
    /// 将任务置于 `PENDING` (`GF_PREPROC`) 队列，等待一台或多台 GPU 节点上的 `cangling-data worker` 并发认领
    Worker,
}

#[derive(Debug, Clone)]
pub struct GfPreprocSettings {
    pub bin_path: PathBuf,
    pub mode: GfDispatchMode,
    pub device: String,
    pub cog_compress: String,
    pub emit_visual_cog: bool,
    pub pan_sharpen: String,
    pub target_crs: String,
    pub base_data_dir: Option<PathBuf>,
    pub default_dem: Option<PathBuf>,
    pub default_ref_raster: Option<PathBuf>,
    pub tile_size: usize,
}

#[derive(Debug, Clone, Default)]
struct GfRuntimeOverrides {
    emit_visual_cog: Option<bool>,
    cog_compress: Option<String>,
    pan_sharpen: Option<String>,
    target_crs: Option<String>,
    base_data_dir: Option<Option<PathBuf>>,
    default_dem: Option<Option<PathBuf>>,
    default_ref_raster: Option<Option<PathBuf>>,
}

fn gf_runtime_overrides_cell() -> &'static RwLock<GfRuntimeOverrides> {
    static CELL: OnceLock<RwLock<GfRuntimeOverrides>> = OnceLock::new();
    CELL.get_or_init(|| RwLock::new(GfRuntimeOverrides::default()))
}

/// 规范化并校验高分目标投影坐标系参数（缺省为 `EPSG:4490` CGCS2000）。
pub fn normalize_gf_target_crs(raw: &str) -> Result<String, CatalogError> {
    let norm = raw.trim().to_ascii_uppercase();
    match norm.as_str() {
        "" | "CGCS2000" | "CGC2000" | "EPSG:4490" | "4490" => Ok("EPSG:4490".into()),
        "CGCS2000_GK3" | "CGCS2000_3DEG" | "GK3" => Ok("CGCS2000_GK3".into()),
        "CGCS2000_GK6" | "CGCS2000_6DEG" | "GK6" => Ok("CGCS2000_GK6".into()),
        "WGS84" | "EPSG:4326" | "4326" => Ok("EPSG:4326".into()),
        "WGS84_UTM" | "UTM" => Ok("WGS84_UTM".into()),
        "WEB_MERCATOR" | "EPSG:3857" | "3857" => Ok("EPSG:3857".into()),
        other => {
            let num_str = other.strip_prefix("EPSG:").unwrap_or(other).trim();
            let code: u32 = num_str.parse().map_err(|_| {
                CatalogError::InvalidInput(format!(
                    "不支持的目标投影坐标系 `{raw}`，请输入 CGCS2000 (EPSG:4490)、CGCS2000_GK3、CGCS2000_GK6、EPSG:4326、WGS84_UTM、EPSG:3857 或有效 EPSG:<code>"
                ))
            })?;
            gdal::spatial_ref::SpatialRef::from_epsg(code).map_err(|e| {
                CatalogError::InvalidInput(format!("无效的 EPSG 投影编码 EPSG:{code}: {e}"))
            })?;
            Ok(format!("EPSG:{code}"))
        }
    }
}

/// 更新运行时高分系列预处理策略覆盖项（由管理员在“自动流水线配置 -> GF系列”保存或服务启动加载持久化配置时同步）。
pub fn update_gf_runtime_overrides(
    emit_visual_cog: Option<bool>,
    cog_compress: Option<&str>,
    pan_sharpen: Option<&str>,
    target_crs: Option<&str>,
) {
    if let Ok(mut guard) = gf_runtime_overrides_cell().write() {
        if let Some(emit) = emit_visual_cog {
            guard.emit_visual_cog = Some(emit);
        }
        if let Some(comp) = cog_compress
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| matches!(s.as_str(), "zstd" | "lzw" | "deflate"))
        {
            guard.cog_compress = Some(comp);
        }
        if let Some(ps) = pan_sharpen
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| matches!(s.as_str(), "gram-schmidt" | "none"))
        {
            guard.pan_sharpen = Some(ps);
        }
        if let Some(crs_raw) = target_crs
            && let Ok(norm) = normalize_gf_target_crs(crs_raw)
        {
            guard.target_crs = Some(norm);
        }
    }
}

/// 更新运行时基础空间数据目录（`CANGLING_BASE_DATA_DIR`）与默认高程/基准影像覆盖项。
pub fn update_gf_base_data_overrides(
    base_data_dir: Option<Option<PathBuf>>,
    default_dem: Option<Option<PathBuf>>,
    default_ref_raster: Option<Option<PathBuf>>,
) {
    if let Ok(mut guard) = gf_runtime_overrides_cell().write() {
        if let Some(dir) = base_data_dir {
            guard.base_data_dir = Some(dir);
        }
        if let Some(dem) = default_dem {
            guard.default_dem = Some(dem);
        }
        if let Some(rf) = default_ref_raster {
            guard.default_ref_raster = Some(rf);
        }
    }
}

/// 读取当前生效（含未建目录原始路径）的基础空间数据目录配置项，供管理界面回显。
pub fn current_gf_base_data_config() -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let rt = gf_runtime_overrides_cell()
        .read()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_default();
    let env_base = std::env::var("CANGLING_BASE_DATA_DIR")
        .ok()
        .or_else(|| std::env::var("CATALOG_BASE_DATA_DIR").ok())
        .or_else(|| std::env::var("GF_BASE_DATA_DIR").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let env_dem = std::env::var("CATALOG_GF_DEFAULT_DEM")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let env_ref = std::env::var("CATALOG_GF_DEFAULT_REF_RASTER")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    (
        rt.base_data_dir.unwrap_or(env_base),
        rt.default_dem.unwrap_or(env_dem),
        rt.default_ref_raster.unwrap_or(env_ref),
    )
}

impl GfPreprocSettings {
    pub fn from_env() -> Self {
        let bin_path = std::env::var("CATALOG_DATA_PREPROC_BIN")
            .ok()
            .or_else(|| std::env::var("CATALOG_GF_PREPROC_BIN").ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(discover_default_gf_binary);

        let mode = match std::env::var("CATALOG_GF_PREPROC_MODE")
            .unwrap_or_else(|_| "local".into())
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "worker" | "distributed" | "queue" => GfDispatchMode::Worker,
            _ => GfDispatchMode::Local,
        };

        let device = std::env::var("CATALOG_GF_COMPUTE_DEVICE")
            .ok()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| matches!(s.as_str(), "auto" | "gpu" | "cpu"))
            .unwrap_or_else(|| "auto".into());

        let env_cog_compress = std::env::var("CATALOG_GF_COG_COMPRESS")
            .ok()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| matches!(s.as_str(), "zstd" | "lzw" | "deflate"))
            .unwrap_or_else(|| "zstd".into());

        let env_emit_visual_cog = std::env::var("CATALOG_GF_EMIT_VISUAL_COG")
            .ok()
            .map(|s| {
                !matches!(
                    s.trim().to_ascii_lowercase().as_str(),
                    "0" | "false" | "no" | "off"
                )
            })
            .unwrap_or_else(|| {
                !std::env::var("GF_NO_VISUAL_COG").ok().is_some_and(|s| {
                    matches!(
                        s.trim().to_ascii_lowercase().as_str(),
                        "1" | "true" | "yes" | "on"
                    )
                })
            });

        let env_pan_sharpen = std::env::var("CATALOG_GF_PAN_SHARPEN")
            .ok()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| matches!(s.as_str(), "gram-schmidt" | "none"))
            .unwrap_or_else(|| "gram-schmidt".into());

        let env_target_crs = std::env::var("CATALOG_GF_TARGET_CRS")
            .ok()
            .or_else(|| std::env::var("GF_TARGET_CRS").ok())
            .and_then(|s| normalize_gf_target_crs(&s).ok())
            .unwrap_or_else(|| "EPSG:4490".into());

        let rt = gf_runtime_overrides_cell()
            .read()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default();
        let cog_compress = rt.cog_compress.unwrap_or(env_cog_compress);
        let emit_visual_cog = rt.emit_visual_cog.unwrap_or(env_emit_visual_cog);
        let pan_sharpen = rt.pan_sharpen.unwrap_or(env_pan_sharpen);
        let target_crs = rt.target_crs.unwrap_or(env_target_crs);

        let (raw_base_dir, raw_dem, raw_ref) = current_gf_base_data_config();
        let base_data_dir = raw_base_dir.filter(|p| p.is_dir());
        let default_dem = raw_dem.filter(|p| p.exists());
        let default_ref_raster = raw_ref.filter(|p| p.exists());

        let tile_size = std::env::var("CATALOG_GF_TILE_SIZE")
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(2048)
            .clamp(256, 4096);

        Self {
            bin_path,
            mode,
            device,
            cog_compress,
            emit_visual_cog,
            pan_sharpen,
            target_crs,
            base_data_dir,
            default_dem,
            default_ref_raster,
            tile_size,
        }
    }
}

fn discover_default_gf_binary() -> PathBuf {
    let candidates = [
        PathBuf::from("/zjs/satway/dev/cangling-data/target/release/cangling-data"),
        PathBuf::from("/zjs/satway/dev/cangling-data/target/debug/cangling-data"),
        PathBuf::from("../cangling-data/target/release/cangling-data"),
        PathBuf::from("/usr/local/bin/cangling-data"),
    ];
    for c in candidates {
        if c.is_file() {
            return c;
        }
    }
    PathBuf::from("cangling-data")
}

const MAX_ZIP_EXTRACTED_BYTES: u64 = 64 * 1024 * 1024 * 1024; // 64 GiB safety cap

/// 判断文件名是否为 `.tar.gz` / `.tgz` / `.tar` 压缩包。
pub fn is_tar_archive_name(file_name: &str) -> bool {
    let lower = file_name.trim().to_ascii_lowercase();
    lower.ends_with(".tar.gz") || lower.ends_with(".tgz") || lower.ends_with(".tar")
}

/// 判断文件名是否为 `.zip` 压缩包。
pub fn is_zip_archive_name(file_name: &str) -> bool {
    file_name.trim().to_ascii_lowercase().ends_with(".zip")
}

/// 判断文件名是否为支持的整景压缩包（`.tar.gz` / `.tgz` / `.tar` / `.zip`）。
pub fn is_gf_archive_name(file_name: &str) -> bool {
    is_tar_archive_name(file_name) || is_zip_archive_name(file_name)
}

/// 仅读取 `.zip` 中央目录（不解压像素数据，亚毫秒级），检测包内是否含有 `.rpb` / `.rpc` / `_rpc.txt` 有理多项式几何模型文件。
pub fn zip_contains_rpc_sidecar(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(archive) = zip::ZipArchive::new(std::io::BufReader::new(file)) else {
        return false;
    };
    for name in archive.file_names() {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".rpb") || lower.ends_with(".rpc") || lower.ends_with("_rpc.txt") {
            return true;
        }
    }
    false
}

/// 安全解压 `.zip` 卫星景压缩包至目标临时目录（防 Zip-Slip 路径穿越、防软链接逃逸、防超大解压炸弹）。
pub fn safe_unpack_zip_to_dir(zip_path: &Path, dest: &Path) -> Result<(), CatalogError> {
    let file = std::fs::File::open(zip_path).map_err(|e| {
        CatalogError::NotFound(format!("打开 ZIP 压缩包失败 {}: {e}", zip_path.display()))
    })?;
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(|e| {
        CatalogError::InvalidInput(format!(
            "解析 ZIP 压缩包目录结构失败 {}: {e}",
            zip_path.display()
        ))
    })?;
    let mut total_bytes = 0u64;
    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| CatalogError::InvalidInput(format!("读取 ZIP 条目 #{idx} 失败: {e}")))?;
        if entry.is_symlink() {
            return Err(CatalogError::InvalidInput(
                "拒绝解压包含符号链接的 ZIP 压缩包".into(),
            ));
        }
        let Some(rel_path) = entry.enclosed_name() else {
            return Err(CatalogError::InvalidInput(format!(
                "拒绝包含越界路径的 ZIP 条目: {}",
                entry.name()
            )));
        };
        let out_path = dest.join(&rel_path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path).map_err(|e| {
                CatalogError::Internal(format!("创建解压子目录 {} 失败: {e}", out_path.display()))
            })?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                CatalogError::Internal(format!("创建解压父目录 {} 失败: {e}", parent.display()))
            })?;
        }
        let remaining = MAX_ZIP_EXTRACTED_BYTES.saturating_sub(total_bytes);
        let mut out_file = std::fs::File::create(&out_path).map_err(|e| {
            CatalogError::Internal(format!("创建解压目标文件 {} 失败: {e}", out_path.display()))
        })?;
        let mut limited = (&mut entry).take(remaining.saturating_add(1));
        let written = std::io::copy(&mut limited, &mut out_file).map_err(|e| {
            CatalogError::InvalidInput(format!("解压 ZIP 条目 {} 失败: {e}", out_path.display()))
        })?;
        total_bytes = total_bytes.saturating_add(written);
        if total_bytes > MAX_ZIP_EXTRACTED_BYTES {
            return Err(CatalogError::InvalidInput(format!(
                "ZIP 压缩包解压总大小超过安全上限 ({MAX_ZIP_EXTRACTED_BYTES} bytes)"
            )));
        }
    }
    Ok(())
}

/// 判断一个目录是否为已解包的高分 L1A 景目录（同时包含 `.tif`/`.tiff` 与 `.rpb`/`_rpc.txt` 有理多项式模型文件）。
/// 若是，扫描器应将整个目录视为单一逻辑景（以便 `cangling-data` 自动配对并融合 `MSS` + `PAN`）。
pub fn is_unpacked_gf_scene_dir(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut has_tif = false;
    let mut has_rpc_sidecar = false;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".tif") || name.ends_with(".tiff") {
            has_tif = true;
        } else if name.ends_with(".rpb") || name.ends_with(".rpc") || name.ends_with("_rpc.txt") {
            has_rpc_sidecar = true;
        }
        if has_tif && has_rpc_sidecar {
            return true;
        }
    }
    false
}

/// 判断单个栅格文件是否携带 `.rpb` / `*_rpc.txt` 伴随文件或内嵌 GDAL `RPC` 模型域（适合交由 `cangling-data` 正射处理）。
pub fn has_rpc_camera_model(raster_path: &Path) -> bool {
    let Some(stem) = raster_path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    if let Some(parent) = raster_path.parent() {
        let stem_lower = stem.to_ascii_lowercase();
        if let Ok(entries) = std::fs::read_dir(parent) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if name == format!("{stem_lower}.rpb")
                    || name == format!("{stem_lower}.rpc")
                    || name == format!("{stem_lower}_rpc.txt")
                {
                    return true;
                }
            }
        }
    }
    if let Ok(ds) = Dataset::open(raster_path)
        && let Some(rpc_dom) = ds.metadata_domain("RPC")
        && !rpc_dom.is_empty()
    {
        // 若单文件 GeoTIFF 已具备投影坐标系（如 UTM / 高斯投影，常见于 Capella GEO/GEC 或商业正射产品附带参考 RPC 标签）
        // 且拥有合法非单位矩阵 GeoTransform，绝不可误判为未正射 L1A 景二次跑常高程 RPC 重投影（否则会引入数十米侧视高程视差偏移）。
        let already_projected_ortho = ds
            .spatial_ref()
            .ok()
            .is_some_and(|srs| srs.is_projected())
            && ds.geo_transform().ok().is_some_and(|gt| {
                let is_identity = gt[0].abs() < 1e-9
                    && (gt[1] - 1.0).abs() < 1e-9
                    && gt[2].abs() < 1e-9
                    && gt[3].abs() < 1e-9
                    && gt[4].abs() < 1e-9
                    && (gt[5].abs() - 1.0).abs() < 1e-9;
                !is_identity && gt[1].abs() > 0.0 && gt[5].abs() > 0.0
            });
        if !already_projected_ortho {
            return true;
        }
    }
    false
}

/// 判断给定输入路径与文件名是否应直接路由至 `cangling-data` 高分预处理引擎。
pub fn should_route_to_gf_preproc(path: &Path, file_name: &str) -> bool {
    if is_tar_archive_name(file_name) {
        return true;
    }
    if is_zip_archive_name(file_name) && path.is_file() {
        return zip_contains_rpc_sidecar(path);
    }
    if path.is_dir() && is_unpacked_gf_scene_dir(path) {
        return true;
    }
    if path.is_file() && has_rpc_camera_model(path) {
        return true;
    }
    false
}

/// 计算单文件或已解包高分景目录的确定性总字节数与 SHA-256 指纹（保证目录扫描幂等去重）。
pub async fn compute_gf_input_sha256(path: &Path) -> Result<(u64, String), CatalogError> {
    if path.is_file() {
        return compute_file_sha256(path).await;
    }
    let dir = path.to_path_buf();
    let entries = tokio::task::spawn_blocking(move || -> Result<Vec<PathBuf>, CatalogError> {
        let mut files = Vec::new();
        for e in std::fs::read_dir(&dir).map_err(|err| {
            CatalogError::NotFound(format!("读取高分景目录失败 {}: {err}", dir.display()))
        })? {
            let e = e.map_err(|err| CatalogError::Internal(format!("读取目录项失败: {err}")))?;
            let p = e.path();
            if p.is_file() {
                files.push(p);
            }
        }
        files.sort();
        Ok(files)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("高分目录哈希线程异常退出: {e}")))??;

    let mut total_size = 0u64;
    let mut combined = Sha256::new();
    for f in entries {
        let (sz, sha) = compute_file_sha256(&f).await?;
        total_size = total_size.saturating_add(sz);
        if let Some(name) = f.file_name().and_then(|s| s.to_str()) {
            combined.update(name.as_bytes());
        }
        combined.update(b":");
        combined.update(sha.as_bytes());
        combined.update(b"\n");
    }
    Ok((total_size, format!("{:x}", combined.finalize())))
}

/// 与 `cangling-data` `--json-progress` 标准输出及 Worker HTTP 回调对齐的进度结构。
#[derive(Debug, Clone, Deserialize)]
pub struct GfCliProgressLine {
    pub stage: String,
    pub percent: f32,
    pub message: String,
}

pub fn translate_gf_stage_cn(stage: &str, raw_msg: &str) -> String {
    let trimmed = raw_msg.trim();
    // If cangling-data already emitted a localized Chinese sub-stage message, show it verbatim!
    let has_cjk = trimmed
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    match stage {
        "unpack_and_probe" => {
            if has_cjk {
                trimmed.to_string()
            } else {
                "正在解包影像数据并执行元数据与几何模型预检".into()
            }
        }
        "load_dem" => "正在加载 DEM 地形高程网格".into(),
        "auto_coregister" => "正在基于参考正射底图自动校准几何位置".into(),
        "fit_pan_fusion" => "正在拟合 4 波段近红外补偿全色锐化模型".into(),
        "ortho_and_fuse" => {
            if has_cjk {
                trimmed.to_string()
            } else {
                format!("正在执行正射纠正与多波段对齐融合 ({trimmed})")
            }
        }
        "cloud_and_dehaze" => {
            if has_cjk {
                trimmed.to_string()
            } else {
                "正在执行自适应 HOT 薄云退霾与软羽化云掩膜提取".into()
            }
        }
        "cog_encode" => {
            if has_cjk {
                trimmed.to_string()
            } else {
                "正在封装标准 ZSTD COG 金字塔、内嵌 CANGLING 元数据与快视图".into()
            }
        }
        "radiometric_and_gpu_overviews" => {
            if has_cjk {
                trimmed.to_string()
            } else if trimmed.is_empty() {
                "正在执行 Auto-DOS 去雾增强与 GPU 金字塔多级下采样".into()
            } else {
                format!("正在执行 Auto-DOS 去雾与金字塔构建 ({trimmed})")
            }
        }
        "encode_cog_and_quicklook" => {
            if has_cjk {
                trimmed.to_string()
            } else if trimmed.is_empty() {
                "正在单次写出标准 COG 与透明 WebP 快视图".into()
            } else {
                format!("正在压缩写出标准 COG 与快视图 ({trimmed})")
            }
        }
        "done" => "高分 GPU 预处理已完成，正在校验并归档至对象存储".into(),
        _ => trimmed.to_string(),
    }
}

/// 本机异步调用 `cangling-data run --json-progress`，实时刷新任务进度并将生成的双 COG + 快视图归档入库。
#[allow(clippy::too_many_arguments)]
pub async fn run_local_gf_preproc_and_archive(
    repo: Option<&CatalogRepository>,
    storage: &PosixStorage,
    job_id: Option<Uuid>,
    input_path: &Path,
    raw_href: &str,
    raw_size_bytes: u64,
    raw_sha256: &str,
    file_name: &str,
    opts: LocalRasterIngestOptions,
) -> Result<PreparedArchiveBundle, CatalogError> {
    run_local_gf_preproc_with_overrides(
        repo,
        storage,
        job_id,
        input_path,
        None,
        None,
        raw_href,
        raw_size_bytes,
        raw_sha256,
        file_name,
        opts,
        |_, _| {},
    )
    .await
}

/// 支持自定义单任务的 `dem_override` / `ref_raster_override` 及实时进度回调钩子的本机 `cangling-data` 子进程执行器。
#[allow(clippy::too_many_arguments)]
pub async fn run_local_gf_preproc_with_overrides<F>(
    repo: Option<&CatalogRepository>,
    storage: &PosixStorage,
    job_id: Option<Uuid>,
    input_path: &Path,
    dem_override: Option<&Path>,
    ref_raster_override: Option<&Path>,
    raw_href: &str,
    raw_size_bytes: u64,
    raw_sha256: &str,
    file_name: &str,
    opts: LocalRasterIngestOptions,
    mut on_progress: F,
) -> Result<PreparedArchiveBundle, CatalogError>
where
    F: FnMut(u8, &str),
{
    let settings = GfPreprocSettings::from_env();
    let run_id = job_id.unwrap_or_else(Uuid::new_v4);
    let out_dir = storage
        .root()
        .join("staging")
        .join(format!("gf_preproc_{run_id}"));
    tokio::fs::create_dir_all(&out_dir)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建 GF 预处理暂存目录失败: {e}")))?;

    let mut cmd = Command::new(&settings.bin_path);
    cmd.arg("run")
        .arg("--input")
        .arg(input_path)
        .arg("--output-dir")
        .arg(&out_dir)
        .arg("--device")
        .arg(&settings.device)
        .arg("--cog-compress")
        .arg(&settings.cog_compress)
        .arg("--pan-sharpen")
        .arg(&settings.pan_sharpen)
        .arg("--target-crs")
        .arg(&settings.target_crs)
        .arg("--tile-size")
        .arg(settings.tile_size.to_string())
        .arg("--json-progress")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if !settings.emit_visual_cog {
        cmd.arg("--no-visual-cog");
    }

    if let Some(ref base_dir) = settings.base_data_dir {
        cmd.env("CANGLING_BASE_DATA_DIR", base_dir);
        cmd.arg("--base-data-dir").arg(base_dir);
    }
    if let Some(dem) = dem_override.or(settings.default_dem.as_deref()) {
        cmd.arg("--dem").arg(dem);
    }
    if let Some(ref_ras) = ref_raster_override.or(settings.default_ref_raster.as_deref()) {
        cmd.arg("--ref-raster").arg(ref_ras);
    }

    let mut child = cmd.spawn().map_err(|e| {
        CatalogError::Internal(format!(
            "启动高分预处理引擎 `{}` 失败（请检查 CATALOG_GF_PREPROC_BIN）: {e}",
            settings.bin_path.display()
        ))
    })?;

    if let Some(stdout) = child.stdout.take() {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(ev) = serde_json::from_str::<GfCliProgressLine>(trimmed) {
                // Map subprocess 0..100% smoothly into 2..91%, reserving 92..99% for S3/managed storage archiving
                let scaled = 2.0 + (ev.percent.clamp(0.0, 100.0) * 0.89);
                let pct = scaled.round().clamp(1.0, 91.0) as u8;
                let stage_cn = translate_gf_stage_cn(&ev.stage, &ev.message);
                on_progress(pct, &stage_cn);
                if let (Some(r), Some(jid)) = (repo, job_id) {
                    let patch = json!({
                        "progress_pct": i64::from(pct),
                        "progress_stage": stage_cn,
                        "gf_engine": "local-subprocess",
                    });
                    let _ = r
                        .update_ingest_job_progress(
                            jid,
                            raw_size_bytes as i64,
                            Some(raw_size_bytes as i64),
                            &patch,
                        )
                        .await;
                }
            }
        }
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| CatalogError::Internal(format!("等待 cangling-data 退出失败: {e}")))?;

    if !output.status.success() {
        let stderr_text = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let _ = tokio::fs::remove_dir_all(&out_dir).await;
        return Err(CatalogError::Internal(format!(
            "cangling-data 预处理失败 (exit={:?}): {}",
            output.status.code(),
            stderr_text
        )));
    }

    let res = finalize_gf_output_dir_to_bundle_with_progress(
        repo,
        job_id,
        storage,
        &out_dir,
        raw_href,
        raw_size_bytes,
        raw_sha256,
        file_name,
        opts,
        &mut on_progress,
    )
    .await;

    let _ = tokio::fs::remove_dir_all(&out_dir).await;
    res
}

/// 将 `cangling-data` 生成的标准化输出目录（`analytic_cog.tif`、`visual_cog.tif`、`quicklook.webp`、
/// `stac_item.json`、`preprocess_report.json`）严格校验空间红线后归档至受管存储并组装 `PreparedArchiveBundle`。
/// 本函数同时被本机直连模式与远程多机 `POST /api/v1/ingest/gf-preproc/{job_id}/complete` 回调复用。
pub async fn finalize_gf_output_dir_to_bundle(
    storage: &PosixStorage,
    out_dir: &Path,
    raw_href: &str,
    raw_size_bytes: u64,
    raw_sha256: &str,
    file_name: &str,
    opts: LocalRasterIngestOptions,
) -> Result<PreparedArchiveBundle, CatalogError> {
    let mut noop = |_: u8, _: &str| {};
    finalize_gf_output_dir_to_bundle_with_progress(
        None,
        None,
        storage,
        out_dir,
        raw_href,
        raw_size_bytes,
        raw_sha256,
        file_name,
        opts,
        &mut noop,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn finalize_gf_output_dir_to_bundle_with_progress<F>(
    repo: Option<&CatalogRepository>,
    job_id: Option<Uuid>,
    storage: &PosixStorage,
    out_dir: &Path,
    raw_href: &str,
    raw_size_bytes: u64,
    raw_sha256: &str,
    file_name: &str,
    opts: LocalRasterIngestOptions,
    on_progress: &mut F,
) -> Result<PreparedArchiveBundle, CatalogError>
where
    F: FnMut(u8, &str),
{
    let stac_path = out_dir.join("stac_item.json");
    let report_path = out_dir.join("preprocess_report.json");
    let accuracy_html_path = out_dir.join("accuracy_report.html");
    let accuracy_md_path = out_dir.join("accuracy_report.md");
    let accuracy_json_path = out_dir.join("accuracy_report.json");
    let analytic_path = out_dir.join("analytic_cog.tif");
    let visual_path = out_dir.join("visual_cog.tif");
    let cloud_mask_path = out_dir.join("cloud_mask.tif");
    let quicklook_path = out_dir.join("quicklook.webp");

    let stac_bytes = tokio::fs::read(&stac_path).await.map_err(|e| {
        CatalogError::Internal(format!("缺少 cangling-data 输出 stac_item.json: {e}"))
    })?;
    let stac_val: Value = serde_json::from_slice(&stac_bytes)
        .map_err(|e| CatalogError::Internal(format!("解析 stac_item.json 失败: {e}")))?;

    let report_val: Value = if let Ok(rb) = tokio::fs::read(&report_path).await {
        serde_json::from_slice(&rb).unwrap_or_else(|_| json!({}))
    } else {
        json!({})
    };

    let has_analytic = analytic_path.is_file();
    let has_visual = visual_path.is_file();
    if !has_analytic && !has_visual {
        return Err(CatalogError::Internal(format!(
            "缺少 cangling-data 输出 COG 产物（analytic_cog.tif 或 visual_cog.tif）: {}",
            out_dir.display()
        )));
    }
    if !quicklook_path.is_file() {
        return Err(CatalogError::Internal(format!(
            "缺少透明 WebP 快视图产物: {}",
            quicklook_path.display()
        )));
    }

    // 强制复核空间红线：反子午线切分、WGS84 MultiPolygon 合法性与椭球真实平方公里面积
    let geom_val = stac_val
        .get("geometry")
        .ok_or_else(|| CatalogError::InvalidInput("stac_item.json 缺少 geometry".into()))?;
    let stac_fp = NormalizedFootprint::from_geojson(geom_val)?;

    let stac_props = stac_val
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let acq_time = opts
        .acquisition_time
        .or_else(|| {
            stac_props
                .get("datetime")
                .and_then(Value::as_str)
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&Utc))
        })
        .unwrap_or_else(Utc::now);

    let start_datetime = stac_props
        .get("start_datetime")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));
    let end_datetime = stac_props
        .get("end_datetime")
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));

    let item_id = opts.target_item_id.unwrap_or_else(Uuid::new_v4);
    let date_prefix = acq_time.format("%Y/%m").to_string();

    // 读取生成的 COG 栅格真实 RasterMeta，并对包含四周 NoData 空白三角角的正北 COG 提取紧致倾斜有效景边界
    let analytic_for_meta = has_analytic.then(|| analytic_path.clone());
    let visual_for_meta = has_visual.then(|| visual_path.clone());
    let primary_for_fp = if has_analytic {
        analytic_path.clone()
    } else {
        visual_path.clone()
    };
    let ql_for_refine = quicklook_path.clone();
    let stac_area_km2 = stac_fp.area_km2;
    let (analytic_probe_opt, visual_probe_opt, refined_fp_opt) = tokio::task::spawn_blocking(
        move || -> Result<
            (
                Option<(RasterMeta, String, Vec<Value>, Option<Value>)>,
                Option<(RasterMeta, String, Vec<Value>, Option<Value>)>,
                Option<NormalizedFootprint>,
            ),
            CatalogError,
        > {
            let a_probe = match analytic_for_meta {
                Some(ap) => Some(crate::probe_raster_file_cangling_meta(&ap)?),
                None => None,
            };
            let v_probe = match visual_for_meta {
                Some(vp) => Some(crate::probe_raster_file_cangling_meta(&vp)?),
                None => None,
            };
            let tight_opt = crate::extract_valid_raster_path_footprint(&primary_for_fp)
                .ok()
                .flatten()
                .filter(|fp| stac_area_km2 <= 0.0 || fp.area_km2 < stac_area_km2 * 0.965);
            if let Some(ref tight_fp) = tight_opt {
                let (ql_w, ql_h) = crate::compute_quicklook_dimensions(tight_fp.bbox, 512);
                if let Ok(ql_webp) = catalog_tile::render_window_in_process(
                    primary_for_fp,
                    "EPSG:4326",
                    tight_fp.bbox,
                    ql_w,
                    ql_h,
                    catalog_tile::OutputTileFormat::Webp,
                ) {
                    let _ = std::fs::write(&ql_for_refine, ql_webp);
                }
            }
            Ok((a_probe, v_probe, tight_opt))
        },
    )
    .await
    .map_err(|e| CatalogError::Internal(format!("读取 COG 元数据线程失败: {e}")))??;
    let norm_fp = refined_fp_opt.unwrap_or(stac_fp);

    let (visual_meta_opt, visual_dtype_opt, visual_bands_opt, visual_cangling_opt) =
        match visual_probe_opt {
            Some((m, dt, bs, cg)) => (Some(m), Some(dt), Some(bs), cg),
            None => (None, None, None, None),
        };

    // 归档 16-bit 多光谱分析 COG (`analytic_cog`) 与 8-bit 真彩色/DOM COG (`visual_cog`) + `quicklook`
    let analytic_promoted = if has_analytic {
        let analytic_mb = tokio::fs::metadata(&analytic_path)
            .await
            .map(|m| m.len() as f64 / (1024.0 * 1024.0))
            .unwrap_or(0.0);
        let msg_a = format!("正在归档多光谱分析级 COG 原图至受管存储 (0 / {analytic_mb:.0} MB)");
        on_progress(91, &msg_a);
        if let (Some(r), Some(jid)) = (repo, job_id) {
            let _ = r
                .update_ingest_job_progress(
                    jid,
                    raw_size_bytes as i64,
                    Some(raw_size_bytes as i64),
                    &json!({ "progress_pct": 91, "progress_stage": msg_a, "gf_engine": "local-subprocess" }),
                )
                .await;
        }

        let analytic_rel = format!("cog/{date_prefix}/{item_id}_analytic.tif");
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u8, String)>();
        let mut last_reported_bytes: u64 = 0;
        let upload_fut = async {
            let res = storage
                .promote_local_file_to_managed_with_progress(
                    &analytic_path,
                    &analytic_rel,
                    "image/tiff; application=geotiff; profile=cloud-optimized",
                    |done_b, total_b| {
                        if done_b >= total_b || done_b.saturating_sub(last_reported_bytes) >= 128 * 1024 * 1024 {
                            last_reported_bytes = done_b;
                            let ratio = (done_b as f64 / total_b.max(1) as f64).clamp(0.0, 1.0);
                            let pct = (91.0 + ratio * 4.0).round().clamp(91.0, 95.0) as u8;
                            let done_mb = done_b as f64 / (1024.0 * 1024.0);
                            let tot_mb = total_b as f64 / (1024.0 * 1024.0);
                            let _ = tx.send((
                                pct,
                                format!(
                                    "正在归档多光谱分析级 COG 原图至受管存储 ({done_mb:.0} / {tot_mb:.0} MB · {:.0}%)",
                                    ratio * 100.0
                                ),
                            ));
                        }
                    },
                )
                .await;
            drop(tx);
            res
        };
        let drain_fut = async {
            while let Some((pct, stage_msg)) = rx.recv().await {
                on_progress(pct, &stage_msg);
                if let (Some(r), Some(jid)) = (repo, job_id) {
                    let _ = r
                        .update_ingest_job_progress(
                            jid,
                            raw_size_bytes as i64,
                            Some(raw_size_bytes as i64),
                            &json!({ "progress_pct": pct, "progress_stage": stage_msg, "gf_engine": "local-subprocess" }),
                        )
                        .await;
                }
            }
        };
        let (res, _) = tokio::join!(upload_fut, drain_fut);
        Some(res?)
    } else {
        None
    };

    let visual_promoted = if visual_path.is_file() {
        let vis_mb = tokio::fs::metadata(&visual_path)
            .await
            .map(|m| m.len() as f64 / (1024.0 * 1024.0))
            .unwrap_or(0.0);
        let msg_v = format!("正在归档 8-bit 真彩色预览 COG 至受管存储 (0 / {vis_mb:.0} MB)");
        on_progress(95, &msg_v);
        if let (Some(r), Some(jid)) = (repo, job_id) {
            let _ = r
                .update_ingest_job_progress(
                    jid,
                    raw_size_bytes as i64,
                    Some(raw_size_bytes as i64),
                    &json!({ "progress_pct": 95, "progress_stage": msg_v, "gf_engine": "local-subprocess" }),
                )
                .await;
        }
        let visual_rel = format!("cog/{date_prefix}/{item_id}.tif");
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u8, String)>();
        let mut last_reported_bytes: u64 = 0;
        let upload_fut = async {
            let res = storage
                .promote_local_file_to_managed_with_progress(
                    &visual_path,
                    &visual_rel,
                    "image/tiff; application=geotiff; profile=cloud-optimized",
                    |done_b, total_b| {
                        if done_b >= total_b || done_b.saturating_sub(last_reported_bytes) >= 128 * 1024 * 1024 {
                            last_reported_bytes = done_b;
                            let ratio = (done_b as f64 / total_b.max(1) as f64).clamp(0.0, 1.0);
                            let pct = (95.0 + ratio * 3.0).round().clamp(95.0, 98.0) as u8;
                            let done_mb = done_b as f64 / (1024.0 * 1024.0);
                            let tot_mb = total_b as f64 / (1024.0 * 1024.0);
                            let _ = tx.send((
                                pct,
                                format!(
                                    "正在归档 8-bit 真彩色预览 COG 至受管存储 ({done_mb:.0} / {tot_mb:.0} MB · {:.0}%)",
                                    ratio * 100.0
                                ),
                            ));
                        }
                    },
                )
                .await;
            drop(tx);
            res
        };
        let drain_fut = async {
            while let Some((pct, stage_msg)) = rx.recv().await {
                on_progress(pct, &stage_msg);
                if let (Some(r), Some(jid)) = (repo, job_id) {
                    let _ = r
                        .update_ingest_job_progress(
                            jid,
                            raw_size_bytes as i64,
                            Some(raw_size_bytes as i64),
                            &json!({ "progress_pct": pct, "progress_stage": stage_msg, "gf_engine": "local-subprocess" }),
                        )
                        .await;
                }
            }
        };
        let (res, _) = tokio::join!(upload_fut, drain_fut);
        Some(res?)
    } else {
        None
    };

    let cloud_mask_promoted = if cloud_mask_path.is_file() {
        let cm_rel = format!("cog/{date_prefix}/{item_id}_cloud_mask.tif");
        Some(
            storage
                .promote_local_file_to_managed_with_progress(
                    &cloud_mask_path,
                    &cm_rel,
                    "image/tiff; application=geotiff; profile=cloud-optimized",
                    |_, _| {},
                )
                .await?,
        )
    } else {
        None
    };

    let msg_r = "正在归档透明快视图、单页 HTML 精度报告并生成 STAC 元数据快照";
    on_progress(98, msg_r);
    if let (Some(r), Some(jid)) = (repo, job_id) {
        let _ = r
            .update_ingest_job_progress(
                jid,
                raw_size_bytes as i64,
                Some(raw_size_bytes as i64),
                &json!({ "progress_pct": 98, "progress_stage": msg_r, "gf_engine": "local-subprocess" }),
            )
            .await;
    }

    let ql_bytes = tokio::fs::read(&quicklook_path)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取 quicklook.webp 失败: {e}")))?;
    let ql_rel = format!("quicklooks/{date_prefix}/{item_id}.webp");
    let (ql_href, ql_size, ql_sha) = storage.write_managed_bytes(&ql_rel, &ql_bytes).await?;

    let acc_html_archived = if accuracy_html_path.is_file() {
        let raw_bytes = tokio::fs::read(&accuracy_html_path)
            .await
            .map_err(|e| CatalogError::Internal(format!("读取 accuracy_report.html 失败: {e}")))?;
        let patched = normalize_accuracy_report_html_bytes(raw_bytes.clone());
        let bytes = if patched.is_empty() { raw_bytes } else { patched };
        let rel = format!("reports/{date_prefix}/{item_id}_accuracy_report.html");
        Some(storage.write_managed_bytes(&rel, &bytes).await?)
    } else {
        None
    };

    let acc_md_archived = if acc_html_archived.is_none() && accuracy_md_path.is_file() {
        let bytes = tokio::fs::read(&accuracy_md_path)
            .await
            .map_err(|e| CatalogError::Internal(format!("读取 accuracy_report.md 失败: {e}")))?;
        let rel = format!("reports/{date_prefix}/{item_id}_accuracy_report.md");
        Some(storage.write_managed_bytes(&rel, &bytes).await?)
    } else {
        None
    };

    let (acc_json_archived, acc_json_val) = if accuracy_json_path.is_file() {
        let bytes = tokio::fs::read(&accuracy_json_path)
            .await
            .map_err(|e| CatalogError::Internal(format!("读取 accuracy_report.json 失败: {e}")))?;
        let parsed: Option<Value> = serde_json::from_slice(&bytes).ok();
        let archived = if acc_html_archived.is_none() {
            let rel = format!("reports/{date_prefix}/{item_id}_accuracy_report.json");
            Some(storage.write_managed_bytes(&rel, &bytes).await?)
        } else {
            None
        };
        (archived, parsed)
    } else {
        (None, report_val.get("accuracy_report").cloned())
    };

    let detected_sat_opt = stac_props
        .get("platform")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let primary_band_count = analytic_probe_opt
        .as_ref()
        .map(|(m, _, _, _)| m.bands)
        .or_else(|| visual_meta_opt.as_ref().map(|m| m.bands))
        .unwrap_or(3);
    let primary_band_items: &[Value] = analytic_probe_opt
        .as_ref()
        .map(|(_, _, b, _)| b.as_slice())
        .or(visual_bands_opt.as_deref())
        .unwrap_or(&[]);
    let (satellite_id, constellation, resolved_sensor) =
        crate::resolve_default_platform_and_sensor(
            file_name,
            detected_sat_opt,
            primary_band_count,
            primary_band_items,
            &opts,
        );

    let raw_stac_id_orig = stac_val
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("GF_SCENE");
    let clean_stac_base = ["gf_in_", "zip_primary_"]
        .into_iter()
        .find_map(|pfx| {
            raw_stac_id_orig.strip_prefix(pfx).and_then(|rest| {
                if rest.len() > 37 && rest.as_bytes()[36] == b'_' {
                    Some(&rest[37..])
                } else {
                    None
                }
            })
        })
        .unwrap_or(raw_stac_id_orig);
    let stac_id = opts
        .stac_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("{}_{}", clean_stac_base, &item_id.simple().to_string()[..8]));

    let gsd = stac_props
        .get("gsd")
        .and_then(Value::as_f64)
        .filter(|&v| v > 0.0)
        .unwrap_or(1.0);
    let cloud_cover = opts
        .cloud_cover
        .or_else(|| stac_props.get("eo:cloud_cover").and_then(Value::as_f64));
    let off_nadir = opts
        .off_nadir
        .or_else(|| stac_props.get("view:off_nadir").and_then(Value::as_f64));
    let sun_elevation = stac_props.get("view:sun_elevation").and_then(Value::as_f64);

    let [center_lon, center_lat] = norm_fp.center_lon_lat();
    let canonical_hash = compute_canonical_hash(&satellite_id, acq_time, center_lon, center_lat);

    let mut merged_props = stac_props;
    if let Some(Value::Object(extra)) = opts.properties {
        for (k, v) in extra {
            merged_props.insert(k, v);
        }
    }
    merged_props.insert("cangling:pipeline".into(), json!("cangling-data"));
    if let Some(pk) = report_val.get("pipeline_kind").and_then(Value::as_str) {
        merged_props.insert("cangling:pipeline_kind".into(), json!(pk));
    }
    if let Some(timings) = report_val.get("timings_ms") {
        merged_props.insert("cangling:preproc_timings_ms".into(), timings.clone());
    }
    if let Some(acc) = acc_json_val.as_ref() {
        if let Some(dem_name) = acc.pointer("/dem/source_name").and_then(Value::as_str) {
            merged_props.insert("cangling:dem_source".into(), json!(dem_name));
        }
        if let Some(vdatum) = acc
            .pointer("/dem/vertical_datum")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            merged_props.insert("cangling:dem_vertical_datum".into(), json!(vdatum));
        }
        if let Some(geoid_n) = acc
            .pointer("/dem/mean_geoid_undulation_m")
            .and_then(Value::as_f64)
        {
            merged_props.insert("cangling:geoid_undulation_m".into(), json!(geoid_n));
        }
        if let Some(ref_name) = acc
            .pointer("/reference_imagery/source_name")
            .and_then(Value::as_str)
        {
            merged_props.insert("cangling:reference_imagery".into(), json!(ref_name));
        }
        if let Some(grade) = acc
            .pointer("/reference_imagery/accuracy_grade")
            .and_then(Value::as_str)
        {
            merged_props.insert("cangling:accuracy_grade".into(), json!(grade));
        }
    }
    let primary_meta = analytic_probe_opt
        .as_ref()
        .map(|(m, _, _, _)| m)
        .or(visual_meta_opt.as_ref())
        .ok_or_else(|| CatalogError::Internal("缺少主 COG 栅格元数据".into()))?;
    merged_props.insert("cangling:native_crs".into(), json!(primary_meta.crs));
    merged_props.insert(
        "cangling:raster_size".into(),
        json!([primary_meta.width, primary_meta.height]),
    );
    merged_props.insert("cangling:band_count".into(), json!(primary_meta.bands));

    let cog_compress_name = merged_props
        .get("cangling:cog_compression")
        .and_then(Value::as_str)
        .unwrap_or("ZSTD")
        .to_string();
    let cloud_mask_algo_name = merged_props
        .get("cangling:cloud_mask_algorithm")
        .and_then(Value::as_str)
        .unwrap_or("MFC-4Band-v1")
        .to_string();

    let resolved_product_level = opts
        .product_level
        .or_else(|| {
            merged_props
                .get("cangling:source_product_level")
                .and_then(Value::as_str)
                .filter(|s| {
                    !matches!(
                        s.to_ascii_uppercase().as_str(),
                        "LEVEL1A" | "L1A" | "LEVEL1B" | "L1B"
                    )
                })
                .map(ToOwned::to_owned)
        })
        .or_else(|| Some("L2A_ORTHO_COG".into()));

    let resolved_cloud_cover = if resolved_sensor == SensorType::Sar {
        None
    } else {
        cloud_cover
    };

    let now = Utc::now();
    let item = ImageryItem {
        id: item_id,
        stac_id,
        canonical_hash: Some(canonical_hash),
        satellite_id,
        constellation,
        sensor_type: resolved_sensor,
        parent_strip_id: None,
        geometry_granularity: GeometryGranularity::Scene,
        product_level: resolved_product_level,
        acquisition_time: acq_time,
        start_datetime,
        end_datetime,
        footprint_geojson: norm_fp.to_geojson(),
        bbox: norm_fp.bbox,
        area_km2: norm_fp.area_km2,
        gsd,
        cloud_cover: resolved_cloud_cover,
        off_nadir,
        sun_elevation,
        incidence_angle: None,
        properties: Value::Object(merged_props),
        availability_status: AvailabilityStatus::LocalArchive,
        has_quicklook: true,
        is_visible: true,
        created_at: now,
        updated_at: now,
    };

    let active_backend = storage.active_backend_kind();
    let raw_backend = if raw_href.trim().starts_with("s3://") {
        StorageBackendKind::S3Internal
    } else {
        StorageBackendKind::PosixShared
    };
    let raw_mime = if is_gf_archive_name(file_name) {
        "application/gzip"
    } else if is_zip_archive_name(file_name) {
        "application/zip"
    } else {
        "image/tiff; application=geotiff"
    };

    let mut assets = vec![ImageryAsset {
        asset_id: Uuid::new_v4(),
        item_id,
        item_acq_time: acq_time,
        asset_key: "raw_archive".into(),
        asset_role: "archive".into(),
        storage_backend: raw_backend,
        href: raw_href.to_string(),
        mime_type: raw_mime.into(),
        file_size_bytes: Some(raw_size_bytes as i64),
        checksum_sha256: Some(raw_sha256.to_string()),
        raster_meta: None,
        extra_metadata: json!({"original_file_name": file_name}),
    }];

    if let (
        Some((analytic_href, analytic_size, analytic_sha)),
        Some((analytic_meta, analytic_dtype, analytic_bands, analytic_cangling)),
    ) = (analytic_promoted, analytic_probe_opt)
    {
        assets.push(ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id,
            item_acq_time: acq_time,
            asset_key: "analytic_cog".into(),
            asset_role: "data".into(),
            storage_backend: active_backend,
            href: analytic_href,
            mime_type: "image/tiff; application=geotiff; profile=cloud-optimized".into(),
            file_size_bytes: Some(analytic_size as i64),
            checksum_sha256: Some(analytic_sha),
            raster_meta: Some(analytic_meta),
            extra_metadata: {
                let mut em = json!({
                    "profile": "COG",
                    "compress": cog_compress_name,
                    "data_type": analytic_dtype,
                    "bands": analytic_bands,
                    "gpu_overviews": true,
                    "blocksize": 512
                });
                if let (Some(obj), Some(cg)) = (em.as_object_mut(), analytic_cangling) {
                    obj.insert("cangling".into(), cg);
                }
                em
            },
        });
    }

    assets.push(ImageryAsset {
        asset_id: Uuid::new_v4(),
        item_id,
        item_acq_time: acq_time,
        asset_key: "quicklook".into(),
        asset_role: "overview".into(),
        storage_backend: active_backend,
        href: ql_href,
        mime_type: "image/webp".into(),
        file_size_bytes: Some(ql_size as i64),
        checksum_sha256: Some(ql_sha),
        raster_meta: None,
        extra_metadata: json!({"bbox": norm_fp.bbox, "stretch_version": 2}),
    });

    if let Some((v_href, v_size, v_sha)) = visual_promoted {
        let v_role = if has_analytic { "visual" } else { "data" };
        assets.push(ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id,
            item_acq_time: acq_time,
            asset_key: "visual_cog".into(),
            asset_role: v_role.into(),
            storage_backend: active_backend,
            href: v_href,
            mime_type: "image/tiff; application=geotiff; profile=cloud-optimized".into(),
            file_size_bytes: Some(v_size as i64),
            checksum_sha256: Some(v_sha),
            raster_meta: visual_meta_opt,
            extra_metadata: {
                let mut em = json!({
                    "profile": "COG",
                    "compress": cog_compress_name,
                    "data_type": visual_dtype_opt.unwrap_or_else(|| "UInt8".into()),
                    "bands": visual_bands_opt.unwrap_or_default(),
                    "gpu_overviews": true,
                    "blocksize": 512
                });
                if let (Some(obj), Some(cg)) = (em.as_object_mut(), visual_cangling_opt) {
                    obj.insert("cangling".into(), cg);
                }
                em
            },
        });
    }

    if let Some((cm_href, cm_size, cm_sha)) = cloud_mask_promoted {
        assets.push(ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id,
            item_acq_time: acq_time,
            asset_key: "cloud_mask".into(),
            asset_role: "cloud-mask".into(),
            storage_backend: active_backend,
            href: cm_href,
            mime_type: "image/tiff; application=geotiff; profile=cloud-optimized".into(),
            file_size_bytes: Some(cm_size as i64),
            checksum_sha256: Some(cm_sha),
            raster_meta: None,
            extra_metadata: json!({
                "profile": "COG",
                "data_type": "UInt8",
                "algorithm": cloud_mask_algo_name,
                "title": "软羽化云与云影权重掩膜"
            }),
        });
    }

    if let Some((html_href, html_size, html_sha)) = acc_html_archived {
        assets.push(ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id,
            item_acq_time: acq_time,
            asset_key: "accuracy_report_html".into(),
            asset_role: "metadata".into(),
            storage_backend: active_backend,
            href: html_href,
            mime_type: "text/html; charset=utf-8".into(),
            file_size_bytes: Some(html_size as i64),
            checksum_sha256: Some(html_sha),
            raster_meta: None,
            extra_metadata: json!({
                "format": "html",
                "self_contained": true,
                "title": "精度与溯源报告 (单页 HTML)"
            }),
        });
    }

    if let Some((md_href, md_size, md_sha)) = acc_md_archived {
        assets.push(ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id,
            item_acq_time: acq_time,
            asset_key: "accuracy_report".into(),
            asset_role: "metadata".into(),
            storage_backend: active_backend,
            href: md_href,
            mime_type: "text/markdown; charset=utf-8".into(),
            file_size_bytes: Some(md_size as i64),
            checksum_sha256: Some(md_sha),
            raster_meta: None,
            extra_metadata: json!({
                "format": "markdown",
                "title": "精度与溯源报告"
            }),
        });
    }

    if let Some((js_href, js_size, js_sha)) = acc_json_archived {
        assets.push(ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id,
            item_acq_time: acq_time,
            asset_key: "accuracy_report_json".into(),
            asset_role: "metadata".into(),
            storage_backend: active_backend,
            href: js_href,
            mime_type: "application/json".into(),
            file_size_bytes: Some(js_size as i64),
            checksum_sha256: Some(js_sha),
            raster_meta: None,
            extra_metadata: json!({
                "format": "json",
                "title": "精度报告数据"
            }),
        });
    }

    let sidecar_rel = format!("cog/{date_prefix}/{item_id}.stac.json");
    let _ = storage
        .write_s3_stac_sidecar_if_enabled(&sidecar_rel, &item, &assets)
        .await?;

    Ok(PreparedArchiveBundle { item, assets })
}

#[allow(dead_code)]
fn read_cog_raster_meta(path: &Path) -> Result<RasterMeta, CatalogError> {
    let ds = Dataset::open(path).map_err(|e| {
        CatalogError::Internal(format!("无法打开生成的 COG {}: {e}", path.display()))
    })?;
    let (w, h) = ds.raster_size();
    let bands = ds.raster_count();
    let gt = ds
        .geo_transform()
        .map_err(|e| CatalogError::Internal(format!("读取 COG GeoTransform 失败: {e}")))?;
    let crs = ds
        .spatial_ref()
        .ok()
        .and_then(|s| s.authority().or_else(|_| s.to_wkt()).ok())
        .unwrap_or_else(|| "EPSG:4326".into());
    Ok(RasterMeta {
        width: w as u32,
        height: h as u32,
        bands: bands as u32,
        crs,
        geotransform: gt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdal::DriverManager;
    use gdal::raster::Buffer;
    use gdal::spatial_ref::{AxisMappingStrategy, SpatialRef};

    #[tokio::test]
    async fn end_to_end_cangling_data_l2_multiband_and_ortho_dom_roundtrip() {
        let gf_settings = GfPreprocSettings::from_env();
        if !gf_settings.bin_path.is_file() {
            return;
        }

        let tmp = tempfile::tempdir().unwrap();
        let storage = PosixStorage::init(&tmp.path().join("managed")).await.unwrap();

        // 1) L2Multiband: 模拟 REMOTE_PULL 落盘的分波段 16-bit Sentinel-2 场景 + SCL + scene_manifest.json
        let s2_dir = tmp.path().join("s2_staged_scene");
        std::fs::create_dir_all(&s2_dir).unwrap();
        let gtiff = DriverManager::get_driver_by_name("GTiff").unwrap();
        let mut srs = SpatialRef::from_epsg(32650).unwrap();
        srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        let gt = [500_000.0, 10.0, 0.0, 4_100_000.0, 0.0, -10.0];

        for (fname, base_dn) in [
            ("red.tif", 1350_u16),
            ("green.tif", 1500_u16),
            ("blue.tif", 1200_u16),
            ("nir.tif", 2900_u16),
        ] {
            let mut ds = gtiff
                .create_with_band_type::<u16, _>(s2_dir.join(fname), 64, 64, 1)
                .unwrap();
            ds.set_geo_transform(&gt).unwrap();
            ds.set_spatial_ref(&srs).unwrap();
            let mut pixels = vec![base_dn; 64 * 64];
            for y in 16..32 {
                for x in 16..32 {
                    pixels[y * 64 + x] = 8600;
                }
            }
            let mut band = ds.rasterband(1).unwrap();
            band.set_no_data_value(Some(0.0)).unwrap();
            let mut buf = Buffer::new((64, 64), pixels);
            band.write((0, 0), (64, 64), &mut buf).unwrap();
            ds.flush_cache().unwrap();
        }
        {
            let mut ds = gtiff
                .create_with_band_type::<u8, _>(s2_dir.join("scl.tif"), 64, 64, 1)
                .unwrap();
            ds.set_geo_transform(&gt).unwrap();
            ds.set_spatial_ref(&srs).unwrap();
            let mut scl_px = vec![4_u8; 64 * 64];
            for y in 16..32 {
                for x in 16..32 {
                    scl_px[y * 64 + x] = 9; // high-probability cloud
                }
            }
            let mut band = ds.rasterband(1).unwrap();
            let mut buf = Buffer::new((64, 64), scl_px);
            band.write((0, 0), (64, 64), &mut buf).unwrap();
            ds.flush_cache().unwrap();
        }
        std::fs::write(
            s2_dir.join("scene_manifest.json"),
            serde_json::to_vec_pretty(&json!({
                "stac_id": "S2C_50SMG_20261224_0_L2A",
                "satellite_id": "S2C",
                "constellation": "SENTINEL-2",
                "product_level": "L2A",
                "acquisition_time": "2026-12-24T03:05:10Z",
                "band_files": {
                    "red": "red.tif",
                    "green": "green.tif",
                    "blue": "blue.tif",
                    "nir": "nir.tif",
                    "scl": "scl.tif"
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let s2_bundle = run_local_gf_preproc_and_archive(
            None,
            &storage,
            None,
            &s2_dir,
            "raw/2026/12/s2_test.zip",
            4096,
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "S2C_50SMG_20261224_0_L2A.tif",
            LocalRasterIngestOptions {
                stac_id: Some("S2C_50SMG_20261224_0_L2A".into()),
                satellite_id: Some("S2C".into()),
                constellation: Some("SENTINEL-2".into()),
                ..Default::default()
            },
        )
        .await
        .expect("run cangling-data L2Multiband roundtrip");

        assert_eq!(s2_bundle.item.satellite_id, "S2C");
        assert_eq!(s2_bundle.item.constellation, "SENTINEL-2");
        assert_eq!(
            s2_bundle.item.properties["cangling:pipeline"],
            json!("cangling-data")
        );
        assert_eq!(
            s2_bundle.item.properties["cangling:pipeline_kind"],
            json!("l2_multiband")
        );
        assert!(
            s2_bundle
                .assets
                .iter()
                .any(|a| a.asset_key == "analytic_cog"),
            "L2Multiband must produce analytic_cog"
        );
        assert!(
            s2_bundle.assets.iter().any(|a| a.asset_key == "cloud_mask"),
            "L2Multiband must produce companion cloud_mask"
        );
        assert!(
            s2_bundle
                .assets
                .iter()
                .any(|a| a.asset_key == "accuracy_report_html"),
            "L2Multiband must produce HTML quality report"
        );

        // 2) OrthoRaster: 8-bit 3 波段 RGB DOM GeoTIFF -> visual_cog-only 归档模式
        let dom_tif = tmp.path().join("DOM_SHANGHE_RGB8.tif");
        {
            let mut ds = gtiff
                .create_with_band_type::<u8, _>(&dom_tif, 64, 64, 3)
                .unwrap();
            ds.set_geo_transform(&gt).unwrap();
            ds.set_spatial_ref(&srs).unwrap();
            for b in 1..=3 {
                let mut band = ds.rasterband(b).unwrap();
                let px: Vec<u8> = (0..(64 * 64))
                    .map(|i| (40 + ((i + b * 25) % 160)) as u8)
                    .collect();
                let mut buf = Buffer::new((64, 64), px);
                band.write((0, 0), (64, 64), &mut buf).unwrap();
            }
            ds.flush_cache().unwrap();
        }

        let dom_bundle = run_local_gf_preproc_and_archive(
            None,
            &storage,
            None,
            &dom_tif,
            "raw/2026/12/dom_test.tif",
            2048,
            "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
            "DOM_SHANGHE_RGB8.tif",
            LocalRasterIngestOptions::default(),
        )
        .await
        .expect("run cangling-data OrthoRaster 8-bit DOM roundtrip");

        assert!(dom_bundle.item.area_km2 > 0.0);
        assert_eq!(dom_bundle.item.constellation, "IMAGEBOT");
        assert_eq!(dom_bundle.item.satellite_id, "IB-ORTHO");
        assert_eq!(dom_bundle.item.sensor_type, SensorType::Optical);
        assert_eq!(dom_bundle.item.footprint_geojson["type"], "MultiPolygon");
        assert_eq!(
            dom_bundle.item.properties["cangling:pipeline_kind"],
            json!("ortho_raster")
        );
        assert!(
            dom_bundle
                .assets
                .iter()
                .any(|a| a.asset_key == "visual_cog"),
            "8-bit DOM OrthoRaster must archive visual_cog"
        );
        assert!(
            dom_bundle.assets.iter().any(|a| a.asset_key == "quicklook"),
            "8-bit DOM OrthoRaster must archive quicklook"
        );
    }
}
