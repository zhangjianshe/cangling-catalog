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
        Arc, LazyLock,
        atomic::{AtomicI64, AtomicU8, AtomicU64, Ordering},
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
    raster::{ColorInterpretation, GdalDataType, RasterCreationOptions, ResampleAlg},
    spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{
    fs,
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::{Mutex, Notify, oneshot},
};
use uuid::Uuid;

use crate::{LocalRasterIngestOptions, stac_sync::validate_stac_search_url};

const RANGE_SLICE_BYTES: u64 = 131_072; // 128 KiB 单次 Range 请求上限
const MAX_CROP_SIDE_PX: usize = 4096;
const MAX_FULL_SCENE_SIDE_PX: usize = 3072;

pub const DEFAULT_REMOTE_PULL_CONCURRENCY: usize = 2;
pub const MIN_REMOTE_PULL_CONCURRENCY: usize = 1;
pub const MAX_REMOTE_PULL_CONCURRENCY: usize = 32;
pub const DEFAULT_REMOTE_PULL_MAX_RESUMES: i64 = 3;
pub const MAX_REMOTE_PULL_MAX_RESUMES: i64 = 10;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct RemotePullRuntimeStats {
    pub max_concurrency: usize,
    pub active_running: usize,
    pub waiting_queued: usize,
    pub max_auto_resumes: i64,
}

#[derive(Debug)]
struct DynamicLimiterState {
    active: usize,
    limit: usize,
    waiting: usize,
}

struct DynamicConcurrencyLimiter {
    state: std::sync::Mutex<DynamicLimiterState>,
    notify: Notify,
}

struct WaiterDropGuard<'a>(&'a DynamicConcurrencyLimiter, bool);

impl Drop for WaiterDropGuard<'_> {
    fn drop(&mut self) {
        if self.1 {
            let wake_next = if let Ok(mut guard) = self.0.state.lock() {
                guard.waiting = guard.waiting.saturating_sub(1);
                guard.active < guard.limit && guard.waiting > 0
            } else {
                false
            };
            if wake_next {
                self.0.notify.notify_one();
            }
        }
    }
}

struct DynamicConcurrencyPermit<'a>(&'a DynamicConcurrencyLimiter);

impl Drop for DynamicConcurrencyPermit<'_> {
    fn drop(&mut self) {
        let should_wake = if let Ok(mut guard) = self.0.state.lock() {
            guard.active = guard.active.saturating_sub(1);
            guard.active < guard.limit && guard.waiting > 0
        } else {
            true
        };
        if should_wake {
            self.0.notify.notify_one();
        }
    }
}

impl DynamicConcurrencyLimiter {
    fn new(initial_limit: usize) -> Self {
        Self {
            state: std::sync::Mutex::new(DynamicLimiterState {
                active: 0,
                limit: initial_limit.clamp(MIN_REMOTE_PULL_CONCURRENCY, MAX_REMOTE_PULL_CONCURRENCY),
                waiting: 0,
            }),
            notify: Notify::new(),
        }
    }

    async fn acquire(&self) -> DynamicConcurrencyPermit<'_> {
        let mut wait_guard = WaiterDropGuard(self, false);
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();

            {
                let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if guard.active < guard.limit {
                    if wait_guard.1 {
                        guard.waiting = guard.waiting.saturating_sub(1);
                        wait_guard.1 = false;
                    }
                    guard.active += 1;
                    return DynamicConcurrencyPermit(self);
                }
                if !wait_guard.1 {
                    guard.waiting += 1;
                    wait_guard.1 = true;
                }
            }

            notified.await;
        }
    }

    fn set_limit(&self, next_limit: usize) -> usize {
        let clamped = next_limit.clamp(MIN_REMOTE_PULL_CONCURRENCY, MAX_REMOTE_PULL_CONCURRENCY);
        let wake_waiters = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.limit = clamped;
            guard.active < guard.limit && guard.waiting > 0
        };
        if wake_waiters {
            self.notify.notify_waiters();
        }
        clamped
    }

    fn snapshot(&self) -> (usize, usize, usize) {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (guard.limit, guard.active, guard.waiting)
    }
}

/// 全局可热调并发整景/区域远程拉取限流器（默认同时执行 2 个大体积栅格拉取与 COG 转码，超出任务自动排队等待，支持通过系统参数实时调整）
static REMOTE_PULL_SLOTS: LazyLock<DynamicConcurrencyLimiter> =
    LazyLock::new(|| DynamicConcurrencyLimiter::new(DEFAULT_REMOTE_PULL_CONCURRENCY));
static REMOTE_PULL_MAX_RESUMES_CFG: AtomicI64 = AtomicI64::new(DEFAULT_REMOTE_PULL_MAX_RESUMES);

/// 动态热更新外部远程拉取并发槽位上限（`1..=32`）与单任务自动恢复上限（`0..=10`）。
pub fn set_remote_pull_runtime_limits(max_concurrency: usize, max_auto_resumes: i64) {
    REMOTE_PULL_SLOTS.set_limit(max_concurrency);
    REMOTE_PULL_MAX_RESUMES_CFG.store(
        max_auto_resumes.clamp(0, MAX_REMOTE_PULL_MAX_RESUMES),
        Ordering::Relaxed,
    );
}

/// 查询当前外部远程拉取运行时并发槽位与排队统计。
pub fn remote_pull_runtime_stats() -> RemotePullRuntimeStats {
    let (max_concurrency, active_running, waiting_queued) = REMOTE_PULL_SLOTS.snapshot();
    RemotePullRuntimeStats {
        max_concurrency,
        active_running,
        waiting_queued,
        max_auto_resumes: REMOTE_PULL_MAX_RESUMES_CFG.load(Ordering::Relaxed),
    }
}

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
    } else if let Some(rest) = trimmed.strip_prefix("s3://capella-open-data/") {
        format!("https://capella-open-data.s3.us-west-2.amazonaws.com/{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("https://capella-open-data.s3.amazonaws.com/") {
        format!("https://capella-open-data.s3.us-west-2.amazonaws.com/{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("s3://umbra-open-data-catalog/") {
        format!("https://umbra-open-data-catalog.s3.us-west-2.amazonaws.com/{rest}")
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

    // 回退查找单文件 GeoTIFF / COG（如 visual / true_color / SAR vv / hh / vh / Capella GEC）
    let single_priority = [
        "visual",
        "true_color",
        "vv",
        "hh",
        "vh",
        "hv",
        "GEC",
        "analytic",
        "data",
        "red",
        "B04",
    ];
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

/// 从远端资产中定位 Sentinel-2 L2A 场景分类波段（SCL），用于生成像素级云/云阴影掩膜。
/// 优先使用显式 `scl` 资产；历史同步条目未收录 `scl` 时，按 Sentinel-2 COG 桶的同目录命名约定从红光波段推导 `SCL.tif`。
pub fn find_scl_source(
    assets: &[ImageryAsset],
    allow_loopback_for_test: bool,
) -> Option<SelectedBandSource> {
    let remote = |a: &&ImageryAsset| !a.storage_backend.is_managed();
    if let Some(a) = assets
        .iter()
        .filter(remote)
        .find(|a| a.asset_key.eq_ignore_ascii_case("scl"))
        && let Ok(https_url) =
            normalize_and_validate_remote_asset_url(&a.href, allow_loopback_for_test)
    {
        return Some(SelectedBandSource {
            asset_key: a.asset_key.clone(),
            description: "Scene Classification (SCL)".into(),
            https_url,
        });
    }
    let red = assets.iter().filter(remote).find(|a| {
        a.asset_key.eq_ignore_ascii_case("red") || a.asset_key.eq_ignore_ascii_case("B04")
    })?;
    let href = red.href.trim();
    let is_s2_cog = href.contains("sentinel-cogs") && href.contains("sentinel-s2-l2a-cogs");
    if !is_s2_cog {
        return None;
    }
    let (dir, file) = href.rsplit_once('/')?;
    if !file.to_ascii_uppercase().starts_with("B04") {
        return None;
    }
    let derived = format!("{dir}/SCL.tif");
    let https_url =
        normalize_and_validate_remote_asset_url(&derived, allow_loopback_for_test).ok()?;
    Some(SelectedBandSource {
        asset_key: "scl".into(),
        description: "Scene Classification (SCL)".into(),
        https_url,
    })
}

/// Sentinel-2 SCL 中需要掩掉的类别：0 无数据、1 饱和/坏像元、3 云阴影、8 中概率云、9 高概率云、10 薄卷云。
pub fn is_scl_masked_class(v: u8) -> bool {
    matches!(v, 0 | 1 | 3 | 8 | 9 | 10)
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

    // 幂等保护：若该景当前已有排队或进行中的 REMOTE_PULL 任务，直接复用现有任务，避免重复下载
    if let Some(existing) = repo.find_active_remote_pull_job(item.id).await? {
        return Ok(existing);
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
    let scl_source = if matches!(plan, RemotePullPlan::Multispectral(_)) {
        find_scl_source(&assets, allow_loopback_for_test)
    } else {
        None
    };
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

    let initial_bands_total = match &plan {
        RemotePullPlan::Multispectral(b) => b.len(),
        RemotePullPlan::SingleAsset(_) => 1,
    };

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
        review_context: json!({
            "progress_pct": 1,
            "progress_stage": "准备连接远端卫星数据源",
            "bands_done": 0,
            "bands_total": initial_bands_total,
            "is_cropped": req.crop_bbox.is_some(),
            // 记录原始拉取参数，服务重启后据此自动恢复任务
            "pull_request": serde_json::to_value(&req).unwrap_or(serde_json::Value::Null),
        }),
        lease_expires_at: None,
        created_at: now,
        updated_at: now,
    };

    repo.create_ingest_job(&job).await?;

    let job_for_ret = job.clone();
    spawn_remote_pull_pipeline(repo, storage, job_id, item, plan, scl_source, req.crop_bbox);

    Ok(job_for_ret)
}

/// 后台执行拉取流水线；运行期间每 20 秒刷新任务心跳（`updated_at`），
/// 供服务重启或多实例部署时区分“仍在运行”与“已孤立”的任务。
fn spawn_remote_pull_pipeline(
    repo: CatalogRepository,
    storage: PosixStorage,
    job_id: Uuid,
    item: ImageryItem,
    plan: RemotePullPlan,
    scl_source: Option<SelectedBandSource>,
    crop_bbox: Option<[f64; 4]>,
) {
    tokio::spawn(async move {
        let repo_hb = repo.clone();
        let heartbeat = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(REMOTE_PULL_HEARTBEAT);
            loop {
                ticker.tick().await;
                let _ = repo_hb.touch_ingest_job(job_id).await;
            }
        });
        let _permit = REMOTE_PULL_SLOTS.acquire().await;
        let res =
            run_remote_pull_pipeline(&repo, &storage, job_id, &item, plan, scl_source, crop_bbox)
                .await;
        heartbeat.abort();
        if let Err(err) = res {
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
}

/// 任务心跳间隔
pub const REMOTE_PULL_HEARTBEAT: Duration = Duration::from_secs(20);
/// 单个拉取任务因服务重启而自动恢复的最大次数
pub const REMOTE_PULL_MAX_RESUMES: i64 = 3;

/// 孤立任务的处理结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeOutcome {
    /// 已重新开始拉取（第 n 次恢复）
    Restarted(i64),
    /// 原图其实已入库（中断发生在升级条目之后、写完成状态之前），直接标记完成
    AlreadyCompleted,
    /// 无法恢复，已标记失败
    Failed(String),
}

/// 恢复一个因服务重启而中断的 `REMOTE_PULL` 任务：按任务记录的原始参数从头重新拉取。
/// 调用方须先通过 `claim_stale_ingest_jobs` 原子认领任务，避免多实例重复恢复。
pub async fn resume_remote_pull_job(
    repo: CatalogRepository,
    storage: PosixStorage,
    job: IngestJob,
    allow_loopback_for_test: bool,
) -> Result<ResumeOutcome, CatalogError> {
    let job_id = job.job_id;
    let fail = |msg: String| {
        let repo = repo.clone();
        async move {
            repo.update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                .await?;
            Ok::<_, CatalogError>(ResumeOutcome::Failed(msg))
        }
    };

    let ctx = &job.review_context;
    let resume_count = ctx
        .get("resume_count")
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
        + 1;
    let max_resumes = REMOTE_PULL_MAX_RESUMES_CFG
        .load(Ordering::Relaxed)
        .clamp(0, MAX_REMOTE_PULL_MAX_RESUMES);
    if resume_count > max_resumes {
        return fail(format!(
            "服务多次重启导致拉取中断（已达自动恢复上限 {max_resumes} 次），请重新发起拉取"
        ))
        .await;
    }

    let Some(item_id) = job.target_item_id else {
        return fail("服务重启导致拉取中断，且任务未关联影像条目".into()).await;
    };
    let Some(item) = repo.get_item(&item_id.to_string()).await? else {
        return fail("服务重启导致拉取中断，且目标影像条目已不存在".into()).await;
    };
    if item.availability_status == AvailabilityStatus::LocalArchive {
        repo.update_ingest_job_progress(
            job_id,
            job.received_bytes.max(1),
            None,
            &json!({ "progress_pct": 100, "progress_stage": "已完成入库归档" }),
        )
        .await?;
        repo.update_ingest_job_status(job_id, IngestJobStatus::Completed, Some(item.id), None)
            .await?;
        return Ok(ResumeOutcome::AlreadyCompleted);
    }

    let req: RemotePullRequest = match ctx.get("pull_request") {
        Some(v) if !v.is_null() => match serde_json::from_value(v.clone()) {
            Ok(r) => r,
            Err(e) => {
                return fail(format!("服务重启导致拉取中断，原始拉取参数无法解析: {e}")).await;
            }
        },
        // 旧版任务未记录参数：整景拉取可按默认参数恢复，区域裁切无法还原裁切范围
        _ if job.file_name.contains("整景拉取") => RemotePullRequest {
            crop_bbox: None,
            prefer_multispectral: true,
        },
        _ => {
            return fail(
                "服务重启导致拉取中断；该任务创建于旧版本，未记录裁切范围，无法自动恢复，请在影像详情中重新发起拉取"
                    .into(),
            )
            .await;
        }
    };

    let assets = repo.list_assets(item.id).await?;
    let plan =
        match build_remote_pull_plan(&assets, req.prefer_multispectral, allow_loopback_for_test) {
            Ok(p) => p,
            Err(e) => return fail(format!("服务重启后恢复拉取失败: {e}")).await,
        };
    let scl_source = if matches!(plan, RemotePullPlan::Multispectral(_)) {
        find_scl_source(&assets, allow_loopback_for_test)
    } else {
        None
    };
    let bands_total = match &plan {
        RemotePullPlan::Multispectral(b) => b.len(),
        RemotePullPlan::SingleAsset(_) => 1,
    };

    repo.update_ingest_job_progress(
        job_id,
        0,
        None,
        &json!({
            "progress_pct": 1,
            "progress_stage": format!("服务重启后自动恢复，重新拉取（第 {resume_count} 次）"),
            "bands_done": 0,
            "bands_total": bands_total,
            "resume_count": resume_count,
            "pull_request": serde_json::to_value(&req).unwrap_or(serde_json::Value::Null),
        }),
    )
    .await?;
    repo.update_ingest_job_status(job_id, IngestJobStatus::Uploading, Some(item.id), None)
        .await?;

    spawn_remote_pull_pipeline(repo, storage, job_id, item, plan, scl_source, req.crop_bbox);
    Ok(ResumeOutcome::Restarted(resume_count))
}

struct PullProgressTracker {
    progress_pct: AtomicU8,
    bands_done: AtomicU8,
    bands_total: AtomicU8,
    /// 当前波段区间上限百分比（用于在单次概览读取期间按字节比例平滑插值，避免越界）
    band_cap_pct: AtomicU8,
    /// 像素窗口占源栅格的比例（百万分比 1..=1_000_000；0 表示尚未完成头部空间窗口解析）
    window_ratio_ppm: AtomicU64,
    /// 下载阶段已完成的工作量比例（百万分比 0..=1_000_000）
    dl_work_ppm: AtomicU64,
    stage: std::sync::Mutex<String>,
}

impl PullProgressTracker {
    fn new(initial_bands: u8) -> Self {
        Self {
            progress_pct: AtomicU8::new(2),
            bands_done: AtomicU8::new(0),
            bands_total: AtomicU8::new(initial_bands.max(1)),
            band_cap_pct: AtomicU8::new(84),
            window_ratio_ppm: AtomicU64::new(0),
            dl_work_ppm: AtomicU64::new(0),
            stage: std::sync::Mutex::new("正在连接远端数据源".to_string()),
        }
    }

    fn set_stage(&self, pct: u8, cap_pct: u8, msg: impl Into<String>) {
        self.progress_pct.store(pct.min(99), Ordering::Relaxed);
        self.band_cap_pct.store(cap_pct.min(99), Ordering::Relaxed);
        if let Ok(mut g) = self.stage.lock() {
            *g = msg.into();
        }
    }

    fn stage_snapshot(&self) -> String {
        self.stage
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "正在下载远端影像".to_string())
    }
}

async fn run_remote_pull_pipeline(
    repo: &CatalogRepository,
    storage: &PosixStorage,
    job_id: Uuid,
    original_item: &ImageryItem,
    plan: RemotePullPlan,
    scl_source: Option<SelectedBandSource>,
    crop_bbox: Option<[f64; 4]>,
) -> Result<(), CatalogError> {
    let sources: Vec<SelectedBandSource> = match plan {
        RemotePullPlan::Multispectral(b) => b,
        RemotePullPlan::SingleAsset(s) => vec![s],
    };

    let mut route_map = HashMap::new();
    for (idx, src) in sources.iter().enumerate() {
        let signed = maybe_sign_planetary_computer_url(&src.https_url).await;
        route_map.insert(format!("/b{idx}.tif"), signed);
    }
    if let Some(ref scl) = scl_source {
        let signed_scl = maybe_sign_planetary_computer_url(&scl.https_url).await;
        route_map.insert("/scl.tif".into(), signed_scl);
    }
    let total_route_files = route_map.len().max(1);

    let downloaded_bytes = Arc::new(AtomicU64::new(0));
    let tracker = Arc::new(PullProgressTracker::new(sources.len() as u8));
    let proxy = LocalRangeProxy::start(route_map, downloaded_bytes.clone()).await?;
    let proxy_size_cache = proxy.size_cache.clone();

    // 后台进度同步协程：每 600ms 将已下载字节数、预估总字节数、波段进度与百分比同步至 ingest_jobs
    let repo_progress = repo.clone();
    let bytes_progress = downloaded_bytes.clone();
    let tracker_bg = tracker.clone();
    let progress_handle = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(600));
        let mut peak_pct: u8 = 2;
        loop {
            ticker.tick().await;
            let cur_u64 = bytes_progress.load(Ordering::Relaxed);
            let cur = cur_u64 as i64;
            let ratio_ppm = tracker_bg.window_ratio_ppm.load(Ordering::Relaxed);
            let work_ppm = tracker_bg.dl_work_ppm.load(Ordering::Relaxed);

            let (probed_cnt, probed_sum) = {
                let guard = proxy_size_cache.lock().await;
                (guard.len(), guard.values().copied().sum::<u64>())
            };

            let est_bytes: Option<i64> = if probed_cnt > 0 && ratio_ppm > 0 {
                let scaled_full =
                    (probed_sum as f64) * (total_route_files as f64) / (probed_cnt as f64);
                let ratio = (ratio_ppm as f64) / 1_000_000.0;
                let header_overhead = if ratio < 0.98 {
                    (total_route_files as f64) * 163_840.0
                } else {
                    0.0
                };
                let geom_est = scaled_full * ratio + header_overhead;
                let blended = if work_ppm >= 100_000 && cur_u64 > 65_536 {
                    let frac = ((work_ppm as f64) / 1_000_000.0).clamp(0.10, 1.0);
                    let empirical = (cur_u64 as f64) / frac;
                    let w = ((frac - 0.10) / 0.40).clamp(0.0, 1.0);
                    geom_est * (1.0 - w) + empirical * w
                } else {
                    geom_est
                };
                Some((blended.round() as i64).max(cur))
            } else if work_ppm >= 100_000 && cur_u64 > 65_536 {
                let frac = ((work_ppm as f64) / 1_000_000.0).clamp(0.10, 1.0);
                Some((((cur_u64 as f64) / frac).round() as i64).max(cur))
            } else {
                None
            };

            let mut pct = tracker_bg.progress_pct.load(Ordering::Relaxed);
            let cap = tracker_bg.band_cap_pct.load(Ordering::Relaxed);
            if let Some(exp) = est_bytes
                && exp > 0
            {
                let byte_pct =
                    (4.0 + 80.0 * ((cur as f64) / (exp as f64)).clamp(0.0, 1.0)).round() as u8;
                if byte_pct > pct && byte_pct <= cap {
                    pct = byte_pct;
                }
            }
            if pct > peak_pct {
                peak_pct = pct;
            }
            let patch = json!({
                "progress_pct": peak_pct,
                "progress_stage": tracker_bg.stage_snapshot(),
                "bands_done": tracker_bg.bands_done.load(Ordering::Relaxed),
                "bands_total": tracker_bg.bands_total.load(Ordering::Relaxed),
            });
            let _ = repo_progress
                .update_ingest_job_progress(job_id, cur, est_bytes, &patch)
                .await;
        }
    });

    let staging_dir = storage.root().join("staging");
    fs::create_dir_all(&staging_dir)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建 staging 目录失败: {e}")))?;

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

    let scl_vsi = scl_source
        .as_ref()
        .map(|_| format!("/vsicurl/http://127.0.0.1:{}/scl.tif", proxy.port));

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

    let gf_settings = crate::gf_preproc::GfPreprocSettings::from_env();
    if gf_settings.bin_path.is_file() {
        let staged_scene_dir = staging_dir.join(format!("remote_pull_scene_{job_id}"));
        fs::create_dir_all(&staged_scene_dir)
            .await
            .map_err(|e| CatalogError::Internal(format!("创建远程拉取分波段暂存目录失败: {e}")))?;

        let scene_dir_for_worker = staged_scene_dir.clone();
        let vsi_for_worker = vsi_entries.clone();
        let scl_for_worker = scl_vsi.clone();
        let tracker_worker = tracker.clone();
        let item_for_manifest = original_item.clone();
        let pull_stage_res = tokio::task::spawn_blocking(move || {
            pull_remote_bands_to_scene_dir(
                &vsi_for_worker,
                scl_for_worker.as_deref(),
                crop_bbox,
                &item_for_manifest,
                &scene_dir_for_worker,
                &tracker_worker,
            )
        })
        .await
        .map_err(|e| CatalogError::Internal(format!("GDAL 远程分波段拉取工作线程异常退出: {e}")))?;

        progress_handle.abort();
        proxy.shutdown();

        if let Err(e) = pull_stage_res {
            let _ = fs::remove_dir_all(&staged_scene_dir).await;
            return Err(e);
        }

        let final_pulled = downloaded_bytes.load(Ordering::Relaxed) as i64;
        let total_bands_done = tracker.bands_total.load(Ordering::Relaxed);

        // 将暂存目录打包为无重压缩 .zip 归档至受管存储（同时满足本地 POSIX、S3 归档与跨主机 GPU Worker 物化）
        let staged_zip_path = staging_dir.join(format!("remote_pull_raw_{job_id}.zip"));
        let dir_for_zip = staged_scene_dir.clone();
        let zip_out = staged_zip_path.clone();
        tokio::task::spawn_blocking(move || pack_scene_dir_to_stored_zip(&dir_for_zip, &zip_out))
            .await
            .map_err(|e| CatalogError::Internal(format!("打包远程拉取原包线程异常退出: {e}")))??;

        let raw_rel = format!(
            "raw/{date_prefix}/{}_{}_scene.zip",
            original_item.id, safe_stem
        );
        let (raw_href, raw_size, raw_sha256) = storage
            .promote_local_file_to_managed(&staged_zip_path, &raw_rel, "application/zip")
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
        let ingest_opts = LocalRasterIngestOptions {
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
        };

        if gf_settings.mode == crate::gf_preproc::GfDispatchMode::Worker {
            let queue_bytes = (raw_size as i64).max(final_pulled).max(1);
            let queue_patch = json!({
                "data_queue": true,
                "gf_queue": true,
                "gf_input_path": staged_scene_dir.to_string_lossy(),
                "staged_cleanup_dir": staged_scene_dir.to_string_lossy(),
                "upgrade_existing_item_id": original_item.id.to_string(),
                "raw_href": raw_href,
                "raw_size_bytes": raw_size,
                "raw_sha256": raw_sha256,
                "ingest_opts": ingest_opts,
                "bands_done": total_bands_done,
                "bands_total": total_bands_done,
                "progress_pct": 76,
                "progress_stage": "远端波段下载完成，已移交 cangling-data 流水线队列等待工作终端处理",
            });
            let _ = repo
                .update_ingest_job_progress(job_id, queue_bytes, Some(queue_bytes), &queue_patch)
                .await;
            repo.update_ingest_job_status(
                job_id,
                IngestJobStatus::Pending,
                Some(original_item.id),
                None,
            )
            .await?;
            return Ok(());
        }

        let _ = repo
            .update_ingest_job_progress(
                job_id,
                final_pulled.max(1),
                Some(final_pulled.max(1)),
                &json!({
                    "progress_pct": 78,
                    "progress_stage": "远端波段下载完成，正在调用 cangling-data 执行去薄雾、去云掩膜与标准 COG 封装",
                    "bands_done": total_bands_done,
                    "bands_total": total_bands_done,
                }),
            )
            .await;
        repo.update_ingest_job_status(
            job_id,
            IngestJobStatus::Normalizing,
            Some(original_item.id),
            None,
        )
        .await?;

        let bundle_res = crate::gf_preproc::run_local_gf_preproc_and_archive(
            Some(repo),
            storage,
            Some(job_id),
            &staged_scene_dir,
            &raw_href,
            raw_size,
            &raw_sha256,
            &format!("{safe_stem}.tif"),
            ingest_opts,
        )
        .await;
        let _ = fs::remove_dir_all(&staged_scene_dir).await;
        let bundle = bundle_res?;

        repo.upgrade_item_with_local_archive(
            original_item.id,
            original_item.acquisition_time,
            &bundle.item,
            &bundle.assets,
        )
        .await?;

        let final_bytes = (raw_size as i64).max(final_pulled);
        let _ = repo
            .update_ingest_job_progress(
                job_id,
                final_bytes,
                Some(final_bytes),
                &json!({
                    "progress_pct": 100,
                    "progress_stage": "已完成入库归档",
                }),
            )
            .await;
        repo.update_ingest_job_status(
            job_id,
            IngestJobStatus::Completed,
            Some(original_item.id),
            None,
        )
        .await?;
        return Ok(());
    }

    let assembled_path = staging_dir.join(format!("remote_pull_{job_id}.tif"));
    let assembled_for_worker = assembled_path.clone();
    let tracker_worker = tracker.clone();
    let pull_res = tokio::task::spawn_blocking(move || {
        pull_and_assemble_via_gdal(
            &vsi_entries,
            scl_vsi.as_deref(),
            crop_bbox,
            &assembled_for_worker,
            &tracker_worker,
        )
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("GDAL 远程拉取工作线程异常退出: {e}")))?;

    progress_handle.abort();
    proxy.shutdown();

    let cloud_mask_stats = match pull_res {
        Ok(stats) => stats,
        Err(e) => {
            let _ = fs::remove_file(&assembled_path).await;
            return Err(e);
        }
    };

    let final_pulled = downloaded_bytes.load(Ordering::Relaxed) as i64;
    let total_bands_done = tracker.bands_total.load(Ordering::Relaxed);
    let _ = repo
        .update_ingest_job_progress(
            job_id,
            final_pulled.max(1),
            Some(final_pulled.max(1)),
            &json!({
                "progress_pct": 88,
                "progress_stage": "下载完成，正在转码标准 COG 金字塔与透明快视图",
                "bands_done": total_bands_done,
                "bands_total": total_bands_done,
            }),
        )
        .await;
    repo.update_ingest_job_status(
        job_id,
        IngestJobStatus::Normalizing,
        Some(original_item.id),
        None,
    )
    .await?;

    // 将拉取合成的原始 GeoTIFF 先直接在本地 staging 转码标准 COG + WebP 快视图，再一并提升至目标受管存储（本地目录或 S3）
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
    if let Some(masked_pct) = cloud_mask_stats {
        extra_props.insert("cangling:cloud_mask_source".into(), json!("SCL"));
        extra_props.insert(
            "cangling:cloud_masked_pct".into(),
            json!((masked_pct * 100.0).round() / 100.0),
        );
    }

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

    let final_bytes = (raw_size as i64).max(final_pulled);
    let _ = repo
        .update_ingest_job_progress(
            job_id,
            final_bytes,
            Some(final_bytes),
            &json!({
                "progress_pct": 100,
                "progress_stage": "已完成入库归档",
            }),
        )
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

// ---------------- GDAL 窗口定位、分波段落盘与多波段合成（阻塞线程池内执行） ----------------

/// 仅负责通过分块断点续传代理拉取远端各波段（及原始 SCL 分类波段）落盘至 `scene_dir` 并写入 `scene_manifest.json`，
/// 像素级波段对齐、薄雾去除 (`HOT`)、软羽化云掩膜 (`SCL + MFC`)、自描述 `CANGLING_*` 标签注入与 COG 封装统一移交 `cangling-data` 执行。
fn pull_remote_bands_to_scene_dir(
    vsi_entries: &[(String, String)],
    scl_vsi: Option<&str>,
    crop_bbox: Option<[f64; 4]>,
    original_item: &ImageryItem,
    scene_dir: &Path,
    tracker: &PullProgressTracker,
) -> Result<(), CatalogError> {
    const STRIP_ROWS: usize = 512;

    let _ = set_config_option("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR");
    let _ = set_config_option("CPL_VSIL_CURL_CHUNK_SIZE", "262144");
    let _ = set_config_option("GDAL_HTTP_MERGE_CONSECUTIVE_RANGES", "NO");

    if vsi_entries.is_empty() {
        return Err(CatalogError::InvalidInput(
            "未提供可拉取的远端波段源".into(),
        ));
    }

    let mut datasets = Vec::with_capacity(vsi_entries.len());
    for (idx, (vsi_url, _)) in vsi_entries.iter().enumerate() {
        tracker.set_stage(
            2 + ((idx * 3) / vsi_entries.len().max(1)) as u8,
            6,
            format!("解析远端影像头 ({}/{})", idx + 1, vsi_entries.len()),
        );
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

    let is_multiband_split = datasets.len() >= 3;
    let single_multi_bands = if datasets.len() == 1 {
        first_ds.raster_count().clamp(1, 4)
    } else {
        1
    };
    let total_progress_bands = if is_multiband_split {
        datasets.len()
    } else {
        single_multi_bands
    };
    tracker
        .bands_total
        .store(total_progress_bands.max(1) as u8, Ordering::Relaxed);

    let total_px = (ds_w as f64) * (ds_h as f64);
    let eff_ratio = if out_w < win_w || out_h < win_h {
        (((out_w as f64) * (out_h as f64) / total_px) * 1.35).clamp(0.004, 1.0)
    } else {
        ((win_w as f64) * (win_h as f64) / total_px).clamp(0.004, 1.0)
    };
    tracker.window_ratio_ppm.store(
        ((eff_ratio * 1_000_000.0).round() as u64).clamp(1, 1_000_000),
        Ordering::Relaxed,
    );

    let gtiff_drv = DriverManager::get_driver_by_name("GTiff")
        .map_err(|e| CatalogError::Internal(format!("获取 GTiff 驱动失败: {e}")))?;
    let create_opts =
        RasterCreationOptions::from_iter(["COMPRESS=DEFLATE", "TILED=YES", "PREDICTOR=2"]);
    let wkt = native_srs
        .to_wkt()
        .map_err(|e| CatalogError::Internal(format!("导出原生 CRS WKT 失败: {e}")))?;

    let mut band_files = HashMap::<String, String>::new();

    // 1) 若存在远端 SCL 分类波段且为分波段光学影像，下载原生 u8 分类值 (0..11) 落盘为 scl.tif 供 cangling-data 执行 SCL+MFC 软羽化融合
    let has_scl = if is_multiband_split && let Some(url) = scl_vsi {
        tracker.set_stage(6, 12, "拉取场景分类层 (SCL)");
        match download_scl_raw_u8_to_tif(
            url,
            &native_srs,
            &wkt,
            &out_gt,
            out_w,
            out_h,
            &scene_dir.join("scl.tif"),
        ) {
            Ok(()) => {
                band_files.insert("scl".into(), "scl.tif".into());
                tracker.dl_work_ppm.store(80_000, Ordering::Relaxed);
                tracker.set_stage(12, 14, "已完成场景分类层 (SCL) 下载");
                true
            }
            Err(err) => {
                eprintln!("[remote_pull] 拉取远端 SCL 分类层失败，将由 cangling-data 纯光谱 MFC 自动生成云掩膜: {err}");
                false
            }
        }
    } else {
        false
    };

    let dl_start_pct: f64 = if has_scl { 12.0 } else { 6.0 };
    let dl_span_pct: f64 = 74.0 - dl_start_pct;
    let base_work: f64 = if has_scl { 0.08 } else { 0.0 };
    let work_span: f64 = 1.0 - base_work;
    let native_1to1 = win_w == out_w && win_h == out_h;

    let first_band_type = first_ds
        .rasterband(1)
        .map_err(|e| CatalogError::Internal(format!("读取远端第 1 波段失败: {e}")))?
        .band_type();
    let use_u8 = first_band_type == GdalDataType::UInt8;

    if is_multiband_split {
        let canonical_keys = ["red", "green", "blue", "nir"];
        for (idx, src_ds) in datasets.iter().enumerate() {
            let key = canonical_keys.get(idx).copied().unwrap_or("aux");
            let file_name = format!("{key}.tif");
            let out_band_path = scene_dir.join(&file_name);
            band_files.insert(key.to_string(), file_name);

            let desc = vsi_entries[idx].1.clone();
            let band_frac0 = (idx as f64) / (datasets.len().max(1) as f64);
            let band_frac1 = ((idx + 1) as f64) / (datasets.len().max(1) as f64);
            let band_cap = (dl_start_pct + dl_span_pct * band_frac1).round() as u8;
            let stage_msg = format!("下载波段 {}/{} · {desc}", idx + 1, datasets.len());
            tracker.set_stage(
                (dl_start_pct + dl_span_pct * band_frac0).round() as u8,
                band_cap,
                stage_msg.clone(),
            );

            let sb = src_ds
                .rasterband(1)
                .map_err(|e| CatalogError::Internal(format!("读取远端波段失败: {e}")))?;
            let nodata = sb
                .no_data_value()
                .or(if use_u8 { None } else { Some(0.0) });

            if use_u8 {
                let mut out_ds = gtiff_drv
                    .create_with_band_type_with_options::<u8, _>(
                        &out_band_path,
                        out_w,
                        out_h,
                        1,
                        &create_opts,
                    )
                    .map_err(|e| CatalogError::Internal(format!("创建单波段 8-bit GeoTIFF 失败: {e}")))?;
                out_ds
                    .set_geo_transform(&out_gt)
                    .map_err(|e| CatalogError::Internal(format!("写入 GeoTransform 失败: {e}")))?;
                out_ds
                    .set_projection(&wkt)
                    .map_err(|e| CatalogError::Internal(format!("写入 CRS 投影失败: {e}")))?;
                let mut ob = out_ds
                    .rasterband(1)
                    .map_err(|e| CatalogError::Internal(format!("获取输出波段失败: {e}")))?;
                let _ = ob.set_description(&desc);
                if let Some(nd) = nodata {
                    let _ = ob.set_no_data_value(Some(nd));
                }
                copy_band_window_u8(
                    &sb,
                    &mut ob,
                    (xoff, yoff, win_w, win_h, out_w, out_h, native_1to1),
                    STRIP_ROWS,
                    (band_frac0, band_frac1, dl_start_pct, dl_span_pct, base_work, work_span, band_cap),
                    &stage_msg,
                    tracker,
                )?;
                out_ds
                    .flush_cache()
                    .map_err(|e| CatalogError::Internal(format!("刷盘分波段 GeoTIFF 失败: {e}")))?;
            } else {
                let mut out_ds = gtiff_drv
                    .create_with_band_type_with_options::<u16, _>(
                        &out_band_path,
                        out_w,
                        out_h,
                        1,
                        &create_opts,
                    )
                    .map_err(|e| CatalogError::Internal(format!("创建单波段 16-bit GeoTIFF 失败: {e}")))?;
                out_ds
                    .set_geo_transform(&out_gt)
                    .map_err(|e| CatalogError::Internal(format!("写入 GeoTransform 失败: {e}")))?;
                out_ds
                    .set_projection(&wkt)
                    .map_err(|e| CatalogError::Internal(format!("写入 CRS 投影失败: {e}")))?;
                let mut ob = out_ds
                    .rasterband(1)
                    .map_err(|e| CatalogError::Internal(format!("获取输出波段失败: {e}")))?;
                let _ = ob.set_description(&desc);
                let _ = ob.set_no_data_value(nodata);
                copy_band_window_u16(
                    &sb,
                    &mut ob,
                    (xoff, yoff, win_w, win_h, out_w, out_h, native_1to1),
                    STRIP_ROWS,
                    (band_frac0, band_frac1, dl_start_pct, dl_span_pct, base_work, work_span, band_cap),
                    &stage_msg,
                    tracker,
                )?;
                out_ds
                    .flush_cache()
                    .map_err(|e| CatalogError::Internal(format!("刷盘分波段 GeoTIFF 失败: {e}")))?;
            }
            tracker
                .bands_done
                .store((idx + 1) as u8, Ordering::Relaxed);
        }
    } else {
        // 单文件远端栅格（如 3 波段 8-bit visual TCI 或单波段 SAR VV/VH）落盘为 single.tif，交由 cangling-data OrthoRaster 流水线处理
        let out_single_path = scene_dir.join("single.tif");
        if use_u8 {
            let mut out_ds = gtiff_drv
                .create_with_band_type_with_options::<u8, _>(
                    &out_single_path,
                    out_w,
                    out_h,
                    single_multi_bands,
                    &create_opts,
                )
                .map_err(|e| CatalogError::Internal(format!("创建单文件 8-bit GeoTIFF 失败: {e}")))?;
            out_ds
                .set_geo_transform(&out_gt)
                .map_err(|e| CatalogError::Internal(format!("写入 GeoTransform 失败: {e}")))?;
            out_ds
                .set_projection(&wkt)
                .map_err(|e| CatalogError::Internal(format!("写入 CRS 投影失败: {e}")))?;
            for b_idx in 1..=single_multi_bands {
                let desc = if single_multi_bands > 1 {
                    format!("Band {b_idx}")
                } else {
                    vsi_entries[0].1.clone()
                };
                let band_frac0 = ((b_idx - 1) as f64) / (single_multi_bands.max(1) as f64);
                let band_frac1 = (b_idx as f64) / (single_multi_bands.max(1) as f64);
                let band_cap = (dl_start_pct + dl_span_pct * band_frac1).round() as u8;
                let stage_msg = format!("下载波段 {b_idx}/{single_multi_bands} · {desc}");
                let sb = first_ds
                    .rasterband(b_idx)
                    .map_err(|e| CatalogError::Internal(format!("读取源波段失败: {e}")))?;
                let nodata = sb.no_data_value();
                let mut ob = out_ds
                    .rasterband(b_idx)
                    .map_err(|e| CatalogError::Internal(format!("获取输出波段失败: {e}")))?;
                let _ = ob.set_description(&desc);
                if let Some(nd) = nodata {
                    let _ = ob.set_no_data_value(Some(nd));
                }
                copy_band_window_u8(
                    &sb,
                    &mut ob,
                    (xoff, yoff, win_w, win_h, out_w, out_h, native_1to1),
                    STRIP_ROWS,
                    (band_frac0, band_frac1, dl_start_pct, dl_span_pct, base_work, work_span, band_cap),
                    &stage_msg,
                    tracker,
                )?;
                tracker.bands_done.store(b_idx as u8, Ordering::Relaxed);
            }
            out_ds
                .flush_cache()
                .map_err(|e| CatalogError::Internal(format!("刷盘单文件 GeoTIFF 失败: {e}")))?;
        } else {
            let mut out_ds = gtiff_drv
                .create_with_band_type_with_options::<u16, _>(
                    &out_single_path,
                    out_w,
                    out_h,
                    single_multi_bands,
                    &create_opts,
                )
                .map_err(|e| CatalogError::Internal(format!("创建单文件 16-bit GeoTIFF 失败: {e}")))?;
            out_ds
                .set_geo_transform(&out_gt)
                .map_err(|e| CatalogError::Internal(format!("写入 GeoTransform 失败: {e}")))?;
            out_ds
                .set_projection(&wkt)
                .map_err(|e| CatalogError::Internal(format!("写入 CRS 投影失败: {e}")))?;
            for b_idx in 1..=single_multi_bands {
                let desc = if single_multi_bands > 1 {
                    format!("Band {b_idx}")
                } else {
                    vsi_entries[0].1.clone()
                };
                let band_frac0 = ((b_idx - 1) as f64) / (single_multi_bands.max(1) as f64);
                let band_frac1 = (b_idx as f64) / (single_multi_bands.max(1) as f64);
                let band_cap = (dl_start_pct + dl_span_pct * band_frac1).round() as u8;
                let stage_msg = format!("下载波段 {b_idx}/{single_multi_bands} · {desc}");
                let sb = first_ds
                    .rasterband(b_idx)
                    .map_err(|e| CatalogError::Internal(format!("读取源波段失败: {e}")))?;
                let is_float_band =
                    matches!(sb.band_type(), GdalDataType::Float32 | GdalDataType::Float64);
                let nodata = if is_float_band {
                    Some(0.0)
                } else {
                    sb.no_data_value().or(Some(0.0))
                };
                let mut ob = out_ds
                    .rasterband(b_idx)
                    .map_err(|e| CatalogError::Internal(format!("获取输出波段失败: {e}")))?;
                let _ = ob.set_description(&desc);
                let _ = ob.set_no_data_value(nodata);
                copy_band_window_u16(
                    &sb,
                    &mut ob,
                    (xoff, yoff, win_w, win_h, out_w, out_h, native_1to1),
                    STRIP_ROWS,
                    (band_frac0, band_frac1, dl_start_pct, dl_span_pct, base_work, work_span, band_cap),
                    &stage_msg,
                    tracker,
                )?;
                tracker.bands_done.store(b_idx as u8, Ordering::Relaxed);
            }
            out_ds
                .flush_cache()
                .map_err(|e| CatalogError::Internal(format!("刷盘单文件 GeoTIFF 失败: {e}")))?;
        }
    }

    let sun_azimuth = original_item
        .properties
        .get("view:sun_azimuth")
        .and_then(|v| v.as_f64());
    let sun_elevation = original_item
        .properties
        .get("view:sun_elevation")
        .and_then(|v| v.as_f64());
    let sensor_id = original_item
        .properties
        .get("instruments")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);

    let mut extra_props = serde_json::Map::new();
    if let Some(obj) = original_item.properties.as_object() {
        for (k, v) in obj {
            extra_props.insert(k.clone(), v.clone());
        }
    }
    extra_props.insert(
        "cangling:original_catalog_bbox".into(),
        json!(original_item.bbox),
    );
    extra_props.insert(
        "cangling:remote_pull_cropped".into(),
        json!(crop_bbox.is_some()),
    );

    let manifest = json!({
        "stac_id": original_item.stac_id,
        "satellite_id": original_item.satellite_id,
        "constellation": original_item.constellation,
        "sensor_id": sensor_id,
        "product_level": original_item.product_level,
        "acquisition_time": original_item.acquisition_time.to_rfc3339(),
        "cloud_cover": original_item.cloud_cover,
        "off_nadir": original_item.off_nadir,
        "sun_azimuth": sun_azimuth,
        "sun_elevation": sun_elevation,
        "band_files": band_files,
        "extra_properties": extra_props,
    });
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| CatalogError::Internal(format!("序列化 scene_manifest.json 失败: {e}")))?;
    std::fs::write(scene_dir.join("scene_manifest.json"), manifest_bytes)
        .map_err(|e| CatalogError::Internal(format!("写入 scene_manifest.json 失败: {e}")))?;

    tracker.dl_work_ppm.store(1_000_000, Ordering::Relaxed);
    tracker.set_stage(75, 76, "远端波段下载落盘完毕");
    Ok(())
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn copy_band_window_u8(
    sb: &gdal::raster::RasterBand<'_>,
    ob: &mut gdal::raster::RasterBand<'_>,
    (xoff, yoff, win_w, win_h, out_w, out_h, native_1to1): (isize, isize, usize, usize, usize, usize, bool),
    strip_rows: usize,
    (band_frac0, band_frac1, dl_start_pct, dl_span_pct, base_work, work_span, band_cap): (f64, f64, f64, f64, f64, f64, u8),
    stage_msg: &str,
    tracker: &PullProgressTracker,
) -> Result<(), CatalogError> {
    tracker.set_stage(
        (dl_start_pct + dl_span_pct * band_frac0).round() as u8,
        band_cap,
        stage_msg.to_string(),
    );
    if native_1to1 {
        let mut strip_y = 0usize;
        while strip_y < out_h {
            let cur_h = (out_h - strip_y).min(strip_rows);
            let mut buf = sb
                .read_as::<u8>(
                    (xoff, yoff + strip_y as isize),
                    (win_w, cur_h),
                    (out_w, cur_h),
                    None,
                )
                .map_err(|e| CatalogError::Internal(format!("拉取远端 8-bit 波段数据块失败: {e}")))?;
            ob.write((0, strip_y as isize), (out_w, cur_h), &mut buf)
                .map_err(|e| CatalogError::Internal(format!("写入输出波段失败: {e}")))?;
            strip_y += cur_h;
            let sub = (strip_y as f64) / (out_h.max(1) as f64);
            let f = band_frac0 + (band_frac1 - band_frac0) * sub;
            tracker.dl_work_ppm.store(
                ((base_work + work_span * f) * 1_000_000.0).round() as u64,
                Ordering::Relaxed,
            );
            tracker.set_stage(
                (dl_start_pct + dl_span_pct * f).round() as u8,
                band_cap,
                stage_msg.to_string(),
            );
        }
    } else {
        let mut buf = sb
            .read_as::<u8>(
                (xoff, yoff),
                (win_w, win_h),
                (out_w, out_h),
                Some(ResampleAlg::Bilinear),
            )
            .map_err(|e| CatalogError::Internal(format!("拉取远端 8-bit 波段数据块失败: {e}")))?;
        ob.write((0, 0), (out_w, out_h), &mut buf)
            .map_err(|e| CatalogError::Internal(format!("写入输出波段失败: {e}")))?;
        tracker.dl_work_ppm.store(
            ((base_work + work_span * band_frac1) * 1_000_000.0).round() as u64,
            Ordering::Relaxed,
        );
        tracker.set_stage(band_cap, band_cap, stage_msg.to_string());
    }
    Ok(())
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn copy_band_window_u16(
    sb: &gdal::raster::RasterBand<'_>,
    ob: &mut gdal::raster::RasterBand<'_>,
    (xoff, yoff, win_w, win_h, out_w, out_h, native_1to1): (isize, isize, usize, usize, usize, usize, bool),
    strip_rows: usize,
    (band_frac0, band_frac1, dl_start_pct, dl_span_pct, base_work, work_span, band_cap): (f64, f64, f64, f64, f64, f64, u8),
    stage_msg: &str,
    tracker: &PullProgressTracker,
) -> Result<(), CatalogError> {
    tracker.set_stage(
        (dl_start_pct + dl_span_pct * band_frac0).round() as u8,
        band_cap,
        stage_msg.to_string(),
    );
    let is_float_band = matches!(sb.band_type(), GdalDataType::Float32 | GdalDataType::Float64);
    let src_nodata = sb.no_data_value();

    if native_1to1 {
        let mut strip_y = 0usize;
        while strip_y < out_h {
            let cur_h = (out_h - strip_y).min(strip_rows);
            let mut buf = read_band_window_as_u16(
                sb,
                is_float_band,
                src_nodata,
                (xoff, yoff + strip_y as isize),
                (win_w, cur_h),
                (out_w, cur_h),
                None,
            )?;
            ob.write((0, strip_y as isize), (out_w, cur_h), &mut buf)
                .map_err(|e| CatalogError::Internal(format!("写入输出波段失败: {e}")))?;
            strip_y += cur_h;
            let sub = (strip_y as f64) / (out_h.max(1) as f64);
            let f = band_frac0 + (band_frac1 - band_frac0) * sub;
            tracker.dl_work_ppm.store(
                ((base_work + work_span * f) * 1_000_000.0).round() as u64,
                Ordering::Relaxed,
            );
            tracker.set_stage(
                (dl_start_pct + dl_span_pct * f).round() as u8,
                band_cap,
                stage_msg.to_string(),
            );
        }
    } else {
        let mut buf = read_band_window_as_u16(
            sb,
            is_float_band,
            src_nodata,
            (xoff, yoff),
            (win_w, win_h),
            (out_w, out_h),
            Some(ResampleAlg::Bilinear),
        )?;
        ob.write((0, 0), (out_w, out_h), &mut buf)
            .map_err(|e| CatalogError::Internal(format!("写入输出波段失败: {e}")))?;
        tracker.dl_work_ppm.store(
            ((base_work + work_span * band_frac1) * 1_000_000.0).round() as u64,
            Ordering::Relaxed,
        );
        tracker.set_stage(band_cap, band_cap, stage_msg.to_string());
    }
    Ok(())
}

/// 读取远端波段窗口并归一化为 `u16` Buffer：
/// - 原生整型波段（如 Sentinel-2 反射率、Capella GEC SAR 振幅）直接按 `u16` 读取；
/// - 浮点型波段（如 Sentinel-1 RTC 线性后向散射系数 $\gamma^0 \in (0, 10]$）自动转换为 `[-35 dB, +5 dB] -> [1, 65535]` 对数分贝量化（`0` 为透明 NoData），避免浮点小值截断全黑。
fn read_band_window_as_u16(
    sb: &gdal::raster::RasterBand<'_>,
    is_float_band: bool,
    src_nodata: Option<f64>,
    window_offset: (isize, isize),
    window_size: (usize, usize),
    out_size: (usize, usize),
    resample: Option<ResampleAlg>,
) -> Result<gdal::raster::Buffer<u16>, CatalogError> {
    if !is_float_band {
        return sb
            .read_as::<u16>(window_offset, window_size, out_size, resample)
            .map_err(|e| CatalogError::Internal(format!("拉取远端 16-bit 波段数据块失败: {e}")));
    }

    let fbuf = sb
        .read_as::<f32>(window_offset, window_size, out_size, resample)
        .map_err(|e| CatalogError::Internal(format!("拉取远端 Float32 SAR/栅格数据块失败: {e}")))?;

    let shape = fbuf.shape();
    let data: Vec<u16> = fbuf
        .data()
        .iter()
        .map(|&v| {
            if !v.is_finite()
                || v <= 0.0
                || src_nodata.is_some_and(|nd| ((v as f64) - nd).abs() < 1e-6)
            {
                0_u16
            } else if v <= 100.0 {
                let db = 10.0 * (v as f64).log10();
                let norm = ((db - (-35.0)) / 40.0).clamp(0.0, 1.0);
                1_u16 + (norm * 65534.0).round() as u16
            } else {
                v.round().clamp(1.0, 65535.0) as u16
            }
        })
        .collect();
    Ok(gdal::raster::Buffer::new(shape, data))
}

/// 针对 Microsoft Planetary Computer 托管于 Azure Blob Storage (`*.blob.core.windows.net`) 的公开 COG（如 `sentinel-1-rtc`），
/// 若 URL 尚未携带 SAS `sig=` 令牌，自动请求官方匿名签名端点补齐短期只读 SAS。
async fn maybe_sign_planetary_computer_url(raw_url: &str) -> String {
    let Ok(parsed) = reqwest::Url::parse(raw_url) else {
        return raw_url.to_string();
    };
    let Some(host) = parsed.host_str() else {
        return raw_url.to_string();
    };
    if !host.to_ascii_lowercase().ends_with(".blob.core.windows.net") {
        return raw_url.to_string();
    }
    if parsed
        .query()
        .is_some_and(|q| q.contains("sig=") || q.contains("sv="))
    {
        return raw_url.to_string();
    }

    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .connect_timeout(Duration::from_secs(4))
        .build()
    else {
        return raw_url.to_string();
    };
    let Ok(mut sign_ep) = reqwest::Url::parse("https://planetarycomputer.microsoft.com/api/sas/v1/sign") else {
        return raw_url.to_string();
    };
    sign_ep.query_pairs_mut().append_pair("href", raw_url);

    match client.get(sign_ep).send().await {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(val) = resp.json::<serde_json::Value>().await
                && let Some(signed) = val.get("href").and_then(serde_json::Value::as_str)
                && !signed.trim().is_empty()
            {
                return signed.to_string();
            }
            raw_url.to_string()
        }
        _ => raw_url.to_string(),
    }
}

fn download_scl_raw_u8_to_tif(
    scl_vsi: &str,
    native_srs: &SpatialRef,
    wkt: &str,
    out_gt: &GeoTransform,
    out_w: usize,
    out_h: usize,
    out_scl_path: &Path,
) -> Result<(), CatalogError> {
    let scl_ds = Dataset::open(Path::new(scl_vsi))
        .map_err(|e| CatalogError::Internal(format!("打开远端 SCL 失败: {e}")))?;
    let mut scl_srs = scl_ds
        .spatial_ref()
        .map_err(|e| CatalogError::Internal(format!("SCL 缺少 CRS: {e}")))?;
    scl_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let same_crs =
        scl_srs.auth_code().ok() == native_srs.auth_code().ok() && scl_srs.auth_code().is_ok();
    if !same_crs {
        return Err(CatalogError::InvalidInput(
            "SCL 与光谱波段坐标系不一致".into(),
        ));
    }
    let scl_gt = scl_ds
        .geo_transform()
        .map_err(|e| CatalogError::Internal(format!("SCL 缺少 GeoTransform: {e}")))?;
    let (scl_w, scl_h) = scl_ds.raster_size();

    let fx0 = (out_gt[0] - scl_gt[0]) / scl_gt[1];
    let fy0 = (out_gt[3] - scl_gt[3]) / scl_gt[5];
    let fx1 = fx0 + (out_w as f64) * out_gt[1] / scl_gt[1];
    let fy1 = fy0 + (out_h as f64) * out_gt[5] / scl_gt[5];
    let x0 = fx0.floor().max(0.0) as isize;
    let y0 = fy0.floor().max(0.0) as isize;
    let x1 = (fx1.ceil() as isize).min(scl_w as isize);
    let y1 = (fy1.ceil() as isize).min(scl_h as isize);
    if x1 <= x0 || y1 <= y0 {
        return Err(CatalogError::InvalidInput("拉取窗口与 SCL 无交集".into()));
    }
    let win_w = (x1 - x0) as usize;
    let win_h = (y1 - y0) as usize;
    let band = scl_ds
        .rasterband(1)
        .map_err(|e| CatalogError::Internal(format!("读取 SCL 波段失败: {e}")))?;
    let raw = band
        .read_as::<u8>((x0, y0), (win_w, win_h), (win_w, win_h), None)
        .map_err(|e| CatalogError::Internal(format!("拉取 SCL 数据块失败: {e}")))?
        .into_shape_and_vec()
        .1;

    let mut out_classes = vec![0_u8; out_w * out_h];
    for oy in 0..out_h {
        let sy = fy0 + (oy as f64 + 0.5) * out_gt[5] / scl_gt[5];
        let iy = (sy.floor() as isize) - y0;
        for ox in 0..out_w {
            let sx = fx0 + (ox as f64 + 0.5) * out_gt[1] / scl_gt[1];
            let ix = (sx.floor() as isize) - x0;
            if ix >= 0 && iy >= 0 && ix < win_w as isize && iy < win_h as isize {
                out_classes[oy * out_w + ox] = raw[(iy as usize) * win_w + ix as usize];
            }
        }
    }

    let gtiff_drv = DriverManager::get_driver_by_name("GTiff")
        .map_err(|e| CatalogError::Internal(format!("获取 GTiff 驱动失败: {e}")))?;
    let create_opts = RasterCreationOptions::from_iter(["COMPRESS=DEFLATE", "TILED=YES"]);
    let mut out_ds = gtiff_drv
        .create_with_band_type_with_options::<u8, _>(out_scl_path, out_w, out_h, 1, &create_opts)
        .map_err(|e| CatalogError::Internal(format!("创建 SCL GeoTIFF 失败: {e}")))?;
    out_ds
        .set_geo_transform(out_gt)
        .map_err(|e| CatalogError::Internal(format!("写入 SCL GeoTransform 失败: {e}")))?;
    out_ds
        .set_projection(wkt)
        .map_err(|e| CatalogError::Internal(format!("写入 SCL CRS 失败: {e}")))?;
    let mut ob = out_ds
        .rasterband(1)
        .map_err(|e| CatalogError::Internal(format!("获取 SCL 输出波段失败: {e}")))?;
    let _ = ob.set_description("Sentinel-2 Scene Classification Layer (SCL)");
    let mut buf = gdal::raster::Buffer::new((out_w, out_h), out_classes);
    ob.write((0, 0), (out_w, out_h), &mut buf)
        .map_err(|e| CatalogError::Internal(format!("写入 SCL 像素失败: {e}")))?;
    out_ds
        .flush_cache()
        .map_err(|e| CatalogError::Internal(format!("刷盘 SCL GeoTIFF 失败: {e}")))?;
    Ok(())
}

fn pack_scene_dir_to_stored_zip(scene_dir: &Path, zip_out_path: &Path) -> Result<(), CatalogError> {
    use std::io::Write as _;
    let f = std::fs::File::create(zip_out_path)
        .map_err(|e| CatalogError::Internal(format!("创建远程拉取归档 ZIP 失败: {e}")))?;
    let mut zw = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .large_file(true);
    let entries = std::fs::read_dir(scene_dir)
        .map_err(|e| CatalogError::Internal(format!("遍历暂存景目录失败: {e}")))?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| CatalogError::Internal(format!("读取目录项失败: {e}")))?;
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        zw.start_file(name, opts)
            .map_err(|e| CatalogError::Internal(format!("写入归档 ZIP 条目头失败: {e}")))?;
        let bytes = std::fs::read(&p)
            .map_err(|e| CatalogError::Internal(format!("读取暂存文件 {name} 失败: {e}")))?;
        zw.write_all(&bytes)
            .map_err(|e| CatalogError::Internal(format!("写入归档 ZIP 条目内容失败: {e}")))?;
    }
    zw.finish()
        .map_err(|e| CatalogError::Internal(format!("封装归档 ZIP 失败: {e}")))?;
    Ok(())
}

/// 拉取并合成多波段 GeoTIFF。若提供 SCL 场景分类源，则额外写入一个 Alpha 通道：
/// 云 / 云阴影 / 薄卷云 / 坏像元 / 无数据像素置 0，其余置满值；原始波段像素值完整保留。
/// 返回被掩膜像素占比（百分比），未做掩膜时返回 `None`。
fn pull_and_assemble_via_gdal(
    vsi_entries: &[(String, String)],
    scl_vsi: Option<&str>,
    crop_bbox: Option<[f64; 4]>,
    out_path: &Path,
    tracker: &PullProgressTracker,
) -> Result<Option<f64>, CatalogError> {
    const STRIP_ROWS: usize = 512;

    let _ = set_config_option("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR");
    let _ = set_config_option("CPL_VSIL_CURL_CHUNK_SIZE", "262144");
    let _ = set_config_option("GDAL_HTTP_MERGE_CONSECUTIVE_RANGES", "NO");

    if vsi_entries.is_empty() {
        return Err(CatalogError::InvalidInput(
            "未提供可拉取的远端波段源".into(),
        ));
    }

    let mut datasets = Vec::with_capacity(vsi_entries.len());
    for (idx, (vsi_url, _)) in vsi_entries.iter().enumerate() {
        tracker.set_stage(
            2 + ((idx * 3) / vsi_entries.len().max(1)) as u8,
            6,
            format!("解析远端影像头 ({}/{})", idx + 1, vsi_entries.len()),
        );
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
    tracker
        .bands_total
        .store(total_out_bands.max(1) as u8, Ordering::Relaxed);

    // 有效下载像素比：原生裁切按窗口面积占比；降采样整景拉取命中概览金字塔层，按输出网格面积占比乘 1.35 概览冗余系数
    let total_px = (ds_w as f64) * (ds_h as f64);
    let eff_ratio = if out_w < win_w || out_h < win_h {
        (((out_w as f64) * (out_h as f64) / total_px) * 1.35).clamp(0.004, 1.0)
    } else {
        ((win_w as f64) * (win_h as f64) / total_px).clamp(0.004, 1.0)
    };
    tracker.window_ratio_ppm.store(
        ((eff_ratio * 1_000_000.0).round() as u64).clamp(1, 1_000_000),
        Ordering::Relaxed,
    );

    let first_band_type = first_ds
        .rasterband(1)
        .map_err(|e| CatalogError::Internal(format!("读取远端第 1 波段失败: {e}")))?
        .band_type();
    let use_u8 = first_band_type == GdalDataType::UInt8;

    // 像素级云掩膜：仅对 16-bit 多波段合成生效；SCL 拉取失败时降级为不掩膜，不影响主流程
    let cloud_alpha: Option<Vec<u16>> = if !use_u8 && !single_multi {
        scl_vsi.and_then(|url| {
            tracker.set_stage(6, 12, "拉取云掩膜分类层 (SCL)");
            match read_scl_alpha_mask(url, &native_srs, &out_gt, out_w, out_h) {
                Ok(m) => {
                    tracker.dl_work_ppm.store(80_000, Ordering::Relaxed);
                    tracker.set_stage(12, 14, "已完成云掩膜解析");
                    Some(m)
                }
                Err(err) => {
                    eprintln!(
                        "[remote_pull] 读取 SCL 场景分类波段失败，本次拉取不生成云掩膜: {err}"
                    );
                    None
                }
            }
        })
    } else {
        None
    };
    let masked_pct = cloud_alpha.as_ref().map(|m| {
        let masked = m.iter().filter(|&&v| v == 0).count();
        100.0 * (masked as f64) / (m.len().max(1) as f64)
    });

    let dl_start_pct: f64 = if cloud_alpha.is_some() { 12.0 } else { 6.0 };
    let dl_span_pct: f64 = 85.0 - dl_start_pct;
    let base_work: f64 = if cloud_alpha.is_some() { 0.08 } else { 0.0 };
    let work_span: f64 = 1.0 - base_work;
    let native_1to1 = win_w == out_w && win_h == out_h;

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
            let band_frac0 = (b_idx - 1) as f64 / (total_out_bands.max(1) as f64);
            let band_frac1 = (b_idx as f64) / (total_out_bands.max(1) as f64);
            let band_cap = (dl_start_pct + dl_span_pct * band_frac1).round() as u8;
            let stage_msg = format!("下载波段 {b_idx}/{total_out_bands} · {desc}");
            tracker.set_stage(
                (dl_start_pct + dl_span_pct * band_frac0).round() as u8,
                band_cap,
                stage_msg.clone(),
            );

            let sb = src_ds
                .rasterband(src_band_no)
                .map_err(|e| CatalogError::Internal(format!("读取源波段失败: {e}")))?;
            let nodata = sb.no_data_value();
            let mut ob = out_ds
                .rasterband(b_idx)
                .map_err(|e| CatalogError::Internal(format!("获取输出波段失败: {e}")))?;
            let _ = ob.set_description(&desc);
            if let Some(nd) = nodata {
                let _ = ob.set_no_data_value(Some(nd));
            }

            if native_1to1 {
                let mut strip_y = 0usize;
                while strip_y < out_h {
                    let cur_h = (out_h - strip_y).min(STRIP_ROWS);
                    let mut buf = sb
                        .read_as::<u8>(
                            (xoff, yoff + strip_y as isize),
                            (win_w, cur_h),
                            (out_w, cur_h),
                            None,
                        )
                        .map_err(|e| {
                            CatalogError::Internal(format!("拉取远端 8-bit 波段数据块失败: {e}"))
                        })?;
                    ob.write((0, strip_y as isize), (out_w, cur_h), &mut buf)
                        .map_err(|e| CatalogError::Internal(format!("写入输出波段失败: {e}")))?;
                    strip_y += cur_h;
                    let sub = (strip_y as f64) / (out_h.max(1) as f64);
                    let f = band_frac0 + (band_frac1 - band_frac0) * sub;
                    tracker.dl_work_ppm.store(
                        ((base_work + work_span * f) * 1_000_000.0).round() as u64,
                        Ordering::Relaxed,
                    );
                    tracker.set_stage(
                        (dl_start_pct + dl_span_pct * f).round() as u8,
                        band_cap,
                        stage_msg.clone(),
                    );
                }
            } else {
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
                ob.write((0, 0), (out_w, out_h), &mut buf)
                    .map_err(|e| CatalogError::Internal(format!("写入输出波段失败: {e}")))?;
                tracker.dl_work_ppm.store(
                    ((base_work + work_span * band_frac1) * 1_000_000.0).round() as u64,
                    Ordering::Relaxed,
                );
                tracker.set_stage(band_cap, band_cap, stage_msg);
            }
            tracker.bands_done.store(b_idx as u8, Ordering::Relaxed);
        }
        out_ds
            .flush_cache()
            .map_err(|e| CatalogError::Internal(format!("刷盘临时 GeoTIFF 失败: {e}")))?;
    } else {
        let out_band_count = total_out_bands + usize::from(cloud_alpha.is_some());
        let mut out_ds = gtiff_drv
            .create_with_band_type_with_options::<u16, _>(
                out_path,
                out_w,
                out_h,
                out_band_count,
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
            let band_frac0 = (b_idx - 1) as f64 / (total_out_bands.max(1) as f64);
            let band_frac1 = (b_idx as f64) / (total_out_bands.max(1) as f64);
            let band_cap = (dl_start_pct + dl_span_pct * band_frac1).round() as u8;
            let stage_msg = format!("下载波段 {b_idx}/{total_out_bands} · {desc}");
            tracker.set_stage(
                (dl_start_pct + dl_span_pct * band_frac0).round() as u8,
                band_cap,
                stage_msg.clone(),
            );

            let sb = src_ds
                .rasterband(src_band_no)
                .map_err(|e| CatalogError::Internal(format!("读取源波段失败: {e}")))?;
            let is_float_band =
                matches!(sb.band_type(), GdalDataType::Float32 | GdalDataType::Float64);
            let src_nodata = sb.no_data_value();
            let nodata = if is_float_band {
                Some(0.0)
            } else {
                src_nodata.or(Some(0.0))
            };
            let mut ob = out_ds
                .rasterband(b_idx)
                .map_err(|e| CatalogError::Internal(format!("获取输出波段失败: {e}")))?;
            let _ = ob.set_description(&desc);
            let _ = ob.set_no_data_value(nodata);

            if native_1to1 {
                let mut strip_y = 0usize;
                while strip_y < out_h {
                    let cur_h = (out_h - strip_y).min(STRIP_ROWS);
                    let mut buf = read_band_window_as_u16(
                        &sb,
                        is_float_band,
                        src_nodata,
                        (xoff, yoff + strip_y as isize),
                        (win_w, cur_h),
                        (out_w, cur_h),
                        None,
                    )?;
                    ob.write((0, strip_y as isize), (out_w, cur_h), &mut buf)
                        .map_err(|e| CatalogError::Internal(format!("写入输出波段失败: {e}")))?;
                    strip_y += cur_h;
                    let sub = (strip_y as f64) / (out_h.max(1) as f64);
                    let f = band_frac0 + (band_frac1 - band_frac0) * sub;
                    tracker.dl_work_ppm.store(
                        ((base_work + work_span * f) * 1_000_000.0).round() as u64,
                        Ordering::Relaxed,
                    );
                    tracker.set_stage(
                        (dl_start_pct + dl_span_pct * f).round() as u8,
                        band_cap,
                        stage_msg.clone(),
                    );
                }
            } else {
                let mut buf = read_band_window_as_u16(
                    &sb,
                    is_float_band,
                    src_nodata,
                    (xoff, yoff),
                    (win_w, win_h),
                    (out_w, out_h),
                    Some(ResampleAlg::Bilinear),
                )?;
                ob.write((0, 0), (out_w, out_h), &mut buf)
                    .map_err(|e| CatalogError::Internal(format!("写入输出波段失败: {e}")))?;
                tracker.dl_work_ppm.store(
                    ((base_work + work_span * band_frac1) * 1_000_000.0).round() as u64,
                    Ordering::Relaxed,
                );
                tracker.set_stage(band_cap, band_cap, stage_msg);
            }
            tracker.bands_done.store(b_idx as u8, Ordering::Relaxed);
        }
        if let Some(alpha) = cloud_alpha {
            let alpha_idx = out_band_count;
            let mut ab = out_ds
                .rasterband(alpha_idx)
                .map_err(|e| CatalogError::Internal(format!("获取云掩膜 Alpha 波段失败: {e}")))?;
            let _ = ab.set_color_interpretation(ColorInterpretation::AlphaBand);
            let _ = ab.set_description("Cloud mask from Sentinel-2 SCL (0 = cloud/shadow/nodata)");
            let mut abuf = gdal::raster::Buffer::new((out_w, out_h), alpha);
            ab.write((0, 0), (out_w, out_h), &mut abuf)
                .map_err(|e| CatalogError::Internal(format!("写入云掩膜 Alpha 波段失败: {e}")))?;
        }
        out_ds
            .flush_cache()
            .map_err(|e| CatalogError::Internal(format!("刷盘临时 GeoTIFF 失败: {e}")))?;
    }

    tracker.dl_work_ppm.store(1_000_000, Ordering::Relaxed);
    tracker.set_stage(86, 88, "远端数据合成完毕");
    Ok(masked_pct)
}

/// 读取 SCL 并按最邻近重采样到输出网格，生成 16-bit Alpha 掩膜（0 = 掩掉，65535 = 有效）。
pub(crate) fn read_scl_alpha_mask(
    scl_vsi: &str,
    native_srs: &SpatialRef,
    out_gt: &GeoTransform,
    out_w: usize,
    out_h: usize,
) -> Result<Vec<u16>, CatalogError> {
    let scl_ds = Dataset::open(Path::new(scl_vsi))
        .map_err(|e| CatalogError::Internal(format!("打开远端 SCL 失败: {e}")))?;
    let mut scl_srs = scl_ds
        .spatial_ref()
        .map_err(|e| CatalogError::Internal(format!("SCL 缺少 CRS: {e}")))?;
    scl_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let same_crs =
        scl_srs.auth_code().ok() == native_srs.auth_code().ok() && scl_srs.auth_code().is_ok();
    if !same_crs {
        return Err(CatalogError::InvalidInput(
            "SCL 与光谱波段坐标系不一致".into(),
        ));
    }
    let scl_gt = scl_ds
        .geo_transform()
        .map_err(|e| CatalogError::Internal(format!("SCL 缺少 GeoTransform: {e}")))?;
    let (scl_w, scl_h) = scl_ds.raster_size();

    // 输出窗口在 SCL 像素网格中的位置（两者均为正北朝上、无旋转的 UTM 网格）
    let fx0 = (out_gt[0] - scl_gt[0]) / scl_gt[1];
    let fy0 = (out_gt[3] - scl_gt[3]) / scl_gt[5];
    let fx1 = fx0 + (out_w as f64) * out_gt[1] / scl_gt[1];
    let fy1 = fy0 + (out_h as f64) * out_gt[5] / scl_gt[5];
    let x0 = fx0.floor().max(0.0) as isize;
    let y0 = fy0.floor().max(0.0) as isize;
    let x1 = (fx1.ceil() as isize).min(scl_w as isize);
    let y1 = (fy1.ceil() as isize).min(scl_h as isize);
    if x1 <= x0 || y1 <= y0 {
        return Err(CatalogError::InvalidInput("拉取窗口与 SCL 无交集".into()));
    }
    let win_w = (x1 - x0) as usize;
    let win_h = (y1 - y0) as usize;
    let band = scl_ds
        .rasterband(1)
        .map_err(|e| CatalogError::Internal(format!("读取 SCL 波段失败: {e}")))?;
    let raw = band
        .read_as::<u8>((x0, y0), (win_w, win_h), (win_w, win_h), None)
        .map_err(|e| CatalogError::Internal(format!("拉取 SCL 数据块失败: {e}")))?
        .into_shape_and_vec()
        .1;

    let mut out = vec![65535_u16; out_w * out_h];
    for oy in 0..out_h {
        let sy = fy0 + (oy as f64 + 0.5) * out_gt[5] / scl_gt[5];
        let iy = (sy.floor() as isize) - y0;
        for ox in 0..out_w {
            let sx = fx0 + (ox as f64 + 0.5) * out_gt[1] / scl_gt[1];
            let ix = (sx.floor() as isize) - x0;
            let masked = if ix < 0 || iy < 0 || ix >= win_w as isize || iy >= win_h as isize {
                false
            } else {
                is_scl_masked_class(raw[(iy as usize) * win_w + ix as usize])
            };
            if masked {
                out[oy * out_w + ox] = 0;
            }
        }
    }
    Ok(out)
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
    size_cache: Arc<Mutex<HashMap<String, u64>>>,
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
        let size_cache_bg = size_cache.clone();
        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut stop_rx => break,
                    acc = listener.accept() => {
                        let Ok((stream, _)) = acc else { break; };
                        let client = client.clone();
                        let routes = routes.clone();
                        let size_cache = size_cache_bg.clone();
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
            size_cache,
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
        .connect_timeout(Duration::from_secs(12))
        .read_timeout(Duration::from_secs(25))
        .timeout(Duration::from_secs(90))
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
        .or_else(|| {
            item.properties
                .get("proj:code")
                .and_then(|v| v.as_str())
                .and_then(|s| s.trim().strip_prefix("EPSG:").or_else(|| s.trim().strip_prefix("epsg:")))
                .and_then(|num| num.parse::<i64>().ok())
        })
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
    } else if bands == 2 {
        let gray = read_u8(1)?;
        let raw_a = read_u8(2)?;
        let alpha: Vec<u8> = (0..gray.len())
            .map(|i| {
                if raw_a[i] == 0 || gray[i] == 0 {
                    0
                } else {
                    raw_a[i]
                }
            })
            .collect();
        (gray.clone(), gray.clone(), gray, alpha)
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

    #[tokio::test]
    async fn dynamic_concurrency_limiter_hot_resizes_up_and_down() {
        let limiter = Arc::new(DynamicConcurrencyLimiter::new(2));
        let p1 = limiter.acquire().await;
        let p2 = limiter.acquire().await;
        assert_eq!(limiter.snapshot(), (2, 2, 0));

        let l_wait = limiter.clone();
        let (tx_entered, rx_entered) = oneshot::channel();
        let (tx_release, rx_release) = oneshot::channel();
        let waiter = tokio::spawn(async move {
            let _p3 = l_wait.acquire().await;
            let _ = tx_entered.send(());
            let _ = rx_release.await;
        });

        tokio::time::sleep(Duration::from_millis(25)).await;
        assert_eq!(limiter.snapshot(), (2, 2, 1));

        // 实时调大并发上限 2 -> 4，排队任务立即唤醒执行
        limiter.set_limit(4);
        tokio::time::timeout(Duration::from_secs(1), rx_entered)
            .await
            .expect("waiter should wake immediately when limit increases")
            .unwrap();
        assert_eq!(limiter.snapshot(), (4, 3, 0));

        // 实时调小并发上限 4 -> 1，已在运行的 3 个任务平滑收尾，不阻塞也不中断
        limiter.set_limit(1);
        assert_eq!(limiter.snapshot(), (1, 3, 0));
        drop(p1);
        drop(p2);
        let _ = tx_release.send(());
        waiter.await.unwrap();
        assert_eq!(limiter.snapshot(), (1, 0, 0));
    }
}
