//! Sentinel-2 / Landsat 等分波段（Multi-File Single-Band）整景目录自动识别与 4 波段多光谱合成入库器
//!
//! 解决公开卫星原始包将每个光谱波段拆分为独立 GeoTIFF / JP2 单文件（如 `B01..B12.tif`、`SCL.tif`、`WVP.tif`、
//! `LC09_*_SR_B1..B7.TIF`、`*.SAFE/GRANULE/*/IMG_DATA/R10m/*_B02..B08_10m.jp2`）时被通用目录递归误拆为数十条单波段记录的问题：
//! 1. 自动识别三类标准分波段整景目录：
//!    - STAC 本地归档景目录（含 `metadata.json` / `stac_item.json` + `source/*` 分波段文件）
//!    - ESA Sentinel-2 `.SAFE` 解包景目录（含 `MTD_MSIL*.xml` + `GRANULE/*/IMG_DATA/`）
//!    - 平铺分波段景目录（同目录直接存放 `B02/B03/B04/B08` 或 `LC08/LC09 *_SR_B2..B5`）
//! 2. 按 `[Red, Green, Blue, NIR]`（+ 可选 `SCL` 云/云阴影掩膜 `Alpha` 通道）流式合成为单景多光谱 `ZSTD` 标准 COG 与透明 WebP 快视图，
//!    并完整继承 STAC / SAFE / MTL 元数据（景号、卫星、云量、采集时间、产品级别）。

use std::path::{Path, PathBuf};

use catalog_core::{CatalogError, ImageryItem, SensorType};
use catalog_storage::{CatalogRepository, PosixStorage};
use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};
use gdal::{
    Dataset, DriverManager, Metadata as _,
    raster::{ColorInterpretation, GdalDataType, RasterCreationOptions, ResampleAlg},
    spatial_ref::AxisMappingStrategy,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    LocalRasterIngestOptions, PreparedArchiveBundle, compute_file_sha256,
    prepare_local_raster_archive_with_source, remote_pull::read_scl_alpha_mask,
    stac_sync::classify_platform,
};

#[derive(Debug, Clone)]
pub struct DiscoveredMultibandScene {
    pub scene_dir: PathBuf,
    pub display_name: String,
    pub red_path: PathBuf,
    pub green_path: PathBuf,
    pub blue_path: PathBuf,
    pub nir_path: Option<PathBuf>,
    pub scl_path: Option<PathBuf>,
    pub meta_file: Option<PathBuf>,
    pub stac_id: Option<String>,
    pub satellite_id: Option<String>,
    pub constellation: Option<String>,
    pub sensor_type: SensorType,
    pub product_level: Option<String>,
    pub acquisition_time: Option<DateTime<Utc>>,
    pub cloud_cover: Option<f64>,
    pub off_nadir: Option<f64>,
    pub extra_properties: serde_json::Map<String, Value>,
}

/// 快速判断目录是否为应整体合并入库的分波段卫星整景目录（命中后目录递归器不再向下拆分其内部单波段文件）。
pub fn is_multiband_scene_dir(dir: &Path) -> bool {
    detect_multiband_scene_dir(dir).is_some()
}

/// 探测并解析分波段卫星整景目录的波段文件路径与景级元数据。
pub fn detect_multiband_scene_dir(dir: &Path) -> Option<DiscoveredMultibandScene> {
    if !dir.is_dir() {
        return None;
    }
    if let Some(s) = detect_stac_bundle_dir(dir) {
        return Some(s);
    }
    if let Some(s) = detect_sentinel2_safe_dir(dir) {
        return Some(s);
    }
    detect_flat_multiband_dir(dir)
}

fn is_raster_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "tif" | "tiff" | "jp2"))
}

#[derive(Default)]
struct BandCandidates {
    red: Option<PathBuf>,
    green: Option<PathBuf>,
    blue: Option<PathBuf>,
    nir: Option<PathBuf>,
    scl: Option<PathBuf>,
}

impl BandCandidates {
    fn has_rgb(&self) -> bool {
        self.red.is_some() && self.green.is_some() && self.blue.is_some()
    }
}

fn match_band_role(path: &Path, is_landsat_hint: bool) -> Option<&'static str> {
    if !is_raster_ext(path) {
        return None;
    }
    let parent_lower = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let stem_lower = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    // 1. 先匹配明确的语义子目录名（如 Earth Search 下载目录中的 source/red/B04.tif、source/nir08/LC09_*_SR_B5.TIF）
    match parent_lower.as_str() {
        "red" => return Some("red"),
        "green" => return Some("green"),
        "blue" => return Some("blue"),
        "nir" => return Some("nir"),
        "nir08"
            if is_landsat_hint
                || stem_lower.contains("sr_b5")
                || stem_lower.starts_with("lc0")
                || stem_lower.starts_with("le0") =>
        {
            return Some("nir");
        }
        "scl" => return Some("scl"),
        _ => {}
    }

    // 2. 按标准文件名波段后缀匹配（严格区分 Sentinel-2 B08 与 Landsat SR_B5，避免误把 Sentinel-2 红边 B05 当作近红外）
    let is_landsat = is_landsat_hint
        || stem_lower.contains("_sr_b")
        || stem_lower.starts_with("lc08_")
        || stem_lower.starts_with("lc09_")
        || stem_lower.starts_with("le07_")
        || stem_lower.starts_with("lt05_");

    if is_landsat {
        if stem_lower.ends_with("_sr_b4") || stem_lower.ends_with("_b4") {
            return Some("red");
        }
        if stem_lower.ends_with("_sr_b3") || stem_lower.ends_with("_b3") {
            return Some("green");
        }
        if stem_lower.ends_with("_sr_b2") || stem_lower.ends_with("_b2") {
            return Some("blue");
        }
        if stem_lower.ends_with("_sr_b5") || stem_lower.ends_with("_b5") {
            return Some("nir");
        }
        return None;
    }

    // Sentinel-2 命名：B04 / *_B04 / *_B04_10m
    if stem_lower == "b04" || stem_lower.ends_with("_b04") || stem_lower.ends_with("_b04_10m") {
        return Some("red");
    }
    if stem_lower == "b03" || stem_lower.ends_with("_b03") || stem_lower.ends_with("_b03_10m") {
        return Some("green");
    }
    if stem_lower == "b02" || stem_lower.ends_with("_b02") || stem_lower.ends_with("_b02_10m") {
        return Some("blue");
    }
    if stem_lower == "b08" || stem_lower.ends_with("_b08") || stem_lower.ends_with("_b08_10m") {
        return Some("nir");
    }
    if stem_lower == "scl" || stem_lower.ends_with("_scl") || stem_lower.ends_with("_scl_20m") {
        return Some("scl");
    }
    None
}

fn assign_candidate(cands: &mut BandCandidates, role: &str, path: PathBuf) {
    let is_10m_preferred = path.to_string_lossy().to_ascii_lowercase().contains("10m");
    let slot = match role {
        "red" => &mut cands.red,
        "green" => &mut cands.green,
        "blue" => &mut cands.blue,
        "nir" => &mut cands.nir,
        "scl" => &mut cands.scl,
        _ => return,
    };
    if slot.is_none() || is_10m_preferred {
        *slot = Some(path);
    }
}

fn collect_rasters_bounded(dir: &Path, max_depth: usize, out: &mut Vec<PathBuf>) {
    if max_depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut sorted: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    sorted.sort();
    for p in sorted {
        let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            collect_rasters_bounded(&p, max_depth - 1, out);
        } else if p.is_file() && is_raster_ext(&p) {
            out.push(p);
        }
    }
}

/// 1. 识别含 `metadata.json` / `stac_item.json` STAC Feature 的分波段下载景目录
fn detect_stac_bundle_dir(dir: &Path) -> Option<DiscoveredMultibandScene> {
    let meta_path = ["metadata.json", "stac_item.json"]
        .into_iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())?;
    let meta_len = std::fs::metadata(&meta_path).ok()?.len();
    if meta_len == 0 || meta_len > 4 * 1024 * 1024 {
        return None;
    }
    let raw = std::fs::read(&meta_path).ok()?;
    let feat: Value = serde_json::from_slice(&raw).ok()?;
    if feat.get("type").and_then(Value::as_str) != Some("Feature") {
        return None;
    }
    let props = feat.get("properties")?.as_object()?;
    let stac_id = feat
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();

    let collection = feat
        .get("collection")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let platform = props
        .get("platform")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let constellation_prop = props
        .get("constellation")
        .and_then(Value::as_str)
        .unwrap_or_default();

    let (constellation, satellite_id, sensor_type, _, _) =
        classify_platform(collection, constellation_prop, platform, props, None, None);
    let is_landsat = constellation == "LANDSAT";

    let mut rasters = Vec::new();
    let source_sub = dir.join("source");
    if source_sub.is_dir() {
        collect_rasters_bounded(&source_sub, 3, &mut rasters);
    } else {
        collect_rasters_bounded(dir, 2, &mut rasters);
    }

    let mut cands = BandCandidates::default();
    for p in rasters {
        if let Some(role) = match_band_role(&p, is_landsat) {
            assign_candidate(&mut cands, role, p);
        }
    }
    if !cands.has_rgb() {
        return None;
    }

    let acquisition_time = props
        .get("datetime")
        .or_else(|| props.get("start_datetime"))
        .and_then(Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc));
    let cloud_cover = props
        .get("eo:cloud_cover")
        .and_then(Value::as_f64)
        .filter(|v| (0.0..=100.0).contains(v));
    let off_nadir = props
        .get("view:off_nadir")
        .and_then(Value::as_f64)
        .filter(|v| (0.0..=90.0).contains(v));

    let product_level = props
        .get("s2:product_type")
        .or_else(|| props.get("landsat:correction"))
        .or_else(|| props.get("processing:level"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .or_else(|| {
            let lower = collection.to_ascii_lowercase();
            if lower.contains("l2a") {
                Some("L2A".into())
            } else if lower.contains("l2") {
                Some("L2".into())
            } else {
                None
            }
        });

    let mut extra_props = serde_json::Map::new();
    for (k, v) in props {
        if k.starts_with("eo:")
            || k.starts_with("view:")
            || k.starts_with("proj:")
            || k.starts_with("s2:")
            || k.starts_with("mgrs:")
            || k.starts_with("landsat:")
        {
            extra_props.insert(k.clone(), v.clone());
        }
    }
    extra_props.insert("cangling:multiband_bundle".into(), json!("STAC_DIR"));

    Some(DiscoveredMultibandScene {
        scene_dir: dir.to_path_buf(),
        display_name: stac_id.clone(),
        red_path: cands.red?,
        green_path: cands.green?,
        blue_path: cands.blue?,
        nir_path: cands.nir,
        scl_path: cands.scl,
        meta_file: Some(meta_path),
        stac_id: Some(stac_id),
        satellite_id: Some(satellite_id),
        constellation: Some(constellation),
        sensor_type,
        product_level,
        acquisition_time,
        cloud_cover,
        off_nadir,
        extra_properties: extra_props,
    })
}

/// 2. 识别 ESA Sentinel-2 `.SAFE` 标准解包景目录（如 `S2C_MSIL2A_20261004T183221_N0513_R027_T11SLT_20261004T230904.SAFE`）
fn detect_sentinel2_safe_dir(dir: &Path) -> Option<DiscoveredMultibandScene> {
    let dir_name = dir.file_name().and_then(|s| s.to_str())?;
    let mtd_l2a = dir.join("MTD_MSIL2A.xml");
    let mtd_l1c = dir.join("MTD_MSIL1C.xml");
    let is_safe = dir_name.to_ascii_lowercase().ends_with(".safe")
        || ((mtd_l2a.is_file() || mtd_l1c.is_file()) && dir.join("GRANULE").is_dir());
    if !is_safe {
        return None;
    }

    let granule_dir = dir.join("GRANULE");
    if !granule_dir.is_dir() {
        return None;
    }

    let mut rasters = Vec::new();
    collect_rasters_bounded(&granule_dir, 4, &mut rasters);

    let mut cands = BandCandidates::default();
    for p in rasters {
        if let Some(role) = match_band_role(&p, false) {
            assign_candidate(&mut cands, role, p);
        }
    }
    if !cands.has_rgb() {
        return None;
    }

    let clean_stem = dir_name
        .strip_suffix(".SAFE")
        .or_else(|| dir_name.strip_suffix(".safe"))
        .unwrap_or(dir_name)
        .to_string();
    let upper = clean_stem.to_ascii_uppercase();
    let sat_id = if upper.starts_with("S2B") {
        "S2B"
    } else if upper.starts_with("S2C") {
        "S2C"
    } else {
        "S2A"
    };
    let product_level = if upper.contains("MSIL2A") || mtd_l2a.is_file() {
        Some("L2A".into())
    } else if upper.contains("MSIL1C") || mtd_l1c.is_file() {
        Some("L1C".into())
    } else {
        None
    };

    // 从 S2C_MSIL2A_20261004T183221_... 提取采集时间
    let acq_time = clean_stem
        .split('_')
        .find(|tok| tok.len() == 15 && tok.as_bytes().get(8) == Some(&b'T'))
        .and_then(|tok| NaiveDateTime::parse_from_str(tok, "%Y%m%dT%H%M%S").ok())
        .map(|ndt| Utc.from_utc_datetime(&ndt));

    let meta_file = if mtd_l2a.is_file() {
        Some(mtd_l2a)
    } else if mtd_l1c.is_file() {
        Some(mtd_l1c)
    } else {
        None
    };

    let mut extra_props = serde_json::Map::new();
    extra_props.insert("cangling:multiband_bundle".into(), json!("SENTINEL2_SAFE"));

    Some(DiscoveredMultibandScene {
        scene_dir: dir.to_path_buf(),
        display_name: clean_stem.clone(),
        red_path: cands.red?,
        green_path: cands.green?,
        blue_path: cands.blue?,
        nir_path: cands.nir,
        scl_path: cands.scl,
        meta_file,
        stac_id: Some(clean_stem),
        satellite_id: Some(sat_id.into()),
        constellation: Some("SENTINEL-2".into()),
        sensor_type: SensorType::Optical,
        product_level,
        acquisition_time: acq_time,
        cloud_cover: None,
        off_nadir: Some(0.0),
        extra_properties: extra_props,
    })
}

/// 3. 识别同级目录平铺存放分波段单文件的 Sentinel-2 或 Landsat 景目录
fn detect_flat_multiband_dir(dir: &Path) -> Option<DiscoveredMultibandScene> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut files: Vec<PathBuf> = Vec::new();
    let mut mtl_json: Option<PathBuf> = None;
    for e in entries.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        let name_lower = e.file_name().to_string_lossy().to_ascii_lowercase();
        if name_lower.starts_with('.') {
            continue;
        }
        if name_lower.ends_with("_mtl.json") {
            mtl_json = Some(p.clone());
        }
        if is_raster_ext(&p) {
            files.push(p);
        }
    }
    if files.len() < 3 {
        return None;
    }
    files.sort();

    let is_landsat_dir = mtl_json.is_some()
        || files.iter().any(|f| {
            let n = f
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            n.contains("_sr_b") || n.starts_with("lc08_") || n.starts_with("lc09_")
        });

    let mut cands = BandCandidates::default();
    for p in &files {
        if let Some(role) = match_band_role(p, is_landsat_dir) {
            assign_candidate(&mut cands, role, p.clone());
        }
    }
    if !cands.has_rgb() {
        return None;
    }

    let red_stem = cands
        .red
        .as_ref()?
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("SCENE");
    let dir_stem = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("MULTIBAND_SCENE");

    let (scene_id, sat_id, constellation, level, acq_time) = if is_landsat_dir {
        let base = red_stem
            .strip_suffix("_SR_B4")
            .or_else(|| red_stem.strip_suffix("_sr_b4"))
            .or_else(|| red_stem.strip_suffix("_B4"))
            .or_else(|| red_stem.strip_suffix("_b4"))
            .unwrap_or(dir_stem)
            .to_string();
        let up = base.to_ascii_uppercase();
        let sat = if up.starts_with("LC09") {
            "LANDSAT-9"
        } else {
            "LANDSAT-8"
        };
        let parts: Vec<&str> = base.split('_').collect();
        let lvl = parts.get(1).map(|s| (*s).to_string());
        let dt = parts
            .get(3)
            .filter(|s| s.len() == 8 && s.chars().all(|c| c.is_ascii_digit()))
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y%m%d").ok())
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|ndt| Utc.from_utc_datetime(&ndt));
        (base, sat.to_string(), "LANDSAT".to_string(), lvl, dt)
    } else {
        let base = red_stem
            .strip_suffix("_B04_10m")
            .or_else(|| red_stem.strip_suffix("_b04_10m"))
            .or_else(|| red_stem.strip_suffix("_B04"))
            .or_else(|| red_stem.strip_suffix("_b04"))
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("B04"))
            .unwrap_or(dir_stem)
            .to_string();
        let up = base.to_ascii_uppercase();
        let sat = if up.starts_with("S2B") {
            "S2B"
        } else if up.starts_with("S2C") {
            "S2C"
        } else {
            "S2A"
        };
        (base, sat.to_string(), "SENTINEL-2".to_string(), None, None)
    };

    let mut extra_props = serde_json::Map::new();
    extra_props.insert("cangling:multiband_bundle".into(), json!("FLAT_DIR"));

    Some(DiscoveredMultibandScene {
        scene_dir: dir.to_path_buf(),
        display_name: scene_id.clone(),
        red_path: cands.red?,
        green_path: cands.green?,
        blue_path: cands.blue?,
        nir_path: cands.nir,
        scl_path: cands.scl,
        meta_file: mtl_json,
        stac_id: Some(scene_id),
        satellite_id: Some(sat_id),
        constellation: Some(constellation),
        sensor_type: SensorType::Optical,
        product_level: level,
        acquisition_time: acq_time,
        cloud_cover: None,
        off_nadir: Some(0.0),
        extra_properties: extra_props,
    })
}

/// 计算分波段整景核心波段文件与元数据文件的确定性组合 SHA-256 及总字节数。
pub async fn compute_multiband_scene_sha256(
    scene: &DiscoveredMultibandScene,
) -> Result<(u64, String), CatalogError> {
    let mut paths: Vec<(&str, &Path)> = vec![
        ("red", &scene.red_path),
        ("green", &scene.green_path),
        ("blue", &scene.blue_path),
    ];
    if let Some(ref nir) = scene.nir_path {
        paths.push(("nir", nir));
    }
    if let Some(ref scl) = scene.scl_path {
        paths.push(("scl", scl));
    }
    if let Some(ref mf) = scene.meta_file {
        paths.push(("meta", mf));
    }

    let mut total_size = 0u64;
    let mut hasher = Sha256::new();
    hasher.update(b"cangling-multiband-v1\n");
    for (role, p) in paths {
        let (sz, sha) = compute_file_sha256(p).await?;
        total_size = total_size.saturating_add(sz);
        hasher.update(role.as_bytes());
        hasher.update(b":");
        hasher.update(sha.as_bytes());
        hasher.update(b"\n");
    }
    Ok((total_size, format!("{:x}", hasher.finalize())))
}

/// 流式合并分波段整景为 4 波段 `[Red, Green, Blue, NIR]`（+ 可选 `SCL` 云掩膜 Alpha）标准 `ZSTD` COG 与透明 WebP 快视图。
pub async fn ingest_multiband_scene_dir(
    repo: Option<&CatalogRepository>,
    storage: &PosixStorage,
    job_id: Option<Uuid>,
    scene: &DiscoveredMultibandScene,
    raw_size_bytes: u64,
    raw_sha256: &str,
    default_opts: LocalRasterIngestOptions,
) -> Result<PreparedArchiveBundle, CatalogError> {
    let run_id = job_id.unwrap_or_else(Uuid::new_v4);
    let staging_dir = storage.root().join("staging");
    tokio::fs::create_dir_all(&staging_dir)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建多波段合成暂存目录失败: {e}")))?;

    let stacked_tmp = staging_dir.join(format!("multiband_stack_{run_id}.tif"));
    let stacked_for_worker = stacked_tmp.clone();
    let scene_clone = scene.clone();

    if let (Some(r), Some(jid)) = (repo, job_id) {
        let _ = r
            .update_ingest_job_progress(
                jid,
                raw_size_bytes as i64,
                Some(raw_size_bytes as i64),
                &json!({
                    "progress_pct": 15,
                    "progress_stage": "正在按整景合并 Red / Green / Blue / NIR 多光谱波段",
                }),
            )
            .await;
    }

    let masked_pct = tokio::task::spawn_blocking(move || {
        stack_multiband_to_geotiff(&scene_clone, &stacked_for_worker)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("多波段合成工作线程异常退出: {e}")))??;

    if let (Some(r), Some(jid)) = (repo, job_id) {
        let _ = r
            .update_ingest_job_progress(
                jid,
                raw_size_bytes as i64,
                Some(raw_size_bytes as i64),
                &json!({
                    "progress_pct": 65,
                    "progress_stage": "波段合并完成，正在生成 ZSTD 标准 COG 金字塔与透明快视图",
                }),
            )
            .await;
    }

    let acq_time = default_opts
        .acquisition_time
        .or(scene.acquisition_time)
        .unwrap_or_else(Utc::now);
    let date_prefix = acq_time.format("%Y/%m").to_string();
    let safe_stem: String = scene
        .display_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(96)
        .collect();

    // 保留合并后的 4 波段 GeoTIFF 至 raw/ 受管存储（若启用 S3 则同步归档），同时用本地文件直接转码 COG 避免回读网络
    let promote_copy = staging_dir.join(format!("multiband_promote_{run_id}.tif"));
    tokio::fs::copy(&stacked_tmp, &promote_copy)
        .await
        .map_err(|e| CatalogError::Internal(format!("复制多波段合成暂存文件失败: {e}")))?;
    let raw_rel = format!("raw/{date_prefix}/{run_id}_{safe_stem}.tif");
    let (raw_href, _, _) = storage
        .promote_local_file_to_managed(&promote_copy, &raw_rel, "image/tiff; application=geotiff")
        .await?;

    let mut props = scene.extra_properties.clone();
    if let Some(Value::Object(user_props)) = default_opts.properties {
        for (k, v) in user_props {
            props.insert(k, v);
        }
    }
    let band_names = if scene.nir_path.is_some() {
        vec!["red", "green", "blue", "nir"]
    } else {
        vec!["red", "green", "blue"]
    };
    props.insert("cangling:composite_bands".into(), json!(band_names));
    if let Some(pct) = masked_pct {
        props.insert("cangling:cloud_mask_source".into(), json!("SCL"));
        props.insert(
            "cangling:cloud_masked_pct".into(),
            json!((pct * 100.0).round() / 100.0),
        );
    }

    let merged_opts = LocalRasterIngestOptions {
        stac_id: default_opts.stac_id.or_else(|| scene.stac_id.clone()),
        satellite_id: default_opts
            .satellite_id
            .or_else(|| scene.satellite_id.clone()),
        constellation: default_opts
            .constellation
            .or_else(|| scene.constellation.clone()),
        sensor_type: default_opts.sensor_type.or(Some(scene.sensor_type)),
        product_level: default_opts
            .product_level
            .or_else(|| scene.product_level.clone()),
        acquisition_time: Some(acq_time),
        cloud_cover: default_opts.cloud_cover.or(scene.cloud_cover),
        off_nadir: default_opts.off_nadir.or(scene.off_nadir),
        properties: Some(Value::Object(props)),
        target_item_id: default_opts.target_item_id,
    };

    // 注意：必须传入整景确定性 raw_sha256，确保后续目录重复扫描 / 自动盯盘通过 find_item_by_asset_sha256 100% 幂等命中
    let bundle_res = prepare_local_raster_archive_with_source(
        storage,
        &raw_href,
        Some(&stacked_tmp),
        raw_size_bytes,
        raw_sha256,
        &format!("{safe_stem}.tif"),
        merged_opts,
    )
    .await;
    let _ = tokio::fs::remove_file(&stacked_tmp).await;
    bundle_res
}

fn stack_multiband_to_geotiff(
    scene: &DiscoveredMultibandScene,
    out_path: &Path,
) -> Result<Option<f64>, CatalogError> {
    const STRIP_ROWS: usize = 512;

    let mut band_sources: Vec<(&Path, &'static str)> = vec![
        (&scene.red_path, "Red"),
        (&scene.green_path, "Green"),
        (&scene.blue_path, "Blue"),
    ];
    if let Some(ref nir) = scene.nir_path {
        band_sources.push((nir.as_path(), "NIR"));
    }

    let mut datasets = Vec::with_capacity(band_sources.len());
    for (p, label) in &band_sources {
        let ds = Dataset::open(p).map_err(|e| {
            CatalogError::InvalidInput(format!(
                "打开分波段栅格 {label} ({}) 失败: {e}",
                p.display()
            ))
        })?;
        datasets.push(ds);
    }

    let first_ds = &datasets[0];
    let (out_w, out_h) = first_ds.raster_size();
    if out_w == 0 || out_h == 0 {
        return Err(CatalogError::InvalidInput("分波段主栅格尺寸为 0".into()));
    }
    let out_gt = first_ds
        .geo_transform()
        .map_err(|e| CatalogError::InvalidInput(format!("分波段栅格缺少 GeoTransform: {e}")))?;
    let mut native_srs = first_ds
        .spatial_ref()
        .map_err(|e| CatalogError::InvalidInput(format!("分波段栅格缺少空间参考 CRS: {e}")))?;
    native_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let wkt = native_srs
        .to_wkt()
        .map_err(|e| CatalogError::Internal(format!("导出原生 CRS WKT 失败: {e}")))?;

    let dt = first_ds
        .rasterband(1)
        .map_err(|e| CatalogError::Internal(format!("读取第 1 波段类型失败: {e}")))?
        .band_type();
    let use_u8 = dt == GdalDataType::UInt8;

    let cloud_alpha: Option<Vec<u16>> = if !use_u8 {
        scene.scl_path.as_ref().and_then(|scl_p| {
            read_scl_alpha_mask(&scl_p.to_string_lossy(), &native_srs, &out_gt, out_w, out_h).ok()
        })
    } else {
        None
    };
    let masked_pct = cloud_alpha.as_ref().map(|m| {
        let masked = m.iter().filter(|&&v| v == 0).count();
        100.0 * (masked as f64) / (m.len().max(1) as f64)
    });

    let spectral_bands = datasets.len();
    let total_bands = spectral_bands + usize::from(cloud_alpha.is_some());

    let gtiff_drv = DriverManager::get_driver_by_name("GTiff")
        .map_err(|e| CatalogError::Internal(format!("获取 GTiff 驱动失败: {e}")))?;
    // 临时合并中间文件采用无压缩分块 + BIGTIFF=IF_SAFER，最大化磁盘吞吐并支持 >4GB 大景，压缩交由后续 ZSTD COG 单次完成
    let create_opts = RasterCreationOptions::from_iter([
        "TILED=YES",
        "BLOCKXSIZE=512",
        "BLOCKYSIZE=512",
        "BIGTIFF=IF_SAFER",
    ]);

    if use_u8 {
        let mut out_ds = gtiff_drv
            .create_with_band_type_with_options::<u8, _>(
                out_path,
                out_w,
                out_h,
                total_bands,
                &create_opts,
            )
            .map_err(|e| CatalogError::Internal(format!("创建 8-bit 合成 GeoTIFF 失败: {e}")))?;
        out_ds
            .set_geo_transform(&out_gt)
            .map_err(|e| CatalogError::Internal(format!("设置合成 GeoTransform 失败: {e}")))?;
        out_ds
            .set_projection(&wkt)
            .map_err(|e| CatalogError::Internal(format!("设置合成 CRS 失败: {e}")))?;

        for (idx, ds) in datasets.iter().enumerate() {
            let b_no = idx + 1;
            let sb = ds
                .rasterband(1)
                .map_err(|e| CatalogError::Internal(format!("读取源波段失败: {e}")))?;
            let (sw, sh) = ds.raster_size();
            let nodata = sb.no_data_value();
            let mut ob = out_ds
                .rasterband(b_no)
                .map_err(|e| CatalogError::Internal(format!("获取目标波段失败: {e}")))?;
            let _ = ob.set_description(band_sources[idx].1);
            if let Some(nd) = nodata {
                let _ = ob.set_no_data_value(Some(nd));
            }

            if sw == out_w && sh == out_h {
                let mut y = 0usize;
                while y < out_h {
                    let h = (out_h - y).min(STRIP_ROWS);
                    let mut buf = sb
                        .read_as::<u8>((0, y as isize), (out_w, h), (out_w, h), None)
                        .map_err(|e| {
                            CatalogError::Internal(format!("读取 8-bit 波段块失败: {e}"))
                        })?;
                    ob.write((0, y as isize), (out_w, h), &mut buf)
                        .map_err(|e| {
                            CatalogError::Internal(format!("写入 8-bit 波段块失败: {e}"))
                        })?;
                    y += h;
                }
            } else {
                let mut buf = sb
                    .read_as::<u8>(
                        (0, 0),
                        (sw, sh),
                        (out_w, out_h),
                        Some(ResampleAlg::Bilinear),
                    )
                    .map_err(|e| CatalogError::Internal(format!("重采样 8-bit 波段失败: {e}")))?;
                ob.write((0, 0), (out_w, out_h), &mut buf)
                    .map_err(|e| CatalogError::Internal(format!("写入 8-bit 波段失败: {e}")))?;
            }
        }
        out_ds
            .flush_cache()
            .map_err(|e| CatalogError::Internal(format!("刷盘合成 GeoTIFF 失败: {e}")))?;
    } else {
        let mut out_ds = gtiff_drv
            .create_with_band_type_with_options::<u16, _>(
                out_path,
                out_w,
                out_h,
                total_bands,
                &create_opts,
            )
            .map_err(|e| CatalogError::Internal(format!("创建 16-bit 合成 GeoTIFF 失败: {e}")))?;
        out_ds
            .set_geo_transform(&out_gt)
            .map_err(|e| CatalogError::Internal(format!("设置合成 GeoTransform 失败: {e}")))?;
        out_ds
            .set_projection(&wkt)
            .map_err(|e| CatalogError::Internal(format!("设置合成 CRS 失败: {e}")))?;

        for (idx, ds) in datasets.iter().enumerate() {
            let b_no = idx + 1;
            let sb = ds
                .rasterband(1)
                .map_err(|e| CatalogError::Internal(format!("读取源波段失败: {e}")))?;
            let (sw, sh) = ds.raster_size();
            let nodata = sb.no_data_value();
            let mut ob = out_ds
                .rasterband(b_no)
                .map_err(|e| CatalogError::Internal(format!("获取目标波段失败: {e}")))?;
            let _ = ob.set_description(band_sources[idx].1);
            if cloud_alpha.is_none() {
                let _ = ob.set_no_data_value(Some(nodata.unwrap_or(0.0)));
            }

            if sw == out_w && sh == out_h {
                let mut y = 0usize;
                while y < out_h {
                    let h = (out_h - y).min(STRIP_ROWS);
                    let mut buf = sb
                        .read_as::<u16>((0, y as isize), (out_w, h), (out_w, h), None)
                        .map_err(|e| {
                            CatalogError::Internal(format!("读取 16-bit 波段块失败: {e}"))
                        })?;
                    ob.write((0, y as isize), (out_w, h), &mut buf)
                        .map_err(|e| {
                            CatalogError::Internal(format!("写入 16-bit 波段块失败: {e}"))
                        })?;
                    y += h;
                }
            } else {
                let mut buf = sb
                    .read_as::<u16>(
                        (0, 0),
                        (sw, sh),
                        (out_w, out_h),
                        Some(ResampleAlg::Bilinear),
                    )
                    .map_err(|e| CatalogError::Internal(format!("重采样 16-bit 波段失败: {e}")))?;
                ob.write((0, 0), (out_w, out_h), &mut buf)
                    .map_err(|e| CatalogError::Internal(format!("写入 16-bit 波段失败: {e}")))?;
            }
        }

        if let Some(alpha) = cloud_alpha {
            let mut ab = out_ds
                .rasterband(total_bands)
                .map_err(|e| CatalogError::Internal(format!("获取云掩膜 Alpha 波段失败: {e}")))?;
            let _ = ab.set_color_interpretation(ColorInterpretation::AlphaBand);
            let _ = ab.set_description("Cloud mask from Sentinel-2 SCL (0 = cloud/shadow/nodata)");
            let mut abuf = gdal::raster::Buffer::new((out_w, out_h), alpha);
            ab.write((0, 0), (out_w, out_h), &mut abuf)
                .map_err(|e| CatalogError::Internal(format!("写入云掩膜 Alpha 波段失败: {e}")))?;
        }

        out_ds
            .flush_cache()
            .map_err(|e| CatalogError::Internal(format!("刷盘合成 GeoTIFF 失败: {e}")))?;
    }

    let _ = std::mem::size_of::<ImageryItem>();
    Ok(masked_pct)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdal::spatial_ref::SpatialRef;

    fn write_single_band_utm_tif(path: &Path, val: u16) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let drv = DriverManager::get_driver_by_name("GTiff").unwrap();
        let mut ds = drv
            .create_with_band_type::<u16, _>(path, 64, 64, 1)
            .unwrap();
        let srs = SpatialRef::from_epsg(32649).unwrap();
        ds.set_projection(&srs.to_wkt().unwrap()).unwrap();
        ds.set_geo_transform(&[760_000.0, 10.0, 0.0, 3_850_000.0, 0.0, -10.0])
            .unwrap();
        let mut b = ds.rasterband(1).unwrap();
        let mut buf = gdal::raster::Buffer::new((64, 64), vec![val; 64 * 64]);
        b.write((0, 0), (64, 64), &mut buf).unwrap();
    }

    #[tokio::test]
    async fn detects_stac_multiband_bundle_and_merges_4band_cog() {
        let tmp = tempfile::tempdir().unwrap();
        let scene_dir = tmp.path().join("s2_bundle");
        std::fs::create_dir_all(&scene_dir).unwrap();

        write_single_band_utm_tif(&scene_dir.join("source/red/B04.tif"), 1800);
        write_single_band_utm_tif(&scene_dir.join("source/green/B03.tif"), 1600);
        write_single_band_utm_tif(&scene_dir.join("source/blue/B02.tif"), 1200);
        write_single_band_utm_tif(&scene_dir.join("source/nir/B08.tif"), 3200);
        // 附加两个辅助波段文件，验证扫描器不会把它们拆成独立景
        write_single_band_utm_tif(&scene_dir.join("source/swir16/B11.tif"), 2100);
        write_single_band_utm_tif(&scene_dir.join("source/wvp/WVP.tif"), 450);

        let meta_json = json!({
            "type": "Feature",
            "stac_version": "1.0.0",
            "id": "S2B_49RGQ_20261217_0_L2A",
            "collection": "sentinel-2-l2a",
            "properties": {
                "datetime": "2026-12-17T03:05:10Z",
                "platform": "sentinel-2b",
                "eo:cloud_cover": 4.25,
                "view:off_nadir": 0.0
            }
        });
        std::fs::write(
            scene_dir.join("metadata.json"),
            serde_json::to_vec(&meta_json).unwrap(),
        )
        .unwrap();

        let detected = detect_multiband_scene_dir(&scene_dir).expect("should detect STAC bundle");
        assert_eq!(detected.display_name, "S2B_49RGQ_20261217_0_L2A");
        assert_eq!(detected.satellite_id.as_deref(), Some("S2B"));
        assert_eq!(detected.constellation.as_deref(), Some("SENTINEL-2"));
        assert!(detected.nir_path.is_some());

        let storage_dir = tmp.path().join("managed");
        let store = PosixStorage::init(&storage_dir).await.unwrap();
        let (sz, sha) = compute_multiband_scene_sha256(&detected).await.unwrap();
        let bundle = ingest_multiband_scene_dir(
            None,
            &store,
            None,
            &detected,
            sz,
            &sha,
            LocalRasterIngestOptions::default(),
        )
        .await
        .unwrap();

        assert_eq!(bundle.item.stac_id, "S2B_49RGQ_20261217_0_L2A");
        assert_eq!(bundle.item.satellite_id, "S2B");
        assert_eq!(bundle.item.cloud_cover, Some(4.25));
        let cog = bundle
            .assets
            .iter()
            .find(|a| a.asset_key == "visual_cog")
            .unwrap();
        assert_eq!(cog.raster_meta.as_ref().unwrap().bands, 4);
    }
}
