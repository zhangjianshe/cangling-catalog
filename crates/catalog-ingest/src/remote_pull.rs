//! 远端公开编目影像按需异步拉取与本地 COG 归档引擎（`REMOTE_PULL`）
//!
//! 核心特性：
//! 1. 自动识别单文件远端 GeoTIFF（如 `visual` / `vv`）或分离多光谱波段（如 Sentinel-2/Landsat 的 `red, green, blue[, nir]`），
//!    在线合成为统一的多波段（最高 16-bit 四波段）标准 GeoTIFF；
//! 2. 内置进程内 128 KiB 分块断点续传 HTTP Range 代理，规避跨洋对象存储长连接大块 Range 截断导致的 `TIFFFillTile` 失败，
//!    并实时统计已拉取字节数回写 `ingest_jobs.received_bytes`；
//! 3. 支持按 `crop_bbox`（`EPSG:4326 [west, south, east, north]`）在线裁切原生全分辨率窗口，或整景自适应概览层拉取；
//! 4. 拉取完成后复用 `prepare_local_raster_archive` 转码标准 COG + 透明 WebP 快视图，并将原 `REMOTE_CATALOG` 条目原地平滑升级为 `LOCAL_ARCHIVE`。

use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use catalog_core::{
    AvailabilityStatus, CatalogError, ImageryAsset, ImageryItem, IngestJob, IngestJobStatus,
    StorageBackendKind,
};
use catalog_storage::{CatalogRepository, PosixStorage};
use catalog_tile::{OutputTileFormat, render_window_in_process};
use chrono::Utc;
use gdal::{
    Dataset, DriverManager, GeoTransform, GeoTransformEx, Metadata as _,
    config::set_config_option,
    raster::{GdalDataType, RasterCreationOptions, ResampleAlg},
    spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{
    fs,
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::{Mutex, oneshot},
};
use uuid::Uuid;

use crate::{LocalRasterIngestOptions, stac_sync::validate_stac_search_url};

const RANGE_SLICE_BYTES: u64 = 131_072; // 128 KiB 单次 Range 请求上限
const MAX_CROP_SIDE_PX: usize = 4096;
const MAX_FULL_SCENE_SIDE_PX: usize = 3072;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RemotePullRequest {
    /// 可选：仅裁切拉取指定 WGS84 经纬度窗口 `[west, south, east, north]`（原生分辨率）
    pub crop_bbox: Option<[f64; 4]>,
    /// 当同时存在多光谱单波段（红/绿/蓝/近红外）与 8-bit 预览图时，优先合成 16-bit 多光谱原图（默认 true）
    #[serde(default = "default_prefer_multispectral")]
    pub prefer_multispectral: bool,
}

fn default_prefer_multispectral() -> bool {
    true
}

#[derive(Debug, Clone)]
pub struct SelectedBandSource {
    pub asset_key: String,
    pub description: String,
    pub https_url: String,
}

#[derive(Debug, Clone)]
pub enum RemotePullPlan {
    Multispectral(Vec<SelectedBandSource>),
    SingleAsset(SelectedBandSource),
}

impl RemotePullPlan {
    pub fn summary_label(&self) -> String {
        match self {
            Self::Multispectral(bands) => format!("{}波段多光谱合成", bands.len()),
            Self::SingleAsset(src) => format!("单文件栅格 ({})", src.asset_key),
        }
    }
}

/// 将 `s3://sentinel-cogs/...` 等公开桶 URI 归一化为标准 HTTPS URL，并通过 SSRF 校验。
pub fn normalize_and_validate_remote_asset_url(
    raw_href: &str,
    allow_loopback_for_test: bool,
) -> Result<String, CatalogError> {
    let trimmed = raw_href.trim();
    let normalized = if let Some(rest) = trimmed.strip_prefix("s3://sentinel-cogs/") {
        format!("https://sentinel-cogs.s3.us-west-2.amazonaws.com/{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("s3://usgs-landsat/") {
        format!("https://landsatlook.usgs.gov/data/{rest}")
    } else {
        trimmed.to_string()
    };

    let parsed = validate_stac_search_url(&normalized)?;
    if !allow_loopback_for_test
        && let Some(host) = parsed.host_str()
        && (host.eq_ignore_ascii_case("localhost")
            || host == "127.0.0.1"
            || host == "::1"
            || host == "[::1]")
    {
        return Err(CatalogError::InvalidInput(
            "禁止远程拉取服务本机回环地址".into(),
        ));
    }
    Ok(parsed.to_string())
}

/// 从条目的远端 `imagery_assets` 列表中挑选最佳可拉取的 GeoTIFF 数据源计划。
pub fn build_remote_pull_plan(
    assets: &[ImageryAsset],
    prefer_multispectral: bool,
    allow_loopback_for_test: bool,
) -> Result<RemotePullPlan, CatalogError> {
    let find_band = |candidates: &[&str], desc: &str| -> Option<SelectedBandSource> {
        for key in candidates {
            if let Some(a) = assets
                .iter()
                .find(|a| !a.storage_backend.is_managed() && a.asset_key.eq_ignore_ascii_case(key))
                && let Ok(https_url) =
                    normalize_and_validate_remote_asset_url(&a.href, allow_loopback_for_test)
            {
                return Some(SelectedBandSource {
                    asset_key: a.asset_key.clone(),
                    description: desc.to_string(),
                    https_url,
                });
            }
        }
        None
    };

    if prefer_multispectral
        && let (Some(r), Some(g), Some(b)) = (
            find_band(&["red", "B04"], "Red (B04)"),
            find_band(&["green", "B03"], "Green (B03)"),
            find_band(&["blue", "B02"], "Blue (B02)"),
        )
    {
        let mut bands = vec![r, g, b];
        if let Some(nir) = find_band(&["nir", "B08", "nir08"], "NIR (B08)") {
            bands.push(nir);
        }
        return Ok(RemotePullPlan::Multispectral(bands));
    }

    // 回退查找单文件 GeoTIFF / COG（如 visual / true_color / SAR vv / vh）
    let single_priority = ["visual", "true_color", "vv", "vh", "red", "B04"];
    for key in single_priority {
        if let Some(src) = find_band(&[key], key) {
            return Ok(RemotePullPlan::SingleAsset(src));
        }
    }

    for a in assets {
        if a.storage_backend.is_managed() {
            continue;
        }
        let lower_mime = a.mime_type.to_ascii_lowercase();
        let lower_href = a.href.to_ascii_lowercase();
        if (lower_mime.contains("tiff")
            || lower_href.ends_with(".tif")
            || lower_href.ends_with(".tiff"))
            && let Ok(https_url) =
                normalize_and_validate_remote_asset_url(&a.href, allow_loopback_for_test)
        {
            return Ok(RemotePullPlan::SingleAsset(SelectedBandSource {
                asset_key: a.asset_key.clone(),
                description: a.asset_key.clone(),
                https_url,
            }));
        }
    }

    Err(CatalogError::Conflict(
        "该外部目录影像未包含公开可下载的 GeoTIFF 原图链接（商业付费卫星需通过渠道采购交付后扫描入库）".into(),
    ))
}

/// 校验并创建一条 `REMOTE_PULL` 入库任务记录，随后在后台 Tokio 任务中异步执行拉取与原地升级。
pub async fn start_remote_pull_job(
    repo: CatalogRepository,
    storage: PosixStorage,
    item: ImageryItem,
    assets: Vec<ImageryAsset>,
    req: RemotePullRequest,
    allow_loopback_for_test: bool,
) -> Result<IngestJob, CatalogError> {
    if item.availability_status == AvailabilityStatus::LocalArchive {
        return Err(CatalogError::Conflict(
            "该影像本地已存有高清原图，无需重复远程拉取".into(),
        ));
    }

    if let Some([w, s, e, n]) = req.crop_bbox
        && (!(-180.0..=180.0).contains(&w)
            || !(-180.0..=180.0).contains(&e)
            || !(-90.0..=90.0).contains(&s)
            || !(-90.0..=90.0).contains(&n)
            || w >= e
            || s >= n)
    {
        return Err(CatalogError::InvalidInput(
            "裁切经纬度范围非法，须满足西经 < 东经 且 南纬 < 北纬".into(),
        ));
    }

    let plan = build_remote_pull_plan(&assets, req.prefer_multispectral, allow_loopback_for_test)?;
    let job_id = Uuid::new_v4();
    let now = Utc::now();
    let scope_tag = if req.crop_bbox.is_some() {
        "区域裁切"
    } else {
        "整景拉取"
    };
    let display_file_name = format!(
        "{}_{}_{}.tif",
        item.stac_id,
        plan.summary_label(),
        scope_tag
    )
    .chars()
    .take(240)
    .collect::<String>();

    let job = IngestJob {
        job_id,
        source_kind: "REMOTE_PULL".into(),
        source_ref: Some(item.stac_id.chars().take(240).collect()),
        file_name: display_file_name.clone(),
        expected_bytes: None,
        received_bytes: 0,
        expected_sha256: None,
        staging_path: None,
        status: IngestJobStatus::Uploading,
        target_item_id: Some(item.id),
        error_message: None,
        lease_expires_at: None,
        created_at: now,
        updated_at: now,
    };

    repo.create_ingest_job(&job).await?;

    let job_for_ret = job.clone();
    tokio::spawn(async move {
        if let Err(err) =
            run_remote_pull_pipeline(&repo, &storage, job_id, &item, plan, req.crop_bbox).await
        {
            let msg = err.to_string();
            let _ = repo
                .update_ingest_job_status(
                    job_id,
                    IngestJobStatus::Failed,
                    Some(item.id),
                    Some(&msg),
                )
                .await;
        }
    });

    Ok(job_for_ret)
}

async fn run_remote_pull_pipeline(
    repo: &CatalogRepository,
    storage: &PosixStorage,
    job_id: Uuid,
    original_item: &ImageryItem,
    plan: RemotePullPlan,
    crop_bbox: Option<[f64; 4]>,
) -> Result<(), CatalogError> {
    let sources: Vec<SelectedBandSource> = match plan {
        RemotePullPlan::Multispectral(b) => b,
        RemotePullPlan::SingleAsset(s) => vec![s],
    };

    let mut route_map = HashMap::new();
    for (idx, src) in sources.iter().enumerate() {
        route_map.insert(format!("/b{idx}.tif"), src.https_url.clone());
    }

    let downloaded_bytes = Arc::new(AtomicU64::new(0));
    let proxy = LocalRangeProxy::start(route_map, downloaded_bytes.clone()).await?;

    // 后台进度同步协程：每秒将已拉取字节数刷新至 ingest_jobs.received_bytes
    let repo_progress = repo.clone();
    let bytes_progress = downloaded_bytes.clone();
    let progress_handle = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(850));
        loop {
            ticker.tick().await;
            let cur = bytes_progress.load(Ordering::Relaxed) as i64;
            let _ = repo_progress.update_ingest_job_offset(job_id, cur).await;
        }
    });

    let staging_dir = storage.root().join("staging");
    fs::create_dir_all(&staging_dir)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建 staging 目录失败: {e}")))?;
    let assembled_path = staging_dir.join(format!("remote_pull_{job_id}.tif"));

    let vsi_entries: Vec<(String, String)> = sources
        .iter()
        .enumerate()
        .map(|(idx, src)| {
            (
                format!("/vsicurl/http://127.0.0.1:{}/b{idx}.tif", proxy.port),
                src.description.clone(),
            )
        })
        .collect();

    let assembled_for_worker = assembled_path.clone();
    let pull_res = tokio::task::spawn_blocking(move || {
        pull_and_assemble_via_gdal(&vsi_entries, crop_bbox, &assembled_for_worker)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("GDAL 远程拉取工作线程异常退出: {e}")))?;

    progress_handle.abort();
    proxy.shutdown();

    if let Err(e) = pull_res {
        let _ = fs::remove_file(&assembled_path).await;
        return Err(e);
    }

    let final_pulled = downloaded_bytes.load(Ordering::Relaxed) as i64;
    let _ = repo
        .update_ingest_job_offset(job_id, final_pulled.max(1))
        .await;
    repo.update_ingest_job_status(
        job_id,
        IngestJobStatus::Normalizing,
        Some(original_item.id),
        None,
    )
    .await?;

    // 将拉取合成的原始 GeoTIFF 先直接在本地 staging 转码标准 COG + WebP 快视图，再一并提升至目标受管存储（本地目录或 S3）
    let date_prefix = original_item.acquisition_time.format("%Y/%m").to_string();
    let safe_stem: String = original_item
        .stac_id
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
    let raw_rel = format!("raw/{date_prefix}/{}_{}.tif", original_item.id, safe_stem);
    let assembled_copy = staging_dir.join(format!("remote_pull_promote_{job_id}.tif"));
    fs::copy(&assembled_path, &assembled_copy)
        .await
        .map_err(|e| CatalogError::Internal(format!("准备远程拉取归档副本失败: {e}")))?;
    let (raw_href, raw_size, raw_sha256) = storage
        .promote_local_file_to_managed(&assembled_copy, &raw_rel, "image/tiff; application=geotiff")
        .await?;

    let mut extra_props = serde_json::Map::new();
    extra_props.insert(
        "cangling:original_catalog_bbox".into(),
        json!(original_item.bbox),
    );
    extra_props.insert(
        "cangling:remote_pull_cropped".into(),
        json!(crop_bbox.is_some()),
    );

    let bundle_res = crate::prepare_local_raster_archive_with_source(
        storage,
        &raw_href,
        Some(&assembled_path),
        raw_size,
        &raw_sha256,
        &format!("{safe_stem}.tif"),
        LocalRasterIngestOptions {
            stac_id: Some(original_item.stac_id.clone()),
            satellite_id: Some(original_item.satellite_id.clone()),
            constellation: Some(original_item.constellation.clone()),
            sensor_type: Some(original_item.sensor_type),
            product_level: original_item.product_level.clone(),
            acquisition_time: Some(original_item.acquisition_time),
            cloud_cover: original_item.cloud_cover,
            off_nadir: original_item.off_nadir,
            properties: Some(serde_json::Value::Object(extra_props)),
            target_item_id: Some(original_item.id),
        },
    )
    .await;
    let _ = fs::remove_file(&assembled_path).await;
    let bundle = bundle_res?;

    repo.upgrade_item_with_local_archive(
        original_item.id,
        original_item.acquisition_time,
        &bundle.item,
        &bundle.assets,
    )
    .await?;

    let _ = repo
        .update_ingest_job_offset(job_id, (raw_size as i64).max(final_pulled))
        .await;
    repo.update_ingest_job_status(
        job_id,
        IngestJobStatus::Completed,
        Some(original_item.id),
        None,
    )
    .await?;

    Ok(())
}

// ---------------- GDAL 窗口定位与多波段合成（阻塞线程池内执行） ----------------

fn pull_and_assemble_via_gdal(
    vsi_entries: &[(String, String)],
    crop_bbox: Option<[f64; 4]>,
    out_path: &Path,
) -> Result<(), CatalogError> {
    let _ = set_config_option("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR");
    let _ = set_config_option("CPL_VSIL_CURL_CHUNK_SIZE", "262144");
    let _ = set_config_option("GDAL_HTTP_MERGE_CONSECUTIVE_RANGES", "NO");

    if vsi_entries.is_empty() {
        return Err(CatalogError::InvalidInput(
            "未提供可拉取的远端波段源".into(),
        ));
    }

    let mut datasets = Vec::with_capacity(vsi_entries.len());
    for (vsi_url, _) in vsi_entries {
        let ds = Dataset::open(Path::new(vsi_url)).map_err(|e| {
            CatalogError::Internal(format!("通过分块代理打开远端 COG 失败 ({vsi_url}): {e}"))
        })?;
        datasets.push(ds);
    }

    let first_ds = &datasets[0];
    let (ds_w, ds_h) = first_ds.raster_size();
    if ds_w == 0 || ds_h == 0 {
        return Err(CatalogError::InvalidInput("远端栅格宽高为 0".into()));
    }

    let gt = first_ds
        .geo_transform()
        .map_err(|e| CatalogError::InvalidInput(format!("远端栅格缺少 GeoTransform: {e}")))?;
    let mut native_srs = first_ds
        .spatial_ref()
        .map_err(|e| CatalogError::InvalidInput(format!("远端栅格缺少空间参考 CRS: {e}")))?;
    native_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);

    let (xoff, yoff, win_w, win_h, out_w, out_h, out_gt) =
        compute_pull_window(ds_w, ds_h, &gt, &native_srs, crop_bbox)?;

    // 若第一个源本身含多个波段（例如 3 波段 RGB `visual` TCI）且只有一个源，则完整复制其所有波段
    let single_multi = datasets.len() == 1 && first_ds.raster_count() > 1;
    let total_out_bands = if single_multi {
        first_ds.raster_count().min(4)
    } else {
        datasets.len()
    };

    let first_band_type = first_ds
        .rasterband(1)
        .map_err(|e| CatalogError::Internal(format!("读取远端第 1 波段失败: {e}")))?
        .band_type();
    let use_u8 = first_band_type == GdalDataType::UInt8;

    let gtiff_drv = DriverManager::get_driver_by_name("GTiff")
        .map_err(|e| CatalogError::Internal(format!("获取 GTiff 驱动失败: {e}")))?;
    let create_opts =
        RasterCreationOptions::from_iter(["COMPRESS=DEFLATE", "TILED=YES", "PREDICTOR=2"]);

    let wkt = native_srs
        .to_wkt()
        .map_err(|e| CatalogError::Internal(format!("导出原生 CRS WKT 失败: {e}")))?;

    if use_u8 {
        let mut out_ds = gtiff_drv
            .create_with_band_type_with_options::<u8, _>(
                out_path,
                out_w,
                out_h,
                total_out_bands,
                &create_opts,
            )
            .map_err(|e| CatalogError::Internal(format!("创建 8-bit 临时 GeoTIFF 失败: {e}")))?;
        out_ds
            .set_geo_transform(&out_gt)
            .map_err(|e| CatalogError::Internal(format!("写入 GeoTransform 失败: {e}")))?;
        out_ds
            .set_projection(&wkt)
            .map_err(|e| CatalogError::Internal(format!("写入 CRS 投影失败: {e}")))?;

        for b_idx in 1..=total_out_bands {
            let (src_ds, src_band_no, desc) = if single_multi {
                (first_ds, b_idx, format!("Band {b_idx}"))
            } else {
                (&datasets[b_idx - 1], 1, vsi_entries[b_idx - 1].1.clone())
            };
            let sb = src_ds
                .rasterband(src_band_no)
                .map_err(|e| CatalogError::Internal(format!("读取源波段失败: {e}")))?;
            let nodata = sb.no_data_value();
            let mut buf = sb
                .read_as::<u8>(
                    (xoff, yoff),
                    (win_w, win_h),
                    (out_w, out_h),
                    Some(ResampleAlg::Bilinear),
                )
                .map_err(|e| {
                    CatalogError::Internal(format!("拉取远端 8-bit 波段数据块失败: {e}"))
                })?;
            let mut ob = out_ds
                .rasterband(b_idx)
                .map_err(|e| CatalogError::Internal(format!("获取输出波段失败: {e}")))?;
            let _ = ob.set_description(&desc);
            if let Some(nd) = nodata {
                let _ = ob.set_no_data_value(Some(nd));
            }
            ob.write((0, 0), (out_w, out_h), &mut buf)
                .map_err(|e| CatalogError::Internal(format!("写入输出波段失败: {e}")))?;
        }
        out_ds
            .flush_cache()
            .map_err(|e| CatalogError::Internal(format!("刷盘临时 GeoTIFF 失败: {e}")))?;
    } else {
        let mut out_ds = gtiff_drv
            .create_with_band_type_with_options::<u16, _>(
                out_path,
                out_w,
                out_h,
                total_out_bands,
                &create_opts,
            )
            .map_err(|e| CatalogError::Internal(format!("创建 16-bit 临时 GeoTIFF 失败: {e}")))?;
        out_ds
            .set_geo_transform(&out_gt)
            .map_err(|e| CatalogError::Internal(format!("写入 GeoTransform 失败: {e}")))?;
        out_ds
            .set_projection(&wkt)
            .map_err(|e| CatalogError::Internal(format!("写入 CRS 投影失败: {e}")))?;

        for b_idx in 1..=total_out_bands {
            let (src_ds, src_band_no, desc) = if single_multi {
                (first_ds, b_idx, format!("Band {b_idx}"))
            } else {
                (&datasets[b_idx - 1], 1, vsi_entries[b_idx - 1].1.clone())
            };
            let sb = src_ds
                .rasterband(src_band_no)
                .map_err(|e| CatalogError::Internal(format!("读取源波段失败: {e}")))?;
            let nodata = sb.no_data_value().or(Some(0.0));
            let mut buf = sb
                .read_as::<u16>(
                    (xoff, yoff),
                    (win_w, win_h),
                    (out_w, out_h),
                    Some(ResampleAlg::Bilinear),
                )
                .map_err(|e| {
                    CatalogError::Internal(format!("拉取远端 16-bit 波段数据块失败: {e}"))
                })?;
            let mut ob = out_ds
                .rasterband(b_idx)
                .map_err(|e| CatalogError::Internal(format!("获取输出波段失败: {e}")))?;
            let _ = ob.set_description(&desc);
            let _ = ob.set_no_data_value(nodata);
            ob.write((0, 0), (out_w, out_h), &mut buf)
                .map_err(|e| CatalogError::Internal(format!("写入输出波段失败: {e}")))?;
        }
        out_ds
            .flush_cache()
            .map_err(|e| CatalogError::Internal(format!("刷盘临时 GeoTIFF 失败: {e}")))?;
    }

    Ok(())
}

#[allow(clippy::type_complexity)]
fn compute_pull_window(
    ds_w: usize,
    ds_h: usize,
    gt: &GeoTransform,
    native_srs: &SpatialRef,
    crop_bbox: Option<[f64; 4]>,
) -> Result<(isize, isize, usize, usize, usize, usize, GeoTransform), CatalogError> {
    let (xoff, yoff, win_w, win_h, max_side) = if let Some([w, s, e, n]) = crop_bbox {
        let mut wgs84 = SpatialRef::from_epsg(4326)
            .map_err(|err| CatalogError::Internal(format!("初始化 EPSG:4326 失败: {err}")))?;
        wgs84.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        let ct = CoordTransform::new(&wgs84, native_srs).map_err(|err| {
            CatalogError::InvalidInput(format!("转换裁切窗口至源影像坐标系失败: {err}"))
        })?;

        let mut xs = vec![w, e, e, w, 0.5 * (w + e), 0.5 * (w + e)];
        let mut ys = vec![s, s, n, n, s, n];
        let mut zs = vec![0.0; xs.len()];
        ct.transform_coords(&mut xs, &mut ys, &mut zs)
            .map_err(|err| CatalogError::InvalidInput(format!("重投影裁切角点失败: {err}")))?;

        let inv_gt = gt
            .invert()
            .map_err(|err| CatalogError::InvalidInput(format!("源 GeoTransform 不可逆: {err}")))?;

        let mut cols = Vec::with_capacity(xs.len());
        let mut rows = Vec::with_capacity(xs.len());
        for (&gx, &gy) in xs.iter().zip(ys.iter()) {
            let (col, row) = inv_gt.apply(gx, gy);
            cols.push(col);
            rows.push(row);
        }

        let min_c = cols
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min)
            .floor()
            .max(0.0) as usize;
        let max_c = (cols
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil()
            .max(0.0) as usize)
            .min(ds_w);
        let min_r = rows
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min)
            .floor()
            .max(0.0) as usize;
        let max_r = (rows
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil()
            .max(0.0) as usize)
            .min(ds_h);

        if min_c >= max_c || min_r >= max_r || (max_c - min_c) < 4 || (max_r - min_r) < 4 {
            return Err(CatalogError::InvalidInput(
                "所选裁切经纬度范围与该影像实际覆盖区无有效交集，请调整范围后重试".into(),
            ));
        }
        (
            min_c as isize,
            min_r as isize,
            max_c - min_c,
            max_r - min_r,
            MAX_CROP_SIDE_PX,
        )
    } else {
        (0, 0, ds_w, ds_h, MAX_FULL_SCENE_SIDE_PX)
    };

    let largest = win_w.max(win_h);
    let (out_w, out_h) = if largest > max_side {
        let ratio = (max_side as f64) / (largest as f64);
        (
            ((win_w as f64 * ratio).round() as usize).max(16),
            ((win_h as f64 * ratio).round() as usize).max(16),
        )
    } else {
        (win_w, win_h)
    };

    let (origin_x, origin_y) = gt.apply(xoff as f64, yoff as f64);
    let scale_x = (win_w as f64) / (out_w as f64);
    let scale_y = (win_h as f64) / (out_h as f64);
    let out_gt = [
        origin_x,
        gt[1] * scale_x,
        gt[2] * scale_x,
        origin_y,
        gt[4] * scale_y,
        gt[5] * scale_y,
    ];

    Ok((xoff, yoff, win_w, win_h, out_w, out_h, out_gt))
}

// ---------------- 进程内 128 KiB 断点续传本地 HTTP Range 代理 ----------------

struct LocalRangeProxy {
    port: u16,
    stop_tx: Option<oneshot::Sender<()>>,
}

impl LocalRangeProxy {
    async fn start(
        routes: HashMap<String, String>,
        downloaded_bytes: Arc<AtomicU64>,
    ) -> Result<Self, CatalogError> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| CatalogError::Internal(format!("绑定本地 Range 代理端口失败: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| CatalogError::Internal(format!("读取本地代理端口失败: {e}")))?
            .port();

        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(25))
            .user_agent("cangling-catalog-remote-pull/0.1")
            .build()
            .map_err(|e| CatalogError::Internal(format!("初始化远程拉取 HTTP 客户端失败: {e}")))?;

        let routes = Arc::new(routes);
        let size_cache: Arc<Mutex<HashMap<String, u64>>> = Arc::new(Mutex::new(HashMap::new()));
        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut stop_rx => break,
                    acc = listener.accept() => {
                        let Ok((stream, _)) = acc else { break; };
                        let client = client.clone();
                        let routes = routes.clone();
                        let size_cache = size_cache.clone();
                        let downloaded = downloaded_bytes.clone();
                        tokio::spawn(async move {
                            let _ = handle_proxy_conn(stream, client, routes, size_cache, downloaded).await;
                        });
                    }
                }
            }
        });

        Ok(Self {
            port,
            stop_tx: Some(stop_tx),
        })
    }

    fn shutdown(mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
    }
}

async fn handle_proxy_conn(
    stream: TcpStream,
    client: reqwest::Client,
    routes: Arc<HashMap<String, String>>,
    size_cache: Arc<Mutex<HashMap<String, u64>>>,
    downloaded_bytes: Arc<AtomicU64>,
) -> Result<(), String> {
    let (rd, mut wr) = stream.into_split();
    let mut reader = BufReader::new(rd);
    let mut req_line = String::new();
    if reader
        .read_line(&mut req_line)
        .await
        .map_err(|e| e.to_string())?
        == 0
    {
        return Ok(());
    }

    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let raw_target = parts.next().unwrap_or("");
    let path_only = raw_target.split('?').next().unwrap_or("");

    let mut range_header: Option<String> = None;
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .await
            .map_err(|e| e.to_string())?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("range")
        {
            range_header = Some(v.trim().to_string());
        }
    }

    let Some(remote_url) = routes.get(path_only).cloned() else {
        let _ = wr
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return Ok(());
    };

    let total_size = match probe_remote_size(&client, &remote_url, &size_cache).await {
        Ok(sz) => sz,
        Err(err) => {
            let body = err.as_bytes();
            let hdr = format!(
                "HTTP/1.1 502 Bad Gateway\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = wr.write_all(hdr.as_bytes()).await;
            let _ = wr.write_all(body).await;
            return Ok(());
        }
    };

    if method == "HEAD" {
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {total_size}\r\nContent-Type: image/tiff\r\nConnection: close\r\n\r\n"
        );
        let _ = wr.write_all(hdr.as_bytes()).await;
        return Ok(());
    }

    let (start, end, is_partial) = if let Some(ref rh) = range_header {
        let Some((s, e)) = parse_byte_range(rh, total_size) else {
            let hdr = format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total_size}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = wr.write_all(hdr.as_bytes()).await;
            return Ok(());
        };
        (s, e, true)
    } else {
        (0, total_size.saturating_sub(1), false)
    };

    match fetch_segmented_range(&client, &remote_url, start, end, &downloaded_bytes).await {
        Ok(payload) => {
            let hdr = if is_partial {
                format!(
                    "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total_size}\r\nContent-Length: {}\r\nContent-Type: image/tiff\r\nConnection: close\r\n\r\n",
                    payload.len()
                )
            } else {
                format!(
                    "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nContent-Type: image/tiff\r\nConnection: close\r\n\r\n",
                    payload.len()
                )
            };
            let _ = wr.write_all(hdr.as_bytes()).await;
            let _ = wr.write_all(&payload).await;
        }
        Err(err) => {
            let body = err.as_bytes();
            let hdr = format!(
                "HTTP/1.1 502 Bad Gateway\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = wr.write_all(hdr.as_bytes()).await;
            let _ = wr.write_all(body).await;
        }
    }

    Ok(())
}

fn parse_byte_range(header_val: &str, total_size: u64) -> Option<(u64, u64)> {
    if total_size == 0 {
        return None;
    }
    let spec = header_val.trim().strip_prefix("bytes=")?;
    let first_range = spec.split(',').next()?.trim();
    let (s_raw, e_raw) = first_range.split_once('-')?;
    if s_raw.is_empty() {
        let suffix: u64 = e_raw.parse().ok()?;
        let start = total_size.saturating_sub(suffix);
        return Some((start, total_size - 1));
    }
    let start: u64 = s_raw.parse().ok()?;
    if start >= total_size {
        return None;
    }
    let end = if e_raw.is_empty() {
        total_size - 1
    } else {
        e_raw.parse::<u64>().ok()?.min(total_size - 1)
    };
    (start <= end).then_some((start, end))
}

async fn probe_remote_size(
    client: &reqwest::Client,
    url: &str,
    cache: &Mutex<HashMap<String, u64>>,
) -> Result<u64, String> {
    if let Some(&sz) = cache.lock().await.get(url) {
        return Ok(sz);
    }

    for attempt in 0..5 {
        if let Ok(resp) = client
            .get(url)
            .header(reqwest::header::RANGE, "bytes=0-0")
            .send()
            .await
        {
            if resp.status() == reqwest::StatusCode::PARTIAL_CONTENT
                && let Some(cr) = resp
                    .headers()
                    .get(reqwest::header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                && let Some((_, total_str)) = cr.rsplit_once('/')
                && let Ok(total) = total_str.trim().parse::<u64>()
            {
                cache.lock().await.insert(url.to_string(), total);
                return Ok(total);
            } else if resp.status().is_success()
                && let Some(cl) = resp.content_length()
                && cl > 0
            {
                cache.lock().await.insert(url.to_string(), cl);
                return Ok(cl);
            }
        }
        tokio::time::sleep(Duration::from_millis(300 * (attempt + 1))).await;
    }

    Err(format!("无法探测远端 COG 文件长度: {url}"))
}

async fn fetch_segmented_range(
    client: &reqwest::Client,
    url: &str,
    start: u64,
    end: u64,
    downloaded_bytes: &Arc<AtomicU64>,
) -> Result<Vec<u8>, String> {
    let total_expected = (end - start + 1) as usize;
    let mut slices = Vec::new();
    let mut cur = start;
    while cur <= end {
        let s_end = (cur + RANGE_SLICE_BYTES - 1).min(end);
        slices.push((cur, s_end));
        cur = s_end + 1;
    }

    let mut out = Vec::with_capacity(total_expected);
    // 按最多 4 并发协程真正并行拉取 128 KiB 分片，兼顾速度与连接稳定性
    for batch in slices.chunks(4) {
        let mut set = tokio::task::JoinSet::new();
        for (idx, &(s0, s1)) in batch.iter().enumerate() {
            let c = client.clone();
            let u = url.to_string();
            let dl = downloaded_bytes.clone();
            set.spawn(async move {
                let data = fetch_exact_slice(&c, &u, s0, s1, &dl).await?;
                Ok::<(usize, Vec<u8>), String>((idx, data))
            });
        }
        let mut ordered: Vec<Option<Vec<u8>>> = vec![None; batch.len()];
        while let Some(joined) = set.join_next().await {
            let (idx, chunk) = joined.map_err(|e| format!("分片协程退出: {e}"))??;
            ordered[idx] = Some(chunk);
        }
        for slot in ordered.into_iter().flatten() {
            out.extend_from_slice(&slot);
        }
    }

    if out.len() != total_expected {
        return Err(format!(
            "分段拉取字节数不匹配: got {}, expected {total_expected}",
            out.len()
        ));
    }
    Ok(out)
}

async fn fetch_exact_slice(
    client: &reqwest::Client,
    url: &str,
    start: u64,
    end: u64,
    downloaded_bytes: &Arc<AtomicU64>,
) -> Result<Vec<u8>, String> {
    let expected = (end - start + 1) as usize;
    let mut buf = Vec::with_capacity(expected);

    for attempt in 0..7 {
        let cur_start = start + (buf.len() as u64);
        if cur_start > end {
            break;
        }
        match client
            .get(url)
            .header(reqwest::header::RANGE, format!("bytes={cur_start}-{end}"))
            .send()
            .await
        {
            Ok(mut resp) if resp.status().is_success() || resp.status().as_u16() == 206 => {
                // 若远端忽略 Range 返回 200 全量且 start > 0，则避免错位拼接
                if resp.status() == reqwest::StatusCode::OK && cur_start > 0 {
                    if let Ok(full) = resp.bytes().await
                        && (end as usize) < full.len()
                    {
                        let slice = &full[(start as usize)..=(end as usize)];
                        downloaded_bytes.fetch_add(slice.len() as u64, Ordering::Relaxed);
                        return Ok(slice.to_vec());
                    }
                } else {
                    while let Ok(Some(chunk)) = resp.chunk().await {
                        let remain = expected.saturating_sub(buf.len());
                        let take = chunk.len().min(remain);
                        buf.extend_from_slice(&chunk[..take]);
                        downloaded_bytes.fetch_add(take as u64, Ordering::Relaxed);
                        if buf.len() >= expected {
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
        if buf.len() >= expected {
            break;
        }
        tokio::time::sleep(Duration::from_millis(320 * (attempt + 1))).await;
    }

    if buf.len() != expected {
        return Err(format!(
            "远端 Range [{start}-{end}] 重试后仍未完整返回 (got {}/{expected})",
            buf.len()
        ));
    }
    Ok(buf)
}

// ---------------- 外部目录远端缩略图按需拉取、原生投影配准与透明 WebP 本地缓存 ----------------

const MAX_REMOTE_THUMBNAIL_BYTES: usize = 8 * 1024 * 1024;

pub async fn fetch_and_cache_remote_quicklook_webp(
    repo: &CatalogRepository,
    storage: &PosixStorage,
    item: &ImageryItem,
    assets: &[ImageryAsset],
    allow_loopback_for_test: bool,
) -> Result<Vec<u8>, CatalogError> {
    if item.bbox.len() != 4 || (item.bbox[2] - item.bbox[0]).abs() > 180.0 {
        return Err(CatalogError::NotFound(
            "跨反子午线或无有效包络框的远端条目暂不生成静态贴地快视图".into(),
        ));
    }
    let bbox = [item.bbox[0], item.bbox[1], item.bbox[2], item.bbox[3]];

    let priority_keys = [
        "remote_rendered_preview",
        "rendered_preview",
        "remote_thumbnail",
        "thumbnail",
    ];
    let mut remote_url: Option<String> = None;
    let mut ext_hint = "jpg";

    for key in priority_keys {
        if let Some(a) = assets.iter().find(|a| {
            a.storage_backend != StorageBackendKind::PosixShared
                && a.asset_key.eq_ignore_ascii_case(key)
        }) && let Ok(u) =
            normalize_and_validate_remote_asset_url(&a.href, allow_loopback_for_test)
        {
            if a.mime_type.contains("png") || u.to_ascii_lowercase().ends_with(".png") {
                ext_hint = "png";
            } else if a.mime_type.contains("webp") || u.to_ascii_lowercase().ends_with(".webp") {
                ext_hint = "webp";
            }
            remote_url = Some(u);
            break;
        }
    }

    let Some(target_url) = remote_url else {
        return Err(CatalogError::NotFound(format!(
            "影像 {} 未提供远端缩略预览图链接",
            item.id
        )));
    };

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .user_agent("cangling-catalog-quicklook-cache/0.1")
        .build()
        .map_err(|e| CatalogError::Internal(format!("初始化快视图 HTTP 客户端失败: {e}")))?;

    let mut raw_img: Option<Vec<u8>> = None;
    for attempt in 0..3 {
        if let Ok(resp) = client.get(&target_url).send().await {
            if resp.status() == reqwest::StatusCode::NOT_FOUND {
                return Err(CatalogError::NotFound(format!(
                    "远端缩略图返回 404: {target_url}"
                )));
            }
            if resp.status().is_success()
                && let Ok(bytes) = resp.bytes().await
                && !bytes.is_empty()
                && bytes.len() <= MAX_REMOTE_THUMBNAIL_BYTES
            {
                raw_img = Some(bytes.to_vec());
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(250 * (attempt + 1))).await;
    }

    let img_bytes = raw_img.ok_or_else(|| {
        CatalogError::NotFound(format!("拉取远端缩略预览图失败或超时: {target_url}"))
    })?;

    let staging_dir = storage.root().join("staging");
    fs::create_dir_all(&staging_dir)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建快视图 staging 目录失败: {e}")))?;

    let token = Uuid::new_v4();
    let src_tmp = staging_dir.join(format!("ql_remote_{token}.{ext_hint}"));
    let georef_tmp = staging_dir.join(format!("ql_georef_{token}.tif"));

    fs::write(&src_tmp, &img_bytes)
        .await
        .map_err(|e| CatalogError::Internal(format!("写入临时远端缩略图失败: {e}")))?;

    let footprint_geojson = item.footprint_geojson.clone();
    let proj_epsg = item
        .properties
        .get("proj:epsg")
        .and_then(|v| v.as_i64())
        .filter(|&code| code > 0 && code <= 65535)
        .map(|code| code as u32);

    let src_for_worker = src_tmp.clone();
    let georef_for_worker = georef_tmp.clone();
    let webp_res = tokio::task::spawn_blocking(move || {
        georef_and_warp_thumbnail_to_webp(
            &src_for_worker,
            &georef_for_worker,
            &footprint_geojson,
            bbox,
            proj_epsg,
        )
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("远端缩略图重投影线程异常退出: {e}")))?;

    let _ = fs::remove_file(&src_tmp).await;
    let _ = fs::remove_file(&georef_tmp).await;
    let webp_bytes = webp_res?;

    let date_prefix = item.acquisition_time.format("%Y/%m").to_string();
    let ql_rel = format!("quicklooks/{date_prefix}/{}.webp", item.id);
    let (ql_href, ql_size, ql_sha256) = storage.write_managed_bytes(&ql_rel, &webp_bytes).await?;

    let ql_asset = ImageryAsset {
        asset_id: Uuid::new_v4(),
        item_id: item.id,
        item_acq_time: item.acquisition_time,
        asset_key: "quicklook".into(),
        asset_role: "overview".into(),
        storage_backend: storage.active_backend_kind(),
        href: ql_href,
        mime_type: "image/webp".into(),
        file_size_bytes: Some(ql_size as i64),
        checksum_sha256: Some(ql_sha256),
        raster_meta: None,
        extra_metadata: json!({
            "bbox": bbox,
            "cached_from_remote": target_url,
        }),
    };
    let _ = repo
        .save_cached_quicklook_asset(item.id, item.acquisition_time, &ql_asset)
        .await;

    Ok(webp_bytes)
}

fn georef_and_warp_thumbnail_to_webp(
    src_img_path: &Path,
    georef_tif_path: &Path,
    footprint_geojson: &serde_json::Value,
    wgs84_bbox: [f64; 4],
    proj_epsg: Option<u32>,
) -> Result<Vec<u8>, CatalogError> {
    let src_ds = Dataset::open(src_img_path)
        .map_err(|e| CatalogError::InvalidInput(format!("解码远端缩略图失败: {e}")))?;
    let (w, h) = src_ds.raster_size();
    let bands = src_ds.raster_count();
    if w == 0 || h == 0 || bands == 0 {
        return Err(CatalogError::InvalidInput(
            "远端缩略图宽高或波段为 0".into(),
        ));
    }

    // 优先在原生投影坐标系（如 Sentinel-2 UTM 分带 EPSG:32649/32650）下定界，使重投影至 WGS84 后四角旋转与景框严丝合缝
    let (target_srs, gt) =
        resolve_thumbnail_srs_and_gt(w, h, footprint_geojson, wgs84_bbox, proj_epsg)?;
    let wkt = target_srs
        .to_wkt()
        .map_err(|e| CatalogError::Internal(format!("导出缩略图 CRS WKT 失败: {e}")))?;

    let read_u8 = |b_idx: usize| -> Result<Vec<u8>, CatalogError> {
        let b = src_ds
            .rasterband(b_idx)
            .map_err(|e| CatalogError::Internal(format!("读取缩略图波段 {b_idx} 失败: {e}")))?;
        let buf = b
            .read_as::<u8>((0, 0), (w, h), (w, h), None)
            .map_err(|e| CatalogError::Internal(format!("读取缩略图像素失败: {e}")))?;
        Ok(buf.data().to_vec())
    };

    let (r, g, b, alpha) = if bands >= 4 {
        let r = read_u8(1)?;
        let g = read_u8(2)?;
        let b = read_u8(3)?;
        let raw_a = read_u8(4)?;
        // 部分 STAC rendered_preview PNG 虽带 Alpha 通道，但刈幅外无效区仍填为不透明纯黑 (0,0,0,255)
        let alpha: Vec<u8> = (0..r.len())
            .map(|i| {
                if raw_a[i] == 0 || (r[i] <= 4 && g[i] <= 4 && b[i] <= 4) {
                    0
                } else {
                    raw_a[i]
                }
            })
            .collect();
        (r, g, b, alpha)
    } else if bands >= 3 {
        let r = read_u8(1)?;
        let g = read_u8(2)?;
        let b = read_u8(3)?;
        // 将半景刈幅外的纯黑/JPEG 近黑背景像元置为透明
        let alpha: Vec<u8> = (0..r.len())
            .map(|i| {
                if r[i] <= 4 && g[i] <= 4 && b[i] <= 4 {
                    0
                } else {
                    255
                }
            })
            .collect();
        (r, g, b, alpha)
    } else {
        let gray = read_u8(1)?;
        let alpha: Vec<u8> = gray.iter().map(|&v| if v == 0 { 0 } else { 255 }).collect();
        (gray.clone(), gray.clone(), gray, alpha)
    };

    let drv = DriverManager::get_driver_by_name("GTiff")
        .map_err(|e| CatalogError::Internal(format!("获取 GTiff 驱动失败: {e}")))?;
    let mut out_ds = drv
        .create_with_band_type::<u8, _>(georef_tif_path, w, h, 4)
        .map_err(|e| CatalogError::Internal(format!("创建配准缩略图 GeoTIFF 失败: {e}")))?;
    out_ds
        .set_geo_transform(&gt)
        .map_err(|e| CatalogError::Internal(format!("写入缩略图 GeoTransform 失败: {e}")))?;
    out_ds
        .set_projection(&wkt)
        .map_err(|e| CatalogError::Internal(format!("写入缩略图 CRS 失败: {e}")))?;

    for (idx, channel) in [r, g, b, alpha].into_iter().enumerate() {
        let mut band = out_ds
            .rasterband(idx + 1)
            .map_err(|e| CatalogError::Internal(format!("获取配准波段失败: {e}")))?;
        let mut buf = gdal::raster::Buffer::new((w, h), channel);
        band.write((0, 0), (w, h), &mut buf)
            .map_err(|e| CatalogError::Internal(format!("写入配准缩略图波段失败: {e}")))?;
    }
    out_ds
        .flush_cache()
        .map_err(|e| CatalogError::Internal(format!("刷盘配准缩略图失败: {e}")))?;
    drop(out_ds);

    let span_lon = (wgs84_bbox[2] - wgs84_bbox[0]).abs().max(1e-6);
    let span_lat = (wgs84_bbox[3] - wgs84_bbox[1]).abs().max(1e-6);
    let max_side = 512.0_f64;
    let (ql_w, ql_h) = if span_lon >= span_lat {
        let ow = max_side as u32;
        let oh = ((max_side * (span_lat / span_lon)).round() as u32).clamp(32, 512);
        (ow, oh)
    } else {
        let oh = max_side as u32;
        let ow = ((max_side * (span_lon / span_lat)).round() as u32).clamp(32, 512);
        (ow, oh)
    };

    render_window_in_process(
        georef_tif_path.to_path_buf(),
        "EPSG:4326",
        wgs84_bbox,
        ql_w,
        ql_h,
        OutputTileFormat::Webp,
    )
}

fn resolve_thumbnail_srs_and_gt(
    w: usize,
    h: usize,
    footprint_geojson: &serde_json::Value,
    wgs84_bbox: [f64; 4],
    proj_epsg: Option<u32>,
) -> Result<(SpatialRef, GeoTransform), CatalogError> {
    if let Some(epsg) = proj_epsg
        && epsg != 4326
        && let Ok(mut native_srs) = SpatialRef::from_epsg(epsg)
        && let Ok(mut wgs84) = SpatialRef::from_epsg(4326)
    {
        native_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        wgs84.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        if let Ok(ct) = CoordTransform::new(&wgs84, &native_srs) {
            let mut xs = Vec::new();
            let mut ys = Vec::new();
            collect_geojson_lon_lat(footprint_geojson, &mut xs, &mut ys);
            if xs.len() >= 4 {
                let mut zs = vec![0.0; xs.len()];
                if ct.transform_coords(&mut xs, &mut ys, &mut zs).is_ok() {
                    let min_x = xs.iter().copied().fold(f64::INFINITY, f64::min);
                    let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    let min_y = ys.iter().copied().fold(f64::INFINITY, f64::min);
                    let max_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    if min_x.is_finite()
                        && max_x.is_finite()
                        && min_y.is_finite()
                        && max_y.is_finite()
                        && max_x > min_x
                        && max_y > min_y
                    {
                        let gt = [
                            min_x,
                            (max_x - min_x) / (w as f64),
                            0.0,
                            max_y,
                            0.0,
                            -(max_y - min_y) / (h as f64),
                        ];
                        return Ok((native_srs, gt));
                    }
                }
            }
        }
    }

    let mut wgs84 = SpatialRef::from_epsg(4326)
        .map_err(|e| CatalogError::Internal(format!("初始化 EPSG:4326 失败: {e}")))?;
    wgs84.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let [west, south, east, north] = wgs84_bbox;
    let gt = [
        west,
        (east - west) / (w as f64),
        0.0,
        north,
        0.0,
        -(north - south) / (h as f64),
    ];
    Ok((wgs84, gt))
}

fn collect_geojson_lon_lat(val: &serde_json::Value, xs: &mut Vec<f64>, ys: &mut Vec<f64>) {
    if let Some(coords) = val.get("coordinates") {
        collect_coord_arrays(coords, xs, ys);
    } else {
        collect_coord_arrays(val, xs, ys);
    }
}

fn collect_coord_arrays(val: &serde_json::Value, xs: &mut Vec<f64>, ys: &mut Vec<f64>) {
    let Some(arr) = val.as_array() else {
        return;
    };
    if arr.len() >= 2
        && let (Some(lon), Some(lat)) = (arr[0].as_f64(), arr[1].as_f64())
    {
        xs.push(lon);
        ys.push(lat);
        return;
    }
    for child in arr {
        collect_coord_arrays(child, xs, ys);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn mock_remote_asset(key: &str, href: &str) -> ImageryAsset {
        ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id: Uuid::new_v4(),
            item_acq_time: Utc.with_ymd_and_hms(2026, 11, 29, 3, 18, 0).unwrap(),
            asset_key: key.into(),
            asset_role: "data".into(),
            storage_backend: StorageBackendKind::OssPublic,
            href: href.into(),
            mime_type: "image/tiff; application=geotiff; profile=cloud-optimized".into(),
            file_size_bytes: None,
            checksum_sha256: None,
            raster_meta: None,
            extra_metadata: json!({}),
        }
    }

    #[test]
    fn selects_4band_multispectral_plan_and_blocks_loopback_by_default() {
        let assets = vec![
            mock_remote_asset(
                "visual",
                "https://sentinel-cogs.s3.us-west-2.amazonaws.com/TCI.tif",
            ),
            mock_remote_asset("red", "s3://sentinel-cogs/49/S/GU/B04.tif"),
            mock_remote_asset(
                "green",
                "https://sentinel-cogs.s3.us-west-2.amazonaws.com/B03.tif",
            ),
            mock_remote_asset(
                "blue",
                "https://sentinel-cogs.s3.us-west-2.amazonaws.com/B02.tif",
            ),
            mock_remote_asset(
                "nir",
                "https://sentinel-cogs.s3.us-west-2.amazonaws.com/B08.tif",
            ),
        ];

        let plan = build_remote_pull_plan(&assets, true, false).unwrap();
        match plan {
            RemotePullPlan::Multispectral(bands) => {
                assert_eq!(bands.len(), 4);
                assert!(
                    bands[0]
                        .https_url
                        .starts_with("https://sentinel-cogs.s3.us-west-2.amazonaws.com/")
                );
            }
            _ => panic!("expected 4-band multispectral plan"),
        }

        // 默认拒绝非测试回环地址防 SSRF
        let loopback_err =
            normalize_and_validate_remote_asset_url("http://127.0.0.1:8080/a.tif", false);
        assert!(loopback_err.is_err());
    }
}
