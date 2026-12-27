//! `catalog-ingest` — 本地归档影像探查、空间红线清洗、自动转 COG、快视图提取与厂商编目接入适配层

pub mod gf_preproc;
pub mod multiband_scene;
pub mod orbit_tle;
pub mod remote_pull;
pub mod stac_sync;
pub use gf_preproc::{
    GfCliProgressLine, GfDispatchMode, GfPreprocSettings, compute_gf_input_sha256,
    current_gf_base_data_config, finalize_gf_output_dir_to_bundle, has_rpc_camera_model,
    is_gf_archive_name, is_tar_archive_name, is_unpacked_gf_scene_dir, is_zip_archive_name,
    normalize_accuracy_report_html_bytes, normalize_gf_target_crs,
    run_local_gf_preproc_and_archive, run_local_gf_preproc_with_overrides, safe_unpack_zip_to_dir,
    should_route_to_gf_preproc, translate_gf_stage_cn, update_gf_base_data_overrides,
    update_gf_runtime_overrides, zip_contains_rpc_sidecar,
};
pub use multiband_scene::{
    DiscoveredMultibandScene, compute_multiband_scene_sha256, detect_multiband_scene_dir,
    ingest_multiband_scene_dir, is_multiband_scene_dir,
};
pub use orbit_tle::{FetchedTle, fetch_tle_online};
pub use remote_pull::{
    DEFAULT_REMOTE_PULL_CONCURRENCY, DEFAULT_REMOTE_PULL_MAX_RESUMES, MAX_REMOTE_PULL_CONCURRENCY,
    MAX_REMOTE_PULL_MAX_RESUMES, MIN_REMOTE_PULL_CONCURRENCY, RemotePullPlan, RemotePullRequest,
    RemotePullRuntimeStats, ResumeOutcome, build_remote_pull_plan,
    fetch_and_cache_remote_quicklook_webp, remote_pull_runtime_stats, resume_remote_pull_job,
    set_remote_pull_runtime_limits, start_remote_pull_job,
};
pub use stac_sync::{
    normalize_external_stac_feature, sync_external_stac_search, sync_external_stac_search_quiet,
    validate_stac_search_url,
};

use std::path::{Path, PathBuf};

use cangling_gdal_core::{DataSource, DatasetInfo, DatasetKind, GdalEngine};
use catalog_core::{
    AvailabilityStatus, CatalogError, DirectoryScanReport, GeometryGranularity, ImageryAsset,
    ImageryItem, IngestJob, IngestJobStatus, RasterMeta, ScanFileFailure, ScannedSceneEntry,
    SensorType, StorageBackendKind, compute_canonical_hash,
};
use catalog_geo::NormalizedFootprint;
use catalog_storage::{CatalogRepository, PosixStorage, posix::compute_file_sha256};
use catalog_tile::{OutputTileFormat, render_window_in_process};
use chrono::{DateTime, Utc};
use gdal::{
    Dataset, DriverManager, GeoTransformEx as _, Metadata as _,
    raster::{ColorInterpretation, GdalDataType, RasterCreationOptions},
    spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef},
};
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

/// 本地实景栅格文件（如通过 Keeper 断点续传或共享目录扫描得到）入库时的可选业务覆盖属性。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LocalRasterIngestOptions {
    pub stac_id: Option<String>,
    pub satellite_id: Option<String>,
    pub constellation: Option<String>,
    pub sensor_type: Option<SensorType>,
    pub acquisition_time: Option<DateTime<Utc>>,
    pub cloud_cover: Option<f64>,
    pub off_nadir: Option<f64>,
    pub product_level: Option<String>,
    pub properties: Option<Value>,
    #[serde(skip)]
    pub target_item_id: Option<Uuid>,
}

/// 将 `S3Storage` 的连接端点与凭证注入进程内 `libgdal`，开启 `/vsis3/` 免下载按块直读。
pub fn configure_gdal_vsis3(s3: &catalog_storage::S3Storage) {
    for (k, v) in s3.gdal_vsis3_options() {
        let _ = gdal::config::set_config_option(k, &v);
    }
}

/// 当栅格文件像素可读但缺失空间参考系（CRS）、缺失地理定位（GeoTransform）或坐标越界无法自动归一化时，
/// 生成结构化的“待人工审核”诊断摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RasterReviewRequirement {
    pub reason: String,
    pub missing_fields: Vec<String>,
    pub detected_width: u32,
    pub detected_height: u32,
    pub detected_bands: u32,
    pub detected_crs: Option<String>,
    pub detected_geotransform: Option<[f64; 6]>,
}

/// 管理员对 `NEEDS_REVIEW`（待人工审核）入库任务的人工补全与重入库请求。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManualReviewApproveRequest {
    /// 人工指定的原图坐标系（如 `"EPSG:4326"`、`"EPSG:32649"`、`"EPSG:4490"`）
    pub override_crs: Option<String>,
    /// 人工指定的原图四至范围 `[west, south, east, north]`（单位与 `override_crs` 一致，默认 WGS84 经纬度）
    pub override_bbox: Option<[f64; 4]>,
    pub satellite_id: Option<String>,
    pub constellation: Option<String>,
    pub sensor_type: Option<SensorType>,
    pub acquisition_time: Option<DateTime<Utc>>,
    pub cloud_cover: Option<f64>,
    pub product_level: Option<String>,
}

/// 进程内检测栅格文件是否具备自动入库所需的完整空间参考与有效地理范围：
/// - 若文件损坏或根本不是有效栅格，返回 `Err(...)`（对应 `FAILED`）；
/// - 若像素正常可读但缺少 CRS / GeoTransform 或投影越界，返回 `Ok(Some(RasterReviewRequirement))`（对应 `NEEDS_REVIEW`）；
/// - 若空间信息完备合法，返回 `Ok(None)`（可全自动继续转 COG 入库）。
pub async fn probe_raster_review_requirement(
    raster_path: PathBuf,
) -> Result<Option<RasterReviewRequirement>, CatalogError> {
    tokio::task::spawn_blocking(move || probe_raster_review_blocking(&raster_path))
        .await
        .map_err(|e| CatalogError::Internal(format!("空间预检工作线程异常退出: {e}")))?
}

fn is_unreferenced_identity_geotransform(gt: &[f64; 6]) -> bool {
    (gt[0].abs() < 1e-9)
        && ((gt[1] - 1.0).abs() < 1e-9)
        && (gt[2].abs() < 1e-9)
        && (gt[3].abs() < 1e-9)
        && (gt[4].abs() < 1e-9)
        && ((gt[5].abs() - 1.0).abs() < 1e-9)
}

fn parse_user_spatial_ref(raw: &str) -> Result<SpatialRef, CatalogError> {
    let trimmed = raw.trim();
    if let Some(code_str) = trimmed
        .strip_prefix("EPSG:")
        .or_else(|| trimmed.strip_prefix("epsg:"))
        && let Ok(epsg) = code_str.trim().parse::<u32>()
    {
        return SpatialRef::from_epsg(epsg)
            .map_err(|e| CatalogError::InvalidInput(format!("无效的 EPSG 编码 {trimmed}: {e}")));
    }
    if let Ok(epsg) = trimmed.parse::<u32>() {
        return SpatialRef::from_epsg(epsg)
            .map_err(|e| CatalogError::InvalidInput(format!("无效的 EPSG 编码 {epsg}: {e}")));
    }
    SpatialRef::from_definition(trimmed)
        .map_err(|e| CatalogError::InvalidInput(format!("无法解析空间坐标系 '{trimmed}': {e}")))
}

fn probe_raster_review_blocking(
    raw_path: &Path,
) -> Result<Option<RasterReviewRequirement>, CatalogError> {
    let src_ds = Dataset::open(raw_path)
        .map_err(|e| CatalogError::InvalidInput(format!("无法作为有效栅格文件打开: {e}")))?;
    let (width, height) = src_ds.raster_size();
    let bands = src_ds.raster_count();
    if width == 0 || height == 0 || bands == 0 {
        return Err(CatalogError::InvalidInput(format!(
            "栅格尺寸或波段数非法: {width}x{height}, bands={bands}"
        )));
    }

    let mut missing_fields = Vec::new();
    let mut reasons = Vec::new();

    let srs_opt = src_ds.spatial_ref().ok().and_then(|srs| {
        let wkt = srs.to_wkt().unwrap_or_default();
        if wkt.trim().is_empty() {
            None
        } else {
            Some(srs)
        }
    });
    let detected_crs = srs_opt
        .as_ref()
        .and_then(|s| s.authority().or_else(|_| s.to_wkt()).ok());

    if srs_opt.is_none() {
        missing_fields.push("crs".to_string());
        reasons.push("缺少空间参考系 (CRS)".to_string());
    }

    let gt_raw = src_ds.geo_transform().ok();
    let gt_missing = match gt_raw {
        None => true,
        Some(ref gt) => {
            is_unreferenced_identity_geotransform(gt)
                && (srs_opt.is_none() || width > 360 || height > 180)
        }
    };
    let detected_geotransform = if gt_missing { None } else { gt_raw };

    if gt_missing {
        missing_fields.push("geotransform".to_string());
        reasons.push("缺少地理坐标定位范围 (GeoTransform)".to_string());
    }

    if let (Some(mut src_srs), Some(gt)) = (srs_opt, detected_geotransform) {
        src_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        if let Ok(mut wgs84_srs) = SpatialRef::from_epsg(4326) {
            wgs84_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
            match CoordTransform::new(&src_srs, &wgs84_srs) {
                Ok(ct) => {
                    let wf = width as f64;
                    let hf = height as f64;
                    let corners = [(0.0, 0.0), (wf, 0.0), (wf, hf), (0.0, hf)];
                    let mut xs = Vec::with_capacity(4);
                    let mut ys = Vec::with_capacity(4);
                    for (c, r) in corners {
                        let (gx, gy) = gt.apply(c, r);
                        xs.push(gx);
                        ys.push(gy);
                    }
                    let mut zs = vec![0.0_f64; 4];
                    if let Err(e) = ct.transform_coords(&mut xs, &mut ys, &mut zs) {
                        missing_fields.push("valid_bounds".to_string());
                        reasons.push(format!("重投影至 WGS84 失败 ({e})"));
                    } else {
                        let ring: Vec<[f64; 2]> = (0..4).map(|i| [xs[i], ys[i]]).collect();
                        if let Err(e) = NormalizedFootprint::from_exterior_ring(ring) {
                            missing_fields.push("valid_bounds".to_string());
                            reasons.push(format!("重投影后经纬度越界或几何非法 ({e})"));
                        }
                    }
                }
                Err(e) => {
                    missing_fields.push("crs".to_string());
                    reasons.push(format!("无法构建至 WGS84 坐标转换 ({e})"));
                }
            }
        }
    }

    if missing_fields.is_empty() {
        return Ok(None);
    }

    Ok(Some(RasterReviewRequirement {
        reason: format!("{}，需人工审核补全空间信息后入库", reasons.join("、")),
        missing_fields,
        detected_width: width as u32,
        detected_height: height as u32,
        detected_bands: bands as u32,
        detected_crs,
        detected_geotransform,
    }))
}

/// 管理员人工补全 `NEEDS_REVIEW` 任务缺失的空间参考 / 四至范围 / 卫星属性后，对原图盖章并执行标准 COG + 透明快视图入库。
pub async fn resolve_review_job_and_ingest(
    repo: &CatalogRepository,
    storage: &PosixStorage,
    job_id: Uuid,
    req: ManualReviewApproveRequest,
) -> Result<PreparedArchiveBundle, CatalogError> {
    let job = repo
        .get_ingest_job(job_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到入库任务: {job_id}")))?;
    if job.status != IngestJobStatus::NeedsReview {
        return Err(CatalogError::Conflict(format!(
            "任务当前状态为 {}，仅待人工审核 (NEEDS_REVIEW) 任务可执行人工补全入库",
            job.status.as_db_str()
        )));
    }

    let raw_href = job
        .review_context
        .get("raw_href")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .or(job.source_ref.as_deref())
        .ok_or_else(|| CatalogError::InvalidInput("待审核任务缺少原始影像暂存路径".into()))?
        .to_string();

    let raw_bytes_vec = if raw_href.starts_with("posix://") || raw_href.starts_with("s3://") {
        storage.read_all(&raw_href).await?
    } else {
        tokio::fs::read(&raw_href).await.map_err(|e| {
            CatalogError::NotFound(format!("读取待审核源文件失败 ({raw_href}): {e}"))
        })?
    };

    let staging_dir = storage.root().join("staging");
    let src_tmp = staging_dir.join(format!("{job_id}_review_src.tif"));
    let stamped_tmp = staging_dir.join(format!("{job_id}_review_stamped.tif"));
    tokio::fs::write(&src_tmp, &raw_bytes_vec)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入审核临时源文件失败: {e}")))?;

    let override_crs = req.override_crs.clone();
    let override_bbox = req.override_bbox;
    let src_tmp_for_worker = src_tmp.clone();
    let stamped_for_worker = stamped_tmp.clone();

    tokio::task::spawn_blocking(move || -> Result<(), CatalogError> {
        let src_ds = Dataset::open(&src_tmp_for_worker)
            .map_err(|e| CatalogError::InvalidInput(format!("打开待审核栅格失败: {e}")))?;
        let (width, height) = src_ds.raster_size();
        if width == 0 || height == 0 {
            return Err(CatalogError::InvalidInput("栅格宽高非法".into()));
        }
        let gtiff_drv = DriverManager::get_driver_by_name("GTiff")
            .map_err(|e| CatalogError::Internal(format!("获取 GTiff 驱动失败: {e}")))?;
        let copy_opts = RasterCreationOptions::from_iter(["TILED=YES", "COMPRESS=DEFLATE"]);
        let mut out_ds = src_ds
            .create_copy(&gtiff_drv, &stamped_for_worker, &copy_opts)
            .map_err(|e| CatalogError::Internal(format!("创建人工补全 GeoTIFF 副本失败: {e}")))?;

        if let Some(ref crs_str) = override_crs
            && !crs_str.trim().is_empty()
        {
            let mut srs = parse_user_spatial_ref(crs_str)?;
            srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
            out_ds
                .set_spatial_ref(&srs)
                .map_err(|e| CatalogError::InvalidInput(format!("写入空间参考系失败: {e}")))?;
        } else if out_ds
            .spatial_ref()
            .ok()
            .and_then(|s| s.to_wkt().ok())
            .is_none_or(|w| w.trim().is_empty())
        {
            // 若原图无 CRS 且用户填写了经纬度 bbox，默认采用标准 WGS84 (EPSG:4326)
            let mut wgs84 = SpatialRef::from_epsg(4326)
                .map_err(|e| CatalogError::Internal(format!("初始化 EPSG:4326 失败: {e}")))?;
            wgs84.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
            out_ds
                .set_spatial_ref(&wgs84)
                .map_err(|e| CatalogError::Internal(format!("写入默认 EPSG:4326 失败: {e}")))?;
        }

        if let Some([w, s, e, n]) = override_bbox {
            if !w.is_finite()
                || !s.is_finite()
                || !e.is_finite()
                || !n.is_finite()
                || w >= e
                || s >= n
            {
                return Err(CatalogError::InvalidInput(format!(
                    "四至范围不合法（须满足 西 < 东 且 南 < 北），收到: [{w}, {s}, {e}, {n}]"
                )));
            }
            let px_w = (e - w) / (width as f64);
            let px_h = -(n - s) / (height as f64);
            out_ds
                .set_geo_transform(&[w, px_w, 0.0, n, 0.0, px_h])
                .map_err(|e| CatalogError::InvalidInput(format!("写入四至仿射变换失败: {e}")))?;
        }

        out_ds.flush_cache().ok();
        Ok(())
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("人工补全盖章线程异常退出: {e}")))??;

    let _ = tokio::fs::remove_file(&src_tmp).await;

    // 复核补全后的文件是否已满足全部空间红线要求
    if let Some(still_missing) = probe_raster_review_requirement(stamped_tmp.clone()).await? {
        let _ = tokio::fs::remove_file(&stamped_tmp).await;
        return Err(CatalogError::InvalidInput(format!(
            "补全后的空间参数仍未通过校验：{}",
            still_missing.reason
        )));
    }

    repo.update_ingest_job_status(job_id, IngestJobStatus::Normalizing, None, None)
        .await?;

    let date_prefix = Utc::now().format("%Y/%m");
    let stamped_rel = format!("raw/{date_prefix}/{job_id}_reviewed_{}", job.file_name);
    let (stamped_href, stamped_bytes, stamped_sha) = storage
        .copy_external_file_to_managed(&stamped_tmp, &stamped_rel)
        .await?;

    let opts = LocalRasterIngestOptions {
        stac_id: None,
        satellite_id: req.satellite_id,
        constellation: req.constellation,
        sensor_type: req.sensor_type,
        acquisition_time: req.acquisition_time,
        cloud_cover: req.cloud_cover,
        off_nadir: None,
        product_level: req.product_level,
        properties: Some(json!({ "cangling:manual_reviewed": true })),
        target_item_id: job.target_item_id,
    };

    let bundle_res = prepare_local_raster_archive_with_source(
        storage,
        &stamped_href,
        Some(&stamped_tmp),
        stamped_bytes,
        &stamped_sha,
        &job.file_name,
        opts,
    )
    .await;
    let _ = tokio::fs::remove_file(&stamped_tmp).await;

    let mut bundle = match bundle_res {
        Ok(b) => b,
        Err(err) => {
            let msg = err.to_string();
            let _ = repo
                .mark_ingest_job_needs_review(job_id, &msg, &job.review_context)
                .await;
            return Err(err);
        }
    };

    let final_id =
        upsert_item_assets_and_gc_storage(repo, storage, &bundle.item, &bundle.assets).await?;
    bundle.item.id = final_id;
    repo.update_ingest_job_status(job_id, IngestJobStatus::Completed, Some(final_id), None)
        .await?;

    Ok(bundle)
}

/// 幂等/原地写入物理影像与资产记录，并在事务提交后自动清理被原地重导替换掉的旧受管物理文件（COG / 快视图 / 旧报告）。
pub async fn upsert_item_assets_and_gc_storage(
    repo: &CatalogRepository,
    storage: &PosixStorage,
    item: &ImageryItem,
    assets: &[ImageryAsset],
) -> Result<Uuid, CatalogError> {
    let (final_id, superseded_hrefs) = repo.upsert_item_and_assets_with_gc(item, assets).await?;
    for old_href in superseded_hrefs {
        let _ = storage.delete_managed_href(&old_href).await;
    }
    Ok(final_id)
}

/// 真实栅格文件标准化处理后的完整归档产物包（物理影像条目 + 原始归档/COG/快视图三项资产）。
#[derive(Debug, Clone)]
pub struct PreparedArchiveBundle {
    pub item: ImageryItem,
    pub assets: Vec<ImageryAsset>,
}

struct BlockingNormalizedOutput {
    raw_raster_meta: RasterMeta,
    raw_data_type: String,
    raw_bands: Vec<Value>,
    raw_cangling_tags: Option<Value>,
    raster_meta: RasterMeta,
    cog_data_type: String,
    cog_bands: Vec<Value>,
    cog_cangling_tags: Option<Value>,
    embedded_cangling_payload: Option<Value>,
    footprint: NormalizedFootprint,
    measured_gsd_m: f64,
    quicklook_webp: Vec<u8>,
}

fn format_gdal_dtype(dt: GdalDataType) -> &'static str {
    match dt {
        GdalDataType::UInt8 => "UInt8",
        GdalDataType::Int8 => "Int8",
        GdalDataType::UInt16 => "UInt16",
        GdalDataType::Int16 => "Int16",
        GdalDataType::UInt32 => "UInt32",
        GdalDataType::Int32 => "Int32",
        GdalDataType::UInt64 => "UInt64",
        GdalDataType::Int64 => "Int64",
        GdalDataType::Float32 => "Float32",
        GdalDataType::Float64 => "Float64",
        GdalDataType::Unknown => "Unknown",
    }
}

fn classify_band_semantics(
    idx: usize,
    total_bands: usize,
    ci: &ColorInterpretation,
    desc: &str,
    all_cis: &[ColorInterpretation],
) -> (&'static str, String) {
    let d_low = desc.trim().to_ascii_lowercase();
    if !d_low.is_empty() {
        if d_low.contains("alpha") || d_low.contains("opacity") {
            return ("alpha", "透明".into());
        }
        if d_low.contains("cloud mask") || d_low.contains("scl") || d_low.contains("mask") {
            return ("mask", "云掩膜".into());
        }
        if d_low.contains("b04") || d_low.starts_with("red") || d_low.contains(" red") {
            let suffix = if desc.contains("B04") { "(B04)" } else { "" };
            return ("red", format!("红光{suffix}"));
        }
        if d_low.contains("b03") || d_low.starts_with("green") || d_low.contains(" green") {
            let suffix = if desc.contains("B03") { "(B03)" } else { "" };
            return ("green", format!("绿光{suffix}"));
        }
        if d_low.contains("b02") || d_low.starts_with("blue") || d_low.contains(" blue") {
            let suffix = if desc.contains("B02") { "(B02)" } else { "" };
            return ("blue", format!("蓝光{suffix}"));
        }
        if d_low.contains("b08") || d_low.contains("nir") || d_low.contains("near infrared") {
            let suffix = if desc.contains("B08") { "(B08)" } else { "" };
            return ("nir", format!("近红外{suffix}"));
        }
        if d_low.contains("b8a") {
            return ("nir08", "窄近红外(B8A)".into());
        }
        if d_low.contains("b05")
            || d_low.contains("b06")
            || d_low.contains("b07")
            || d_low.contains("rededge")
        {
            return ("rededge", desc.trim().to_string());
        }
        if d_low.contains("swir") || d_low.contains("b11") || d_low.contains("b12") {
            return ("swir", "短波红外".into());
        }
        if d_low.contains("pan") {
            return ("pan", "全色".into());
        }
        if d_low == "vv" || d_low.contains("vv ") {
            return ("vv", "VV 极化".into());
        }
        if d_low == "vh" || d_low.contains("vh ") {
            return ("vh", "VH 极化".into());
        }
        if d_low.contains("alpha") {
            return ("alpha", "透明".into());
        }
        return ("custom", desc.trim().to_string());
    }

    match ci {
        ColorInterpretation::RedBand => ("red", "红光".into()),
        ColorInterpretation::GreenBand => ("green", "绿光".into()),
        ColorInterpretation::BlueBand => ("blue", "蓝光".into()),
        ColorInterpretation::AlphaBand => ("alpha", "透明".into()),
        ColorInterpretation::GrayIndex if total_bands == 1 => ("gray", "单波段".into()),
        ColorInterpretation::PaletteIndex => ("palette", "调色板".into()),
        _ => {
            // 识别典型 4 波段光学多光谱原图（如高分系列 B1=Blue, B2=Green, B3=Red, B4=Undefined -> NIR；或 RGBN）
            if total_bands == 4 && idx == 4 {
                let is_bgrn = matches!(
                    all_cis,
                    [
                        ColorInterpretation::BlueBand,
                        ColorInterpretation::GreenBand,
                        ColorInterpretation::RedBand,
                        ColorInterpretation::Undefined
                    ]
                );
                let is_rgbn = matches!(
                    all_cis,
                    [
                        ColorInterpretation::RedBand,
                        ColorInterpretation::GreenBand,
                        ColorInterpretation::BlueBand,
                        ColorInterpretation::Undefined
                    ]
                );
                if is_bgrn || is_rgbn {
                    return ("nir", "近红外".into());
                }
            }
            ("", format!("波段{idx}"))
        }
    }
}

fn map_common_name_to_cn_label(cn: &str) -> Option<(&'static str, &'static str)> {
    match cn.trim().to_ascii_lowercase().as_str() {
        "blue" => Some(("blue", "蓝光")),
        "green" => Some(("green", "绿光")),
        "red" => Some(("red", "红光")),
        "nir" => Some(("nir", "近红外")),
        "nir08" => Some(("nir08", "窄近红外")),
        "rededge" => Some(("rededge", "红边")),
        "swir" | "swir16" | "swir22" => Some(("swir", "短波红外")),
        "pan" => Some(("pan", "全色")),
        "alpha" => Some(("alpha", "透明")),
        "mask" => Some(("mask", "云掩膜")),
        "vv" => Some(("vv", "VV 极化")),
        "vh" => Some(("vh", "VH 极化")),
        _ => None,
    }
}

/// 从已打开的 GDAL `Dataset` 中读取 `cangling.cog.v1` 内嵌 `CANGLING_*` GeoTIFF 扩展 Tag（返回紧凑展示摘要与可选完整 `CANGLING_JSON` 载荷）。
pub fn probe_cangling_dataset_tags(ds: &Dataset) -> (Option<Value>, Option<Value>) {
    let schema = ds.metadata_item("CANGLING_SCHEMA", "");
    let raw_json = ds.metadata_item("CANGLING_JSON", "");
    if schema.is_none() && raw_json.is_none() && ds.metadata_item("CANGLING_SCENE_ID", "").is_none()
    {
        return (None, None);
    }

    let parsed_payload: Option<Value> = raw_json
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok());

    let mut summary = serde_json::Map::new();
    let copy_str = |m: &mut serde_json::Map<String, Value>, tag: &str, key: &str| {
        if let Some(v) = ds.metadata_item(tag, "") {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                m.insert(key.to_string(), Value::String(trimmed.to_string()));
            }
        }
    };

    copy_str(&mut summary, "CANGLING_SCHEMA", "schema");
    copy_str(&mut summary, "CANGLING_SCENE_ID", "scene_id");
    copy_str(&mut summary, "CANGLING_ASSET_ROLE", "asset_role");
    copy_str(&mut summary, "CANGLING_PROCESSOR", "processor");
    copy_str(&mut summary, "CANGLING_COMPUTE_BACKEND", "compute_backend");
    copy_str(&mut summary, "CANGLING_SATELLITE", "satellite");
    copy_str(&mut summary, "CANGLING_SENSOR", "sensor");
    copy_str(&mut summary, "CANGLING_PRODUCT_LEVEL", "product_level");
    copy_str(&mut summary, "CANGLING_ACQ_TIME_UTC", "acq_time_utc");
    copy_str(&mut summary, "CANGLING_TARGET_CRS", "target_crs");
    copy_str(&mut summary, "CANGLING_DEM_SOURCE", "dem_source");
    copy_str(
        &mut summary,
        "CANGLING_ELEV_MIN_MAX_MEAN_M",
        "elev_min_max_mean_m",
    );
    copy_str(&mut summary, "CANGLING_COREG_REF", "coreg_ref");
    copy_str(&mut summary, "CANGLING_COREG_INLIERS", "coreg_inliers");
    copy_str(&mut summary, "CANGLING_PAN_SHARPEN", "pan_sharpen");
    copy_str(&mut summary, "CANGLING_RADIOMETRIC", "radiometric");
    copy_str(&mut summary, "CANGLING_COG_COMPRESS", "cog_compress");

    if let Some(v) = ds.metadata_item("CANGLING_GEOID_APPLIED", "") {
        summary.insert(
            "geoid_applied".into(),
            Value::Bool(v.trim().eq_ignore_ascii_case("true")),
        );
    }
    if let Some(v) = ds.metadata_item("CANGLING_COREG_APPLIED", "") {
        summary.insert(
            "coreg_applied".into(),
            Value::Bool(v.trim().eq_ignore_ascii_case("true")),
        );
    }
    for (tag, key) in [
        ("CANGLING_GSD_M", "gsd_m"),
        ("CANGLING_AREA_KM2", "area_km2"),
        ("CANGLING_COREG_RMSE_BEFORE_M", "coreg_rmse_before_m"),
        ("CANGLING_COREG_RMSE_M", "coreg_rmse_m"),
        ("CANGLING_COREG_RMSE_PX", "coreg_rmse_px"),
    ] {
        if let Some(v) = ds
            .metadata_item(tag, "")
            .and_then(|s| s.trim().parse::<f64>().ok())
        {
            summary.insert(key.into(), json!(v));
        }
    }

    if summary.is_empty()
        && let Some(ref p) = parsed_payload
    {
        if let Some(s) = p.get("schema").and_then(Value::as_str) {
            summary.insert("schema".into(), Value::String(s.to_string()));
        }
        if let Some(r) = p
            .pointer("/properties/cangling:coregistration_rmse_m")
            .and_then(Value::as_f64)
        {
            summary.insert("coreg_rmse_m".into(), json!(r));
        }
    }

    let summary_val = if summary.is_empty() {
        None
    } else {
        Some(Value::Object(summary))
    };
    (summary_val, parsed_payload)
}

/// 从已打开的 GDAL `Dataset` 中提取逐波段真实数据类型、颜色解释、语义波段清单及内嵌 `CANGLING_*` 光谱定标属性。
pub fn probe_gdal_dataset_bands(ds: &Dataset) -> (String, Vec<Value>) {
    let count = ds.raster_count();
    if count == 0 {
        return ("Unknown".into(), Vec::new());
    }
    let mut raw_bands = Vec::with_capacity(count);
    let mut all_cis = Vec::with_capacity(count);
    for idx in 1..=count {
        if let Ok(rb) = ds.rasterband(idx) {
            let ci = rb.color_interpretation();
            let dt = format_gdal_dtype(rb.band_type());
            let desc = rb.description().unwrap_or_default().trim().to_string();
            let nodata = rb.no_data_value();
            let tag_cn = rb.metadata_item("CANGLING_COMMON_NAME", "");
            let tag_wl_um = rb
                .metadata_item("CANGLING_WAVELENGTH_UM", "")
                .and_then(|s| s.trim().parse::<f64>().ok());
            let tag_fwhm_um = rb
                .metadata_item("CANGLING_FWHM_UM", "")
                .and_then(|s| s.trim().parse::<f64>().ok());
            let tag_range_nm = rb.metadata_item("CANGLING_BAND_RANGE_NM", "");
            let tag_unit = rb.metadata_item("CANGLING_UNIT", "");
            let tag_haze = rb
                .metadata_item("CANGLING_HAZE_FLOOR_DN", "")
                .and_then(|s| s.trim().parse::<u64>().ok());
            let tag_stretch = rb.metadata_item("CANGLING_STRETCH_RANGE_DN", "");
            all_cis.push(ci);
            raw_bands.push((
                idx,
                dt,
                desc,
                nodata,
                tag_cn,
                tag_wl_um,
                tag_fwhm_um,
                tag_range_nm,
                tag_unit,
                tag_haze,
                tag_stretch,
            ));
        }
    }

    let primary_dtype = raw_bands
        .first()
        .map(|(_, dt, _, _, _, _, _, _, _, _, _)| (*dt).to_string())
        .unwrap_or_else(|| "Unknown".into());

    let mut out = Vec::with_capacity(raw_bands.len());
    for (
        (
            idx,
            dt,
            desc,
            nodata,
            tag_cn,
            tag_wl_um,
            tag_fwhm_um,
            tag_range_nm,
            tag_unit,
            tag_haze,
            tag_stretch,
        ),
        ci,
    ) in raw_bands.into_iter().zip(all_cis.iter())
    {
        let (common_name, label) =
            if let Some((cn, lbl)) = tag_cn.as_deref().and_then(map_common_name_to_cn_label) {
                (cn, lbl.to_string())
            } else {
                classify_band_semantics(idx, count, ci, &desc, &all_cis)
            };
        let ci_name = format!("{ci:?}");
        let wl_nm = tag_wl_um.map(|um| (um * 1000.0).round() as u32);
        let mut band_obj = json!({
            "index": idx,
            "name": format!("B{idx}"),
            "common_name": if common_name.is_empty() { Value::Null } else { Value::String(common_name.into()) },
            "label": label,
            "data_type": dt,
            "color_interp": ci_name,
            "description": if desc.is_empty() { Value::Null } else { Value::String(desc) },
            "nodata": nodata,
        });
        if let Some(obj) = band_obj.as_object_mut() {
            if let Some(um) = tag_wl_um {
                obj.insert("center_wavelength_um".into(), json!(um));
            }
            if let Some(nm) = wl_nm {
                obj.insert("wavelength_nm".into(), json!(nm));
            }
            if let Some(fwhm) = tag_fwhm_um {
                obj.insert("fwhm_um".into(), json!(fwhm));
            }
            if let Some(rng) = tag_range_nm.filter(|s| !s.trim().is_empty()) {
                obj.insert("band_range_nm".into(), Value::String(rng));
            }
            if let Some(unit) = tag_unit.filter(|s| !s.trim().is_empty()) {
                obj.insert("unit".into(), Value::String(unit));
            }
            if let Some(haze) = tag_haze {
                obj.insert("haze_floor_dn".into(), json!(haze));
            }
            if let Some(st) = tag_stretch.filter(|s| !s.trim().is_empty()) {
                obj.insert("stretch_range_dn".into(), Value::String(st));
            }
        }
        out.push(band_obj);
    }
    (primary_dtype, out)
}

/// 打开指定 GeoTIFF / COG 路径（支持本地路径或 `/vsis3/`），一次性读取 `RasterMeta`、主数据类型、逐波段详情及内嵌 `CANGLING` 扩展 Tag 摘要。
pub fn probe_raster_file_cangling_meta(
    path: &Path,
) -> Result<(RasterMeta, String, Vec<Value>, Option<Value>), CatalogError> {
    let ds = Dataset::open(path)
        .map_err(|e| CatalogError::Internal(format!("无法打开栅格文件 {}: {e}", path.display())))?;
    let (w, h) = ds.raster_size();
    let bands = ds.raster_count();
    let gt = ds
        .geo_transform()
        .unwrap_or([0.0, 1.0, 0.0, 0.0, 0.0, -1.0]);
    let crs = ds
        .spatial_ref()
        .ok()
        .and_then(|s| s.authority().or_else(|_| s.to_wkt()).ok())
        .unwrap_or_else(|| "EPSG:4326".into());
    let (dtype, band_items) = probe_gdal_dataset_bands(&ds);
    let (cangling_summary, _) = probe_cangling_dataset_tags(&ds);
    Ok((
        RasterMeta {
            width: w as u32,
            height: h as u32,
            bands: bands as u32,
            crs,
            geotransform: gt,
        },
        dtype,
        band_items,
        cangling_summary,
    ))
}

/// 打开指定 GeoTIFF / COG 路径（支持本地路径或 `/vsis3/`），一次性读取 `RasterMeta`、主数据类型及逐波段详情。
pub fn probe_raster_file_meta_and_bands(
    path: &Path,
) -> Result<(RasterMeta, String, Vec<Value>), CatalogError> {
    let (rm, dt, bands, _) = probe_raster_file_cangling_meta(path)?;
    Ok((rm, dt, bands))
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
    let (width, height) = compute_quicklook_dimensions(wgs84_bbox, max_side_px);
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

/// 对已落盘的真实栅格文件执行全链路标准化：
/// 1. 进程内 GDAL 实测宽高、波段、CRS 与仿射变换，拒绝无空间参考数据；
/// 2. 沿影像四边采样重投影至 `EPSG:4326` `[lon, lat]`，执行反子午线切分与真实椭球面积计算，并实测中心像元米制 GSD；
/// 3. 进程内通过 GDAL `COG` 驱动转码为带内部金字塔与分块压缩的 Cloud Optimized GeoTIFF；
/// 4. 通过 `cangling-gdal-core` `/vsimem` 生成标准化 WebP 快视图；
/// 5. 原子切换至 `cog/` 与 `quicklooks/` 受管目录并组装 `ImageryItem` + 三项 `ImageryAsset`。
pub async fn prepare_local_raster_archive(
    storage: &PosixStorage,
    raw_href: &str,
    raw_size_bytes: u64,
    raw_sha256: &str,
    file_name: &str,
    opts: LocalRasterIngestOptions,
) -> Result<PreparedArchiveBundle, CatalogError> {
    prepare_local_raster_archive_with_source(
        storage,
        raw_href,
        None,
        raw_size_bytes,
        raw_sha256,
        file_name,
        opts,
    )
    .await
}

/// 平台自有缺省星座编码（对应 `cc_constellations.code = 'IMAGEBOT'`，名称「ImageBot 自有校准影像」）。
pub const DEFAULT_CUSTOM_CONSTELLATION: &str = "IMAGEBOT";
/// 已几何校准、无伴随元数据的光学/正射 GeoTIFF 缺省卫星代号。
pub const DEFAULT_CUSTOM_OPTICAL_SATELLITE: &str = "IB-ORTHO";
/// 已几何校准、无伴随元数据的 SAR 雷达 GeoTIFF 缺省卫星代号。
pub const DEFAULT_CUSTOM_SAR_SATELLITE: &str = "IB-SAR";
/// 已几何校准、无伴随元数据的高光谱 GeoTIFF 缺省卫星代号。
pub const DEFAULT_CUSTOM_HSI_SATELLITE: &str = "IB-HSI";

fn is_generic_placeholder_platform(code: &str) -> bool {
    matches!(
        code.trim().to_ascii_uppercase().as_str(),
        "" | "ORTHO" | "DOM" | "CUSTOM" | "GENERIC" | "UNKNOWN" | "LOCAL" | "GEOTIFF" | "TIFF"
    )
}

/// 从文件名推断已知真实卫星代号（如 `GF2_...`、`S2A_...`、`S1A_...`、`CAPELLA_...`、`LC08_...`）；
/// 若文件名无明确卫星前缀，返回 `None` 以便回退至 `IMAGEBOT` 自有缺省平台。
pub fn infer_known_satellite_from_filename(file_name: &str) -> Option<&'static str> {
    let f = Path::new(file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name)
        .trim()
        .to_ascii_uppercase();
    for (prefix, sat) in [
        ("GF01", "GF1"),
        ("GF1", "GF1"),
        ("GF02", "GF2"),
        ("GF2", "GF2"),
        ("GF03", "GF03"),
        ("GF3", "GF03"),
        ("GF06", "GF6"),
        ("GF6", "GF6"),
        ("GF07", "GF7"),
        ("GF7", "GF7"),
        ("JL1KF01A", "JL1KF01A"),
        ("JL1GF02A", "JL1GF02A"),
        ("JL1", "JL1GF02A"),
        ("SVNEO", "SVNEO-1"),
        ("BJ3", "BJ3N"),
        ("PIESAT", "PIESAT-1A"),
        ("HT1", "PIESAT-1A"),
        ("WV03", "WV03"),
        ("WV02", "WV02"),
        ("PHR1", "PHR1A"),
        ("PNEO", "PNEO3"),
        ("CAPELLA", "CAPELLA-SAR"),
        ("ICEYE", "ICEYE-X2"),
        ("S1A_", "S1A"),
        ("S1B_", "S1B"),
        ("S1C_", "S1C"),
        ("S1D_", "S1D"),
        ("SENTINEL-1", "S1A"),
        ("S2A_", "S2A"),
        ("S2B_", "S2B"),
        ("S2C_", "S2C"),
        ("SENTINEL-2", "S2A"),
        ("LC08_", "LC08"),
        ("LC09_", "LC09"),
    ] {
        if f.starts_with(prefix) {
            return Some(sat);
        }
    }
    None
}

pub fn infer_constellation_from_sat_code(sat: &str) -> &'static str {
    let u = sat.trim().to_ascii_uppercase();
    if u.starts_with("IB-") || u == "IMAGEBOT" || is_generic_placeholder_platform(&u) {
        DEFAULT_CUSTOM_CONSTELLATION
    } else if u.starts_with("GF") {
        "GAOFEN"
    } else if u.starts_with("JL1") {
        "JILIN-1"
    } else if u.starts_with("SV") {
        "SUPERVIEW"
    } else if u.starts_with("BJ") {
        "BEIJING"
    } else if u.starts_with("WV") {
        "WORLDVIEW"
    } else if u.starts_with("PHR") || u.starts_with("PNEO") {
        "PLEIADES"
    } else if u.starts_with("PSSCENE") || u.starts_with("SKYSAT") {
        "PLANET"
    } else if u.starts_with("S2") || u.starts_with("SENTINEL-2") || u.starts_with("SENTINEL2") {
        "SENTINEL-2"
    } else if u.starts_with("S1") || u.starts_with("SENTINEL-1") || u.starts_with("SENTINEL1") {
        "SENTINEL-1"
    } else if u.starts_with("CAPELLA") {
        "CAPELLA"
    } else if u.starts_with("ICEYE") {
        "ICEYE"
    } else if u.starts_with("PIESAT") || u.starts_with("HT1") {
        "PIESAT"
    } else if u.starts_with("LC0") || u.starts_with("LE0") || u.starts_with("LANDSAT") {
        "LANDSAT"
    } else if u.starts_with("ZY") {
        "ZIYUAN"
    } else {
        DEFAULT_CUSTOM_CONSTELLATION
    }
}

pub(crate) fn infer_sensor_type_from_platform(
    constellation: &str,
    satellite_id: &str,
    file_name: &str,
) -> SensorType {
    let c = constellation.trim().to_ascii_uppercase();
    let s = satellite_id.trim().to_ascii_uppercase();
    let f = file_name.trim().to_ascii_uppercase();
    if matches!(
        c.as_str(),
        "SENTINEL-1" | "CAPELLA" | "ICEYE" | "PIESAT" | "TERRASAR-X" | "RADARSAT"
    ) || s == "IB-SAR"
        || s.starts_with("S1")
        || s.starts_with("GF03")
        || s.starts_with("GF3")
        || s.starts_with("CAPELLA")
        || s.starts_with("ICEYE")
        || s.starts_with("PIESAT")
        || f.starts_with("S1A_")
        || f.starts_with("S1B_")
        || f.starts_with("S1C_")
        || f.starts_with("S1D_")
        || f.starts_with("CAPELLA_")
        || f.starts_with("ICEYE_")
        || f.starts_with("GF3_")
        || f.contains("_SAR_")
        || f.contains("_GRDH_")
        || f.ends_with("_RTC.TIF")
        || f.ends_with("_SAR.TIF")
    {
        SensorType::Sar
    } else if s == "IB-HSI" {
        SensorType::Hyperspectral
    } else {
        SensorType::Optical
    }
}

fn has_sar_band_semantics(bands: &[Value]) -> bool {
    bands.iter().any(|b| {
        let cn = b
            .get("common_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let desc = b
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        matches!(cn.as_str(), "vv" | "vh" | "hh" | "hv")
            || desc.contains("sigma0")
            || desc.contains("gamma0")
            || desc.contains("backscatter")
    })
}

/// 统一解析单文件校准 GeoTIFF 或预处理产物的 `(satellite_id, constellation, sensor_type)`：
/// 1. 优先采用调用方显式指定的 `opts`；
/// 2. 其次采用内嵌非通用卫星名（排除 `ORTHO` / `DOM` / `CUSTOM` 占位符）或文件名已知卫星前缀；
/// 3. 若均为无伴随元数据的普通校准 GeoTIFF，自动按波段与特征归入平台自有的 `IMAGEBOT` 系列（`IB-ORTHO` / `IB-SAR` / `IB-HSI`）。
pub fn resolve_default_platform_and_sensor(
    file_name: &str,
    detected_platform: Option<&str>,
    band_count: u32,
    band_items: &[Value],
    opts: &LocalRasterIngestOptions,
) -> (String, String, SensorType) {
    let explicit_sat = opts
        .satellite_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase);
    let explicit_const = opts
        .constellation
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase);
    let real_detected_sat = detected_platform
        .map(str::trim)
        .filter(|s| !is_generic_placeholder_platform(s))
        .map(str::to_ascii_uppercase)
        .or_else(|| infer_known_satellite_from_filename(file_name).map(str::to_string));

    let inferred_sensor = opts.sensor_type.unwrap_or_else(|| {
        if has_sar_band_semantics(band_items) {
            SensorType::Sar
        } else if let Some(ref sat) = explicit_sat.as_ref().or(real_detected_sat.as_ref()) {
            let c_hint = explicit_const
                .as_deref()
                .unwrap_or_else(|| infer_constellation_from_sat_code(sat));
            infer_sensor_type_from_platform(c_hint, sat, file_name)
        } else {
            let by_name = infer_sensor_type_from_platform(
                explicit_const.as_deref().unwrap_or(""),
                "",
                file_name,
            );
            if by_name == SensorType::Sar {
                SensorType::Sar
            } else if band_count >= 16 {
                SensorType::Hyperspectral
            } else {
                SensorType::Optical
            }
        }
    });

    let satellite_id = explicit_sat.or(real_detected_sat).unwrap_or_else(|| {
        match inferred_sensor {
            SensorType::Sar => DEFAULT_CUSTOM_SAR_SATELLITE.to_string(),
            SensorType::Hyperspectral => DEFAULT_CUSTOM_HSI_SATELLITE.to_string(),
            _ => DEFAULT_CUSTOM_OPTICAL_SATELLITE.to_string(),
        }
    });

    let constellation = explicit_const
        .unwrap_or_else(|| infer_constellation_from_sat_code(&satellite_id).to_string());

    (satellite_id, constellation, inferred_sensor)
}

/// 尝试从文件名中提取 `YYYYMMDD`（可选 `THHMMSS`）或 `YYYY-MM-DD` 拍摄日期（UTC），无匹配时返回 `None`。
pub fn infer_acquisition_time_from_filename(file_name: &str) -> Option<DateTime<Utc>> {
    use chrono::{NaiveDate, NaiveDateTime, TimeZone};
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let bytes = stem.as_bytes();
    for i in 0..bytes.len() {
        // Match YYYY-MM-DD
        if i + 10 <= bytes.len()
            && bytes[i + 4] == b'-'
            && bytes[i + 7] == b'-'
            && bytes[i..i + 4].iter().all(u8::is_ascii_digit)
            && bytes[i + 5..i + 7].iter().all(u8::is_ascii_digit)
            && bytes[i + 8..i + 10].iter().all(u8::is_ascii_digit)
            && let Ok(d_str) = std::str::from_utf8(&bytes[i..i + 10])
            && let Ok(date) = NaiveDate::parse_from_str(d_str, "%Y-%m-%d")
            && (1972..=2100).contains(&date.format("%Y").to_string().parse::<i32>().unwrap_or(0))
            && let Some(ndt) = date.and_hms_opt(0, 0, 0)
        {
            return Some(Utc.from_utc_datetime(&ndt));
        }
        // Match YYYYMMDD[THHMMSS]
        if i + 8 <= bytes.len()
            && (i == 0 || !bytes[i - 1].is_ascii_digit())
            && bytes[i..i + 8].iter().all(u8::is_ascii_digit)
        {
            if i + 15 <= bytes.len()
                && (bytes[i + 8] == b'T' || bytes[i + 8] == b'_')
                && bytes[i + 9..i + 15].iter().all(u8::is_ascii_digit)
                && (i + 15 == bytes.len() || !bytes[i + 15].is_ascii_digit())
                && let Ok(dt_str) = std::str::from_utf8(&bytes[i..i + 15])
            {
                let norm = dt_str.replace('_', "T");
                if let Ok(ndt) = NaiveDateTime::parse_from_str(&norm, "%Y%m%dT%H%M%S")
                    && (1972..=2100)
                        .contains(&ndt.format("%Y").to_string().parse::<i32>().unwrap_or(0))
                {
                    return Some(Utc.from_utc_datetime(&ndt));
                }
            }
            if (i + 8 == bytes.len() || !bytes[i + 8].is_ascii_digit())
                && let Ok(d_str) = std::str::from_utf8(&bytes[i..i + 8])
                && let Ok(date) = NaiveDate::parse_from_str(d_str, "%Y%m%d")
                && (1972..=2100)
                    .contains(&date.format("%Y").to_string().parse::<i32>().unwrap_or(0))
                && let Some(ndt) = date.and_hms_opt(0, 0, 0)
            {
                return Some(Utc.from_utc_datetime(&ndt));
            }
        }
    }
    None
}

/// 支持可选传入本地磁盘临时源路径 `local_source_hint`（避免 S3 模式下转码前重复回读刚上传的 `raw/` 对象），
/// 转码完成后自动归档至当前激活后端（`POSIX_SHARED` 或 `S3_INTERNAL`），并在 S3 模式下伴随生成 `.stac.json` 灾备身份证。
pub async fn prepare_local_raster_archive_with_source(
    storage: &PosixStorage,
    raw_href: &str,
    local_source_hint: Option<&Path>,
    raw_size_bytes: u64,
    raw_sha256: &str,
    file_name: &str,
    opts: LocalRasterIngestOptions,
) -> Result<PreparedArchiveBundle, CatalogError> {
    let raw_path = match local_source_hint {
        Some(p) => p.to_path_buf(),
        None => storage.resolve_gdal_dataset_path(raw_href)?,
    };
    let item_id = opts.target_item_id.unwrap_or_else(Uuid::new_v4);

    let cog_staging_path = storage
        .root()
        .join("staging")
        .join(format!("{item_id}_cog.tif"));
    let cog_staging_for_worker = cog_staging_path.clone();

    let norm_out = tokio::task::spawn_blocking(move || {
        inspect_convert_cog_and_quicklook(&raw_path, &cog_staging_for_worker)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("栅格标准化工作线程异常退出: {e}")))??;

    let emb_payload = norm_out.embedded_cangling_payload.as_ref();
    let emb_props = emb_payload
        .and_then(|p| p.get("properties"))
        .and_then(Value::as_object);

    let parse_dt = |key: &str| -> Option<DateTime<Utc>> {
        emb_payload
            .and_then(|p| p.get(key))
            .and_then(Value::as_str)
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&Utc))
    };

    let acq_time = opts
        .acquisition_time
        .or_else(|| parse_dt("datetime"))
        .or_else(|| infer_acquisition_time_from_filename(file_name))
        .unwrap_or_else(Utc::now);
    let start_datetime = parse_dt("start_datetime");
    let end_datetime = parse_dt("end_datetime");
    let date_prefix = acq_time.format("%Y/%m").to_string();

    // 计算新生成 COG 的精确字节大小与 SHA-256，并归档至当前激活后端（本地 cog/YYYY/MM/ 或 S3 桶）
    let cog_rel = format!("cog/{date_prefix}/{item_id}.tif");
    let (cog_href, cog_size, cog_sha256) = storage
        .promote_local_file_to_managed(
            &cog_staging_path,
            &cog_rel,
            "image/tiff; application=geotiff; profile=cloud-optimized",
        )
        .await?;

    // 写入 WebP 快视图至 quicklooks/YYYY/MM/（本地或 S3）
    let ql_rel = format!("quicklooks/{date_prefix}/{item_id}.webp");
    let (ql_href, ql_size, ql_sha256) = storage
        .write_managed_bytes(&ql_rel, &norm_out.quicklook_webp)
        .await?;

    let emb_sat = emb_props
        .and_then(|m| m.get("platform"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let (satellite_id, constellation, sensor_type) = resolve_default_platform_and_sensor(
        file_name,
        emb_sat,
        norm_out.raster_meta.bands,
        &norm_out.cog_bands,
        &opts,
    );

    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("SCENE")
        .replace(
            |c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-',
            "_",
        );
    let emb_scene_id = emb_payload
        .and_then(|p| p.get("scene_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let stac_id = opts
        .stac_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            if let Some(sid) = emb_scene_id {
                format!("{}_{}", sid, &item_id.simple().to_string()[..8])
            } else {
                format!(
                    "{}_{}_{}_{}",
                    satellite_id,
                    stem.to_ascii_uppercase(),
                    acq_time.format("%Y%m%dT%H%M%SZ"),
                    &item_id.simple().to_string()[..8]
                )
            }
        });

    let [center_lon, center_lat] = norm_out.footprint.center_lon_lat();
    let canonical_hash = compute_canonical_hash(&satellite_id, acq_time, center_lon, center_lat);

    let mut props = serde_json::Map::new();
    if let Some(ep) = emb_props {
        for (k, v) in ep {
            if !v.is_null() {
                props.insert(k.clone(), v.clone());
            }
        }
    }
    if let Some(Value::Object(map)) = opts.properties {
        for (k, v) in map {
            props.insert(k, v);
        }
    }
    props.insert(
        "cangling:native_crs".into(),
        Value::String(norm_out.raster_meta.crs.clone()),
    );
    props.insert(
        "cangling:raster_size".into(),
        json!([norm_out.raster_meta.width, norm_out.raster_meta.height]),
    );
    props.insert(
        "cangling:band_count".into(),
        json!(norm_out.raster_meta.bands),
    );
    if emb_payload.is_some() {
        props.insert("cangling:self_describing_cog".into(), Value::Bool(true));
    }

    let emb_product_level = emb_props
        .and_then(|m| m.get("cangling:product_level"))
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let emb_cloud = emb_props
        .and_then(|m| m.get("eo:cloud_cover"))
        .and_then(Value::as_f64)
        .filter(|v| (0.0..=100.0).contains(v));
    let emb_off_nadir = emb_props
        .and_then(|m| m.get("view:off_nadir"))
        .and_then(Value::as_f64);
    let emb_sun_elev = emb_props
        .and_then(|m| m.get("view:sun_elevation"))
        .and_then(Value::as_f64);
    let emb_gsd = emb_props
        .and_then(|m| m.get("gsd"))
        .and_then(Value::as_f64)
        .filter(|&v| v > 0.0 && v.is_finite());

    let now = Utc::now();
    let item = ImageryItem {
        id: item_id,
        stac_id,
        canonical_hash: Some(canonical_hash),
        satellite_id,
        constellation,
        sensor_type,
        parent_strip_id: None,
        geometry_granularity: GeometryGranularity::Scene,
        product_level: opts
            .product_level
            .or(emb_product_level)
            .or_else(|| Some("L2A_COG".into())),
        acquisition_time: acq_time,
        start_datetime,
        end_datetime,
        footprint_geojson: norm_out.footprint.to_geojson(),
        bbox: norm_out.footprint.bbox,
        area_km2: norm_out.footprint.area_km2,
        gsd: emb_gsd.unwrap_or(norm_out.measured_gsd_m),
        cloud_cover: if sensor_type == SensorType::Sar {
            None
        } else {
            opts.cloud_cover.or(emb_cloud)
        },
        off_nadir: opts.off_nadir.or(emb_off_nadir),
        sun_elevation: emb_sun_elev,
        incidence_angle: None,
        properties: Value::Object(props),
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

    let mut raw_extra = json!({
        "original_file_name": file_name,
        "data_type": norm_out.raw_data_type,
        "bands": norm_out.raw_bands
    });
    if let (Some(obj), Some(ct)) = (raw_extra.as_object_mut(), norm_out.raw_cangling_tags) {
        obj.insert("cangling".into(), ct);
    }

    let mut cog_extra = json!({
        "profile": "COG",
        "compress": "ZSTD",
        "blocksize": 512,
        "data_type": norm_out.cog_data_type,
        "bands": norm_out.cog_bands
    });
    if let (Some(obj), Some(ct)) = (cog_extra.as_object_mut(), norm_out.cog_cangling_tags) {
        obj.insert("cangling".into(), ct);
    }

    let assets = vec![
        ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id,
            item_acq_time: acq_time,
            asset_key: "raw_archive".into(),
            asset_role: "archive".into(),
            storage_backend: raw_backend,
            href: raw_href.to_string(),
            mime_type: "image/tiff; application=geotiff".into(),
            file_size_bytes: Some(raw_size_bytes as i64),
            checksum_sha256: Some(raw_sha256.to_string()),
            raster_meta: Some(norm_out.raw_raster_meta),
            extra_metadata: raw_extra,
        },
        ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id,
            item_acq_time: acq_time,
            asset_key: "visual_cog".into(),
            asset_role: "data".into(),
            storage_backend: active_backend,
            href: cog_href,
            mime_type: "image/tiff; application=geotiff; profile=cloud-optimized".into(),
            file_size_bytes: Some(cog_size as i64),
            checksum_sha256: Some(cog_sha256),
            raster_meta: Some(norm_out.raster_meta),
            extra_metadata: cog_extra,
        },
        ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id,
            item_acq_time: acq_time,
            asset_key: "quicklook".into(),
            asset_role: "overview".into(),
            storage_backend: active_backend,
            href: ql_href,
            mime_type: "image/webp".into(),
            file_size_bytes: Some(ql_size as i64),
            checksum_sha256: Some(ql_sha256),
            raster_meta: None,
            extra_metadata: json!({"bbox": norm_out.footprint.bbox, "stretch_version": 2}),
        },
    ];

    // S3 归档模式下自动在 COG 同目录伴随写入自描述 `.stac.json` 身份证文件
    let sidecar_rel = format!("cog/{date_prefix}/{item_id}.stac.json");
    let _ = storage
        .write_s3_stac_sidecar_if_enabled(&sidecar_rel, &item, &assets)
        .await?;

    Ok(PreparedArchiveBundle { item, assets })
}

fn inspect_convert_cog_and_quicklook(
    raw_path: &Path,
    cog_dest_path: &Path,
) -> Result<BlockingNormalizedOutput, CatalogError> {
    let src_ds = Dataset::open(raw_path)
        .map_err(|e| CatalogError::InvalidInput(format!("无法作为有效 GDAL 栅格打开: {e}")))?;
    let (width, height) = src_ds.raster_size();
    let bands = src_ds.raster_count();
    if width == 0 || height == 0 || bands == 0 {
        return Err(CatalogError::InvalidInput(format!(
            "栅格尺寸或波段数非法: {width}x{height}, bands={bands}"
        )));
    }

    let gt = src_ds.geo_transform().map_err(|e| {
        CatalogError::InvalidInput(format!("栅格缺少仿射地理变换 GeoTransform: {e}"))
    })?;

    let mut src_srs = src_ds
        .spatial_ref()
        .map_err(|e| CatalogError::InvalidInput(format!("栅格缺少空间参考系 CRS: {e}")))?;
    // 强制传统 GIS 轴序 [X/Lon, Y/Lat]，避免 GDAL 3 在 EPSG:4326/4490 等坐标系下将经纬度翻转
    src_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);

    let mut wgs84_srs = SpatialRef::from_epsg(4326)
        .map_err(|e| CatalogError::Internal(format!("初始化 EPSG:4326 失败: {e}")))?;
    wgs84_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);

    let ct = CoordTransform::new(&src_srs, &wgs84_srs)
        .map_err(|e| CatalogError::InvalidInput(format!("构建至 WGS84 坐标转换器失败: {e}")))?;

    // 沿影像四条边界各采样 4 段（共 16 个有序边界点）重投影至 WGS84 [lon, lat]
    let wf = width as f64;
    let hf = height as f64;
    let steps = 4_usize;
    let mut pixel_pts = Vec::with_capacity(steps * 4);
    for i in 0..steps {
        let t = (i as f64) / (steps as f64);
        pixel_pts.push((t * wf, 0.0));
    }
    for i in 0..steps {
        let t = (i as f64) / (steps as f64);
        pixel_pts.push((wf, t * hf));
    }
    for i in 0..steps {
        let t = (i as f64) / (steps as f64);
        pixel_pts.push((wf * (1.0 - t), hf));
    }
    for i in 0..steps {
        let t = (i as f64) / (steps as f64);
        pixel_pts.push((0.0, hf * (1.0 - t)));
    }

    let mut xs: Vec<f64> = Vec::with_capacity(pixel_pts.len() + 3);
    let mut ys: Vec<f64> = Vec::with_capacity(pixel_pts.len() + 3);
    for &(col, row) in &pixel_pts {
        let (gx, gy) = gt.apply(col, row);
        xs.push(gx);
        ys.push(gy);
    }

    // 追加影像中心点及相邻右、下像元用于实测真实地面分辨率 GSD（米）
    let cx = wf * 0.5;
    let cy = hf * 0.5;
    for &(col, row) in &[(cx, cy), (cx + 1.0, cy), (cx, cy + 1.0)] {
        let (gx, gy) = gt.apply(col, row);
        xs.push(gx);
        ys.push(gy);
    }

    let mut zs = vec![0.0_f64; xs.len()];
    ct.transform_coords(&mut xs, &mut ys, &mut zs)
        .map_err(|e| CatalogError::InvalidInput(format!("重投影边界坐标至 WGS84 失败: {e}")))?;

    let perim_count = pixel_pts.len();
    let ring: Vec<[f64; 2]> = (0..perim_count).map(|i| [xs[i], ys[i]]).collect();
    let rect_footprint = NormalizedFootprint::from_exterior_ring(ring)?;

    let (raw_cangling_tags, embedded_cangling_payload) = probe_cangling_dataset_tags(&src_ds);
    // 若单文件 GeoTIFF 内嵌了 `cangling.cog.v1` 精确四角有效 `footprint_epsg4326` 且外包框未发生二次空间裁剪，优先采用真实有效景边界；
    // 否则自动从非 NoData 有效像元提取紧致倾斜条带多边形，剔除正北栅格四周透明空白三角区。
    let footprint = if let Some(ref payload) = embedded_cangling_payload
        && let Some(emb_fp_val) = payload.get("footprint_epsg4326")
        && let Ok(emb_norm_fp) = NormalizedFootprint::from_geojson(emb_fp_val)
    {
        let within_canvas = (emb_norm_fp.bbox[0] >= rect_footprint.bbox[0] - 0.05)
            && (emb_norm_fp.bbox[1] >= rect_footprint.bbox[1] - 0.05)
            && (emb_norm_fp.bbox[2] <= rect_footprint.bbox[2] + 0.05)
            && (emb_norm_fp.bbox[3] <= rect_footprint.bbox[3] + 0.05);
        if within_canvas {
            emb_norm_fp
        } else {
            extract_valid_dataset_footprint(&src_ds)
                .ok()
                .flatten()
                .unwrap_or(rect_footprint)
        }
    } else {
        extract_valid_dataset_footprint(&src_ds)
            .ok()
            .flatten()
            .unwrap_or(rect_footprint)
    };

    let c0 = [xs[perim_count], ys[perim_count]];
    let cx1 = [xs[perim_count + 1], ys[perim_count + 1]];
    let cy1 = [xs[perim_count + 2], ys[perim_count + 2]];
    let dx_m = haversine_distance_m(c0, cx1);
    let dy_m = haversine_distance_m(c0, cy1);
    let measured_gsd_m = (((dx_m + dy_m) * 0.5).max(0.01) * 1000.0).round() / 1000.0;

    let src_crs_str = src_srs
        .authority()
        .or_else(|_| src_srs.to_wkt())
        .unwrap_or_else(|_| "EPSG:4326".into());
    let raw_raster_meta = RasterMeta {
        width: width as u32,
        height: height as u32,
        bands: bands as u32,
        crs: src_crs_str,
        geotransform: gt,
    };
    let (raw_data_type, raw_bands) = probe_gdal_dataset_bands(&src_ds);

    let already_zstd_cog = src_ds.metadata_item("LAYOUT", "IMAGE_STRUCTURE").as_deref()
        == Some("COG")
        && src_ds
            .metadata_item("COMPRESSION", "IMAGE_STRUCTURE")
            .is_some_and(|c| c.eq_ignore_ascii_case("ZSTD"));

    let cog_ds = if already_zstd_cog && raw_path.is_file() {
        if let Some(parent) = cog_dest_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| CatalogError::Internal(format!("创建 COG 暂存父目录失败: {e}")))?;
        }
        std::fs::copy(raw_path, cog_dest_path)
            .map_err(|e| CatalogError::Internal(format!("复用原生 ZSTD COG 文件拷贝失败: {e}")))?;
        Dataset::open(cog_dest_path)
            .map_err(|e| CatalogError::Internal(format!("打开复用的 COG 失败: {e}")))?
    } else {
        // 进程内调用 GDAL COG 驱动生成含内部块与金字塔的 Cloud Optimized GeoTIFF
        let cog_driver = DriverManager::get_driver_by_name("COG")
            .map_err(|e| CatalogError::Internal(format!("当前 GDAL 未启用 COG 驱动: {e}")))?;
        let cog_opts = RasterCreationOptions::from_iter([
            "COMPRESS=ZSTD",
            "LEVEL=3",
            "BLOCKSIZE=512",
            "OVERVIEWS=AUTO",
            "RESAMPLING=BILINEAR",
            "NUM_THREADS=ALL_CPUS",
        ]);
        src_ds
            .create_copy(&cog_driver, cog_dest_path, &cog_opts)
            .map_err(|e| CatalogError::Internal(format!("进程内转码 COG 失败: {e}")))?
    };

    let (cog_w, cog_h) = cog_ds.raster_size();
    let cog_bands = cog_ds.raster_count();
    let cog_gt = cog_ds
        .geo_transform()
        .map_err(|e| CatalogError::Internal(format!("读取生成 COG 的 GeoTransform 失败: {e}")))?;
    let cog_srs = cog_ds
        .spatial_ref()
        .map_err(|e| CatalogError::Internal(format!("读取生成 COG 的 CRS 失败: {e}")))?;
    let cog_crs_str = cog_srs
        .authority()
        .or_else(|_| cog_srs.to_wkt())
        .map_err(|e| CatalogError::Internal(format!("序列化 COG CRS 失败: {e}")))?;

    let raster_meta = RasterMeta {
        width: cog_w as u32,
        height: cog_h as u32,
        bands: cog_bands as u32,
        crs: cog_crs_str,
        geotransform: cog_gt,
    };
    let (cog_data_type, cog_bands_meta) = probe_gdal_dataset_bands(&cog_ds);
    let (cog_cangling_tags, _) = probe_cangling_dataset_tags(&cog_ds);
    drop(cog_ds);
    drop(src_ds);

    // 基于新生成的 COG 在进程内 `/vsimem` 渲染标准化 WebP 快视图
    let (ql_w, ql_h) = compute_quicklook_dimensions(footprint.bbox, 512);
    let quicklook_webp = render_window_in_process(
        cog_dest_path.to_path_buf(),
        "EPSG:4326",
        footprint.bbox,
        ql_w,
        ql_h,
        OutputTileFormat::Webp,
    )?;

    Ok(BlockingNormalizedOutput {
        raw_raster_meta,
        raw_data_type,
        raw_bands,
        raw_cangling_tags,
        raster_meta,
        cog_data_type,
        cog_bands: cog_bands_meta,
        cog_cangling_tags,
        embedded_cangling_payload,
        footprint,
        measured_gsd_m,
        quicklook_webp,
    })
}

pub(crate) fn extract_valid_raster_path_footprint(
    path: &Path,
) -> Result<Option<NormalizedFootprint>, CatalogError> {
    let ds = Dataset::open(path)
        .map_err(|e| CatalogError::InvalidInput(format!("打开栅格提取有效边界失败: {e}")))?;
    extract_valid_dataset_footprint(&ds)
}

/// 从栅格非 `NoData` 有效像元掩膜提取紧致凸包边界（剔除倾斜轨道条带转正北 GeoTIFF 后的四周空白三角区）。
/// 若有效像元铺满整幅矩阵（`>= 98.5%`），返回 `Ok(None)` 以保持标准外框路径。
pub fn extract_valid_dataset_footprint(
    ds: &Dataset,
) -> Result<Option<NormalizedFootprint>, CatalogError> {
    use gdal::raster::ColorInterpretation;

    let (width, height) = ds.raster_size();
    let bands = ds.raster_count();
    if width < 4 || height < 4 || bands == 0 {
        return Ok(None);
    }

    let gt = ds
        .geo_transform()
        .map_err(|e| CatalogError::InvalidInput(format!("读取 GeoTransform 失败: {e}")))?;
    let mut src_srs = ds
        .spatial_ref()
        .map_err(|e| CatalogError::InvalidInput(format!("读取 CRS 失败: {e}")))?;
    src_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);

    let mut wgs84_srs = SpatialRef::from_epsg(4326)
        .map_err(|e| CatalogError::Internal(format!("初始化 EPSG:4326 失败: {e}")))?;
    wgs84_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let ct = CoordTransform::new(&src_srs, &wgs84_srs)
        .map_err(|e| CatalogError::InvalidInput(format!("初始化 WGS84 坐标转换失败: {e}")))?;

    let mut chosen_ov: Option<(usize, usize, usize)> = None;
    let (gw, gh) = if width <= 4096 && height <= 4096 {
        (width, height)
    } else {
        if let Ok(b1) = ds.rasterband(1) {
            let ov_count = b1.overview_count().unwrap_or(0).max(0) as usize;
            for idx in 0..ov_count {
                if let Ok(ov) = b1.overview(idx) {
                    let (ow, oh) = ov.size();
                    if ow <= 4096 && oh <= 4096 && ow >= 1024 && oh >= 1024 {
                        chosen_ov = Some((idx, ow, oh));
                        break;
                    }
                }
            }
        }
        if let Some((_, ow, oh)) = chosen_ov {
            (ow, oh)
        } else {
            (width.clamp(1, 2048), height.clamp(1, 2048))
        }
    };
    let total = gw * gh;

    let read_downsampled_f32 = |b_idx: usize| -> Result<(Vec<f32>, Option<f64>, bool), CatalogError> {
        let rb = ds
            .rasterband(b_idx)
            .map_err(|e| CatalogError::Internal(format!("读取波段 {b_idx} 失败: {e}")))?;
        let is_u8 = rb.band_type() == GdalDataType::UInt8;
        let nd = rb.no_data_value();
        let vec = if let Some((ov_idx, ow, oh)) = chosen_ov
            && let Ok(ov) = rb.overview(ov_idx)
            && ov.size() == (ow, oh)
        {
            ov.read_as::<f32>((0, 0), (ow, oh), (gw, gh), Some(gdal::raster::ResampleAlg::NearestNeighbour))
                .map_err(|e| CatalogError::Internal(format!("读取高清概览图有效掩膜失败: {e}")))?
                .into_shape_and_vec()
                .1
        } else {
            rb.read_as::<f32>((0, 0), (width, height), (gw, gh), Some(gdal::raster::ResampleAlg::NearestNeighbour))
                .map_err(|e| CatalogError::Internal(format!("读取波段有效掩膜失败: {e}")))?
                .into_shape_and_vec()
                .1
        };
        Ok((vec, nd, is_u8))
    };

    let last_band = ds.rasterband(bands).ok();
    let has_trailing_alpha = last_band
        .as_ref()
        .is_some_and(|rb| rb.color_interpretation() == ColorInterpretation::AlphaBand);
    let is_pure_rgba_alpha = has_trailing_alpha
        && (bands == 2 || bands == 4)
        && last_band.as_ref().is_some_and(|rb| {
            rb.band_type() == GdalDataType::UInt8 && {
                let d = rb.description().unwrap_or_default().to_ascii_lowercase();
                !d.contains("scl") && !d.contains("cloud")
            }
        });

    let mut valid = vec![false; total];
    if is_pure_rgba_alpha {
        let (abuf, _, _) = read_downsampled_f32(bands)?;
        for (i, &a) in abuf.iter().enumerate() {
            if a.is_finite() && a > 0.5 {
                valid[i] = true;
            }
        }
    } else {
        let usable_color = if has_trailing_alpha {
            bands.saturating_sub(1).max(1)
        } else {
            bands
        };
        let check_count = usable_color.min(3);
        let mut band_vecs = Vec::with_capacity(check_count);
        let mut nodatas = Vec::with_capacity(check_count);
        let mut is_uint8 = false;
        for b in 1..=check_count {
            let (v, nd, u8_flag) = read_downsampled_f32(b)?;
            if b == 1 {
                is_uint8 = u8_flag;
            }
            band_vecs.push(v);
            nodatas.push(nd);
        }

        let corners = [0, gw - 1, (gh - 1) * gw, total - 1];
        let zero_padded_corners = corners.iter().any(|&ci| {
            (0..check_count).all(|bi| band_vecs[bi][ci].abs() <= 1e-7)
        });

        for i in 0..total {
            let mut px_ok = false;
            for bi in 0..check_count {
                let v = band_vecs[bi][i];
                if !v.is_finite() {
                    continue;
                }
                if let Some(nd) = nodatas[bi]
                    && ((v as f64) - nd).abs() <= 1e-5
                {
                    continue;
                }
                if (!is_uint8 || zero_padded_corners) && v.abs() <= 1e-7 {
                    continue;
                }
                px_ok = true;
                break;
            }
            valid[i] = px_ok;
        }
    }

    let valid_count = valid.iter().filter(|&&f| f).count();
    if valid_count < 4 || (valid_count as f64) >= (total as f64) * 0.985 {
        return Ok(None);
    }

    let sx = (width as f64) / (gw as f64);
    let sy = (height as f64) / (gh as f64);
    let mut boundary_pts: Vec<[f64; 2]> = Vec::with_capacity(gh * 2);
    for ry in 0..gh {
        let row_off = ry * gw;
        let mut first_x: Option<usize> = None;
        let mut last_x: usize = 0;
        for rx in 0..gw {
            if valid[row_off + rx] {
                if first_x.is_none() {
                    first_x = Some(rx);
                }
                last_x = rx;
            }
        }
        if let Some(fx) = first_x {
            let yc = ((ry as f64) + 0.5) * sy;
            boundary_pts.push([((fx as f64) + 0.5) * sx, yc]);
            if last_x != fx {
                boundary_pts.push([((last_x as f64) + 0.5) * sx, yc]);
            }
        }
    }

    let hull = convex_hull_2d(boundary_pts);
    if hull.len() < 3 {
        return Ok(None);
    }

    let tol = (width.max(height) as f64) * 0.0035;
    let corners = simplify_closed_hull(&hull, tol);
    if corners.len() < 3 {
        return Ok(None);
    }

    // 每条直边加密为 8 段再重投影至 WGS84，保持大跨度 UTM 边线在经纬度下的测地曲率精度
    let segs_per_edge = 8_usize;
    let n_corners = corners.len();
    let mut xs = Vec::with_capacity(n_corners * segs_per_edge);
    let mut ys = Vec::with_capacity(n_corners * segs_per_edge);
    for i in 0..n_corners {
        let p0 = corners[i];
        let p1 = corners[(i + 1) % n_corners];
        for s in 0..segs_per_edge {
            let t = (s as f64) / (segs_per_edge as f64);
            let col = p0[0] + (p1[0] - p0[0]) * t;
            let row = p0[1] + (p1[1] - p0[1]) * t;
            let (gx, gy) = gt.apply(col, row);
            xs.push(gx);
            ys.push(gy);
        }
    }
    let mut zs = vec![0.0_f64; xs.len()];
    ct.transform_coords(&mut xs, &mut ys, &mut zs)
        .map_err(|e| CatalogError::InvalidInput(format!("重投影有效条带边界失败: {e}")))?;

    let ring: Vec<[f64; 2]> = xs.into_iter().zip(ys).map(|(x, y)| [x, y]).collect();
    let norm_fp = NormalizedFootprint::from_exterior_ring(ring)?;
    Ok(Some(norm_fp))
}

fn cross_2d(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn convex_hull_2d(mut pts: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    pts.sort_by(|a, b| {
        a[0].partial_cmp(&b[0])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a[1].partial_cmp(&b[1]).unwrap_or(std::cmp::Ordering::Equal))
    });
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
    if pts.len() <= 2 {
        return pts;
    }
    let mut lower: Vec<[f64; 2]> = Vec::with_capacity(pts.len());
    for &p in &pts {
        while lower.len() >= 2
            && cross_2d(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0
        {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<[f64; 2]> = Vec::with_capacity(pts.len());
    for &p in pts.iter().rev() {
        while upper.len() >= 2
            && cross_2d(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0
        {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn point_segment_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len2 = dx * dx + dy * dy;
    if len2 <= 1e-12 {
        return ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt();
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0);
    let proj_x = a[0] + t * dx;
    let proj_y = a[1] + t * dy;
    ((p[0] - proj_x).powi(2) + (p[1] - proj_y).powi(2)).sqrt()
}

fn rdp_open_chain(chain: &[[f64; 2]], tol: f64, out: &mut Vec<[f64; 2]>) {
    if chain.len() <= 2 {
        if let Some(&first) = chain.first() {
            out.push(first);
        }
        return;
    }
    let a = chain[0];
    let b = chain[chain.len() - 1];
    let mut max_d = -1.0_f64;
    let mut max_idx = 0_usize;
    for (idx, &p) in chain.iter().enumerate().take(chain.len() - 1).skip(1) {
        let d = point_segment_dist(p, a, b);
        if d > max_d {
            max_d = d;
            max_idx = idx;
        }
    }
    if max_d > tol && max_idx > 0 {
        rdp_open_chain(&chain[..=max_idx], tol, out);
        rdp_open_chain(&chain[max_idx..], tol, out);
    } else {
        out.push(a);
    }
}

fn simplify_closed_hull(hull: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    let n = hull.len();
    if n <= 4 {
        return hull.to_vec();
    }
    let mut ia = 0_usize;
    let mut ib = n / 2;
    let mut best_d2 = -1.0_f64;
    for i in 0..n {
        for j in (i + 1)..n {
            let d2 = (hull[i][0] - hull[j][0]).powi(2) + (hull[i][1] - hull[j][1]).powi(2);
            if d2 > best_d2 {
                best_d2 = d2;
                ia = i;
                ib = j;
            }
        }
    }
    let chain1: Vec<[f64; 2]> = hull[ia..=ib].to_vec();
    let mut chain2: Vec<[f64; 2]> = Vec::with_capacity(n - (ib - ia) + 1);
    chain2.extend_from_slice(&hull[ib..]);
    chain2.extend_from_slice(&hull[..=ia]);

    let mut out = Vec::with_capacity(16);
    rdp_open_chain(&chain1, tol, &mut out);
    rdp_open_chain(&chain2, tol, &mut out);
    if out.len() < 3 {
        hull.to_vec()
    } else {
        out
    }
}

/// 扫描并修复存量 `LOCAL_ARCHIVE` 影像中因正北 GeoTIFF 四周 `NoData` 空白三角区导致的外框过大问题。
pub async fn repair_local_archive_footprints(
    repo: &CatalogRepository,
    storage: &PosixStorage,
) -> Result<Value, CatalogError> {
    let candidates = repo.list_local_archive_items_with_primary_cog().await?;
    let total_checked = candidates.len();
    let mut repaired_items = Vec::new();
    let mut skipped_missing = 0_usize;

    for (item_id, acq_time, stac_id, old_area_km2, cog_href) in candidates {
        let Ok(gdal_path) = storage.resolve_gdal_dataset_path(&cog_href) else {
            skipped_missing += 1;
            continue;
        };
        let path_for_probe = gdal_path.clone();
        let tight_opt = tokio::task::spawn_blocking(move || -> Option<NormalizedFootprint> {
            extract_valid_raster_path_footprint(&path_for_probe)
                .ok()
                .flatten()
        })
        .await
        .ok()
        .flatten();

        let Some(tight_fp) = tight_opt else {
            continue;
        };
        if old_area_km2 > 0.0 && (tight_fp.area_km2 - old_area_km2).abs() <= old_area_km2 * 0.002 {
            continue;
        }

        let new_area_km2 = repo
            .update_item_footprint_and_bbox(item_id, acq_time, &tight_fp.to_geojson(), tight_fp.bbox)
            .await?;

        // 同步按紧致 bbox 重刷透明 WebP 快视图，确保仅开启快视图贴图时四角也严丝合缝
        let (ql_w, ql_h) = compute_quicklook_dimensions(tight_fp.bbox, 512);
        let bbox_for_ql = tight_fp.bbox;
        if let Ok(Ok(ql_bytes)) = tokio::task::spawn_blocking(move || {
            render_window_in_process(
                gdal_path,
                "EPSG:4326",
                bbox_for_ql,
                ql_w,
                ql_h,
                OutputTileFormat::Webp,
            )
        })
        .await
        {
            let date_prefix = acq_time.format("%Y/%m").to_string();
            let ql_rel = format!("quicklooks/{date_prefix}/{item_id}.webp");
            if let Ok((ql_href, ql_size, ql_sha)) =
                storage.write_managed_bytes(&ql_rel, &ql_bytes).await
            {
                let ql_asset = ImageryAsset {
                    asset_id: Uuid::new_v4(),
                    item_id,
                    item_acq_time: acq_time,
                    asset_key: "quicklook".into(),
                    asset_role: "overview".into(),
                    storage_backend: storage.active_backend_kind(),
                    href: ql_href,
                    mime_type: "image/webp".into(),
                    file_size_bytes: Some(ql_size as i64),
                    checksum_sha256: Some(ql_sha),
                    raster_meta: None,
                    extra_metadata: json!({"bbox": tight_fp.bbox, "stretch_version": 3}),
                };
                let _ = repo
                    .save_cached_quicklook_asset(item_id, acq_time, &ql_asset)
                    .await;
            }
        }

        repaired_items.push(json!({
            "item_id": item_id,
            "stac_id": stac_id,
            "old_area_km2": old_area_km2,
            "new_area_km2": new_area_km2,
            "bbox": tight_fp.bbox,
        }));
    }

    Ok(json!({
        "total_checked": total_checked,
        "repaired_count": repaired_items.len(),
        "skipped_missing_files": skipped_missing,
        "repaired": repaired_items,
    }))
}

pub(crate) fn compute_quicklook_dimensions(wgs84_bbox: [f64; 4], max_side_px: u32) -> (u32, u32) {
    let span_x = (wgs84_bbox[2] - wgs84_bbox[0]).abs().max(1e-6);
    let span_y = (wgs84_bbox[3] - wgs84_bbox[1]).abs().max(1e-6);
    let max_side = max_side_px.clamp(128, 2048);
    if span_x >= span_y {
        let h = ((max_side as f64) * (span_y / span_x)).round() as u32;
        (max_side, h.max(64))
    } else {
        let w = ((max_side as f64) * (span_x / span_y)).round() as u32;
        (w.max(64), max_side)
    }
}

fn haversine_distance_m(a_lon_lat: [f64; 2], b_lon_lat: [f64; 2]) -> f64 {
    const R_EARTH_M: f64 = 6_371_008.8;
    let lon1 = a_lon_lat[0].to_radians();
    let lat1 = a_lon_lat[1].to_radians();
    let lon2 = b_lon_lat[0].to_radians();
    let lat2 = b_lon_lat[1].to_radians();
    let dlon = lon2 - lon1;
    let dlat = lat2 - lat1;
    let h = (dlat * 0.5).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon * 0.5).sin().powi(2);
    2.0 * R_EARTH_M * h.sqrt().asin()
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

/// 递归扫描指定共享目录（如内网 NFS/Samba 存量卷），按 SHA-256 幂等跳过已入库文件，批量转 COG 与快视图入库。
/// - 当 `allowed_roots` 为 `Some`（HTTP 远程触发模式）时，强制校验规范化后的目标目录必须位于白名单根目录之下；
/// - 当 `allowed_roots` 为 `None`（管理员本机 CLI `cangling-catalog scan` 子命令模式）时，允许直接扫描指定路径。
pub async fn scan_shared_directory_and_ingest(
    repo: &CatalogRepository,
    storage: &PosixStorage,
    target_dir: &Path,
    allowed_roots: Option<&[PathBuf]>,
    default_opts: LocalRasterIngestOptions,
    max_files: usize,
) -> Result<DirectoryScanReport, CatalogError> {
    scan_shared_directory_and_ingest_with_kind(
        repo,
        storage,
        target_dir,
        allowed_roots,
        default_opts,
        max_files,
        "SHARED_DIR_SCAN",
    )
    .await
}

pub async fn scan_shared_directory_and_ingest_with_kind(
    repo: &CatalogRepository,
    storage: &PosixStorage,
    target_dir: &Path,
    allowed_roots: Option<&[PathBuf]>,
    default_opts: LocalRasterIngestOptions,
    max_files: usize,
    source_kind: &str,
) -> Result<DirectoryScanReport, CatalogError> {
    scan_shared_directory_and_ingest_with_policy(
        repo,
        storage,
        target_dir,
        allowed_roots,
        default_opts,
        max_files,
        source_kind,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn scan_shared_directory_and_ingest_with_policy(
    repo: &CatalogRepository,
    storage: &PosixStorage,
    target_dir: &Path,
    allowed_roots: Option<&[PathBuf]>,
    default_opts: LocalRasterIngestOptions,
    max_files: usize,
    source_kind: &str,
    move_to_processed_dir: Option<&Path>,
) -> Result<DirectoryScanReport, CatalogError> {
    scan_shared_directory_and_ingest_with_reimport(
        repo,
        storage,
        target_dir,
        allowed_roots,
        default_opts,
        max_files,
        source_kind,
        move_to_processed_dir,
        false,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn scan_shared_directory_and_ingest_with_reimport(
    repo: &CatalogRepository,
    storage: &PosixStorage,
    target_dir: &Path,
    allowed_roots: Option<&[PathBuf]>,
    default_opts: LocalRasterIngestOptions,
    max_files: usize,
    source_kind: &str,
    move_to_processed_dir: Option<&Path>,
    force_reimport: bool,
) -> Result<DirectoryScanReport, CatalogError> {
    let canonical_target = validate_scan_directory(target_dir, allowed_roots)?;
    let mut skip_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(cs) = std::fs::canonicalize(storage.root()) {
        skip_dirs.push(cs);
    }
    // 始终跳过监听目录下的默认已完成子目录 `<watch_dir>/processed` 及管理员显式配置的 `processed_dir`，避免已归档文件被反复重扫
    let default_proc_sub = canonical_target.join("processed");
    if let Ok(cp) = std::fs::canonicalize(&default_proc_sub) {
        if !skip_dirs.contains(&cp) {
            skip_dirs.push(cp);
        }
    } else {
        skip_dirs.push(default_proc_sub);
    }
    let resolved_move_dir: Option<PathBuf> = if let Some(pd) = move_to_processed_dir {
        tokio::fs::create_dir_all(pd).await.map_err(|e| {
            CatalogError::Internal(format!("创建已完成归档目录 {} 失败: {e}", pd.display()))
        })?;
        let canon_pd = std::fs::canonicalize(pd).unwrap_or_else(|_| pd.to_path_buf());
        if canon_pd == canonical_target {
            return Err(CatalogError::InvalidInput(
                "已完成目录不能与监听目录完全相同（建议设为监听目录下的 processed 子目录或独立目录）"
                    .into(),
            ));
        }
        if !skip_dirs.contains(&canon_pd) {
            skip_dirs.push(canon_pd.clone());
        }
        Some(canon_pd)
    } else {
        None
    };

    let cap = max_files.clamp(1, 5_000);

    let target_for_walk = canonical_target.clone();
    let discovered = tokio::task::spawn_blocking(move || {
        let mut files = Vec::new();
        collect_raster_files_recursive(&target_for_walk, &skip_dirs, cap, &mut files)?;
        files.sort();
        Ok::<Vec<PathBuf>, CatalogError>(files)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("目录遍历线程异常退出: {e}")))??;

    let mut report = DirectoryScanReport {
        directory: canonical_target.to_string_lossy().into_owned(),
        scanned_files: discovered.len(),
        ingested_count: 0,
        deduplicated_count: 0,
        moved_processed_count: 0,
        skipped_transferring_count: 0,
        needs_review_count: 0,
        failed_count: 0,
        items: Vec::new(),
        review_job_ids: Vec::new(),
        errors: Vec::new(),
    };

    let is_auto_watch = source_kind == "AUTO_WATCH_DIR";
    let settle_window = if is_auto_watch {
        std::time::Duration::from_secs(watch_settle_secs_from_env())
    } else {
        std::time::Duration::ZERO
    };
    let now_sys = std::time::SystemTime::now();

    // 第一阶段：过滤 0 字节占位文件、含临时传输标记（.part/.tmp/rsync 隐藏文件）及尚处 mtime 冷却静默期内的写入中文件
    let mut prechecked: Vec<(PathBuf, CandidateTransferSnapshot)> =
        Vec::with_capacity(discovered.len());
    for p in discovered {
        let Some(snap1) = capture_candidate_transfer_snapshot(&p) else {
            report.skipped_transferring_count += 1;
            continue;
        };
        if snap1.has_inflight_markers
            || (is_auto_watch && snap1.is_within_settle_window(now_sys, settle_window))
        {
            report.skipped_transferring_count += 1;
            continue;
        }
        prechecked.push((p, snap1));
    }

    // 第二阶段（自动监听模式）：批量等待一次 500ms 后复测大小/子文件数/mtime 双快照，拦截 cp -p / tar 等保留历史时间戳的持续写入流
    let ready_candidates: Vec<(PathBuf, CandidateTransferSnapshot)> =
        if is_auto_watch && !prechecked.is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let mut confirmed = Vec::with_capacity(prechecked.len());
            for (p, snap1) in prechecked {
                match capture_candidate_transfer_snapshot(&p) {
                    Some(snap2) if !snap2.has_inflight_markers && snap2 == snap1 => {
                        confirmed.push((p, snap2));
                    }
                    _ => {
                        report.skipped_transferring_count += 1;
                    }
                }
            }
            confirmed
        } else {
            prechecked
        };

    for (file_path, baseline_snap) in ready_candidates {
        let source_file_str = file_path.to_string_lossy().into_owned();
        let multiband_scene = if file_path.is_dir() {
            multiband_scene::detect_multiband_scene_dir(&file_path)
        } else {
            None
        };
        let file_name = if let Some(ref mb) = multiband_scene {
            mb.display_name.clone()
        } else {
            file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("scene.tif")
                .to_string()
        };
        let is_gf_pkg = multiband_scene.is_none()
            && gf_preproc::should_route_to_gf_preproc(&file_path, &file_name);

        // 路径级活动任务快筛：若同一源文件已处于“排队中 / 正在校验 / 正在处理 / 待人工审核 / 已驳回”，零磁盘读取直接跳过（避免多 GB 压缩包重复算哈希）
        if repo
            .find_active_or_review_job_by_source_ref(&source_file_str)
            .await?
            .is_some()
        {
            report.deduplicated_count += 1;
            continue;
        }

        let job_id = Uuid::new_v4();
        let now = Utc::now();
        let date_prefix = now.format("%Y/%m");
        let target_rel = format!("raw/{date_prefix}/{job_id}_{file_name}");

        // 对大文件（>= 16 MB）、压缩包及整景目录提前在 SHA-256 计算前登记 VERIFYING 任务，确保进入处理第一时间即可在“任务队列 -> 进行中”实时可见
        let pre_registered_verifying = baseline_snap.total_bytes >= 16 * 1024 * 1024
            || file_path.is_dir()
            || gf_preproc::is_gf_archive_name(&file_name);
        if pre_registered_verifying {
            let early_kind = if is_gf_pkg { "GF_PREPROC" } else { source_kind };
            let early_job = IngestJob {
                job_id,
                source_kind: early_kind.to_string(),
                source_ref: Some(source_file_str.clone()),
                file_name: file_name.clone(),
                expected_bytes: Some(baseline_snap.total_bytes as i64),
                received_bytes: baseline_snap.total_bytes as i64,
                expected_sha256: None,
                staging_path: None,
                status: IngestJobStatus::Verifying,
                target_item_id: None,
                error_message: None,
                review_context: json!({
                    "progress_pct": 1,
                    "progress_stage": "正在读取数据并计算 SHA-256 完整性指纹",
                }),
                lease_expires_at: None,
                created_at: now,
                updated_at: now,
            };
            let _ = repo.create_ingest_job(&early_job).await;
        }

        let (file_size, file_sha256) = match if let Some(ref mb) = multiband_scene {
            multiband_scene::compute_multiband_scene_sha256(mb).await
        } else if is_gf_pkg {
            gf_preproc::compute_gf_input_sha256(&file_path).await
        } else {
            compute_file_sha256(&file_path).await
        } {
            Ok(v) => v,
            Err(err) => {
                if pre_registered_verifying {
                    let msg = err.to_string();
                    let _ = repo
                        .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                        .await;
                }
                report.failed_count += 1;
                report.errors.push(ScanFileFailure {
                    source_file: source_file_str,
                    error: err.to_string(),
                });
                continue;
            }
        };

        // 第三阶段（哈希后一致性复核）：若大文件在计算 SHA-256 期间被继续追加写入或替换，清理临时校验单并静默跳过，避免产生 FAILED 脏记录
        let Some(post_hash_snap) = capture_candidate_transfer_snapshot(&file_path) else {
            if pre_registered_verifying {
                let _ = repo.delete_ephemeral_verifying_job(job_id).await;
            }
            report.skipped_transferring_count += 1;
            continue;
        };
        if post_hash_snap.has_inflight_markers || post_hash_snap != baseline_snap {
            if pre_registered_verifying {
                let _ = repo.delete_ephemeral_verifying_job(job_id).await;
            }
            report.skipped_transferring_count += 1;
            continue;
        }

        // 幂等快筛 1：非强制重导模式下，库内已存在相同 SHA-256 的已归档影像则直接跳过
        if !force_reimport
            && let Some(existing_item_id) = repo.find_item_by_asset_sha256(&file_sha256).await?
        {
            if pre_registered_verifying {
                let _ = repo.delete_ephemeral_verifying_job(job_id).await;
            }
            if let Some(ref proc_dir) = resolved_move_dir
                && move_completed_watch_entry(&file_path, &canonical_target, proc_dir)
                    .await
                    .is_ok()
            {
                report.moved_processed_count += 1;
            }
            report.deduplicated_count += 1;
            report.items.push(ScannedSceneEntry {
                source_file: source_file_str,
                item_id: existing_item_id,
                stac_id: None,
                deduplicated: true,
            });
            continue;
        }

        // 幂等快筛 2：若相同 SHA-256 的文件已在“正在处理”队列中（或非强制重导下处于待审核/已完成），不再重复建单
        if let Some((existing_job_id, existing_st)) = repo
            .find_active_or_review_job_by_sha256(&file_sha256)
            .await?
            && existing_job_id != job_id
        {
            let is_inflight = matches!(
                existing_st,
                IngestJobStatus::Pending
                    | IngestJobStatus::Uploading
                    | IngestJobStatus::Verifying
                    | IngestJobStatus::Normalizing
            );
            if !force_reimport || is_inflight {
                if pre_registered_verifying {
                    let _ = repo.delete_ephemeral_verifying_job(job_id).await;
                }
                report.deduplicated_count += 1;
                continue;
            }
        }

        let gf_settings = gf_preproc::GfPreprocSettings::from_env();
        let has_data_engine = gf_settings.bin_path.is_file();

        // Sentinel-2 / Landsat 分波段整景目录（STAC 归档包 / .SAFE / 平铺分波段目录）自动合成为 1 条 4 波段多光谱整景 COG
        if let Some(mb_scene) = multiband_scene {
            if has_data_engine {
                if gf_settings.mode == gf_preproc::GfDispatchMode::Worker {
                    let watch_move_meta = resolved_move_dir.as_ref().map(|proc_dir| {
                        json!({
                            "source_path": source_file_str,
                            "watch_root": canonical_target.to_string_lossy(),
                            "processed_dir": proc_dir.to_string_lossy(),
                        })
                    });
                    let queued_job = IngestJob {
                        job_id,
                        source_kind: source_kind.to_string(),
                        source_ref: Some(source_file_str.clone()),
                        file_name,
                        expected_bytes: Some(file_size as i64),
                        received_bytes: file_size as i64,
                        expected_sha256: Some(file_sha256),
                        staging_path: None,
                        status: IngestJobStatus::Pending,
                        target_item_id: None,
                        error_message: None,
                        review_context: json!({
                            "data_queue": true,
                            "gf_queue": true,
                            "gf_input_path": mb_scene.scene_dir.to_string_lossy(),
                            "raw_href": source_file_str,
                            "raw_size_bytes": file_size,
                            "progress_pct": 1,
                            "progress_stage": "已加入 cangling-data 统一流水线队列 (L2 多波段合成与去云)",
                            "ingest_opts": default_opts,
                            "watch_move_on_complete": watch_move_meta,
                        }),
                        lease_expires_at: None,
                        created_at: now,
                        updated_at: now,
                    };
                    repo.create_ingest_job(&queued_job).await?;
                    continue;
                }

                let job = IngestJob {
                    job_id,
                    source_kind: source_kind.to_string(),
                    source_ref: Some(source_file_str.clone()),
                    file_name: file_name.clone(),
                    expected_bytes: Some(file_size as i64),
                    received_bytes: file_size as i64,
                    expected_sha256: Some(file_sha256.clone()),
                    staging_path: None,
                    status: IngestJobStatus::Normalizing,
                    target_item_id: None,
                    error_message: None,
                    review_context: json!({
                        "progress_pct": 3,
                        "progress_stage": "正在启动 cangling-data L2 多波段合成与去云流水线",
                    }),
                    lease_expires_at: None,
                    created_at: now,
                    updated_at: now,
                };
                repo.create_ingest_job(&job).await?;

                let mb_engine_res: Result<(Uuid, String), CatalogError> = async {
                    let mut bundle = gf_preproc::run_local_gf_preproc_and_archive(
                        Some(repo),
                        storage,
                        Some(job_id),
                        &mb_scene.scene_dir,
                        &source_file_str,
                        file_size,
                        &file_sha256,
                        &file_name,
                        default_opts.clone(),
                    )
                    .await?;
                    if let Some(ref proc_dir) = resolved_move_dir
                        && let Ok(moved_dst) =
                            move_completed_watch_entry(&file_path, &canonical_target, proc_dir)
                                .await
                    {
                        report.moved_processed_count += 1;
                        let moved_str = moved_dst.to_string_lossy().into_owned();
                        for a in &mut bundle.assets {
                            if a.asset_key == "raw_archive" && a.href == source_file_str {
                                a.href = moved_str.clone();
                            }
                        }
                    }
                    let stac_id = bundle.item.stac_id.clone();
                    let final_id = upsert_item_assets_and_gc_storage(
                        repo,
                        storage,
                        &bundle.item,
                        &bundle.assets,
                    )
                    .await?;
                    Ok((final_id, stac_id))
                }
                .await;

                match mb_engine_res {
                    Ok((final_id, stac_id)) => {
                        let _ = repo
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Completed,
                                Some(final_id),
                                None,
                            )
                            .await;
                        report.ingested_count += 1;
                        report.items.push(ScannedSceneEntry {
                            source_file: source_file_str,
                            item_id: final_id,
                            stac_id: Some(stac_id),
                            deduplicated: false,
                        });
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        let _ = repo
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Failed,
                                None,
                                Some(&msg),
                            )
                            .await;
                        report.failed_count += 1;
                        report.errors.push(ScanFileFailure {
                            source_file: source_file_str,
                            error: msg,
                        });
                    }
                }
                continue;
            }

            let job = IngestJob {
                job_id,
                source_kind: source_kind.to_string(),
                source_ref: Some(source_file_str.clone()),
                file_name: file_name.clone(),
                expected_bytes: Some(file_size as i64),
                received_bytes: file_size as i64,
                expected_sha256: Some(file_sha256.clone()),
                staging_path: None,
                status: IngestJobStatus::Normalizing,
                target_item_id: None,
                error_message: None,
                review_context: json!({
                    "progress_pct": 5,
                    "progress_stage": "识别到分波段卫星整景目录，准备合并多光谱波段",
                }),
                lease_expires_at: None,
                created_at: now,
                updated_at: now,
            };
            repo.create_ingest_job(&job).await?;

            let mb_res = multiband_scene::ingest_multiband_scene_dir(
                Some(repo),
                storage,
                Some(job_id),
                &mb_scene,
                file_size,
                &file_sha256,
                default_opts.clone(),
            )
            .await;

            match mb_res {
                Ok(bundle) => match upsert_item_assets_and_gc_storage(
                    repo,
                    storage,
                    &bundle.item,
                    &bundle.assets,
                )
                .await
                {
                    Ok(final_id) => {
                        let _ = repo
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Completed,
                                Some(final_id),
                                None,
                            )
                            .await;
                        if let Some(ref proc_dir) = resolved_move_dir
                            && move_completed_watch_entry(&file_path, &canonical_target, proc_dir)
                                .await
                                .is_ok()
                        {
                            report.moved_processed_count += 1;
                        }
                        report.ingested_count += 1;
                        report.items.push(ScannedSceneEntry {
                            source_file: source_file_str,
                            item_id: final_id,
                            stac_id: Some(bundle.item.stac_id),
                            deduplicated: false,
                        });
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        let _ = repo
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Failed,
                                None,
                                Some(&msg),
                            )
                            .await;
                        report.failed_count += 1;
                        report.errors.push(ScanFileFailure {
                            source_file: source_file_str,
                            error: msg,
                        });
                    }
                },
                Err(err) => {
                    let msg = err.to_string();
                    let _ = repo
                        .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                        .await;
                    report.failed_count += 1;
                    report.errors.push(ScanFileFailure {
                        source_file: source_file_str,
                        error: msg,
                    });
                }
            }
            continue;
        }

        // 高分原始包（.tar.gz / 含 .rpb 的解包目录 / 含 RPC 的 L1A 单文件）专用 GPU 预处理分支
        if is_gf_pkg {
            if gf_settings.mode == gf_preproc::GfDispatchMode::Worker {
                if file_path.is_file() {
                    let staging_job = IngestJob {
                        job_id,
                        source_kind: source_kind.to_string(),
                        source_ref: Some(source_file_str.clone()),
                        file_name: file_name.clone(),
                        expected_bytes: Some(file_size as i64),
                        received_bytes: file_size as i64,
                        expected_sha256: Some(file_sha256.clone()),
                        staging_path: None,
                        status: IngestJobStatus::Verifying,
                        target_item_id: None,
                        error_message: None,
                        review_context: json!({
                            "progress_pct": 1,
                            "progress_stage": "正在归档原始压缩包至受管存储并准备分发给 Worker 节点",
                        }),
                        lease_expires_at: None,
                        created_at: now,
                        updated_at: now,
                    };
                    repo.create_ingest_job(&staging_job).await?;
                }
                let (raw_href, worker_input_path) = if file_path.is_file() {
                    match storage
                        .copy_external_file_to_managed(&file_path, &target_rel)
                        .await
                    {
                        Ok((href, _, _)) => {
                            let local_p = storage
                                .resolve_gdal_dataset_path(&href)
                                .ok()
                                .filter(|p| p.exists())
                                .unwrap_or_else(|| file_path.clone());
                            (href, local_p)
                        }
                        Err(_) => (source_file_str.clone(), file_path.clone()),
                    }
                } else {
                    (source_file_str.clone(), file_path.clone())
                };
                let watch_move_meta = resolved_move_dir.as_ref().map(|proc_dir| {
                    json!({
                        "source_path": source_file_str,
                        "watch_root": canonical_target.to_string_lossy(),
                        "processed_dir": proc_dir.to_string_lossy(),
                    })
                });
                let queued_job = IngestJob {
                    job_id,
                    source_kind: source_kind.to_string(),
                    source_ref: Some(source_file_str),
                    file_name,
                    expected_bytes: Some(file_size as i64),
                    received_bytes: file_size as i64,
                    expected_sha256: Some(file_sha256),
                    staging_path: None,
                    status: IngestJobStatus::Pending,
                    target_item_id: None,
                    error_message: None,
                    review_context: json!({
                        "data_queue": true,
                        "gf_queue": true,
                        "gf_input_path": worker_input_path.to_string_lossy(),
                        "raw_href": raw_href,
                        "raw_size_bytes": file_size,
                        "progress_pct": 1,
                        "progress_stage": "已加入 cangling-data 分布式预处理队列 (L1 RPC 正射精校正)，等待 Worker 节点认领",
                        "ingest_opts": default_opts,
                        "watch_move_on_complete": watch_move_meta,
                    }),
                    lease_expires_at: None,
                    created_at: now,
                    updated_at: now,
                };
                repo.create_ingest_job(&queued_job).await?;
                continue;
            }

            let job = IngestJob {
                job_id,
                source_kind: source_kind.to_string(),
                source_ref: Some(source_file_str.clone()),
                file_name: file_name.clone(),
                expected_bytes: Some(file_size as i64),
                received_bytes: file_size as i64,
                expected_sha256: Some(file_sha256.clone()),
                staging_path: None,
                status: IngestJobStatus::Normalizing,
                target_item_id: None,
                error_message: None,
                review_context: json!({
                    "progress_pct": 2,
                    "progress_stage": if file_path.is_file() {
                        "正在归档备份原始数据包并启动 cangling-data 高分 GPU 预处理引擎"
                    } else {
                        "正在启动 cangling-data 高分 GPU 预处理引擎"
                    },
                }),
                lease_expires_at: None,
                created_at: now,
                updated_at: now,
            };
            repo.create_ingest_job(&job).await?;

            let gf_res: Result<(Uuid, String), CatalogError> = async {
                let (raw_href, raw_bytes, raw_sha) = if file_path.is_file() {
                    storage
                        .copy_external_file_to_managed(&file_path, &target_rel)
                        .await?
                } else {
                    (source_file_str.clone(), file_size, file_sha256.clone())
                };
                let mut bundle = gf_preproc::run_local_gf_preproc_and_archive(
                    Some(repo),
                    storage,
                    Some(job_id),
                    &file_path,
                    &raw_href,
                    raw_bytes,
                    &raw_sha,
                    &file_name,
                    default_opts.clone(),
                )
                .await?;
                if let Some(ref proc_dir) = resolved_move_dir
                    && let Ok(moved_dst) =
                        move_completed_watch_entry(&file_path, &canonical_target, proc_dir).await
                {
                    report.moved_processed_count += 1;
                    let moved_str = moved_dst.to_string_lossy().into_owned();
                    for a in &mut bundle.assets {
                        if a.asset_key == "raw_archive" && a.href == source_file_str {
                            a.href = moved_str.clone();
                        }
                    }
                }
                let stac_id = bundle.item.stac_id.clone();
                let final_id =
                    upsert_item_assets_and_gc_storage(repo, storage, &bundle.item, &bundle.assets)
                        .await?;
                Ok((final_id, stac_id))
            }
            .await;

            match gf_res {
                Ok((final_id, stac_id)) => {
                    let _ = repo
                        .update_ingest_job_status(
                            job_id,
                            IngestJobStatus::Completed,
                            Some(final_id),
                            None,
                        )
                        .await;
                    report.ingested_count += 1;
                    report.items.push(ScannedSceneEntry {
                        source_file: source_file_str,
                        item_id: final_id,
                        stac_id: Some(stac_id),
                        deduplicated: false,
                    });
                }
                Err(err) => {
                    let msg = err.to_string();
                    let _ = repo
                        .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                        .await;
                    report.failed_count += 1;
                    report.errors.push(ScanFileFailure {
                        source_file: source_file_str,
                        error: msg,
                    });
                }
            }
            continue;
        }

        // 通用 .zip 卫星景压缩包（不含独立 .rpb 伴随文件时：自动解包识别 Sentinel-2 .SAFE / Landsat 分波段包、内嵌 RPC 原始景或正射 GeoTIFF/JP2）
        if gf_preproc::is_zip_archive_name(&file_name) {
            let job = IngestJob {
                job_id,
                source_kind: source_kind.to_string(),
                source_ref: Some(source_file_str.clone()),
                file_name: file_name.clone(),
                expected_bytes: Some(file_size as i64),
                received_bytes: file_size as i64,
                expected_sha256: Some(file_sha256.clone()),
                staging_path: None,
                status: IngestJobStatus::Normalizing,
                target_item_id: None,
                error_message: None,
                review_context: json!({
                    "progress_pct": 5,
                    "progress_stage": "正在解包 ZIP 影像压缩包并识别数据结构",
                }),
                lease_expires_at: None,
                created_at: now,
                updated_at: now,
            };
            repo.create_ingest_job(&job).await?;

            let zip_for_unpack = file_path.clone();
            let unpack_res = tokio::task::spawn_blocking(
                move || -> Result<(tempfile::TempDir, PathBuf), CatalogError> {
                    let temp = tempfile::Builder::new()
                        .prefix("cangling-zip-ingest-")
                        .tempdir()
                        .map_err(|e| {
                            CatalogError::Internal(format!("创建 ZIP 解包临时目录失败: {e}"))
                        })?;
                    gf_preproc::safe_unpack_zip_to_dir(&zip_for_unpack, temp.path())?;
                    let unpacked_root = unwrap_single_subdir_chain(temp.path());
                    Ok((temp, unpacked_root))
                },
            )
            .await
            .map_err(|e| CatalogError::Internal(format!("ZIP 解包工作线程异常退出: {e}")));

            let (_temp_guard, unpacked_root) = match unpack_res {
                Ok(Ok(v)) => v,
                Ok(Err(err)) | Err(err) => {
                    let msg = err.to_string();
                    let _ = repo
                        .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                        .await;
                    report.failed_count += 1;
                    report.errors.push(ScanFileFailure {
                        source_file: source_file_str,
                        error: msg,
                    });
                    continue;
                }
            };

            // 1) Sentinel-2 .SAFE.zip / Landsat / STAC 分波段整景包 -> 优先移交 cangling-data L2Multiband 流水线
            if let Some(mb_scene) = multiband_scene::detect_multiband_scene_dir(&unpacked_root) {
                if has_data_engine {
                    drop(_temp_guard);
                    if gf_settings.mode == gf_preproc::GfDispatchMode::Worker {
                        let (raw_href, worker_input_path) = match storage
                            .copy_external_file_to_managed(&file_path, &target_rel)
                            .await
                        {
                            Ok((href, _, _)) => {
                                let local_p = storage
                                    .resolve_gdal_dataset_path(&href)
                                    .ok()
                                    .filter(|p| p.exists())
                                    .unwrap_or_else(|| file_path.clone());
                                (href, local_p)
                            }
                            Err(_) => (source_file_str.clone(), file_path.clone()),
                        };
                        let watch_move_meta = resolved_move_dir.as_ref().map(|proc_dir| {
                            json!({
                                "source_path": source_file_str,
                                "watch_root": canonical_target.to_string_lossy(),
                                "processed_dir": proc_dir.to_string_lossy(),
                            })
                        });
                        let queue_ctx = json!({
                            "data_queue": true,
                            "gf_queue": true,
                            "gf_input_path": worker_input_path.to_string_lossy(),
                            "raw_href": raw_href,
                            "raw_size_bytes": file_size,
                            "raw_sha256": file_sha256,
                            "progress_pct": 5,
                            "progress_stage": "已加入 cangling-data 统一流水线队列 (ZIP L2 多波段合成与去云)",
                            "ingest_opts": default_opts,
                            "watch_move_on_complete": watch_move_meta,
                        });
                        let _ = repo
                            .update_ingest_job_progress(
                                job_id,
                                file_size as i64,
                                Some(file_size as i64),
                                &queue_ctx,
                            )
                            .await;
                        repo.update_ingest_job_status(job_id, IngestJobStatus::Pending, None, None)
                            .await?;
                        continue;
                    }

                    let zip_mb_res: Result<(Uuid, String), CatalogError> = async {
                        let (raw_href, raw_bytes, raw_sha) = storage
                            .copy_external_file_to_managed(&file_path, &target_rel)
                            .await?;
                        let mut bundle = gf_preproc::run_local_gf_preproc_and_archive(
                            Some(repo),
                            storage,
                            Some(job_id),
                            &file_path,
                            &raw_href,
                            raw_bytes,
                            &raw_sha,
                            &file_name,
                            default_opts.clone(),
                        )
                        .await?;
                        if let Some(ref proc_dir) = resolved_move_dir
                            && let Ok(moved_dst) =
                                move_completed_watch_entry(&file_path, &canonical_target, proc_dir)
                                    .await
                        {
                            report.moved_processed_count += 1;
                            let moved_str = moved_dst.to_string_lossy().into_owned();
                            for a in &mut bundle.assets {
                                if a.asset_key == "raw_archive" && a.href == source_file_str {
                                    a.href = moved_str.clone();
                                }
                            }
                        }
                        let stac_id = bundle.item.stac_id.clone();
                        let final_id = upsert_item_assets_and_gc_storage(
                            repo,
                            storage,
                            &bundle.item,
                            &bundle.assets,
                        )
                        .await?;
                        Ok((final_id, stac_id))
                    }
                    .await;

                    match zip_mb_res {
                        Ok((final_id, stac_id)) => {
                            let _ = repo
                                .update_ingest_job_status(
                                    job_id,
                                    IngestJobStatus::Completed,
                                    Some(final_id),
                                    None,
                                )
                                .await;
                            report.ingested_count += 1;
                            report.items.push(ScannedSceneEntry {
                                source_file: source_file_str,
                                item_id: final_id,
                                stac_id: Some(stac_id),
                                deduplicated: false,
                            });
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            let _ = repo
                                .update_ingest_job_status(
                                    job_id,
                                    IngestJobStatus::Failed,
                                    None,
                                    Some(&msg),
                                )
                                .await;
                            report.failed_count += 1;
                            report.errors.push(ScanFileFailure {
                                source_file: source_file_str,
                                error: msg,
                            });
                        }
                    }
                    continue;
                }

                let mb_res = multiband_scene::ingest_multiband_scene_dir(
                    Some(repo),
                    storage,
                    Some(job_id),
                    &mb_scene,
                    file_size,
                    &file_sha256,
                    default_opts.clone(),
                )
                .await;

                match mb_res {
                    Ok(bundle) => {
                        match upsert_item_assets_and_gc_storage(
                            repo,
                            storage,
                            &bundle.item,
                            &bundle.assets,
                        )
                        .await
                        {
                            Ok(final_id) => {
                                let _ = repo
                                    .update_ingest_job_status(
                                        job_id,
                                        IngestJobStatus::Completed,
                                        Some(final_id),
                                        None,
                                    )
                                    .await;
                                if let Some(ref proc_dir) = resolved_move_dir
                                    && move_completed_watch_entry(
                                        &file_path,
                                        &canonical_target,
                                        proc_dir,
                                    )
                                    .await
                                    .is_ok()
                                {
                                    report.moved_processed_count += 1;
                                }
                                report.ingested_count += 1;
                                report.items.push(ScannedSceneEntry {
                                    source_file: source_file_str,
                                    item_id: final_id,
                                    stac_id: Some(bundle.item.stac_id),
                                    deduplicated: false,
                                });
                            }
                            Err(err) => {
                                let msg = err.to_string();
                                let _ = repo
                                    .update_ingest_job_status(
                                        job_id,
                                        IngestJobStatus::Failed,
                                        None,
                                        Some(&msg),
                                    )
                                    .await;
                                report.failed_count += 1;
                                report.errors.push(ScanFileFailure {
                                    source_file: source_file_str,
                                    error: msg,
                                });
                            }
                        }
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        let _ = repo
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Failed,
                                None,
                                Some(&msg),
                            )
                            .await;
                        report.failed_count += 1;
                        report.errors.push(ScanFileFailure {
                            source_file: source_file_str,
                            error: msg,
                        });
                    }
                }
                continue;
            }

            // 2) 查找包内主影像栅格（忽略缩略图与 __MACOSX 元数据文件）
            let Some(primary_raster) = find_primary_raster_in_unpacked_dir(&unpacked_root) else {
                let msg = format!(
                    "ZIP 压缩包 {} 内未找到有效的 GeoTIFF / JP2 影像文件",
                    file_name
                );
                let _ = repo
                    .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                    .await;
                report.failed_count += 1;
                report.errors.push(ScanFileFailure {
                    source_file: source_file_str,
                    error: msg,
                });
                continue;
            };

            // 2a) 若解包后栅格内嵌了 GDAL RPC 几何模型域，转交高分 GPU 正射处理流水线
            if gf_preproc::is_unpacked_gf_scene_dir(&unpacked_root)
                || gf_preproc::has_rpc_camera_model(&primary_raster)
            {
                let gf_target = if gf_preproc::is_unpacked_gf_scene_dir(&unpacked_root) {
                    unpacked_root.clone()
                } else {
                    primary_raster.clone()
                };
                let gf_zip_res: Result<(Uuid, String), CatalogError> = async {
                    let (raw_href, raw_bytes, raw_sha) = storage
                        .copy_external_file_to_managed(&file_path, &target_rel)
                        .await?;
                    let mut bundle = gf_preproc::run_local_gf_preproc_and_archive(
                        Some(repo),
                        storage,
                        Some(job_id),
                        &gf_target,
                        &raw_href,
                        raw_bytes,
                        &raw_sha,
                        &file_name,
                        default_opts.clone(),
                    )
                    .await?;
                    if let Some(ref proc_dir) = resolved_move_dir
                        && let Ok(moved_dst) =
                            move_completed_watch_entry(&file_path, &canonical_target, proc_dir)
                                .await
                    {
                        report.moved_processed_count += 1;
                        let moved_str = moved_dst.to_string_lossy().into_owned();
                        for a in &mut bundle.assets {
                            if a.asset_key == "raw_archive" && a.href == source_file_str {
                                a.href = moved_str.clone();
                            }
                        }
                    }
                    let stac_id = bundle.item.stac_id.clone();
                    let final_id = upsert_item_assets_and_gc_storage(
                        repo,
                        storage,
                        &bundle.item,
                        &bundle.assets,
                    )
                    .await?;
                    Ok((final_id, stac_id))
                }
                .await;

                match gf_zip_res {
                    Ok((final_id, stac_id)) => {
                        let _ = repo
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Completed,
                                Some(final_id),
                                None,
                            )
                            .await;
                        report.ingested_count += 1;
                        report.items.push(ScannedSceneEntry {
                            source_file: source_file_str,
                            item_id: final_id,
                            stac_id: Some(stac_id),
                            deduplicated: false,
                        });
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        let _ = repo
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Failed,
                                None,
                                Some(&msg),
                            )
                            .await;
                        report.failed_count += 1;
                        report.errors.push(ScanFileFailure {
                            source_file: source_file_str,
                            error: msg,
                        });
                    }
                }
                continue;
            }

            // 2b) 标准正射 GeoTIFF / JP2 单景 ZIP 包：执行空间完备度预检并标准化转码 COG
            let raster_name = primary_raster
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("scene.tif")
                .to_string();
            let raster_rel = format!("raw/{date_prefix}/{job_id}_{raster_name}");

            match probe_raster_review_requirement(primary_raster.clone()).await {
                Ok(Some(review_req)) => {
                    let saved_href = match storage
                        .copy_external_file_to_managed(&primary_raster, &raster_rel)
                        .await
                    {
                        Ok((href, _, _)) => href,
                        Err(_) => source_file_str.clone(),
                    };
                    let review_ctx = json!({
                        "raw_href": saved_href,
                        "raw_size_bytes": file_size,
                        "raw_sha256": file_sha256,
                        "source_file": source_file_str,
                        "missing_fields": review_req.missing_fields,
                        "detected_width": review_req.detected_width,
                        "detected_height": review_req.detected_height,
                        "detected_bands": review_req.detected_bands,
                        "detected_crs": review_req.detected_crs,
                        "detected_geotransform": review_req.detected_geotransform,
                        "suggested_satellite_id": default_opts.satellite_id,
                        "suggested_constellation": default_opts.constellation,
                    });
                    let _ = repo
                        .mark_ingest_job_needs_review(job_id, &review_req.reason, &review_ctx)
                        .await;
                    report.needs_review_count += 1;
                    report.review_job_ids.push(job_id);
                    continue;
                }
                Ok(None) => {}
                Err(corrupt_err) => {
                    let msg = corrupt_err.to_string();
                    let _ = repo
                        .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                        .await;
                    report.failed_count += 1;
                    report.errors.push(ScanFileFailure {
                        source_file: source_file_str,
                        error: msg,
                    });
                    continue;
                }
            }

            if has_data_engine {
                drop(_temp_guard);
                if gf_settings.mode == gf_preproc::GfDispatchMode::Worker {
                    let (raw_href, worker_input_path) = match storage
                        .copy_external_file_to_managed(&file_path, &target_rel)
                        .await
                    {
                        Ok((href, _, _)) => {
                            let local_p = storage
                                .resolve_gdal_dataset_path(&href)
                                .ok()
                                .filter(|p| p.exists())
                                .unwrap_or_else(|| file_path.clone());
                            (href, local_p)
                        }
                        Err(_) => (source_file_str.clone(), file_path.clone()),
                    };
                    let watch_move_meta = resolved_move_dir.as_ref().map(|proc_dir| {
                        json!({
                            "source_path": source_file_str,
                            "watch_root": canonical_target.to_string_lossy(),
                            "processed_dir": proc_dir.to_string_lossy(),
                        })
                    });
                    let queue_ctx = json!({
                        "data_queue": true,
                        "gf_queue": true,
                        "gf_input_path": worker_input_path.to_string_lossy(),
                        "raw_href": raw_href,
                        "raw_size_bytes": file_size,
                        "raw_sha256": file_sha256,
                        "progress_pct": 5,
                        "progress_stage": "已加入 cangling-data 统一流水线队列 (ZIP 正射栅格标准化)",
                        "ingest_opts": default_opts,
                        "watch_move_on_complete": watch_move_meta,
                    });
                    let _ = repo
                        .update_ingest_job_progress(
                            job_id,
                            file_size as i64,
                            Some(file_size as i64),
                            &queue_ctx,
                        )
                        .await;
                    repo.update_ingest_job_status(job_id, IngestJobStatus::Pending, None, None)
                        .await?;
                    continue;
                }

                let zip_engine_res: Result<(Uuid, String), CatalogError> = async {
                    let (raw_href, raw_bytes, raw_sha) = storage
                        .copy_external_file_to_managed(&file_path, &target_rel)
                        .await?;
                    let bundle = gf_preproc::run_local_gf_preproc_and_archive(
                        Some(repo),
                        storage,
                        Some(job_id),
                        &file_path,
                        &raw_href,
                        raw_bytes,
                        &raw_sha,
                        &file_name,
                        default_opts.clone(),
                    )
                    .await?;
                    let stac_id = bundle.item.stac_id.clone();
                    let final_id = upsert_item_assets_and_gc_storage(
                        repo,
                        storage,
                        &bundle.item,
                        &bundle.assets,
                    )
                    .await?;
                    Ok((final_id, stac_id))
                }
                .await;

                match zip_engine_res {
                    Ok((final_id, stac_id)) => {
                        let _ = repo
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Completed,
                                Some(final_id),
                                None,
                            )
                            .await;
                        if let Some(ref proc_dir) = resolved_move_dir
                            && move_completed_watch_entry(&file_path, &canonical_target, proc_dir)
                                .await
                                .is_ok()
                        {
                            report.moved_processed_count += 1;
                        }
                        report.ingested_count += 1;
                        report.items.push(ScannedSceneEntry {
                            source_file: source_file_str,
                            item_id: final_id,
                            stac_id: Some(stac_id),
                            deduplicated: false,
                        });
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        let _ = repo
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Failed,
                                None,
                                Some(&msg),
                            )
                            .await;
                        report.failed_count += 1;
                        report.errors.push(ScanFileFailure {
                            source_file: source_file_str,
                            error: msg,
                        });
                    }
                }
                continue;
            }

            let zip_single_res: Result<(Uuid, String), CatalogError> = async {
                let (raw_href, _, _) = storage
                    .copy_external_file_to_managed(&primary_raster, &raster_rel)
                    .await?;
                let bundle = prepare_local_raster_archive_with_source(
                    storage,
                    &raw_href,
                    Some(&primary_raster),
                    file_size,
                    &file_sha256,
                    &raster_name,
                    default_opts.clone(),
                )
                .await?;
                let stac_id = bundle.item.stac_id.clone();
                let final_id =
                    upsert_item_assets_and_gc_storage(repo, storage, &bundle.item, &bundle.assets)
                        .await?;
                Ok((final_id, stac_id))
            }
            .await;

            match zip_single_res {
                Ok((final_id, stac_id)) => {
                    let _ = repo
                        .update_ingest_job_status(
                            job_id,
                            IngestJobStatus::Completed,
                            Some(final_id),
                            None,
                        )
                        .await;
                    if let Some(ref proc_dir) = resolved_move_dir
                        && move_completed_watch_entry(&file_path, &canonical_target, proc_dir)
                            .await
                            .is_ok()
                    {
                        report.moved_processed_count += 1;
                    }
                    report.ingested_count += 1;
                    report.items.push(ScannedSceneEntry {
                        source_file: source_file_str,
                        item_id: final_id,
                        stac_id: Some(stac_id),
                        deduplicated: false,
                    });
                }
                Err(err) => {
                    let msg = err.to_string();
                    let _ = repo
                        .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                        .await;
                    report.failed_count += 1;
                    report.errors.push(ScanFileFailure {
                        source_file: source_file_str,
                        error: msg,
                    });
                }
            }
            continue;
        }

        let job = IngestJob {
            job_id,
            source_kind: source_kind.to_string(),
            source_ref: Some(source_file_str.clone()),
            file_name: file_name.clone(),
            expected_bytes: Some(file_size as i64),
            received_bytes: file_size as i64,
            expected_sha256: Some(file_sha256.clone()),
            staging_path: None,
            status: IngestJobStatus::Normalizing,
            target_item_id: None,
            error_message: None,
            review_context: json!({}),
            lease_expires_at: None,
            created_at: now,
            updated_at: now,
        };
        repo.create_ingest_job(&job).await?;

        // 先执行非破坏性空间信息完备度预检：像素正常但缺 CRS / GeoTransform 时自动转入待人工审核
        match probe_raster_review_requirement(file_path.clone()).await {
            Ok(Some(review_req)) => {
                let raw_copy_res = storage
                    .copy_external_file_to_managed(&file_path, &target_rel)
                    .await;
                let (saved_href, saved_bytes, saved_sha) = match raw_copy_res {
                    Ok(v) => v,
                    Err(_) => (source_file_str.clone(), file_size, file_sha256.clone()),
                };
                let review_ctx = json!({
                    "raw_href": saved_href,
                    "raw_size_bytes": saved_bytes,
                    "raw_sha256": saved_sha,
                    "source_file": source_file_str,
                    "missing_fields": review_req.missing_fields,
                    "detected_width": review_req.detected_width,
                    "detected_height": review_req.detected_height,
                    "detected_bands": review_req.detected_bands,
                    "detected_crs": review_req.detected_crs,
                    "detected_geotransform": review_req.detected_geotransform,
                    "suggested_satellite_id": default_opts.satellite_id,
                    "suggested_constellation": default_opts.constellation,
                });
                let _ = repo
                    .mark_ingest_job_needs_review(job_id, &review_req.reason, &review_ctx)
                    .await;
                report.needs_review_count += 1;
                report.review_job_ids.push(job_id);
                continue;
            }
            Ok(None) => {}
            Err(corrupt_err) => {
                let msg = corrupt_err.to_string();
                let _ = repo
                    .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                    .await;
                report.failed_count += 1;
                report.errors.push(ScanFileFailure {
                    source_file: source_file_str,
                    error: msg,
                });
                continue;
            }
        }

        if has_data_engine {
            if gf_settings.mode == gf_preproc::GfDispatchMode::Worker {
                let (raw_href, worker_input_path) = match storage
                    .copy_external_file_to_managed(&file_path, &target_rel)
                    .await
                {
                    Ok((href, _, _)) => {
                        let local_p = storage
                            .resolve_gdal_dataset_path(&href)
                            .ok()
                            .filter(|p| p.exists())
                            .unwrap_or_else(|| file_path.clone());
                        (href, local_p)
                    }
                    Err(_) => (source_file_str.clone(), file_path.clone()),
                };
                let watch_move_meta = resolved_move_dir.as_ref().map(|proc_dir| {
                    json!({
                        "source_path": source_file_str,
                        "watch_root": canonical_target.to_string_lossy(),
                        "processed_dir": proc_dir.to_string_lossy(),
                    })
                });
                let queue_ctx = json!({
                    "data_queue": true,
                    "gf_queue": true,
                    "gf_input_path": worker_input_path.to_string_lossy(),
                    "raw_href": raw_href,
                    "raw_size_bytes": file_size,
                    "raw_sha256": file_sha256,
                    "progress_pct": 2,
                    "progress_stage": "已加入 cangling-data 统一流水线队列 (正射栅格标准化与云掩膜)",
                    "ingest_opts": default_opts,
                    "watch_move_on_complete": watch_move_meta,
                });
                let _ = repo
                    .update_ingest_job_progress(
                        job_id,
                        file_size as i64,
                        Some(file_size as i64),
                        &queue_ctx,
                    )
                    .await;
                repo.update_ingest_job_status(job_id, IngestJobStatus::Pending, None, None)
                    .await?;
                continue;
            }

            let ortho_engine_res: Result<(Uuid, String), CatalogError> = async {
                let (raw_href, raw_bytes, raw_sha) = storage
                    .copy_external_file_to_managed(&file_path, &target_rel)
                    .await?;
                let bundle = gf_preproc::run_local_gf_preproc_and_archive(
                    Some(repo),
                    storage,
                    Some(job_id),
                    &file_path,
                    &raw_href,
                    raw_bytes,
                    &raw_sha,
                    &file_name,
                    default_opts.clone(),
                )
                .await?;
                let stac_id = bundle.item.stac_id.clone();
                let final_id =
                    upsert_item_assets_and_gc_storage(repo, storage, &bundle.item, &bundle.assets)
                        .await?;
                Ok((final_id, stac_id))
            }
            .await;

            match ortho_engine_res {
                Ok((final_id, stac_id)) => {
                    let _ = repo
                        .update_ingest_job_status(
                            job_id,
                            IngestJobStatus::Completed,
                            Some(final_id),
                            None,
                        )
                        .await;
                    if let Some(ref proc_dir) = resolved_move_dir
                        && move_completed_watch_entry(&file_path, &canonical_target, proc_dir)
                            .await
                            .is_ok()
                    {
                        report.moved_processed_count += 1;
                    }
                    report.ingested_count += 1;
                    report.items.push(ScannedSceneEntry {
                        source_file: source_file_str,
                        item_id: final_id,
                        stac_id: Some(stac_id),
                        deduplicated: false,
                    });
                }
                Err(err) => {
                    let msg = err.to_string();
                    let _ = repo
                        .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                        .await;
                    report.failed_count += 1;
                    report.errors.push(ScanFileFailure {
                        source_file: source_file_str,
                        error: msg,
                    });
                }
            }
            continue;
        }

        let single_result: Result<(Uuid, String), CatalogError> = async {
            let (raw_href, raw_bytes, raw_sha) = storage
                .copy_external_file_to_managed(&file_path, &target_rel)
                .await?;
            let bundle = prepare_local_raster_archive_with_source(
                storage,
                &raw_href,
                Some(&file_path),
                raw_bytes,
                &raw_sha,
                &file_name,
                default_opts.clone(),
            )
            .await?;
            let stac_id = bundle.item.stac_id.clone();
            let final_id =
                upsert_item_assets_and_gc_storage(repo, storage, &bundle.item, &bundle.assets)
                    .await?;
            Ok((final_id, stac_id))
        }
        .await;

        match single_result {
            Ok((final_id, stac_id)) => {
                let _ = repo
                    .update_ingest_job_status(
                        job_id,
                        IngestJobStatus::Completed,
                        Some(final_id),
                        None,
                    )
                    .await;
                if let Some(ref proc_dir) = resolved_move_dir
                    && move_completed_watch_entry(&file_path, &canonical_target, proc_dir)
                        .await
                        .is_ok()
                {
                    report.moved_processed_count += 1;
                }
                report.ingested_count += 1;
                report.items.push(ScannedSceneEntry {
                    source_file: source_file_str,
                    item_id: final_id,
                    stac_id: Some(stac_id),
                    deduplicated: false,
                });
            }
            Err(err) => {
                let msg = err.to_string();
                let _ = repo
                    .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                    .await;
                report.failed_count += 1;
                report.errors.push(ScanFileFailure {
                    source_file: source_file_str,
                    error: msg,
                });
            }
        }
    }

    Ok(report)
}

pub fn validate_scan_directory(
    target_dir: &Path,
    allowed_roots: Option<&[PathBuf]>,
) -> Result<PathBuf, CatalogError> {
    let canonical_target = std::fs::canonicalize(target_dir).map_err(|e| {
        CatalogError::NotFound(format!(
            "待扫描目录不存在或不可访问 {}: {e}",
            target_dir.display()
        ))
    })?;
    if !canonical_target.is_dir() {
        return Err(CatalogError::InvalidInput(format!(
            "目标路径不是目录: {}",
            canonical_target.display()
        )));
    }

    if let Some(roots) = allowed_roots {
        if roots.is_empty() {
            return Err(CatalogError::Unauthorized(
                "服务端未配置 CATALOG_SCAN_ALLOWED_ROOTS 允许扫描的共享根目录白名单".into(),
            ));
        }
        let permitted = roots.iter().any(|root| {
            std::fs::canonicalize(root)
                .map(|canon_root| canonical_target.starts_with(&canon_root))
                .unwrap_or(false)
        });
        if !permitted {
            return Err(CatalogError::Unauthorized(format!(
                "目录 {} 不在允许扫描的白名单根目录范围内",
                canonical_target.display()
            )));
        }
    }
    Ok(canonical_target)
}

pub fn unwrap_single_subdir_chain(root: &Path) -> PathBuf {
    let mut cur = root.to_path_buf();
    for _ in 0..3 {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            break;
        };
        let mut meaningful_dirs = Vec::new();
        let mut meaningful_files = 0usize;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with('.') || name_str == "__MACOSX" {
                continue;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                meaningful_dirs.push(entry.path());
            } else if ft.is_file() {
                meaningful_files += 1;
            }
        }
        if meaningful_files == 0 && meaningful_dirs.len() == 1 {
            cur = meaningful_dirs.remove(0);
        } else {
            break;
        }
    }
    cur
}

pub fn find_primary_raster_in_unpacked_dir(root: &Path) -> Option<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<(u64, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with('.') || name_str == "__MACOSX" {
                continue;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                walk(&path, out);
            } else if ft.is_file() {
                let lower = name_str.to_ascii_lowercase();
                let is_raster =
                    lower.ends_with(".tif") || lower.ends_with(".tiff") || lower.ends_with(".jp2");
                let is_preview = lower.contains("thumb")
                    || lower.contains("browse")
                    || lower.contains("quicklook")
                    || lower.contains("preview");
                if is_raster && !is_preview {
                    let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    out.push((sz, path));
                }
            }
        }
    }

    let mut cands = Vec::new();
    walk(root, &mut cands);
    cands.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    cands.into_iter().next().map(|(_, p)| p)
}

fn collect_raster_files_recursive(
    dir: &Path,
    skip_dirs: &[PathBuf],
    max_files: usize,
    out: &mut Vec<PathBuf>,
) -> Result<(), CatalogError> {
    if out.len() >= max_files {
        return Ok(());
    }
    if skip_dirs.iter().any(|s| dir == s) {
        return Ok(());
    }

    if gf_preproc::is_unpacked_gf_scene_dir(dir) || multiband_scene::is_multiband_scene_dir(dir) {
        out.push(dir.to_path_buf());
        return Ok(());
    }

    let entries = std::fs::read_dir(dir)
        .map_err(|e| CatalogError::Internal(format!("读取目录失败 {}: {e}", dir.display())))?;

    for entry_res in entries {
        if out.len() >= max_files {
            break;
        }
        let entry =
            entry_res.map_err(|e| CatalogError::Internal(format!("读取目录项失败: {e}")))?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if skip_dirs.contains(&path) {
            continue;
        }
        let ft = entry
            .file_type()
            .map_err(|e| CatalogError::Internal(format!("读取文件类型失败: {e}")))?;
        if ft.is_dir() {
            if gf_preproc::is_unpacked_gf_scene_dir(&path)
                || multiband_scene::is_multiband_scene_dir(&path)
            {
                out.push(path);
            } else {
                collect_raster_files_recursive(&path, skip_dirs, max_files, out)?;
            }
        } else if ft.is_file()
            && (path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "tif" | "tiff"))
                || gf_preproc::is_gf_archive_name(&name_str))
        {
            out.push(path);
        }
    }
    Ok(())
}

/// 将监听目录中已完成标准化归档入库的源文件（或整景目录）移动到“已完成目录”（`processed_dir`）：
/// - 自动保留其相对于 `watch_root` 的子目录层级，防止不同子目录同名景覆盖；
/// - 若目标路径已存在同名条目，自动追加时间戳后缀（不覆盖既有归档）；
/// - 同分区优先执行 `rename` 原子瞬移，跨挂载点（`EXDEV`）自动回退递归复制 + 清理；
/// - 移动后自底向上清理 `watch_root` 下已完全腾空的空子目录（保留非空目录与 `watch_root` 本身）。
pub async fn move_completed_watch_entry(
    source_path: &Path,
    watch_root: &Path,
    processed_root: &Path,
) -> Result<PathBuf, CatalogError> {
    if !source_path.exists() {
        return Ok(processed_root.to_path_buf());
    }
    let canon_watch =
        std::fs::canonicalize(watch_root).unwrap_or_else(|_| watch_root.to_path_buf());
    let canon_src =
        std::fs::canonicalize(source_path).unwrap_or_else(|_| source_path.to_path_buf());

    let rel_path: PathBuf = match canon_src.strip_prefix(&canon_watch) {
        Ok(rel) if !rel.as_os_str().is_empty() => rel.to_path_buf(),
        _ => PathBuf::from(
            canon_src
                .file_name()
                .ok_or_else(|| CatalogError::InvalidInput("源路径缺少文件名".into()))?,
        ),
    };

    let candidate_dst = processed_root.join(&rel_path);
    let final_dst = choose_non_colliding_path(&candidate_dst);
    if let Some(parent) = final_dst.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|e| {
            CatalogError::Internal(format!(
                "创建已完成目录父路径 {} 失败: {e}",
                parent.display()
            ))
        })?;
    }

    if let Err(rename_err) = tokio::fs::rename(&canon_src, &final_dst).await {
        // 跨分区挂载（EXDEV = 18）回退为复制后删除源
        let src_for_copy = canon_src.clone();
        let dst_for_copy = final_dst.clone();
        tokio::task::spawn_blocking(move || copy_and_remove_fallback(&src_for_copy, &dst_for_copy))
            .await
            .map_err(|e| {
                CatalogError::Internal(format!("跨分区移动已完成文件线程异常 ({rename_err}): {e}"))
            })??;
    }

    // 清理源路径腾空后的空父级子目录（直到 watch_root 为止，不删除 watch_root 自身或任何非空目录）
    let mut cur_parent = canon_src.parent();
    while let Some(p) = cur_parent {
        if p == canon_watch || !p.starts_with(&canon_watch) {
            break;
        }
        if std::fs::remove_dir(p).is_err() {
            break;
        }
        cur_parent = p.parent();
    }

    Ok(final_dst)
}

fn choose_non_colliding_path(desired: &Path) -> PathBuf {
    if !desired.exists() {
        return desired.to_path_buf();
    }
    let ts = Utc::now().format("%Y%m%d_%H%M%S_%3f");
    let parent = desired.parent().unwrap_or_else(|| Path::new("."));
    let stem = desired
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("item");
    match desired.extension().and_then(|e| e.to_str()) {
        Some(ext) if !ext.is_empty() && !desired.is_dir() => {
            parent.join(format!("{stem}_{ts}.{ext}"))
        }
        _ => {
            let name = desired.file_name().and_then(|s| s.to_str()).unwrap_or(stem);
            parent.join(format!("{name}_{ts}"))
        }
    }
}

fn copy_and_remove_fallback(src: &Path, dst: &Path) -> Result<(), CatalogError> {
    if src.is_dir() {
        copy_dir_recursive_blocking(src, dst)?;
        std::fs::remove_dir_all(src).map_err(|e| {
            CatalogError::Internal(format!(
                "清理跨分区已复制源目录 {} 失败: {e}",
                src.display()
            ))
        })?;
    } else {
        std::fs::copy(src, dst).map_err(|e| {
            CatalogError::Internal(format!(
                "跨分区复制已完成文件 {} -> {} 失败: {e}",
                src.display(),
                dst.display()
            ))
        })?;
        std::fs::remove_file(src).map_err(|e| {
            CatalogError::Internal(format!(
                "清理跨分区已复制源文件 {} 失败: {e}",
                src.display()
            ))
        })?;
    }
    Ok(())
}

fn copy_dir_recursive_blocking(src: &Path, dst: &Path) -> Result<(), CatalogError> {
    std::fs::create_dir_all(dst)
        .map_err(|e| CatalogError::Internal(format!("创建目标目录 {} 失败: {e}", dst.display())))?;
    for entry_res in std::fs::read_dir(src)
        .map_err(|e| CatalogError::Internal(format!("读取源目录 {} 失败: {e}", src.display())))?
    {
        let entry =
            entry_res.map_err(|e| CatalogError::Internal(format!("读取目录项失败: {e}")))?;
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        let ft = entry
            .file_type()
            .map_err(|e| CatalogError::Internal(format!("读取文件类型失败: {e}")))?;
        if ft.is_dir() {
            copy_dir_recursive_blocking(&sp, &dp)?;
        } else if ft.is_file() {
            std::fs::copy(&sp, &dp).map_err(|e| {
                CatalogError::Internal(format!(
                    "复制文件 {} -> {} 失败: {e}",
                    sp.display(),
                    dp.display()
                ))
            })?;
        }
    }
    Ok(())
}

const DEFAULT_WATCH_SETTLE_SECS: u64 = 8;

fn watch_settle_secs_from_env() -> u64 {
    std::env::var("CATALOG_WATCH_SETTLE_SECS")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_WATCH_SETTLE_SECS)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CandidateTransferSnapshot {
    file_count: usize,
    total_bytes: u64,
    latest_mtime: Option<std::time::SystemTime>,
    has_inflight_markers: bool,
}

impl CandidateTransferSnapshot {
    fn is_within_settle_window(
        &self,
        now: std::time::SystemTime,
        settle_window: std::time::Duration,
    ) -> bool {
        if settle_window.is_zero() {
            return false;
        }
        let Some(mtime) = self.latest_mtime else {
            return false;
        };
        match now.duration_since(mtime) {
            Ok(age) => age < settle_window,
            // 若 NFS/SMB 服务端时钟略微超前导致 mtime 在“未来”，同样视为刚刚写入，等待冷却
            Err(_) => true,
        }
    }
}

fn is_temp_transfer_entry_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower == ".ds_store" || lower == ".gitkeep" || lower == "thumbs.db" {
        return false;
    }
    if lower.starts_with('.') || lower.ends_with('~') {
        return true;
    }
    const TEMP_SUFFIXES: &[&str] = &[
        ".part",
        ".tmp",
        ".temp",
        ".partial",
        ".filepart",
        ".crdownload",
        ".uploading",
        ".downloading",
        ".swp",
        ".lock",
    ];
    TEMP_SUFFIXES.iter().any(|sfx| lower.ends_with(sfx))
}

fn has_sibling_transfer_temp_file(file_path: &Path) -> bool {
    let Some(parent) = file_path.parent() else {
        return false;
    };
    let Some(fname) = file_path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return false;
    };
    let dot_prefix = format!(".{fname}.");
    for e in entries.flatten() {
        let s = e.file_name().to_string_lossy().into_owned();
        if s == fname {
            continue;
        }
        if s.starts_with(&dot_prefix) || (s.starts_with(fname) && is_temp_transfer_entry_name(&s)) {
            return true;
        }
    }
    false
}

fn accumulate_dir_transfer_snapshot(
    dir: &Path,
    snap: &mut CandidateTransferSnapshot,
) -> std::io::Result<()> {
    let dir_meta = std::fs::metadata(dir)?;
    if let Ok(m) = dir_meta.modified() {
        snap.latest_mtime = Some(snap.latest_mtime.map_or(m, |cur| cur.max(m)));
    }
    for entry_res in std::fs::read_dir(dir)? {
        let entry = entry_res?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_temp_transfer_entry_name(&name) {
            snap.has_inflight_markers = true;
        }
        let path = entry.path();
        let meta = std::fs::metadata(&path)?;
        if let Ok(m) = meta.modified() {
            snap.latest_mtime = Some(snap.latest_mtime.map_or(m, |cur| cur.max(m)));
        }
        if meta.is_dir() {
            accumulate_dir_transfer_snapshot(&path, snap)?;
        } else if meta.is_file() {
            snap.file_count += 1;
            snap.total_bytes = snap.total_bytes.saturating_add(meta.len());
            if meta.len() == 0 {
                snap.has_inflight_markers = true;
            }
        }
    }
    Ok(())
}

fn capture_candidate_transfer_snapshot(path: &Path) -> Option<CandidateTransferSnapshot> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_file() {
        let fname = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let inflight = meta.len() == 0
            || is_temp_transfer_entry_name(fname)
            || has_sibling_transfer_temp_file(path);
        Some(CandidateTransferSnapshot {
            file_count: 1,
            total_bytes: meta.len(),
            latest_mtime: meta.modified().ok(),
            has_inflight_markers: inflight,
        })
    } else if meta.is_dir() {
        let mut snap = CandidateTransferSnapshot {
            file_count: 0,
            total_bytes: 0,
            latest_mtime: meta.modified().ok(),
            has_inflight_markers: false,
        };
        accumulate_dir_transfer_snapshot(path, &mut snap).ok()?;
        if snap.file_count == 0 {
            snap.has_inflight_markers = true;
        }
        Some(snap)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use gdal::raster::Buffer;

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

    #[tokio::test]
    async fn converts_utm_geotiff_to_cog_extracts_wgs84_footprint_and_webp_quicklook() {
        let tmp = tempfile::tempdir().unwrap();
        let store = PosixStorage::init(tmp.path()).await.unwrap();

        // 在 staging 中生成一张真实 UTM Zone 49N (EPSG:32649，郑州附近) 3 波段 128x128 10米分辨率 GeoTIFF
        let job_id = Uuid::new_v4();
        let raw_staging = store.staging_path(job_id);
        {
            let driver = DriverManager::get_driver_by_name("GTiff").unwrap();
            let mut ds = driver
                .create_with_band_type::<u8, _>(&raw_staging, 128, 128, 3)
                .unwrap();
            // 郑州附近 UTM 49N 坐标: Easting ~ 750_000m, Northing ~ 3_850_000m, 10m GSD
            ds.set_geo_transform(&[750_000.0, 10.0, 0.0, 3_850_000.0, 0.0, -10.0])
                .unwrap();
            let srs = SpatialRef::from_epsg(32649).unwrap();
            ds.set_spatial_ref(&srs).unwrap();

            for b in 1..=3 {
                let mut band = ds.rasterband(b).unwrap();
                let pixels: Vec<u8> = (0..(128 * 128))
                    .map(|idx| ((idx + b * 40) % 255) as u8)
                    .collect();
                let mut buf = Buffer::new((128, 128), pixels);
                band.write((0, 0), (128, 128), &mut buf).unwrap();
            }
            ds.flush_cache().unwrap();
        }

        let (raw_href, raw_size, raw_sha) = store
            .finalize_staging(job_id, None, "raw/2026/12/zhengzhou_utm.tif")
            .await
            .unwrap();

        let bundle = prepare_local_raster_archive(
            &store,
            &raw_href,
            raw_size,
            &raw_sha,
            "zhengzhou_utm.tif",
            LocalRasterIngestOptions {
                satellite_id: Some("S2A".into()),
                constellation: Some("SENTINEL-2".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        assert_eq!(
            bundle.item.availability_status,
            AvailabilityStatus::LocalArchive
        );
        assert!(bundle.item.has_quicklook);
        // 10m UTM 像元实测 GSD 应非常接近 10.0m
        assert!(
            (bundle.item.gsd - 10.0).abs() < 0.2,
            "unexpected measured GSD: {}",
            bundle.item.gsd
        );
        // 转换后的 WGS84 经纬度应落在河南郑州附近 (约 113.7°E, 34.7°N)
        assert!(bundle.item.bbox[0] > 113.0 && bundle.item.bbox[2] < 114.5);
        assert!(bundle.item.bbox[1] > 34.0 && bundle.item.bbox[3] < 35.5);

        assert_eq!(bundle.assets.len(), 3);
        let cog_asset = bundle
            .assets
            .iter()
            .find(|a| a.asset_key == "visual_cog")
            .unwrap();
        let rm = cog_asset.raster_meta.as_ref().unwrap();
        assert_eq!((rm.width, rm.height, rm.bands), (128, 128, 3));

        let ql_asset = bundle
            .assets
            .iter()
            .find(|a| a.asset_key == "quicklook")
            .unwrap();
        let ql_bytes = store.read_all(&ql_asset.href).await.unwrap();
        assert!(ql_bytes.starts_with(b"RIFF") && &ql_bytes[8..12] == b"WEBP");
    }

    #[test]
    fn detects_inflight_files_rsync_temp_siblings_and_settle_window() {
        let tmp = tempfile::tempdir().unwrap();

        // 1. 0 字节刚创建的空文件应标记为传输中
        let zero_tif = tmp.path().join("copying_zero.tif");
        std::fs::write(&zero_tif, b"").unwrap();
        let s_zero = capture_candidate_transfer_snapshot(&zero_tif).unwrap();
        assert!(s_zero.has_inflight_markers);

        // 2. 正在写入且刚更新 mtime 的文件应命中静默冷却窗口
        let active_tif = tmp.path().join("active_write.tif");
        std::fs::write(&active_tif, b"partial-tiff-stream").unwrap();
        let s_active = capture_candidate_transfer_snapshot(&active_tif).unwrap();
        assert!(!s_active.has_inflight_markers);
        assert!(s_active.is_within_settle_window(
            std::time::SystemTime::now(),
            std::time::Duration::from_secs(8)
        ));

        // 3. 解包高分景目录中已拷完 MSS 但仍存在 rsync 临时文件 (.PAN.tif.xY12) 时整景目录应跳过
        let gf_dir = tmp.path().join("GF2_SCENE_UNPACKED");
        std::fs::create_dir_all(&gf_dir).unwrap();
        std::fs::write(gf_dir.join("GF2_MSS1.tif"), b"mss-bytes").unwrap();
        std::fs::write(gf_dir.join("GF2_MSS1.rpb"), b"rpb-bytes").unwrap();
        std::fs::write(gf_dir.join(".GF2_PAN1.tif.a9Z3kQ"), b"pan-partial").unwrap();
        let s_dir = capture_candidate_transfer_snapshot(&gf_dir).unwrap();
        assert!(s_dir.has_inflight_markers);

        // rsync 原子重命名完成后，inflight 标记自动解除
        std::fs::rename(
            gf_dir.join(".GF2_PAN1.tif.a9Z3kQ"),
            gf_dir.join("GF2_PAN1.tif"),
        )
        .unwrap();
        let s_dir_done = capture_candidate_transfer_snapshot(&gf_dir).unwrap();
        assert!(!s_dir_done.has_inflight_markers);
        assert_eq!(s_dir_done.file_count, 3);
    }

    #[tokio::test]
    async fn moves_completed_watch_entries_to_processed_and_skips_rescan() {
        let tmp = tempfile::tempdir().unwrap();
        let watch_root = tmp.path().join("watch");
        let proc_root = watch_root.join("processed");
        let sub = watch_root.join("batch_a/sub");
        std::fs::create_dir_all(&sub).unwrap();
        let src_file = sub.join("scene01.tif");
        std::fs::write(&src_file, b"completed-scene-bytes").unwrap();

        let moved1 = move_completed_watch_entry(&src_file, &watch_root, &proc_root)
            .await
            .unwrap();
        assert_eq!(moved1, proc_root.join("batch_a/sub/scene01.tif"));
        assert!(moved1.is_file());
        assert!(!src_file.exists());
        // 空中间子目录应被清理，但 watch_root 本身必须保留
        assert!(!sub.exists());
        assert!(watch_root.is_dir());

        // 同名文件再次移入时自动附加时间戳，不覆盖既有文件
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(&src_file, b"completed-scene-bytes-v2").unwrap();
        let moved2 = move_completed_watch_entry(&src_file, &watch_root, &proc_root)
            .await
            .unwrap();
        assert_ne!(moved2, moved1);
        assert!(moved1.is_file() && moved2.is_file());

        // 递归扫描时跳过 processed 目录，避免重复扫描已移出文件
        let canon_watch = std::fs::canonicalize(&watch_root).unwrap();
        let canon_proc = std::fs::canonicalize(&proc_root).unwrap();
        let mut found = Vec::new();
        collect_raster_files_recursive(&canon_watch, &[canon_proc], 100, &mut found).unwrap();
        assert!(found.is_empty());
    }

    #[test]
    fn discovers_and_classifies_zip_archives_in_nested_subdirectories() {
        use std::io::Write as _;

        let tmp = tempfile::tempdir().unwrap();
        let watch_root = tmp.path().join("watch");
        let proc_root = watch_root.join("processed");
        let nested = watch_root.join("20261217/batch_gf");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&proc_root).unwrap();

        // 1) 含 .rpb 的高分 L1A .zip 包 -> 应被递归发现并直接路由至 cangling-data
        let gf_zip_path = nested.join("GF2_PMS1_E113.6_N34.7_20261217.zip");
        {
            let f = std::fs::File::create(&gf_zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zw.start_file("GF2_SCENE/GF2_PMS1-MSS1.tiff", opts).unwrap();
            zw.write_all(b"dummy-mss-bytes").unwrap();
            zw.start_file("GF2_SCENE/GF2_PMS1-MSS1.rpb", opts).unwrap();
            zw.write_all(b"satId = \"GF2\";").unwrap();
            zw.finish().unwrap();
        }

        // 2) 不含 .rpb 的普通多波段/正射 .zip 包 -> 应被递归发现，不误判为 RPC 高分包，并能安全解包去外壳目录
        let s2_zip_path = nested.join("S2A_MSIL2A_20261217.SAFE.zip");
        {
            let f = std::fs::File::create(&s2_zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zw.start_file("__MACOSX/._S2A", opts).unwrap();
            zw.write_all(b"appledouble").unwrap();
            zw.start_file("S2A_MSIL2A_20261217.SAFE/MTD_MSIL2A.xml", opts)
                .unwrap();
            zw.write_all(b"<Level-2A_User_Product/>").unwrap();
            zw.start_file("S2A_MSIL2A_20261217.SAFE/scene.tif", opts)
                .unwrap();
            zw.write_all(b"dummy-geotiff-bytes").unwrap();
            zw.finish().unwrap();
        }

        let canon_watch = std::fs::canonicalize(&watch_root).unwrap();
        let canon_proc = std::fs::canonicalize(&proc_root).unwrap();
        let mut found = Vec::new();
        collect_raster_files_recursive(&canon_watch, &[canon_proc], 100, &mut found).unwrap();
        found.sort();
        assert_eq!(found.len(), 2);

        assert!(gf_preproc::should_route_to_gf_preproc(
            &gf_zip_path,
            "GF2_PMS1_E113.6_N34.7_20261217.zip"
        ));
        assert!(!gf_preproc::should_route_to_gf_preproc(
            &s2_zip_path,
            "S2A_MSIL2A_20261217.SAFE.zip"
        ));

        let unpack_tmp = tempfile::tempdir().unwrap();
        gf_preproc::safe_unpack_zip_to_dir(&s2_zip_path, unpack_tmp.path()).unwrap();
        let unwrapped = unwrap_single_subdir_chain(unpack_tmp.path());
        assert_eq!(
            unwrapped.file_name().unwrap().to_str().unwrap(),
            "S2A_MSIL2A_20261217.SAFE"
        );
        let primary = find_primary_raster_in_unpacked_dir(&unwrapped).unwrap();
        assert_eq!(primary.file_name().unwrap().to_str().unwrap(), "scene.tif");
    }

    #[tokio::test]
    async fn ingests_self_describing_cangling_cog_preserving_metadata_and_footprint() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = PosixStorage::init(tmp.path()).await.unwrap();
        let staging_tif = tmp.path().join("src_staging.tif");
        let self_cog = tmp.path().join("GF7_SELF_DESC_COG.tif");

        {
            let gtiff = DriverManager::get_driver_by_name("GTiff").unwrap();
            let mut ds = gtiff
                .create_with_band_type::<u16, _>(&staging_tif, 64, 64, 4)
                .unwrap();
            ds.set_geo_transform(&[117.0, 0.001, 0.0, 37.5, 0.0, -0.001])
                .unwrap();
            let mut srs = SpatialRef::from_epsg(4490).unwrap();
            srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
            ds.set_spatial_ref(&srs).unwrap();

            ds.set_metadata_item("CANGLING_SCHEMA", "1.0", "").unwrap();
            ds.set_metadata_item("CANGLING_SCENE_ID", "GF7_BWD_SHANGHE_TEST", "")
                .unwrap();
            ds.set_metadata_item("CANGLING_SATELLITE", "GF7", "")
                .unwrap();
            ds.set_metadata_item("CANGLING_COREG_APPLIED", "true", "")
                .unwrap();
            ds.set_metadata_item("CANGLING_COREG_RMSE_M", "2.25", "")
                .unwrap();
            // Embedded tilted 4-corner footprint strictly inside the [117.0..117.064, 37.436..37.5] canvas
            let payload = json!({
                "schema": "cangling.cog.v1",
                "scene_id": "GF7_BWD_SHANGHE_TEST",
                "asset_role": "analytic_cog",
                "datetime": "2025-01-17T02:49:12Z",
                "bbox_epsg4326": [117.008, 37.442, 117.058, 37.495],
                "footprint_epsg4326": {
                    "type": "MultiPolygon",
                    "coordinates": [[[[117.012, 37.495], [117.058, 37.488], [117.052, 37.442], [117.008, 37.449], [117.012, 37.495]]]]
                },
                "properties": {
                    "platform": "GF7",
                    "instruments": ["BWD"],
                    "gsd": 0.65,
                    "eo:cloud_cover": 1.5,
                    "view:off_nadir": 0.25,
                    "view:sun_elevation": 30.4,
                    "cangling:product_level": "L2A_ORTHO",
                    "cangling:coregistered": true,
                    "cangling:coregistration_rmse_m": 2.25,
                    "cangling:dem_source": "china_cop30.vrt"
                }
            });
            ds.set_metadata_item("CANGLING_JSON", &payload.to_string(), "")
                .unwrap();
            for (i, (desc, cn, wl)) in [
                ("Blue (B1, 450-520nm)", "blue", "0.485"),
                ("Green (B2, 520-590nm)", "green", "0.555"),
                ("Red (B3, 630-690nm)", "red", "0.660"),
                ("NIR (B4, 770-890nm)", "nir", "0.830"),
            ]
            .into_iter()
            .enumerate()
            {
                let mut rb = ds.rasterband(i + 1).unwrap();
                rb.set_description(desc).unwrap();
                rb.set_metadata_item("CANGLING_COMMON_NAME", cn, "")
                    .unwrap();
                rb.set_metadata_item("CANGLING_WAVELENGTH_UM", wl, "")
                    .unwrap();
                let mut buf = gdal::raster::Buffer::new((64, 64), vec![800u16; 64 * 64]);
                rb.write((0, 0), (64, 64), &mut buf).unwrap();
            }
            let cog_drv = DriverManager::get_driver_by_name("COG").unwrap();
            let opts = RasterCreationOptions::from_iter(["COMPRESS=ZSTD", "BLOCKSIZE=512"]);
            ds.create_copy(&cog_drv, &self_cog, &opts).unwrap();
        }

        let (raw_bytes, sha) = compute_file_sha256(&self_cog).await.unwrap();
        let raw_href = self_cog.display().to_string();

        let bundle = prepare_local_raster_archive_with_source(
            &storage,
            &raw_href,
            Some(&self_cog),
            raw_bytes,
            &sha,
            "GF7_SELF_DESC_COG.tif",
            LocalRasterIngestOptions::default(),
        )
        .await
        .unwrap();

        assert_eq!(bundle.item.satellite_id, "GF7");
        assert_eq!(bundle.item.constellation, "GAOFEN");
        assert_eq!(bundle.item.product_level.as_deref(), Some("L2A_ORTHO"));
        assert_eq!(
            bundle.item.acquisition_time.to_rfc3339(),
            "2025-01-17T02:49:12+00:00"
        );
        assert!((bundle.item.gsd - 0.65).abs() < 1e-6);
        assert_eq!(bundle.item.cloud_cover, Some(1.5));
        assert_eq!(bundle.item.off_nadir, Some(0.25));
        // Must adopt the tilted inner footprint rather than the [117.0..117.064] outer canvas bbox!
        assert!((bundle.item.bbox[0] - 117.008).abs() < 1e-5);
        assert_eq!(
            bundle.item.properties["cangling:coregistration_rmse_m"],
            json!(2.25)
        );
        assert_eq!(
            bundle.item.properties["cangling:self_describing_cog"],
            json!(true)
        );
        let cog_asset = bundle
            .assets
            .iter()
            .find(|a| a.asset_key == "visual_cog")
            .unwrap();
        assert_eq!(
            cog_asset.extra_metadata["cangling"]["coreg_rmse_m"],
            json!(2.25)
        );
        assert_eq!(
            cog_asset.extra_metadata["bands"][0]["wavelength_nm"],
            json!(485)
        );
    }

    #[tokio::test]
    async fn extracts_tilted_swath_tight_footprint_ignoring_nodata_corners() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = PosixStorage::init(tmp.path()).await.unwrap();

        let src_tif = tmp.path().join("S1D_TILTED_SWATH_TEST.tif");
        {
            let gtiff = DriverManager::get_driver_by_name("GTiff").unwrap();
            let mut ds = gtiff
                .create_with_band_type::<u16, _>(&src_tif, 200, 200, 1)
                .unwrap();
            // 1.0° x 1.0° north-up canvas ([119.0..120.0, 29.0..30.0]), but valid swath is a rotated diamond
            // occupying exactly 50% of the canvas area (|x - 100| + |y - 100| <= 95).
            ds.set_geo_transform(&[119.0, 0.005, 0.0, 30.0, 0.0, -0.005])
                .unwrap();
            let srs = SpatialRef::from_epsg(4326).unwrap();
            ds.set_spatial_ref(&srs).unwrap();

            let mut px = vec![0_u16; 200 * 200];
            for r in 0..200_isize {
                for c in 0..200_isize {
                    if (c - 100).abs() + (r - 100).abs() <= 95 {
                        px[(r as usize) * 200 + (c as usize)] = 32000;
                    }
                }
            }
            let mut b1 = ds.rasterband(1).unwrap();
            b1.set_no_data_value(Some(0.0)).unwrap();
            let mut buf = gdal::raster::Buffer::new((200, 200), px);
            b1.write((0, 0), (200, 200), &mut buf).unwrap();
            drop(b1);
            ds.flush_cache().unwrap();
        }

        let (raw_href, raw_bytes, sha) = storage
            .copy_external_file_to_managed(&src_tif, "raw/2026/12/s1_tilted.tif")
            .await
            .unwrap();
        let bundle = prepare_local_raster_archive(
            &storage,
            &raw_href,
            raw_bytes,
            &sha,
            "S1D_TILTED_SWATH_TEST.tif",
            LocalRasterIngestOptions::default(),
        )
        .await
        .unwrap();

        // Full 1°x1° square at 29.5°N is ~10,750 km²; the 50% rotated diamond must be ~4,800..5,400 km²!
        assert_eq!(bundle.item.sensor_type, SensorType::Sar);
        assert!(
            bundle.item.area_km2 > 4200.0 && bundle.item.area_km2 < 5800.0,
            "expected tight diamond area ~4900 km², got {} km²",
            bundle.item.area_km2
        );
    }
}
