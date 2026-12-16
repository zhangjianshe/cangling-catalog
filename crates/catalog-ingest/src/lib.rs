//! `catalog-ingest` — 本地归档影像探查、空间红线清洗、自动转 COG、快视图提取与厂商编目接入适配层

pub mod orbit_tle;
pub mod remote_pull;
pub mod stac_sync;
pub use orbit_tle::{FetchedTle, fetch_tle_online};
pub use remote_pull::{
    RemotePullPlan, RemotePullRequest, ResumeOutcome, build_remote_pull_plan,
    fetch_and_cache_remote_quicklook_webp, resume_remote_pull_job, start_remote_pull_job,
};
pub use stac_sync::{
    normalize_external_stac_feature, sync_external_stac_search, validate_stac_search_url,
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
    Dataset, DriverManager, GeoTransformEx as _,
    raster::RasterCreationOptions,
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

    let final_id = repo
        .upsert_item_and_assets(&bundle.item, &bundle.assets)
        .await?;
    bundle.item.id = final_id;
    repo.update_ingest_job_status(job_id, IngestJobStatus::Completed, Some(final_id), None)
        .await?;

    Ok(bundle)
}

/// 真实栅格文件标准化处理后的完整归档产物包（物理影像条目 + 原始归档/COG/快视图三项资产）。
#[derive(Debug, Clone)]
pub struct PreparedArchiveBundle {
    pub item: ImageryItem,
    pub assets: Vec<ImageryAsset>,
}

struct BlockingNormalizedOutput {
    raster_meta: RasterMeta,
    footprint: NormalizedFootprint,
    measured_gsd_m: f64,
    quicklook_webp: Vec<u8>,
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
    let acq_time = opts.acquisition_time.unwrap_or_else(Utc::now);
    let date_prefix = acq_time.format("%Y/%m").to_string();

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

    let sensor_type = opts.sensor_type.unwrap_or(SensorType::Optical);
    let satellite_id = opts
        .satellite_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("JL1GF02A")
        .to_ascii_uppercase();
    let constellation = opts
        .constellation
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("JILIN-1")
        .to_ascii_uppercase();

    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("SCENE")
        .replace(
            |c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-',
            "_",
        );
    let stac_id = opts
        .stac_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            format!(
                "{}_{}_{}_{}",
                satellite_id,
                stem.to_ascii_uppercase(),
                acq_time.format("%Y%m%dT%H%M%SZ"),
                &item_id.simple().to_string()[..8]
            )
        });

    let [center_lon, center_lat] = norm_out.footprint.center_lon_lat();
    let canonical_hash = compute_canonical_hash(&satellite_id, acq_time, center_lon, center_lat);

    let mut props = match opts.properties {
        Some(Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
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
        product_level: opts.product_level.or_else(|| Some("L2A_COG".into())),
        acquisition_time: acq_time,
        start_datetime: None,
        end_datetime: None,
        footprint_geojson: norm_out.footprint.to_geojson(),
        bbox: norm_out.footprint.bbox,
        area_km2: norm_out.footprint.area_km2,
        gsd: norm_out.measured_gsd_m,
        cloud_cover: if sensor_type == SensorType::Sar {
            None
        } else {
            opts.cloud_cover
        },
        off_nadir: opts.off_nadir,
        sun_elevation: None,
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
            raster_meta: None,
            extra_metadata: json!({"original_file_name": file_name}),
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
            extra_metadata: json!({"profile": "COG", "compress": "DEFLATE", "blocksize": 512}),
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
            extra_metadata: json!({"bbox": norm_out.footprint.bbox}),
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
    let footprint = NormalizedFootprint::from_exterior_ring(ring)?;

    let c0 = [xs[perim_count], ys[perim_count]];
    let cx1 = [xs[perim_count + 1], ys[perim_count + 1]];
    let cy1 = [xs[perim_count + 2], ys[perim_count + 2]];
    let dx_m = haversine_distance_m(c0, cx1);
    let dy_m = haversine_distance_m(c0, cy1);
    let measured_gsd_m = (((dx_m + dy_m) * 0.5).max(0.01) * 1000.0).round() / 1000.0;

    // 进程内调用 GDAL COG 驱动生成含内部块与金字塔的 Cloud Optimized GeoTIFF
    let cog_driver = DriverManager::get_driver_by_name("COG")
        .map_err(|e| CatalogError::Internal(format!("当前 GDAL 未启用 COG 驱动: {e}")))?;
    let cog_opts = RasterCreationOptions::from_iter([
        "COMPRESS=DEFLATE",
        "BLOCKSIZE=512",
        "OVERVIEWS=IGNORE_EXISTING",
        "RESAMPLING=BILINEAR",
    ]);
    let cog_ds = src_ds
        .create_copy(&cog_driver, cog_dest_path, &cog_opts)
        .map_err(|e| CatalogError::Internal(format!("进程内转码 COG 失败: {e}")))?;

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
        raster_meta,
        footprint,
        measured_gsd_m,
        quicklook_webp,
    })
}

fn compute_quicklook_dimensions(wgs84_bbox: [f64; 4], max_side_px: u32) -> (u32, u32) {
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
    let canonical_target = validate_scan_directory(target_dir, allowed_roots)?;
    let canonical_storage_root = std::fs::canonicalize(storage.root()).ok();
    let cap = max_files.clamp(1, 5_000);

    let target_for_walk = canonical_target.clone();
    let discovered = tokio::task::spawn_blocking(move || {
        let mut files = Vec::new();
        collect_raster_files_recursive(
            &target_for_walk,
            canonical_storage_root.as_deref(),
            cap,
            &mut files,
        )?;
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
        needs_review_count: 0,
        failed_count: 0,
        items: Vec::new(),
        review_job_ids: Vec::new(),
        errors: Vec::new(),
    };

    for file_path in discovered {
        let source_file_str = file_path.to_string_lossy().into_owned();
        let (file_size, file_sha256) = match compute_file_sha256(&file_path).await {
            Ok(v) => v,
            Err(err) => {
                report.failed_count += 1;
                report.errors.push(ScanFileFailure {
                    source_file: source_file_str,
                    error: err.to_string(),
                });
                continue;
            }
        };

        // 幂等快筛 1：库内已存在相同 SHA-256 的已归档影像，直接跳过
        if let Some(existing_item_id) = repo.find_item_by_asset_sha256(&file_sha256).await? {
            report.deduplicated_count += 1;
            report.items.push(ScannedSceneEntry {
                source_file: source_file_str,
                item_id: existing_item_id,
                stac_id: None,
                deduplicated: true,
            });
            continue;
        }

        // 幂等快筛 2：若相同 SHA-256 的文件已在“待人工审核 / 已驳回 / 正在处理”队列中，不再重复建单
        if repo
            .find_active_or_review_job_by_sha256(&file_sha256)
            .await?
            .is_some()
        {
            report.deduplicated_count += 1;
            continue;
        }

        let file_name = file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("scene.tif")
            .to_string();
        let job_id = Uuid::new_v4();
        let now = Utc::now();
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

        let date_prefix = now.format("%Y/%m");
        let target_rel = format!("raw/{date_prefix}/{job_id}_{file_name}");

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
            let final_id = repo
                .upsert_item_and_assets(&bundle.item, &bundle.assets)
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

fn collect_raster_files_recursive(
    dir: &Path,
    skip_storage_root: Option<&Path>,
    max_files: usize,
    out: &mut Vec<PathBuf>,
) -> Result<(), CatalogError> {
    if out.len() >= max_files {
        return Ok(());
    }
    if let Some(skip) = skip_storage_root
        && dir == skip
    {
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
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        let ft = entry
            .file_type()
            .map_err(|e| CatalogError::Internal(format!("读取文件类型失败: {e}")))?;
        if ft.is_dir() {
            collect_raster_files_recursive(&path, skip_storage_root, max_files, out)?;
        } else if ft.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "tif" | "tiff"))
        {
            out.push(path);
        }
    }
    Ok(())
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
}
