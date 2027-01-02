use std::{
    collections::HashMap,
    io::{Read as _, Write as _},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Result, bail};
use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{delete, get, patch, post, put},
};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use catalog_core::{
    AvailabilityStatus, CandidateWorkGridCell, CatalogError, CatalogSearchFilter,
    CreateModelDatasetRequest, CreateSampleProjectInput, DatasetAsset, DatasetGridCell,
    DatasetGridSpec, DatasetLabelClass, DatasetPermissionSet, DatasetSampleFeature,
    DatasetWorkGridConfig, DirectoryScanReport, ImageryAsset, IngestJob, IngestJobQueueSummary,
    IngestJobStatus, IngestStatsResponse, LeaseSigner, ModelDataset, NewDatasetSampleInput,
    SampleProject, SampleProjectPermissionSet, SensorType, StacSyncRequest, SystemLogQueryFilter,
    UpdateDatasetSampleInput,
    UpdateModelDatasetRequest, UpdateSampleProjectInput, UpsertDatasetAssetInput,
    UpsertGlobalSampleLabelInput, hex_encode,
};
use catalog_geo::NormalizedFootprint;
use catalog_ingest::{
    GfDispatchMode, GfPreprocSettings, IngestSceneMetadata, LocalRasterIngestOptions,
    ManualReviewApproveRequest, RemotePullRequest, compute_gf_input_sha256, configure_gdal_vsis3,
    fetch_and_cache_remote_quicklook_webp, finalize_gf_output_dir_to_bundle,
    move_completed_watch_entry, normalize_scene_to_item, prepare_local_raster_archive,
    probe_raster_review_requirement, repair_local_archive_footprints,
    resolve_review_job_and_ingest, run_local_gf_preproc_with_overrides,
    scan_shared_directory_and_ingest, scan_shared_directory_and_ingest_with_reimport,
    should_route_to_gf_preproc, start_remote_pull_job, sync_external_stac_search,
    sync_external_stac_search_quiet, translate_gf_stage_cn, upsert_item_assets_and_gc_storage,
    validate_stac_search_url,
};
use catalog_mcp::{
    DEFAULT_PROTOCOL_VERSION, McpConfig, check_origin_allowed, check_protocol_version_header,
    handle_mcp_request,
};
use catalog_model::{ModelPatchQuery, export_daemon_raster_source, extract_model_patch};
use catalog_storage::{
    AdminRegionImportItem, AdminRegionService, CatalogRepository, GeojsonImportOptions,
    PosixStorage, S3Config, S3Storage,
};
use catalog_tile::{
    CanglingTileCacheConfig, CatalogTileService, OutputTileFormat, RasterAnalyticsReport,
    RasterStyleSpec, SarCalibrationHint, XyzTileCoord, compute_raster_analytics_stats,
    estimate_mosaic_texture_density_points, probe_raster_mask_metadata, probe_raster_point,
    rasterize_grid_patch_boundary_mask_png, rasterize_grid_patch_mask_png,
    rasterize_samples_mask_png, render_mosaic_window_in_process, render_raster_mask_xyz_tile,
    sample_raster_transect,
};
use chrono::{TimeZone as _, Utc};
use clap::{Parser, Subcommand};
use rust_embed::Embed;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;
use tower_http::{
    compression::CompressionLayer, limit::RequestBodyLimitLayer, trace::TraceLayer,
};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

mod auth;
mod oidc;
mod realtime_ws;
mod training_api;
use auth::{ADMIN_USERNAME, AdminAuthService, MACHINE_PRINCIPAL, Principal};
use oidc::{
    DEFAULT_OIDC_SCOPES, OIDC_TX_TTL_SECS, OidcBrowserTx, OidcParamsStored, OidcRuntimeHandle,
    probe_oidc_issuer, sanitize_oidc_username,
};
use realtime_ws::{RealtimeEventHub, spawn_realtime_watchdog};

#[derive(Embed)]
#[folder = "web/"]
struct EmbeddedWebAssets;

#[derive(Debug, Parser)]
#[command(
    name = "cangling-catalog",
    version,
    about = "ImageBot 全局空间数据管理与编目中心"
)]
struct Cli {
    /// HTTP 服务监听地址
    #[arg(long, env = "CATALOG_LISTEN_ADDR", default_value = "0.0.0.0:7605")]
    addr: SocketAddr,

    /// PostgreSQL + PostGIS 数据库连接串（未设置时仅以无库降级模式启动协议与静态自检）
    #[arg(long, env = "DATABASE_URL", global = true)]
    database_url: Option<String>,

    /// 数据库连接池上限
    #[arg(long, env = "CATALOG_DB_MAX_CONNECTIONS", default_value_t = 16)]
    db_max_connections: u32,

    /// 启动时跳过自动执行 migrations/
    #[arg(
        long,
        env = "CATALOG_SKIP_MIGRATE",
        default_value_t = false,
        global = true
    )]
    skip_migrate: bool,

    /// 本地 / NFS / Samba 共享物理存储根目录（启用 S3 时亦作为分片上传与转码暂存目录）
    #[arg(long, env = "CATALOG_DATA_DIR", default_value = "./data")]
    data_dir: PathBuf,

    /// 可选：开发期前端静态资源磁盘热读取目录（设置后优先从磁盘读取，无需重新编译 Rust；留空则使用内嵌单二进制资源）
    #[arg(long, env = "CATALOG_WEB_DIR")]
    web_dir: Option<PathBuf>,

    /// 可选：启用内部 S3 对象存储归档引擎（适配 RustFS / MinIO / Ceph / 云 OSS，如 http://127.0.0.1:9000）
    #[arg(long, env = "CATALOG_S3_ENDPOINT")]
    s3_endpoint: Option<String>,

    /// 可选：面向外部客户端签发 S3 预签名下载直链的公开 Endpoint（未配置时复用 CATALOG_S3_ENDPOINT）
    #[arg(long, env = "CATALOG_S3_PUBLIC_ENDPOINT")]
    s3_public_endpoint: Option<String>,

    /// S3 归档存储桶名称（启动时自动幂等校验建桶）
    #[arg(long, env = "CATALOG_S3_BUCKET", default_value = "cangling-imagery")]
    s3_bucket: String,

    /// S3 签名区域（Region）
    #[arg(long, env = "CATALOG_S3_REGION", default_value = "cn-north-1")]
    s3_region: String,

    /// S3 访问密钥 ID（Access Key，统一通过环境变量注入）
    #[arg(long, env = "CATALOG_S3_ACCESS_KEY")]
    s3_access_key: Option<String>,

    /// S3 秘密访问密钥（Secret Key，统一通过环境变量注入）
    #[arg(long, env = "CATALOG_S3_SECRET_KEY")]
    s3_secret_key: Option<String>,

    /// S3 是否采用 Path-Style 路径寻址（私有化 RustFS / MinIO 默认为 true）
    #[arg(long, env = "CATALOG_S3_PATH_STYLE", default_value_t = true)]
    s3_path_style: bool,

    /// 对外公开根 URL（用于构造 STAC links 与 MCP 资源绝对 URL，不信任请求 Host 头）
    #[arg(long, env = "CATALOG_PUBLIC_BASE_URL")]
    public_base_url: Option<String>,

    /// 机器写入与入库管理 Bearer Token
    #[arg(long, env = "CATALOG_AUTH_TOKEN", default_value = "")]
    auth_token: String,

    /// HMAC 传输租约签名密钥（面向 cangling-keeper 分片上传/导出）
    #[arg(
        long,
        env = "CATALOG_LEASE_SECRET",
        default_value = "cangling-catalog-dev-lease-secret"
    )]
    lease_secret: String,

    /// 允许调用 POST /mcp 的浏览器 Origin 白名单（逗号分隔；默认空即拒绝所有浏览器跨域 Origin）
    #[arg(long, env = "CATALOG_MCP_ALLOWED_ORIGINS", default_value = "")]
    mcp_allowed_origins: String,

    /// 可选：对接 cangling-tile 作为持久化瓦片缓存的服务地址（如 http://127.0.0.1:7601）
    #[arg(long, env = "CANGLING_TILE_URL")]
    cangling_tile_url: Option<String>,

    /// 可选：写入 cangling-tile 所需的 Bearer Token
    #[arg(long, env = "CANGLING_TILE_AUTH_TOKEN")]
    cangling_tile_auth_token: Option<String>,

    /// cangling-tile 中用于本编目预览缓存的数据库名
    #[arg(long, env = "CANGLING_TILE_DATABASE", default_value = "catalog")]
    cangling_tile_database: String,

    /// 可选：对接 cangling-map 行政区划与地图服务的根地址（如 http://127.0.0.1:3000）
    #[arg(long, env = "CANGLING_MAP_URL")]
    cangling_map_url: Option<String>,

    /// 可选：本地只读 admin.sqlite 行政区划数据库路径（未配置时自动探测 /data/admin.sqlite 或 ../cangling-map/data/admin.sqlite）
    #[arg(long, env = "CATALOG_ADMIN_SQLITE")]
    admin_sqlite_path: Option<PathBuf>,

    /// 部署级全局开关：是否允许联网查询外部公开卫星目录（涉密/纯内网离线部署设为 false 即硬锁定禁止联网）
    #[arg(
        long,
        env = "CATALOG_ALLOW_ONLINE_SEARCH",
        default_value_t = true,
        action = clap::ArgAction::Set
    )]
    allow_online_search: bool,

    /// 按需自动联网检索所使用的外部标准 STAC Search 地址
    #[arg(
        long,
        env = "CATALOG_ONLINE_STAC_URL",
        default_value = "https://earth-search.aws.element84.com/v1/search"
    )]
    online_stac_url: String,

    /// 按需自动联网检索记录的来源渠道标识
    #[arg(
        long,
        env = "CATALOG_ONLINE_STAC_VENDOR",
        default_value = "EARTH_SEARCH"
    )]
    online_stac_vendor: String,

    /// 按需自动联网检索默认拉取的公开卫星集合（逗号分隔；默认采用免鉴权公网可读的 sentinel-2-l2a）
    #[arg(
        long,
        env = "CATALOG_ONLINE_STAC_COLLECTIONS",
        default_value = "sentinel-2-l2a"
    )]
    online_stac_collections: String,

    /// 允许通过 HTTP 接口触发批量扫描的共享目录根路径白名单（逗号分隔）
    #[arg(long, env = "CATALOG_SCAN_ALLOWED_ROOTS", default_value = "")]
    scan_allowed_roots: String,

    /// 可选：自动化后台盯盘入库目录（未显式指定但配置了 CATALOG_SCAN_ALLOWED_ROOTS 时，自动使用首个根目录下的 incoming_watch 子目录）
    #[arg(long, env = "CATALOG_WATCH_DIR")]
    watch_dir: Option<PathBuf>,

    /// 自动化后台盯盘巡检间隔秒数（最小 5 秒）
    #[arg(long, env = "CATALOG_WATCH_INTERVAL_SECS", default_value_t = 30)]
    watch_interval_secs: u64,

    /// Web 管理控制台管理员 (admin) 初始密码（Argon2id 哈希入库，不存明文）
    #[arg(long, env = "CATALOG_ADMIN_PASSWORD")]
    admin_password: Option<String>,

    /// 是否为管理员会话 Cookie 附加 `Secure` 属性（HTTPS 部署建议开启）
    #[arg(long, env = "CATALOG_SECURE_COOKIES", default_value_t = false)]
    secure_cookies: bool,

    /// 可选：外部解耦 GPU AI 责任格自动提取与训练推理微服务地址（未启动或置空时自动回退至内置纯 Rust 多光谱/双时相提取引擎）
    #[arg(
        long,
        env = "CATALOG_AI_EXTRACT_URL",
        default_value = "http://127.0.0.1:7609"
    )]
    ai_extract_url: String,

    /// 服务器 AI 训练样本集、训练实验工作区与已发布模型权重的统一共享目录（未指定时默认使用 `<CATALOG_DATA_DIR>/ai-shared`）
    #[arg(long, env = "CATALOG_SHARED_AI_DIR")]
    ai_shared_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// 容器探针健康检查
    Healthcheck,
    /// 递归扫描本地或内网 NFS/Samba 共享目录中的存量 GeoTIFF 并幂等入库
    Scan {
        /// 待扫描的影像目录路径
        directory: PathBuf,
        #[arg(long)]
        satellite_id: Option<String>,
        #[arg(long)]
        constellation: Option<String>,
        #[arg(long, default_value_t = 500)]
        max_files: usize,
    },
    /// 重置 Web 管理控制台管理员（或指定本地账号）密码并使历史会话失效
    ResetPassword {
        /// 新密码（至少 8 位），支持 `-p <PASSWORD>` 或 `--password <PASSWORD>`
        #[arg(short = 'p', long)]
        password: String,
        /// 目标账号用户名（默认重置内置管理员 `admin`）
        #[arg(short = 'u', long, default_value = ADMIN_USERNAME)]
        username: String,
    },
    /// 从外部标准 STAC API (如 Earth Search Sentinel-2/Landsat) 幂等同步远端编目与渠道映射
    SyncStac {
        /// STAC Search URL (如 https://earth-search.aws.element84.com/v1/search)
        #[arg(long)]
        url: String,
        #[arg(long, default_value = "EARTH_SEARCH")]
        vendor_code: String,
        /// 逗号分隔的集合名 (如 sentinel-2-l2a)
        #[arg(long, value_delimiter = ',')]
        collections: Vec<String>,
        /// WGS84 范围 west,south,east,north
        #[arg(long)]
        bbox: Option<String>,
        /// RFC3339 时间窗口 (如 2026-08-01T00:00:00Z/2026-08-31T23:59:59Z)
        #[arg(long)]
        datetime: Option<String>,
        #[arg(long, default_value_t = 25)]
        limit: u32,
    },
    /// 将本地 admin.sqlite 或权威 GeoJSON / GeoJSONSeq (.jsonl) 行政区划导入同库 PostGIS 并构建 ST_Subdivide 切分索引
    ImportAdminRegions {
        /// 从既有 admin.sqlite 导入全量多级行政区划
        #[arg(long)]
        sqlite: Option<PathBuf>,
        /// 从标准 GeoJSON 或 GeoJSONSeq (.jsonl/.geojsonl，可由 Shapefile/GeoPackage 经 ogr2ogr -t_srs EPSG:4326 转换) 导入
        #[arg(long)]
        geojson: Option<PathBuf>,
        /// GeoJSON 属性中的区划名称字段名（留空自动识别 name_zh/name/NAME/XZQMC/mc）
        #[arg(long)]
        name_field: Option<String>,
        /// GeoJSON 属性中的行政区划代码字段名（留空自动识别 adcode/ADCODE/PAC/GB/XZQDM）
        #[arg(long)]
        adcode_field: Option<String>,
        /// GeoJSON 属性中的层级字段名（留空自动识别或按行政代码位数推导 2/4/5/6/8/10）
        #[arg(long)]
        level_field: Option<String>,
        /// GeoJSON 未能识别层级时的默认行政层级（如 4=省级, 5=地市, 6=区县, 8=乡镇, 10=村社）
        #[arg(long)]
        default_level: Option<i64>,
        /// GeoJSON 导入记录的 source_id 前缀
        #[arg(long, default_value = "custom")]
        source_prefix: String,
        /// 导入前先清空现有 cc_admin_regions 与 cc_admin_region_subdivided 表
        #[arg(long, default_value_t = false)]
        truncate: bool,
    },
    /// 扫描并修复存量 LOCAL_ARCHIVE 倾斜条带影像的外框（剔除四周 NoData 空白三角区并重算真实面积与快视图）
    RepairFootprints,
}

#[derive(Debug, Clone)]
struct UploadSessionMem {
    file_name: String,
    expected_bytes: Option<u64>,
    expected_sha256: Option<String>,
    received_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicStacSource {
    pub id: String,
    pub name: String,
    pub vendor_code: String,
    pub search_url: String,
    pub collections: Vec<String>,
    pub enabled: bool,
}

fn normalize_public_vendor_code(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .take(32)
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "EXTERNAL_STAC".to_string()
    } else {
        trimmed.to_string()
    }
}

fn default_public_stac_sources(
    primary_url: &str,
    primary_vendor: &str,
    primary_collections: &[String],
) -> Vec<PublicStacSource> {
    let cols = if primary_collections.is_empty() {
        vec!["sentinel-2-l2a".to_string()]
    } else {
        primary_collections.to_vec()
    };
    let clean_url = primary_url.trim().to_string();
    let mut list = vec![PublicStacSource {
        id: "earth-search-aws".to_string(),
        name: "Element84 Earth Search (AWS 公开遥感源)".to_string(),
        vendor_code: normalize_public_vendor_code(primary_vendor),
        search_url: clean_url.clone(),
        collections: cols,
        enabled: true,
    }];
    if !clean_url
        .to_ascii_lowercase()
        .contains("planetarycomputer.microsoft.com")
    {
        list.push(PublicStacSource {
            id: "planetary-computer".to_string(),
            name: "Microsoft Planetary Computer (全球公开光学与 Sentinel-1 SAR 源)".to_string(),
            vendor_code: "PLANETARY_COMPUTER".to_string(),
            search_url: "https://planetarycomputer.microsoft.com/api/stac/v1/search".to_string(),
            collections: vec![
                "sentinel-2-l2a".to_string(),
                "landsat-c2-l2".to_string(),
                "sentinel-1-rtc".to_string(),
            ],
            enabled: false,
        });
    }
    list
}

#[derive(Clone)]
pub struct OnlineSearchPolicy {
    /// 部署期环境变量决定的硬上限（false 时任何人均不可开启联网查询）
    pub deployment_allowed: bool,
    /// 运行时管理员可切换的全局开关（持久化于 catalog_system_settings）
    pub runtime_enabled: Arc<AtomicBool>,
    /// 已配置的公开 STAC 1.0+ 数据源列表（持久化于 catalog_system_settings.public_stac_sources）
    pub sources: Arc<std::sync::RwLock<Vec<PublicStacSource>>>,
}

impl OnlineSearchPolicy {
    pub fn snapshot_sources(&self) -> Vec<PublicStacSource> {
        self.sources.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn active_sources(&self) -> Vec<PublicStacSource> {
        self.snapshot_sources()
            .into_iter()
            .filter(|s| s.enabled)
            .collect()
    }

    pub fn effective_enabled(&self) -> bool {
        self.deployment_allowed
            && self.runtime_enabled.load(Ordering::Relaxed)
            && !self.active_sources().is_empty()
    }

    pub fn active_vendor_summary(&self) -> String {
        let active = self.active_sources();
        if active.is_empty() {
            "NONE".to_string()
        } else {
            active
                .iter()
                .map(|s| s.vendor_code.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    }
}

impl Default for OnlineSearchPolicy {
    fn default() -> Self {
        let defaults = default_public_stac_sources(
            "https://earth-search.aws.element84.com/v1/search",
            "EARTH_SEARCH",
            &["sentinel-2-l2a".to_string()],
        );
        Self {
            deployment_allowed: true,
            runtime_enabled: Arc::new(AtomicBool::new(true)),
            sources: Arc::new(std::sync::RwLock::new(defaults)),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AutoWatchLastRun {
    pub last_scan_at: Option<chrono::DateTime<Utc>>,
    pub scanned_files: usize,
    pub ingested_count: usize,
    pub deduplicated_count: usize,
    pub moved_processed_count: usize,
    pub skipped_transferring_count: usize,
    pub needs_review_count: usize,
    pub failed_count: usize,
    pub last_error: Option<String>,
}

#[derive(Clone)]
pub struct AutoWatchState {
    pub watch_dir: Arc<std::sync::RwLock<Option<PathBuf>>>,
    pub processed_dir: Arc<std::sync::RwLock<Option<PathBuf>>>,
    pub move_to_processed: Arc<AtomicBool>,
    pub interval_secs: Arc<AtomicU64>,
    pub enabled: Arc<AtomicBool>,
    pub running_sweep: Arc<AtomicBool>,
    pub last_run: Arc<RwLock<AutoWatchLastRun>>,
    pub wake_notify: Arc<tokio::sync::Notify>,
    sweep_lock: Arc<tokio::sync::Mutex<()>>,
}

impl AutoWatchState {
    pub fn current_watch_dir(&self) -> Option<PathBuf> {
        self.watch_dir.read().ok().and_then(|g| g.clone())
    }

    pub fn custom_processed_dir(&self) -> Option<PathBuf> {
        self.processed_dir.read().ok().and_then(|g| g.clone())
    }

    pub fn effective_processed_dir(&self) -> Option<PathBuf> {
        self.custom_processed_dir()
            .or_else(|| self.current_watch_dir().map(|wd| wd.join("processed")))
    }

    pub fn active_move_target_dir(&self) -> Option<PathBuf> {
        if self.move_to_processed.load(Ordering::Relaxed) {
            self.effective_processed_dir()
        } else {
            None
        }
    }

    pub fn current_interval_secs(&self) -> u64 {
        self.interval_secs.load(Ordering::Relaxed).max(5)
    }
}

impl Default for AutoWatchState {
    fn default() -> Self {
        Self {
            watch_dir: Arc::new(std::sync::RwLock::new(None)),
            processed_dir: Arc::new(std::sync::RwLock::new(None)),
            move_to_processed: Arc::new(AtomicBool::new(true)),
            interval_secs: Arc::new(AtomicU64::new(30)),
            enabled: Arc::new(AtomicBool::new(false)),
            running_sweep: Arc::new(AtomicBool::new(false)),
            last_run: Arc::new(RwLock::new(AutoWatchLastRun::default())),
            wake_notify: Arc::new(tokio::sync::Notify::new()),
            sweep_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }
}

#[derive(Debug, Clone)]
struct GfWorkerNodeState {
    worker_id: String,
    hostname: String,
    gpu_adapters: Vec<String>,
    is_local_fallback: bool,
    active_job_id: Option<Uuid>,
    active_file_name: Option<String>,
    progress_pct: Option<u8>,
    progress_stage: Option<String>,
    completed_jobs: u64,
    failed_jobs: u64,
    last_heartbeat: std::time::Instant,
    last_seen_at: chrono::DateTime<Utc>,
}

#[derive(Default)]
pub struct GfWorkerRegistry {
    nodes: std::sync::RwLock<HashMap<String, GfWorkerNodeState>>,
    local_fallback_running: AtomicBool,
    realtime: std::sync::OnceLock<RealtimeEventHub>,
}

const GF_WORKER_IDLE_TTL_SECS: u64 = 12;
const GF_WORKER_BUSY_TTL_SECS: u64 = 90;
const GF_WORKER_PRUNE_SECS: u64 = 600;

impl GfWorkerRegistry {
    pub fn attach_realtime(&self, hub: RealtimeEventHub) {
        let _ = self.realtime.set(hub);
    }

    pub fn record_heartbeat(
        &self,
        worker_id: &str,
        hostname: &str,
        gpu_adapters: &[String],
        claimed_job: Option<(Uuid, String)>,
        is_local_fallback: bool,
    ) {
        let mut notify_now = claimed_job.is_some();
        {
            let mut map = self.nodes.write().expect("gf_workers lock");
            let now_inst = std::time::Instant::now();
            let now_utc = Utc::now();
            if map
                .get(worker_id)
                .is_none_or(|n| Self::compute_node_status(n) == "OFFLINE")
            {
                notify_now = true;
            }
            let entry = map
                .entry(worker_id.to_string())
                .or_insert_with(|| GfWorkerNodeState {
                    worker_id: worker_id.to_string(),
                    hostname: hostname.to_string(),
                    gpu_adapters: gpu_adapters.to_vec(),
                    is_local_fallback,
                    active_job_id: None,
                    active_file_name: None,
                    progress_pct: None,
                    progress_stage: None,
                    completed_jobs: 0,
                    failed_jobs: 0,
                    last_heartbeat: now_inst,
                    last_seen_at: now_utc,
                });
            if !hostname.trim().is_empty() {
                entry.hostname = hostname.to_string();
            }
            if !gpu_adapters.is_empty() {
                entry.gpu_adapters = gpu_adapters.to_vec();
            }
            entry.is_local_fallback = is_local_fallback;
            entry.last_heartbeat = now_inst;
            entry.last_seen_at = now_utc;
            if let Some((jid, fname)) = claimed_job {
                entry.active_job_id = Some(jid);
                entry.active_file_name = Some(fname);
                entry.progress_pct = Some(2);
                entry.progress_stage = Some("准备解包高分原始景".into());
            }
        }
        if notify_now && let Some(hub) = self.realtime.get() {
            hub.notify_ingest_pipeline("gf_worker_state", true);
        }
    }

    pub fn record_progress(&self, worker_id: &str, job_id: Uuid, pct: u8, stage: &str) {
        {
            let mut map = self.nodes.write().expect("gf_workers lock");
            let now_inst = std::time::Instant::now();
            let now_utc = Utc::now();
            if let Some(entry) = map.get_mut(worker_id) {
                entry.active_job_id = Some(job_id);
                entry.progress_pct = Some(pct);
                entry.progress_stage = Some(stage.to_string());
                entry.last_heartbeat = now_inst;
                entry.last_seen_at = now_utc;
            }
        }
        if let Some(hub) = self.realtime.get() {
            hub.notify_ingest_pipeline("gf_worker_progress", false);
        }
    }

    pub fn record_complete(&self, worker_id: &str, success: bool) {
        {
            let mut map = self.nodes.write().expect("gf_workers lock");
            let now_inst = std::time::Instant::now();
            let now_utc = Utc::now();
            if let Some(entry) = map.get_mut(worker_id) {
                entry.active_job_id = None;
                entry.active_file_name = None;
                entry.progress_pct = None;
                entry.progress_stage = None;
                if success {
                    entry.completed_jobs += 1;
                } else {
                    entry.failed_jobs += 1;
                }
                entry.last_heartbeat = now_inst;
                entry.last_seen_at = now_utc;
            }
        }
        if let Some(hub) = self.realtime.get() {
            hub.notify_ingest_pipeline("gf_worker_complete", true);
        }
    }

    pub fn remove_worker(&self, worker_id: &str) {
        let mut map = self.nodes.write().expect("gf_workers lock");
        map.remove(worker_id);
    }

    pub fn external_online_count(&self) -> usize {
        let map = self.nodes.read().expect("gf_workers lock");
        map.values()
            .filter(|n| !n.is_local_fallback && Self::compute_node_status(n) != "OFFLINE")
            .count()
    }

    fn compute_node_status(n: &GfWorkerNodeState) -> &'static str {
        let elapsed = n.last_heartbeat.elapsed().as_secs();
        if n.active_job_id.is_some() && elapsed <= GF_WORKER_BUSY_TTL_SECS {
            "BUSY"
        } else if n.active_job_id.is_none() && elapsed <= GF_WORKER_IDLE_TTL_SECS {
            "IDLE"
        } else {
            "OFFLINE"
        }
    }

    pub fn snapshot_json(&self) -> Value {
        {
            let mut map = self.nodes.write().expect("gf_workers lock");
            map.retain(|_, n| n.last_heartbeat.elapsed().as_secs() <= GF_WORKER_PRUNE_SECS);
        }
        let map = self.nodes.read().expect("gf_workers lock");
        let mut list: Vec<&GfWorkerNodeState> = map.values().collect();
        list.sort_by(|a, b| a.worker_id.cmp(&b.worker_id));

        let mut online_count = 0usize;
        let mut external_online_count = 0usize;
        let mut busy_count = 0usize;
        let mut idle_count = 0usize;
        let mut offline_count = 0usize;

        let nodes_json: Vec<Value> = list
            .into_iter()
            .map(|n| {
                let status = Self::compute_node_status(n);
                match status {
                    "BUSY" => {
                        online_count += 1;
                        busy_count += 1;
                        if !n.is_local_fallback {
                            external_online_count += 1;
                        }
                    }
                    "IDLE" => {
                        online_count += 1;
                        idle_count += 1;
                        if !n.is_local_fallback {
                            external_online_count += 1;
                        }
                    }
                    _ => {
                        offline_count += 1;
                    }
                }
                json!({
                    "worker_id": n.worker_id,
                    "hostname": n.hostname,
                    "gpu_adapters": n.gpu_adapters,
                    "is_local_fallback": n.is_local_fallback,
                    "status": status,
                    "active_job_id": n.active_job_id,
                    "active_file_name": n.active_file_name,
                    "progress_pct": n.progress_pct,
                    "progress_stage": n.progress_stage,
                    "completed_jobs": n.completed_jobs,
                    "failed_jobs": n.failed_jobs,
                    "last_seen_at": n.last_seen_at.to_rfc3339(),
                })
            })
            .collect();

        let gf_settings = GfPreprocSettings::from_env();
        let local_bin_ready = gf_settings.bin_path.is_file();

        json!({
            "online_count": online_count,
            "external_online_count": external_online_count,
            "busy_count": busy_count,
            "idle_count": idle_count,
            "offline_count": offline_count,
            "total_tracked": nodes_json.len(),
            "auto_local_fallback": true,
            "local_fallback_running": self.local_fallback_running.load(Ordering::Relaxed),
            "local_binary_available": local_bin_ready,
            "nodes": nodes_json,
        })
    }
}

/// 推送客户端（`cangling-client` 桌面端 / 命令行 Keeper 上传器）在线心跳追踪器。
const CLIENT_PRESENCE_TTL_SECS: u64 = 45;

#[derive(Debug, Clone)]
struct ClientPresenceEntry {
    last_heartbeat: std::time::Instant,
    last_upload_at: Option<std::time::Instant>,
}

#[derive(Default)]
pub struct ClientPresenceRegistry {
    clients: std::sync::RwLock<HashMap<String, ClientPresenceEntry>>,
}

impl ClientPresenceRegistry {
    pub fn record_request(&self, headers: &HeaderMap, path: &str) {
        if path.starts_with("/api/v1/ingest/gf-preproc") {
            return;
        }
        let explicit_id = headers
            .get("x-cangling-client-id")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let ua = headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .unwrap_or("");
        let is_session_upload = path.starts_with("/api/v1/ingest/sessions");

        let client_key = if let Some(cid) = explicit_id {
            format!("cid:{cid}")
        } else if ua.starts_with("cangling-client") || ua.starts_with("cangling-keeper") {
            format!("ua:{ua}")
        } else if is_session_upload && !ua.contains("Mozilla/") {
            format!("upload:{}", if ua.is_empty() { "cli" } else { ua })
        } else {
            return;
        };

        let now = std::time::Instant::now();
        let mut map = self.clients.write().expect("client_presence lock");
        let entry = map.entry(client_key).or_insert(ClientPresenceEntry {
            last_heartbeat: now,
            last_upload_at: None,
        });
        entry.last_heartbeat = now;
        if is_session_upload {
            entry.last_upload_at = Some(now);
        }
        if map.len() > 256 {
            map.retain(|_, v| {
                now.duration_since(v.last_heartbeat).as_secs() <= CLIENT_PRESENCE_TTL_SECS * 2
            });
        }
    }

    pub fn snapshot(&self, active_upload_sessions: usize, active_client_jobs: i64) -> Value {
        let now = std::time::Instant::now();
        let map = self.clients.read().expect("client_presence lock");
        let mut online_count = 0usize;
        let mut uploading_clients = 0usize;
        for entry in map.values() {
            if now.duration_since(entry.last_heartbeat).as_secs() <= CLIENT_PRESENCE_TTL_SECS {
                online_count += 1;
                if entry
                    .last_upload_at
                    .is_some_and(|t| now.duration_since(t).as_secs() <= 15)
                {
                    uploading_clients += 1;
                }
            }
        }
        let job_floor = usize::try_from(active_client_jobs.max(0))
            .unwrap_or(0)
            .min(1);
        let effective_online = online_count
            .max(active_upload_sessions.min(1))
            .max(job_floor);
        let effective_uploading = uploading_clients.max(active_upload_sessions).max(job_floor);
        json!({
            "online_count": effective_online,
            "uploading_count": effective_uploading,
            "active_sessions": active_upload_sessions,
        })
    }
}

fn default_tile_db_name() -> String {
    "catalog".to_string()
}

fn default_true_bool() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BaseDataParamsStored {
    #[serde(default)]
    pub base_data_dir: String,
    #[serde(default)]
    pub default_dem: String,
    #[serde(default)]
    pub default_ref_raster: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TileCacheParamsStored {
    #[serde(default)]
    pub remote_enabled: bool,
    #[serde(default)]
    pub base_url: String,
    #[serde(default = "default_tile_db_name")]
    pub database: String,
    #[serde(default)]
    pub auth_token: Option<String>,
    #[serde(default = "default_true_bool")]
    pub earth_disk_cache_enabled: bool,
}

impl Default for TileCacheParamsStored {
    fn default() -> Self {
        Self {
            remote_enabled: false,
            base_url: String::new(),
            database: default_tile_db_name(),
            auth_token: None,
            earth_disk_cache_enabled: true,
        }
    }
}

fn default_remote_pull_concurrency() -> usize {
    catalog_ingest::DEFAULT_REMOTE_PULL_CONCURRENCY
}

fn default_remote_pull_max_resumes() -> i64 {
    catalog_ingest::DEFAULT_REMOTE_PULL_MAX_RESUMES
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemotePullParamsStored {
    #[serde(default = "default_remote_pull_concurrency")]
    pub max_concurrency: usize,
    #[serde(default = "default_remote_pull_max_resumes")]
    pub max_auto_resumes: i64,
}

impl Default for RemotePullParamsStored {
    fn default() -> Self {
        Self {
            max_concurrency: default_remote_pull_concurrency(),
            max_auto_resumes: default_remote_pull_max_resumes(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemParamsStored {
    #[serde(default)]
    pub base_data: BaseDataParamsStored,
    #[serde(default)]
    pub tile_cache: TileCacheParamsStored,
    #[serde(default)]
    pub remote_pull: RemotePullParamsStored,
    #[serde(default)]
    pub oidc: OidcParamsStored,
}

const SYSTEM_PARAMS_SETTING_KEY: &str = "system_params_config";

fn apply_system_params_runtime(params: &SystemParamsStored, tiles: &CatalogTileService) {
    let opt_path = |raw: &str| -> Option<PathBuf> {
        let s = raw.trim();
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    };
    catalog_ingest::update_gf_base_data_overrides(
        Some(opt_path(&params.base_data.base_data_dir)),
        Some(opt_path(&params.base_data.default_dem)),
        Some(opt_path(&params.base_data.default_ref_raster)),
    );

    let next_remote =
        if params.tile_cache.remote_enabled && !params.tile_cache.base_url.trim().is_empty() {
            let db = if params.tile_cache.database.trim().is_empty() {
                "catalog".to_string()
            } else {
                params.tile_cache.database.trim().to_string()
            };
            Some(CanglingTileCacheConfig {
                base_url: params.tile_cache.base_url.trim().to_string(),
                database: db,
                auth_token: params
                    .tile_cache
                    .auth_token
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned),
            })
        } else {
            None
        };
    tiles.set_remote_cache(next_remote);
    tiles.set_earth_disk_cache_enabled(params.tile_cache.earth_disk_cache_enabled);
    catalog_ingest::set_remote_pull_runtime_limits(
        params.remote_pull.max_concurrency,
        params.remote_pull.max_auto_resumes,
    );
}

struct CachedRfModelEntry {
    model: Arc<catalog_tile::TrainedRfModel>,
    use_basemap: bool,
    basemap_url: Option<String>,
    last_used: std::time::Instant,
}

#[derive(Clone)]
pub struct AppState {
    pub repo: Option<CatalogRepository>,
    pub storage: PosixStorage,
    pub admin_regions: AdminRegionService,
    pub online_policy: OnlineSearchPolicy,
    pub auto_watch: AutoWatchState,
    pub gf_workers: Arc<GfWorkerRegistry>,
    pub client_presence: Arc<ClientPresenceRegistry>,
    pub tiles: CatalogTileService,
    pub mcp_cfg: McpConfig,
    pub public_base_url: String,
    pub auth_token: Arc<str>,
    pub admin_auth: AdminAuthService,
    pub oidc_runtime: OidcRuntimeHandle,
    pub lease_signer: LeaseSigner,
    pub scan_allowed_roots: Arc<[PathBuf]>,
    pub system_params: Arc<std::sync::RwLock<SystemParamsStored>>,
    pub ai_extract_url: Option<String>,
    pub ai_shared_dir: PathBuf,
    pub ai_http_client: reqwest::Client,
    pub realtime: RealtimeEventHub,
    pub web_dir: Option<PathBuf>,
    upload_sessions: Arc<RwLock<HashMap<Uuid, UploadSessionMem>>>,
    rf_model_cache: Arc<RwLock<HashMap<Uuid, CachedRfModelEntry>>>,
    ml_assist_sem: Arc<tokio::sync::Semaphore>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if matches!(cli.command, Some(Commands::Healthcheck)) {
        return run_healthcheck(cli.addr);
    }

    let filter = std::env::var("RUST_LOG")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "catalog_server=info,catalog_tile=info,tower_http=info".into());
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new(filter))
        .init();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(async_main(cli))
}

async fn async_main(cli: Cli) -> Result<()> {
    if let Some(Commands::ResetPassword { password, username }) = cli.command {
        let db_url = cli
            .database_url
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "执行 reset-password 必须配置 DATABASE_URL 环境变量或传入 --database-url"
                )
            })?;
        let r = CatalogRepository::connect(db_url, cli.db_max_connections)
            .await
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        if !cli.skip_migrate {
            r.migrate()
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        }
        let admin_auth = AdminAuthService::init(Some(r), None, cli.secure_cookies)
            .await
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let target_user = username.trim();
        if target_user.is_empty() || target_user == ADMIN_USERNAME {
            admin_auth
                .reset_admin_password(&password)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            println!("已重置管理员账户 ({ADMIN_USERNAME}) 密码，所有旧会话已失效。");
        } else {
            admin_auth
                .set_user_password(target_user, &password)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            println!("已重置用户账户 ({target_user}) 密码，所有旧会话已失效。");
        }
        return Ok(());
    }

    let mut storage = PosixStorage::init(&cli.data_dir)
        .await
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;

    if let Some(s3_ep) = cli
        .s3_endpoint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let s3 = S3Storage::init(S3Config {
            endpoint: s3_ep.to_string(),
            public_endpoint: cli.s3_public_endpoint.clone(),
            bucket: cli.s3_bucket.clone(),
            region: cli.s3_region.clone(),
            access_key: cli.s3_access_key.clone().unwrap_or_default(),
            secret_key: cli.s3_secret_key.clone().unwrap_or_default(),
            path_style: cli.s3_path_style,
        })
        .await
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        configure_gdal_vsis3(&s3);
        storage = storage.with_s3(s3);
    }

    let repo = if let Some(db_url) = cli.database_url.as_ref().filter(|s| !s.trim().is_empty()) {
        let r = CatalogRepository::connect(db_url, cli.db_max_connections)
            .await
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        if !cli.skip_migrate {
            r.migrate()
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            tracing::info!("PostgreSQL + PostGIS 数据库迁移与星座字典初始化已完成");
        }
        Some(r)
    } else {
        tracing::warn!(
            "未配置 DATABASE_URL：以无数据库模式启动（可用于健康检查、静态控制台、MCP 握手及分片存储验证）"
        );
        None
    };

    if let Some(Commands::Scan {
        directory,
        satellite_id,
        constellation,
        max_files,
    }) = cli.command
    {
        let repo = repo.ok_or_else(|| anyhow::anyhow!("执行 scan 子命令必须配置 DATABASE_URL"))?;
        let report = scan_shared_directory_and_ingest(
            &repo,
            &storage,
            &directory,
            None,
            LocalRasterIngestOptions {
                satellite_id,
                constellation,
                ..Default::default()
            },
            max_files,
        )
        .await
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    if let Some(Commands::RepairFootprints) = cli.command {
        let repo = repo.ok_or_else(|| {
            anyhow::anyhow!("执行 repair-footprints 子命令必须配置 DATABASE_URL")
        })?;
        let report = repair_local_archive_footprints(&repo, &storage)
            .await
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    if let Some(Commands::ImportAdminRegions {
        sqlite,
        geojson,
        name_field,
        adcode_field,
        level_field,
        default_level,
        source_prefix,
        truncate,
    }) = cli.command
    {
        let repo = repo.ok_or_else(|| {
            anyhow::anyhow!("执行 import-admin-regions 子命令必须配置 DATABASE_URL")
        })?;
        let svc = AdminRegionService::init(Some(repo.pool().clone()), None, None).await;
        let report = if let Some(ref sqlite_path) = sqlite {
            svc.import_sqlite_to_postgis(sqlite_path, truncate)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string()))?
        } else if let Some(ref geojson_path) = geojson {
            let opts = GeojsonImportOptions {
                name_field,
                adcode_field,
                level_field,
                default_level,
                source_prefix,
                truncate_first: truncate,
            };
            svc.import_geojson_to_postgis(geojson_path, &opts)
                .await
                .map_err(|e| anyhow::anyhow!(e.to_string()))?
        } else {
            bail!("请通过 --sqlite <admin.sqlite> 或 --geojson <file.geojson|file.jsonl> 指定导入源");
        };
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    if let Some(Commands::SyncStac {
        url,
        vendor_code,
        collections,
        bbox,
        datetime,
        limit,
    }) = cli.command
    {
        let repo =
            repo.ok_or_else(|| anyhow::anyhow!("执行 sync-stac 子命令必须配置 DATABASE_URL"))?;
        let parsed_bbox = match bbox {
            Some(ref raw) if !raw.trim().is_empty() => {
                let parts: Vec<f64> = raw
                    .split(',')
                    .map(|s| s.trim().parse::<f64>())
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|e| anyhow::anyhow!("解析 --bbox 失败: {e}"))?;
                if parts.len() != 4 {
                    bail!("--bbox 必须包含 4 个逗号分隔数字: west,south,east,north");
                }
                Some([parts[0], parts[1], parts[2], parts[3]])
            }
            _ => None,
        };
        let report = sync_external_stac_search(
            &repo,
            &StacSyncRequest {
                search_url: url,
                vendor_code,
                collections,
                bbox: parsed_bbox,
                datetime,
                limit,
                default_constellation: None,
                default_satellite_id: None,
                max_cloud_cover: None,
            },
        )
        .await
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    let public_base_url = cli
        .public_base_url
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("http://127.0.0.1:{}", cli.addr.port()));

    let allowed_origins: Vec<String> = cli
        .mcp_allowed_origins
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();

    let scan_allowed_roots: Vec<PathBuf> = cli
        .scan_allowed_roots
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();

    let admin_auth = AdminAuthService::init(
        repo.clone(),
        cli.admin_password.as_deref(),
        cli.secure_cookies,
    )
    .await
    .map_err(|e| anyhow::anyhow!(e.to_string()))?;

    let admin_regions = AdminRegionService::init(
        repo.as_ref().map(|r| r.pool().clone()),
        cli.cangling_map_url.as_deref(),
        cli.admin_sqlite_path.as_deref(),
    )
    .await;

    let initial_runtime_online = if !cli.allow_online_search {
        false
    } else if let Some(ref r) = repo {
        r.get_system_setting_bool("online_search_enabled")
            .await
            .ok()
            .flatten()
            .unwrap_or(true)
    } else {
        true
    };
    let default_online_collections: Vec<String> = cli
        .online_stac_collections
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    let seed_sources = default_public_stac_sources(
        cli.online_stac_url.trim(),
        cli.online_stac_vendor.trim(),
        &default_online_collections,
    );
    let initial_sources: Vec<PublicStacSource> = if let Some(ref r) = repo {
        r.get_system_setting_json("public_stac_sources")
            .await
            .ok()
            .flatten()
            .and_then(|val| {
                if let Some(arr) = val.get("sources") {
                    serde_json::from_value::<Vec<PublicStacSource>>(arr.clone()).ok()
                } else {
                    serde_json::from_value::<Vec<PublicStacSource>>(val).ok()
                }
            })
            .unwrap_or(seed_sources)
    } else {
        seed_sources
    };
    let online_policy = OnlineSearchPolicy {
        deployment_allowed: cli.allow_online_search,
        runtime_enabled: Arc::new(AtomicBool::new(initial_runtime_online)),
        sources: Arc::new(std::sync::RwLock::new(initial_sources)),
    };

    let default_watch_dir: Option<PathBuf> = cli
        .watch_dir
        .clone()
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(|| scan_allowed_roots.first().map(|r| r.join("incoming_watch")));

    let persisted_watch_cfg = if let Some(ref r) = repo {
        r.get_system_setting_json("auto_watch_config")
            .await
            .ok()
            .flatten()
    } else {
        None
    };

    let resolved_watch_dir: Option<PathBuf> = match persisted_watch_cfg
        .as_ref()
        .and_then(|v| v.get("watch_dir"))
        .and_then(Value::as_str)
    {
        Some(saved) if saved.trim().is_empty() => None,
        Some(saved) => Some(PathBuf::from(saved.trim())),
        None => default_watch_dir,
    };

    let resolved_watch_interval: u64 = persisted_watch_cfg
        .as_ref()
        .and_then(|v| v.get("interval_secs"))
        .and_then(Value::as_u64)
        .map(|v| v.clamp(5, 86_400))
        .unwrap_or_else(|| cli.watch_interval_secs.clamp(5, 86_400));

    let resolved_move_to_processed: bool = persisted_watch_cfg
        .as_ref()
        .and_then(|v| v.get("move_to_processed"))
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let resolved_custom_processed_dir: Option<PathBuf> = persisted_watch_cfg
        .as_ref()
        .and_then(|v| v.get("processed_dir"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    if let Some(ref cfg_val) = persisted_watch_cfg {
        catalog_ingest::update_gf_runtime_overrides(
            cfg_val.get("gf_emit_visual_cog").and_then(Value::as_bool),
            cfg_val.get("gf_cog_compress").and_then(Value::as_str),
            cfg_val.get("gf_pan_sharpen").and_then(Value::as_str),
            cfg_val.get("gf_target_crs").and_then(Value::as_str),
        );
    }

    if let Some(ref wd) = resolved_watch_dir
        && let Err(err) = std::fs::create_dir_all(wd)
    {
        tracing::warn!(
            watch_dir = %wd.display(),
            error = %err,
            "自动创建后台盯盘入库目录失败，后续巡检时将重试"
        );
    }
    let initial_auto_watch_enabled = if resolved_watch_dir.is_none() {
        false
    } else if let Some(ref r) = repo {
        r.get_system_setting_bool("auto_watch_ingest_enabled")
            .await
            .ok()
            .flatten()
            .unwrap_or(true)
    } else {
        false
    };
    let auto_watch = AutoWatchState {
        watch_dir: Arc::new(std::sync::RwLock::new(resolved_watch_dir)),
        processed_dir: Arc::new(std::sync::RwLock::new(resolved_custom_processed_dir)),
        move_to_processed: Arc::new(AtomicBool::new(resolved_move_to_processed)),
        interval_secs: Arc::new(AtomicU64::new(resolved_watch_interval)),
        enabled: Arc::new(AtomicBool::new(initial_auto_watch_enabled)),
        running_sweep: Arc::new(AtomicBool::new(false)),
        last_run: Arc::new(RwLock::new(AutoWatchLastRun::default())),
        wake_notify: Arc::new(tokio::sync::Notify::new()),
        sweep_lock: Arc::new(tokio::sync::Mutex::new(())),
    };

    let (env_base_dir, env_default_dem, env_default_ref) =
        catalog_ingest::current_gf_base_data_config();
    let env_tile_url = cli
        .cangling_tile_url
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let env_remote_pull_concurrency = std::env::var("CATALOG_REMOTE_PULL_CONCURRENCY")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .map(|n| {
            n.clamp(
                catalog_ingest::MIN_REMOTE_PULL_CONCURRENCY,
                catalog_ingest::MAX_REMOTE_PULL_CONCURRENCY,
            )
        })
        .unwrap_or(catalog_ingest::DEFAULT_REMOTE_PULL_CONCURRENCY);
    let env_oidc = OidcParamsStored::from_env();
    let mut initial_sys_params = SystemParamsStored {
        base_data: BaseDataParamsStored {
            base_data_dir: env_base_dir
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            default_dem: env_default_dem
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            default_ref_raster: env_default_ref
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        },
        tile_cache: TileCacheParamsStored {
            remote_enabled: !env_tile_url.is_empty(),
            base_url: env_tile_url,
            database: if cli.cangling_tile_database.trim().is_empty() {
                "catalog".to_string()
            } else {
                cli.cangling_tile_database.trim().to_string()
            },
            auth_token: cli
                .cangling_tile_auth_token
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned),
            earth_disk_cache_enabled: true,
        },
        remote_pull: RemotePullParamsStored {
            max_concurrency: env_remote_pull_concurrency,
            max_auto_resumes: catalog_ingest::DEFAULT_REMOTE_PULL_MAX_RESUMES,
        },
        oidc: env_oidc.clone(),
    };

    if let Some(ref r) = repo
        && let Some(saved_val) = r
            .get_system_setting_json(SYSTEM_PARAMS_SETTING_KEY)
            .await
            .ok()
            .flatten()
        && let Ok(mut saved_cfg) = serde_json::from_value::<SystemParamsStored>(saved_val)
    {
        if saved_cfg.oidc.issuer_url.trim().is_empty() && !env_oidc.issuer_url.trim().is_empty() {
            saved_cfg.oidc = env_oidc;
        }
        initial_sys_params = saved_cfg;
    }

    let tiles = CatalogTileService::new(None);
    apply_system_params_runtime(&initial_sys_params, &tiles);
    let oidc_runtime =
        OidcRuntimeHandle::new(initial_sys_params.oidc.clone(), cli.secure_cookies);

    let ai_extract_url = {
        let trimmed = cli.ai_extract_url.trim().trim_end_matches('/');
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") || trimmed == "off" {
            None
        } else {
            Some(trimmed.to_string())
        }
    };
    let ai_http_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let ai_shared_dir = cli
        .ai_shared_dir
        .clone()
        .unwrap_or_else(|| cli.data_dir.join("ai-shared"));
    for sub in ["sample-sets", "training-runs", "published-models", "pretrained"] {
        let _ = std::fs::create_dir_all(ai_shared_dir.join(sub));
    }

    let realtime = RealtimeEventHub::new();
    let gf_workers = Arc::new(GfWorkerRegistry::default());
    gf_workers.attach_realtime(realtime.clone());

    let web_dir = cli.web_dir.filter(|p| !p.as_os_str().is_empty());
    if let Some(dir) = &web_dir {
        tracing::info!(web_dir = %dir.display(), "开发期前端磁盘热读取已启用 (CATALOG_WEB_DIR)");
    }

    let state = AppState {
        repo,
        storage,
        admin_regions,
        online_policy,
        auto_watch,
        gf_workers,
        client_presence: Arc::new(ClientPresenceRegistry::default()),
        tiles,
        mcp_cfg: McpConfig {
            public_base_url: public_base_url.clone(),
            allowed_origins,
        },
        public_base_url,
        auth_token: Arc::from(cli.auth_token),
        admin_auth,
        oidc_runtime,
        lease_signer: LeaseSigner::new(cli.lease_secret),
        scan_allowed_roots: Arc::from(scan_allowed_roots),
        system_params: Arc::new(std::sync::RwLock::new(initial_sys_params)),
        ai_extract_url,
        ai_shared_dir,
        ai_http_client,
        realtime,
        web_dir,
        upload_sessions: Arc::new(RwLock::new(HashMap::new())),
        rf_model_cache: Arc::new(RwLock::new(HashMap::new())),
        ml_assist_sem: Arc::new(tokio::sync::Semaphore::new(2)),
    };

    spawn_realtime_watchdog(state.clone());

    if state.repo.is_some() {
        let bg_state = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            loop {
                if bg_state.auto_watch.enabled.load(Ordering::Relaxed)
                    && bg_state.auto_watch.current_watch_dir().is_some()
                    && let Err(err) = run_auto_watch_sweep_once(&bg_state).await
                {
                    tracing::warn!(error = %err, "后台自动盯盘入库巡检执行失败");
                }
                let wait_secs = bg_state.auto_watch.current_interval_secs();
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(wait_secs)) => {}
                    _ = bg_state.auto_watch.wake_notify.notified() => {}
                }
            }
        });
    }

    if state.repo.is_some() {
        let bg_state = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            loop {
                recover_orphaned_ingest_jobs(&bg_state).await;
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
        });

        // 守护巡检：当队列中存在待处理高分任务且当前无任何在线外部 Worker 时，自动拉起本机进程消费队列
        let gf_watchdog_state = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(4)).await;
            loop {
                ensure_gf_fallback_processor(&gf_watchdog_state);
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
    }

    tracing::info!(
        addr = %cli.addr,
        data_dir = %cli.data_dir.display(),
        db_connected = state.repo.is_some(),
        remote_tile_cache = state.tiles.remote_cache_enabled(),
        "cangling-catalog 启动就绪"
    );

    if let Some(ref repo) = state.repo {
        repo.append_system_log_quiet(
            "system",
            "INFO",
            "SERVER_START",
            "system",
            Some(&cli.addr.to_string()),
            &format!("ImageBot 空间数据编目中心服务启动就绪（监听 {}）", cli.addr),
            &json!({
                "addr": cli.addr.to_string(),
                "data_dir": cli.data_dir.display().to_string(),
                "remote_tile_cache": state.tiles.remote_cache_enabled(),
            }),
        )
        .await;
    }

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(cli.addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

pub fn build_router(state: AppState) -> Router {
    let mcp_routes = Router::new()
        .route("/mcp", post(mcp_post_handler).get(mcp_method_not_allowed))
        .layer(RequestBodyLimitLayer::new(32 * 1024));

    let upload_routes = Router::new()
        .route("/api/v1/ingest/sessions", post(create_upload_session))
        .route(
            "/api/v1/ingest/sessions/{job_id}",
            get(get_upload_session)
                .patch(upload_session_chunk)
                .delete(cancel_upload_session),
        )
        .route(
            "/api/v1/ingest/sessions/{job_id}/complete",
            post(complete_upload_session),
        )
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024));

    Router::new()
        .route("/", get(ui_index))
        .route("/welcome", get(ui_welcome))
        .route("/ui/{*path}", get(ui_asset))
        .route("/health", get(health_handler))
        // Web 管理控制台多用户会话鉴权、个人资料、自管 Token 与账号管理 API
        .route("/api/v1/auth/status", get(api_auth_status))
        .route("/api/v1/auth/login", post(api_auth_login))
        .route("/api/v1/auth/oidc/login", get(api_auth_oidc_login))
        .route("/api/v1/auth/oidc/callback", get(api_auth_oidc_callback))
        .route("/api/v1/auth/logout", post(api_auth_logout))
        .route(
            "/api/v1/auth/change-password",
            post(api_auth_change_password),
        )
        .route(
            "/api/v1/auth/profile",
            get(api_get_my_profile).patch(api_update_my_profile),
        )
        .route(
            "/api/v1/auth/tokens",
            get(api_list_my_tokens).post(api_create_my_personal_token),
        )
        .route(
            "/api/v1/auth/tokens/{token_id}",
            delete(api_revoke_my_personal_token),
        )
        .route(
            "/api/v1/auth/dataset-tokens/{token_id}",
            delete(api_revoke_my_issued_dataset_token),
        )
        .route("/api/v1/users", get(api_list_users).post(api_create_user))
        .route(
            "/api/v1/admin/system-logs",
            get(api_admin_list_system_logs),
        )
        .route("/api/v1/users/directory", get(api_search_user_directory))
        .route(
            "/api/v1/users/{username}/password",
            post(api_admin_reset_user_password),
        )
        .route(
            "/api/v1/users/{username}/disabled",
            post(api_admin_set_user_disabled),
        )
        // 标准 STAC API v1 端点
        .route("/stac/v1", get(stac_landing))
        .route("/stac/v1/collections", get(stac_collections))
        .route("/stac/v1/search", post(stac_search))
        .route("/stac/v1/items/{id}", get(stac_get_item))
        // 编目管理与检索 API
        .route(
            "/api/v1/settings/online-search",
            get(api_get_online_search_setting).post(api_set_online_search_setting),
        )
        .route(
            "/api/v1/settings/system-params",
            get(api_get_system_params).post(api_set_system_params),
        )
        .route(
            "/api/v1/settings/system-params/probe-base-data",
            post(api_probe_base_data_dir),
        )
        .route(
            "/api/v1/settings/system-params/test-tile-cache",
            post(api_test_tile_cache),
        )
        .route(
            "/api/v1/settings/system-params/test-oidc",
            post(api_test_oidc_setting),
        )
        .route(
            "/api/v1/settings/system-params/clear-earth-cache",
            post(api_clear_earth_cache),
        )
        .route(
            "/api/v1/settings/public-sources",
            post(api_upsert_public_stac_source),
        )
        .route(
            "/api/v1/settings/public-sources/{id}",
            delete(api_delete_public_stac_source),
        )
        .route(
            "/api/v1/admin/regions/search",
            get(api_search_admin_regions),
        )
        .route(
            "/api/v1/admin/regions/locate",
            get(api_locate_admin_region),
        )
        .route(
            "/api/v1/admin/regions/stats",
            get(api_get_admin_region_stats),
        )
        .route(
            "/api/v1/admin/regions/import-batch",
            post(api_import_admin_regions_batch).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route(
            "/api/v1/admin/regions/rebuild-subdivided",
            post(api_rebuild_admin_regions_subdivided),
        )
        .route(
            "/api/v1/admin/regions/{id}/boundary",
            get(api_get_admin_region_boundary),
        )
        .route("/api/v1/constellations", get(list_constellations))
        .route("/api/v1/satellites", get(list_satellites))
        .route(
            "/api/v1/satellites/{satellite_id}/orbit",
            get(api_satellite_orbit),
        )
        .route(
            "/api/v1/satellites/{satellite_id}/tle",
            post(api_import_satellite_tle),
        )
        .route("/api/v1/items/search", post(api_search_items))
        .route(
            "/api/v1/items/online-discover",
            post(api_online_discover_items),
        )
        .route(
            "/api/v1/items/{id}",
            get(api_get_item).delete(api_delete_item),
        )
        .route(
            "/api/v1/items/{id}/quicklook.webp",
            get(api_item_quicklook_webp),
        )
        .route(
            "/api/v1/items/{id}/footprint.geojson",
            get(api_item_footprint_geojson),
        )
        .route(
            "/api/v1/items/{id}/earth-overlay",
            get(api_item_earth_overlay_meta),
        )
        .route(
            "/api/v1/items/{id}/earth-overlay.png",
            get(api_item_earth_overlay_png),
        )
        .route(
            "/api/v1/items/{id}/derived-assets",
            post(api_register_derived_asset),
        )
        .route(
            "/api/v1/items/{id}/assets/{asset_key}",
            get(api_download_item_asset),
        )
        .route(
            "/api/v1/items/{id}/assets/{asset_key}/presign",
            get(api_presign_item_asset),
        )
        .route("/api/v1/items/{id}/pull", post(api_pull_remote_item))
        .route("/api/v1/items/{id}/stats", get(api_item_raster_stats))
        .route("/api/v1/items/{id}/probe", get(api_item_raster_probe))
        .route("/api/v1/items/{id}/transect", post(api_item_raster_transect))
        .route("/api/v1/ingest/items", post(api_ingest_scene_metadata))
        .route("/api/v1/ingest/stats", get(api_get_ingest_stats))
        .route(
            "/api/v1/ingest/auto-watch",
            get(api_get_auto_watch_status).post(api_update_auto_watch),
        )
        .route("/api/v1/ingest/jobs", get(api_list_ingest_jobs))
        .route("/api/v1/ingest/jobs/{job_id}", get(api_get_ingest_job))
        .route(
            "/api/v1/ingest/jobs/{job_id}/resolve-review",
            post(api_resolve_review_ingest_job),
        )
        .route(
            "/api/v1/ingest/jobs/{job_id}/reimport",
            post(api_reimport_ingest_job),
        )
        .route(
            "/api/v1/ingest/scan-directory",
            post(api_scan_shared_directory),
        )
        .route("/api/v1/ingest/sync-stac", post(api_sync_external_stac))
        // 统一空间数据预处理引擎 (cangling-data) 多机分布式队列与 Worker 协调接口（同时兼容历史 /gf-preproc/* 与统一 /data-preproc/*）
        .route(
            "/api/v1/ingest/data-preproc/enqueue",
            post(api_enqueue_gf_preproc),
        )
        .route(
            "/api/v1/ingest/data-preproc/claim",
            post(api_claim_gf_preproc_job),
        )
        .route(
            "/api/v1/ingest/data-preproc/{job_id}/progress",
            post(api_progress_gf_preproc_job),
        )
        .route(
            "/api/v1/ingest/data-preproc/{job_id}/complete",
            post(api_complete_gf_preproc_job),
        )
        .route(
            "/api/v1/ingest/data-preproc/workers",
            get(api_list_gf_preproc_workers),
        )
        .route(
            "/api/v1/ingest/gf-preproc/enqueue",
            post(api_enqueue_gf_preproc),
        )
        .route(
            "/api/v1/ingest/gf-preproc/claim",
            post(api_claim_gf_preproc_job),
        )
        .route(
            "/api/v1/ingest/gf-preproc/{job_id}/progress",
            post(api_progress_gf_preproc_job),
        )
        .route(
            "/api/v1/ingest/gf-preproc/{job_id}/complete",
            post(api_complete_gf_preproc_job),
        )
        .route(
            "/api/v1/ingest/gf-preproc/workers",
            get(api_list_gf_preproc_workers),
        )
        // 自有动态栅格瓦片、数据集动态镶嵌瓦片与 PostGIS MVT 景框瓦片
        .route(
            "/tiles/raster/{item_id}/{z}/{x}/{y_ext}",
            get(tile_raster_xyz),
        )
        .route(
            "/tiles/dataset/{code_or_id}/{z}/{x}/{y_ext}",
            get(tile_dataset_mosaic_xyz),
        )
        .route(
            "/tiles/dataset-asset/{code_or_id}/{asset_id}/{z}/{x}/{y_ext}",
            get(tile_dataset_asset_xyz),
        )
        .route(
            "/tiles/footprints/{z}/{x}/{y_pbf}",
            get(tile_footprints_mvt),
        )
        // 面向 AI 模型与 cangling-daemon 的供数接口
        .route(
            "/api/v1/model/items/{item_id}/raster-source",
            get(model_raster_source),
        )
        .route(
            "/api/v1/model/items/{item_id}/patch",
            get(model_extract_patch),
        )
        .route(
            "/api/v1/model/datasets",
            get(api_list_model_datasets).post(api_create_model_dataset),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}",
            get(api_get_model_dataset_detail)
                .patch(api_update_model_dataset)
                .delete(api_delete_model_dataset),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/freeze",
            post(api_freeze_model_dataset),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/unfreeze",
            post(api_unfreeze_model_dataset),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/manifest",
            get(api_get_model_dataset_manifest),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/mosaic-info",
            get(api_get_dataset_mosaic_info),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/items/reorder",
            post(api_reorder_model_dataset_items),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/logs",
            get(api_list_dataset_activity_logs),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/earth-overlay.png",
            get(api_get_dataset_earth_overlay_png),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/stats",
            get(api_dataset_raster_stats),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/probe",
            get(api_dataset_raster_probe),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/transect",
            post(api_dataset_raster_transect),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/collaborators",
            get(api_list_dataset_collaborators).post(api_upsert_dataset_collaborators),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/collaborators/{username}",
            delete(api_remove_dataset_collaborator),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/tokens",
            get(api_list_dataset_tokens).post(api_create_dataset_token),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/tokens/{token_id}",
            patch(api_update_dataset_token).delete(api_revoke_dataset_token),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/classes",
            put(api_update_dataset_classes),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples",
            get(api_list_dataset_samples)
                .post(api_create_dataset_samples)
                .delete(api_clear_dataset_samples),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples/road-buffer",
            post(api_create_road_buffer_dataset_sample),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples/split",
            post(api_split_dataset_samples),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples/erase",
            post(api_erase_dataset_samples),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples/resolve-overlaps",
            post(api_resolve_dataset_sample_overlaps),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples/break",
            post(api_break_dataset_samples_by_cutter),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples/merge",
            post(api_merge_dataset_samples),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples/batch-class",
            post(api_batch_update_dataset_samples_class),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples/mask.png",
            get(api_get_dataset_samples_mask_png),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples/export-patches.zip",
            get(api_export_dataset_grid_patches_zip),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/grid",
            get(api_get_dataset_grid),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/grid/config",
            put(api_update_dataset_grid_config),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/grid/activate",
            post(api_activate_dataset_grid),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/grid/assign",
            post(api_assign_unassigned_dataset_grid),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/grid/cells",
            patch(api_update_dataset_grid_cells).delete(api_delete_dataset_grid_cells),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/grid/cells/{cell_id}/ai-extract",
            post(api_ai_extract_dataset_grid_cell),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/ml-assist/kmeans",
            post(api_ml_assist_kmeans).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/ml-assist/rf/train-predict",
            post(api_ml_assist_rf_train_predict).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/ml-assist/rf/predict-cells",
            post(api_ml_assist_rf_predict_cells).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/samples/{sample_id}",
            patch(api_update_dataset_sample).delete(api_delete_dataset_sample),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/assets",
            get(api_list_dataset_assets).post(api_create_dataset_asset),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/assets/{asset_id}",
            delete(api_delete_dataset_asset),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/assets/{asset_id}/download",
            get(api_download_dataset_asset),
        )
        .route(
            "/api/v1/model/label-catalog",
            get(api_list_global_label_catalog).post(api_upsert_global_label_catalog),
        )
        .route(
            "/api/v1/model/label-catalog/{class_id}",
            delete(api_delete_global_label_catalog),
        )
        .route(
            "/api/v1/model/sample-projects",
            get(api_list_sample_projects).post(api_create_sample_project),
        )
        .route(
            "/api/v1/model/sample-projects/{project_code_or_id}",
            get(api_get_sample_project)
                .patch(api_update_sample_project)
                .delete(api_delete_sample_project),
        )
        .route(
            "/api/v1/model/sample-projects/{project_code_or_id}/members",
            get(api_list_sample_project_members).post(api_upsert_sample_project_members),
        )
        .route(
            "/api/v1/model/sample-projects/{project_code_or_id}/members/{username}",
            delete(api_remove_sample_project_member),
        )
        .route(
            "/api/v1/model/sample-projects/{project_code_or_id}/export.zip",
            get(api_export_sample_project_zip),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/assets/{asset_id}/presign",
            get(api_presign_dataset_asset),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/assets/{asset_id}/promote-to-samples",
            post(api_promote_dataset_asset_to_samples),
        )
        .route("/api/v1/earth-cache", get(api_earth_resource_cache))
        .route("/api/v1/ws/events", get(realtime_ws::api_ws_events))
        .merge(training_api::build_training_routes())
        .merge(mcp_routes)
        .merge(upload_routes)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            track_client_presence_middleware,
        ))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn track_client_presence_middleware(
    State(state): State<AppState>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    state
        .client_presence
        .record_request(req.headers(), req.uri().path());
    next.run(req).await
}

async fn ui_index(
    State(state): State<AppState>,
    axum::extract::RawQuery(raw_query): axum::extract::RawQuery,
    headers: HeaderMap,
) -> Response {
    let is_authed = try_resolve_request_principal(&headers, &state)
        .await
        .ok()
        .flatten()
        .is_some();
    if !is_authed {
        let target = match raw_query {
            Some(q) if !q.is_empty() => format!("/welcome?{q}"),
            _ => "/welcome".to_string(),
        };
        return Redirect::temporary(&target).into_response();
    }
    serve_web_file(&state, "index.html", &headers).await
}

async fn ui_welcome(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let is_authed = try_resolve_request_principal(&headers, &state)
        .await
        .ok()
        .flatten()
        .is_some();
    if is_authed {
        return Redirect::temporary("/").into_response();
    }
    serve_web_file(&state, "welcome.html", &headers).await
}

async fn ui_asset(
    State(state): State<AppState>,
    Path(path): Path<String>,
    headers: HeaderMap,
) -> Response {
    serve_web_file(&state, &path, &headers).await
}

fn sanitize_web_rel_path(path: &str) -> Option<PathBuf> {
    let trimmed = path.trim_start_matches('/');
    if trimmed.is_empty() || trimmed.contains('\\') {
        return None;
    }
    let mut rel = PathBuf::new();
    for comp in std::path::Path::new(trimmed).components() {
        match comp {
            std::path::Component::Normal(seg) => rel.push(seg),
            _ => return None,
        }
    }
    Some(rel)
}

fn client_accepts_encoding(req_headers: &HeaderMap, encoding: &str) -> bool {
    req_headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|s| {
            s.split(',')
                .any(|part| part.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case(encoding))
        })
        .unwrap_or(false)
}

async fn serve_web_file(state: &AppState, path: &str, req_headers: &HeaderMap) -> Response {
    if let Some(web_dir) = &state.web_dir
        && let Some(rel) = sanitize_web_rel_path(path)
    {
        // 对三维地球 WASM 优先返回预压缩 dist/cangling_desktop_bg.wasm.{br,gz}，零 CPU 压缩开销
        if path == "earth/pkg/cangling_desktop_bg.wasm" {
            let precomp = if client_accepts_encoding(req_headers, "br") {
                Some(("dist/cangling_desktop_bg.wasm.br", "br"))
            } else if client_accepts_encoding(req_headers, "gzip") {
                Some(("dist/cangling_desktop_bg.wasm.gz", "gzip"))
            } else {
                None
            };
            if let Some((pre_rel, enc)) = precomp {
                let pre_path = web_dir.join(pre_rel);
                if let Ok(bytes) = tokio::fs::read(&pre_path).await {
                    let hash = Sha256::digest(&bytes);
                    let etag = format!("\"{}-{}\"", hex_encode(&hash[..16]), enc);
                    let cache_control = "public, max-age=31536000, immutable";
                    if let Some(inm) = req_headers
                        .get(header::IF_NONE_MATCH)
                        .and_then(|v| v.to_str().ok())
                        && inm.split(',').any(|tag| tag.trim() == etag)
                    {
                        return (
                            StatusCode::NOT_MODIFIED,
                            [
                                (header::ETAG, etag),
                                (header::CACHE_CONTROL, cache_control.to_string()),
                                (header::VARY, "Accept-Encoding".to_string()),
                            ],
                        )
                            .into_response();
                    }
                    return (
                        StatusCode::OK,
                        [
                            (header::CONTENT_TYPE, "application/wasm".to_string()),
                            (header::CONTENT_ENCODING, enc.to_string()),
                            (header::VARY, "Accept-Encoding".to_string()),
                            (header::ETAG, etag),
                            (header::CACHE_CONTROL, cache_control.to_string()),
                            (
                                axum::http::HeaderName::from_static("x-web-source"),
                                "disk-precompressed".to_string(),
                            ),
                        ],
                        bytes,
                    )
                        .into_response();
                }
            }
        }
        let disk_path = web_dir.join(rel);
        if let Ok(bytes) = tokio::fs::read(&disk_path).await {
            let hash = Sha256::digest(&bytes);
            let etag = format!("\"{}\"", hex_encode(&hash[..16]));
            let is_versioned_pkg = path.starts_with("earth/pkg/");
            let cache_control = if is_versioned_pkg {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            if let Some(inm) = req_headers
                .get(header::IF_NONE_MATCH)
                .and_then(|v| v.to_str().ok())
                && inm.split(',').any(|tag| tag.trim() == etag)
            {
                return (
                    StatusCode::NOT_MODIFIED,
                    [
                        (header::ETAG, etag),
                        (header::CACHE_CONTROL, cache_control.to_string()),
                    ],
                )
                    .into_response();
            }
            let is_wasm = path.ends_with(".wasm");
            let content_type = if is_wasm {
                "application/wasm".to_string()
            } else {
                mime_guess::from_path(path)
                    .first_or_octet_stream()
                    .as_ref()
                    .to_string()
            };
            let raw_len_str = bytes.len().to_string();
            return (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, content_type),
                    (header::ETAG, etag),
                    (header::CACHE_CONTROL, cache_control.to_string()),
                    (
                        axum::http::HeaderName::from_static("x-uncompressed-length"),
                        raw_len_str,
                    ),
                    (
                        axum::http::HeaderName::from_static("x-web-source"),
                        "disk".to_string(),
                    ),
                ],
                bytes,
            )
                .into_response();
        }
    }
    serve_embedded_file(path, req_headers)
}

fn serve_embedded_file(path: &str, req_headers: &HeaderMap) -> Response {
    // 生产单二进制模式下，对三维地球 WASM 优先零拷贝返回预压缩 dist/cangling_desktop_bg.wasm.{br,gz}
    if path == "earth/pkg/cangling_desktop_bg.wasm" {
        let precomp = if client_accepts_encoding(req_headers, "br")
            && EmbeddedWebAssets::get("dist/cangling_desktop_bg.wasm.br").is_some()
        {
            Some(("dist/cangling_desktop_bg.wasm.br", "br"))
        } else if client_accepts_encoding(req_headers, "gzip")
            && EmbeddedWebAssets::get("dist/cangling_desktop_bg.wasm.gz").is_some()
        {
            Some(("dist/cangling_desktop_bg.wasm.gz", "gzip"))
        } else {
            None
        };
        if let Some((pre_path, enc)) = precomp
            && let Some(file) = EmbeddedWebAssets::get(pre_path)
        {
            let etag = format!("\"{}-{}\"", hex_encode(&file.metadata.sha256_hash()[..16]), enc);
            let cache_control = "public, max-age=31536000, immutable";
            if let Some(inm) = req_headers
                .get(header::IF_NONE_MATCH)
                .and_then(|v| v.to_str().ok())
                && inm.split(',').any(|tag| tag.trim() == etag)
            {
                return (
                    StatusCode::NOT_MODIFIED,
                    [
                        (header::ETAG, etag),
                        (header::CACHE_CONTROL, cache_control.to_string()),
                        (header::VARY, "Accept-Encoding".to_string()),
                    ],
                )
                    .into_response();
            }
            return (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "application/wasm".to_string()),
                    (header::CONTENT_ENCODING, enc.to_string()),
                    (header::VARY, "Accept-Encoding".to_string()),
                    (header::ETAG, etag),
                    (header::CACHE_CONTROL, cache_control.to_string()),
                ],
                file.data.into_owned(),
            )
                .into_response();
        }
    }

    // 生产单二进制模式下，若存在 esbuild 构建的压缩产物 dist/*.min.*，则透明优先提供压缩包
    let resolved_path = match path {
        "app.js" if EmbeddedWebAssets::get("dist/app.min.js").is_some() => "dist/app.min.js",
        "styles.css" if EmbeddedWebAssets::get("dist/styles.min.css").is_some() => {
            "dist/styles.min.css"
        }
        _ => path,
    };
    match EmbeddedWebAssets::get(resolved_path) {
        Some(file) => {
            let is_wasm = path.ends_with(".wasm");
            let is_versioned_pkg = path.starts_with("earth/pkg/");
            let etag = format!("\"{}\"", hex_encode(&file.metadata.sha256_hash()[..16]));
            // 带显式版本号（?v=N）的 earth/pkg/* 资源启用长效 immutable 缓存以充分复用 V8 WASM 编译缓存；其余走 ETag 强校验
            let cache_control = if is_versioned_pkg {
                "public, max-age=31536000, immutable"
            } else {
                "public, max-age=0, must-revalidate"
            };
            if let Some(inm) = req_headers
                .get(header::IF_NONE_MATCH)
                .and_then(|v| v.to_str().ok())
                && inm.split(',').any(|tag| tag.trim() == etag)
            {
                return (
                    StatusCode::NOT_MODIFIED,
                    [
                        (header::ETAG, etag),
                        (header::CACHE_CONTROL, cache_control.to_string()),
                    ],
                )
                    .into_response();
            }

            let content_type = if is_wasm {
                "application/wasm".to_string()
            } else {
                mime_guess::from_path(path)
                    .first_or_octet_stream()
                    .as_ref()
                    .to_string()
            };
            let raw_len_str = file.data.len().to_string();
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, content_type),
                    (header::ETAG, etag),
                    (header::CACHE_CONTROL, cache_control.to_string()),
                    (
                        axum::http::HeaderName::from_static("x-uncompressed-length"),
                        raw_len_str,
                    ),
                ],
                file.data.into_owned(),
            )
                .into_response()
        }
        None => (StatusCode::NOT_FOUND, "Not Found").into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct EarthCacheQuery {
    u: String,
}

async fn api_earth_resource_cache(
    State(state): State<AppState>,
    Query(q): Query<EarthCacheQuery>,
    req_headers: HeaderMap,
) -> Result<Response, ApiError> {
    let etag = format!(
        "\"{}\"",
        &hex_encode(&Sha256::digest(q.u.trim().as_bytes()))[..20]
    );
    if let Some(inm) = req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        && inm.split(',').any(|tag| tag.trim() == etag)
    {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [
                (header::ETAG, etag),
                (
                    header::CACHE_CONTROL,
                    "public, max-age=604800, stale-while-revalidate=86400".to_string(),
                ),
            ],
        )
            .into_response());
    }

    let (bytes, disk_hit) = state
        .tiles
        .get_or_fetch_earth_resource(state.storage.root(), &q.u)
        .await?;

    let ct = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"\xFF\xD8\xFF") {
        "image/jpeg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"{") || bytes.starts_with(b"[") {
        "application/json"
    } else {
        "application/octet-stream"
    };

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, ct.to_string()),
            (header::ETAG, etag),
            (
                header::CACHE_CONTROL,
                "public, max-age=604800, stale-while-revalidate=86400".to_string(),
            ),
            (
                header::HeaderName::from_static("x-earth-cache"),
                if disk_hit { "HIT" } else { "MISS" }.to_string(),
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn health_handler(State(state): State<AppState>) -> impl IntoResponse {
    let db_info = match &state.repo {
        Some(repo) => repo.database_health_info().await.ok(),
        None => None,
    };
    let db_ok = db_info.is_some();
    Json(json!({
        "status": "ok",
        "service": "cangling-catalog",
        "version": env!("CARGO_PKG_VERSION"),
        "git_sha": option_env!("CATALOG_GIT_SHA").filter(|s| !s.is_empty()),
        "database_connected": db_ok,
        "database_name": db_info.as_ref().map(|d| d.database_name.as_str()),
        "postgres_version": db_info.as_ref().map(|d| d.postgres_version.as_str()),
        "postgis_version": db_info.as_ref().and_then(|d| d.postgis_version.as_deref()),
        "remote_tile_cache": state.tiles.remote_cache_enabled(),
        "storage_backend": state.storage.active_backend_kind().as_db_str(),
        "s3_bucket": state.storage.s3().map(|s| s.bucket()),
        "admin_regions_available": state.admin_regions.is_available(),
        "admin_regions_source": state.admin_regions.active_source_label(),
        "online_search_deployment_allowed": state.online_policy.deployment_allowed,
        "online_search_runtime_enabled": state.online_policy.runtime_enabled.load(Ordering::Relaxed),
        "online_search_enabled": state.online_policy.effective_enabled(),
        "online_search_active_sources": state.online_policy.active_sources().len(),
        "online_search_vendor": state.online_policy.active_vendor_summary(),
    }))
}

// ---------------- Web 控制台管理员会话鉴权 ----------------

#[derive(Debug, Deserialize)]
struct AdminLoginRequest {
    #[serde(default = "default_admin_username")]
    username: String,
    password: String,
}

fn default_admin_username() -> String {
    ADMIN_USERNAME.to_string()
}

async fn api_auth_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let oidc_cfg = state.oidc_runtime.current_config().await;
    let oidc_enabled = oidc_cfg.is_effective();
    let configured = state.admin_auth.is_configured().await? || oidc_enabled;
    let principal = try_resolve_request_principal(&headers, &state).await?;
    let profile = match (principal.as_ref(), state.repo.as_ref()) {
        (Some(p), Some(repo)) if p.username != MACHINE_PRINCIPAL => {
            repo.get_user_profile(&p.username).await.ok().flatten()
        }
        _ => None,
    };
    let display_name = profile
        .as_ref()
        .and_then(|pr| pr.display_name.as_deref())
        .or_else(|| principal.as_ref().and_then(|p| p.display_name.as_deref()));
    let auth_source = profile
        .as_ref()
        .map(|pr| pr.auth_source.as_str())
        .or_else(|| principal.as_ref().map(|p| p.auth_source.as_str()));
    Ok(Json(json!({
        "configured": configured,
        "authenticated": principal.is_some(),
        "username": principal.as_ref().map(|p| p.username.as_str()),
        "role": principal.as_ref().map(|p| p.role.as_str()),
        "display_name": display_name,
        "email": profile.as_ref().and_then(|pr| pr.email.as_deref()),
        "auth_source": auth_source,
        "token_permission": principal.as_ref().and_then(|p| p.token_permission.as_deref()),
        "oidc_enabled": oidc_enabled,
        "oidc_issuer": if oidc_enabled { Some(oidc_cfg.issuer_url) } else { None },
        "oidc_auto_redirect": oidc_enabled && oidc_cfg.auto_redirect,
    })))
}

async fn api_auth_login(
    State(state): State<AppState>,
    Json(req): Json<AdminLoginRequest>,
) -> Result<Response, ApiError> {
    if !state.admin_auth.is_configured().await? {
        return Err(CatalogError::Conflict(
            "服务尚未配置本地管理员密码，请设置 CATALOG_ADMIN_PASSWORD 或执行 reset-password 子命令"
                .into(),
        )
        .into());
    }
    let Some((token, principal)) = state.admin_auth.login(&req.username, &req.password).await?
    else {
        emit_system_log(
            &state,
            "auth",
            "WARN",
            "LOGIN_FAILED",
            req.username.trim(),
            Some(req.username.trim()),
            format!("账号「{}」本地登录失败（密码错误或账号已停用）", req.username.trim()),
            json!({ "username": req.username.trim(), "auth_source": "local" }),
        );
        return Err(CatalogError::Unauthorized("用户名或密码错误，或账号已被停用".into()).into());
    };
    emit_system_log(
        &state,
        "auth",
        "INFO",
        "LOGIN_LOCAL",
        &principal.username,
        Some(&principal.username),
        format!("用户「{}」({}) 通过本地密码登录系统", principal.username, principal.role),
        json!({ "username": principal.username, "role": principal.role, "auth_source": principal.auth_source }),
    );
    let cookie = state.admin_auth.build_session_set_cookie(&token);
    let cookie_val = HeaderValue::from_str(&cookie)
        .map_err(|_| CatalogError::Internal("生成会话 Cookie 头失败".into()))?;
    let local_marker = state.oidc_runtime.build_session_marker_cookie("local");
    let mut resp = (
        StatusCode::OK,
        Json(json!({
            "authenticated": true,
            "username": principal.username,
            "role": principal.role,
            "display_name": principal.display_name,
            "auth_source": principal.auth_source,
        })),
    )
        .into_response();
    resp.headers_mut().append(header::SET_COOKIE, cookie_val);
    if let Ok(mv) = HeaderValue::from_str(&local_marker) {
        resp.headers_mut().append(header::SET_COOKIE, mv);
    }
    Ok(resp)
}

fn resolve_browser_origin(headers: &HeaderMap, fallback_public_base_url: &str) -> String {
    let fallback = fallback_public_base_url.trim().trim_end_matches('/');
    let candidate = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(|s| s.trim_end_matches('/').to_string())
        .or_else(|| {
            let host = headers
                .get("x-forwarded-host")
                .or_else(|| headers.get(header::HOST))
                .and_then(|v| v.to_str().ok())?
                .split(',')
                .next()?
                .trim();
            if host.is_empty() {
                return None;
            }
            let proto = headers
                .get("x-forwarded-proto")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.split(',').next())
                .map(str::trim)
                .filter(|p| *p == "https" || *p == "http")
                .unwrap_or_else(|| {
                    if fallback.starts_with("https://") {
                        "https"
                    } else {
                        "http"
                    }
                });
            Some(format!("{proto}://{host}"))
        });

    if let Some(orig) = candidate {
        let is_loopback = orig.starts_with("http://127.0.0.1:")
            || orig == "http://127.0.0.1"
            || orig.starts_with("http://localhost:")
            || orig == "http://localhost";
        if orig.eq_ignore_ascii_case(fallback) || is_loopback {
            return orig;
        }
    }
    fallback.to_string()
}

fn encode_uri_query_val(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn build_oidc_error_redirect(state: &AppState, msg: &str) -> Response {
    let loc = format!("/?oidc_error={}", encode_uri_query_val(msg));
    let mut resp = Redirect::to(&loc).into_response();
    if let Ok(clear_val) = HeaderValue::from_str(&state.oidc_runtime.build_tx_clear_cookie()) {
        resp.headers_mut().append(header::SET_COOKIE, clear_val);
    }
    resp
}

/// 弹窗模式回调结果页：通过 postMessage / BroadcastChannel / localStorage 通知发起页后自动关闭。
fn build_oidc_popup_result_page(ok: bool, error: Option<&str>) -> String {
    let payload = serde_json::to_string(&json!({
        "type": "imagebot-oidc",
        "ok": ok,
        "error": error,
    }))
    .unwrap_or_else(|_| "{\"type\":\"imagebot-oidc\",\"ok\":false}".to_string())
    .replace("</", "<\\/");
    let escape = |raw: &str| {
        raw.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let (title, message) = if ok {
        ("登录成功".to_string(), "已完成统一身份认证，正在返回影像工厂…".to_string())
    } else {
        (
            "登录未完成".to_string(),
            escape(error.unwrap_or("统一身份认证失败，请重试")),
        )
    };
    let accent = if ok { "#00A86B" } else { "#B42318" };
    format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{title} · 影像工厂 ImageBot</title>
<style>
  html, body {{ margin: 0; height: 100%; background: #F4F8F6; color: #0B2A20;
    font-family: "PingFang SC", "Noto Sans SC", "Microsoft YaHei", system-ui, sans-serif; }}
  main {{ height: 100%; display: flex; align-items: center; justify-content: center; padding: 24px; box-sizing: border-box; }}
  .card {{ width: 100%; max-width: 340px; padding: 28px 24px; background: #fff; border: 1px solid rgba(0,168,107,0.22);
    box-shadow: 0 18px 40px -26px rgba(11,42,32,0.35); text-align: center; }}
  .mark {{ width: 40px; height: 40px; margin: 0 auto 14px; display: flex; align-items: center; justify-content: center;
    border: 1.5px solid {accent}; color: {accent}; }}
  h1 {{ margin: 0 0 8px; font-size: 18px; }}
  p {{ margin: 0; font-size: 13.5px; line-height: 1.6; color: #4F6B62; word-break: break-word; }}
  .actions {{ margin-top: 18px; display: none; gap: 10px; justify-content: center; }}
  .actions.show {{ display: flex; }}
  button, a.btn {{ height: 34px; padding: 0 14px; font-size: 13.5px; border: 1px solid {accent}; background: {accent};
    color: #fff; cursor: pointer; text-decoration: none; display: inline-flex; align-items: center; }}
  a.btn.secondary {{ background: #fff; color: #0B2A20; border-color: rgba(79,107,98,0.35); }}
</style>
</head>
<body>
<main>
  <div class="card">
    <div class="mark" aria-hidden="true">{icon}</div>
    <h1>{title}</h1>
    <p id="msg">{message}</p>
    <div class="actions" id="actions">
      <button type="button" onclick="window.close()">关闭窗口</button>
      <a class="btn secondary" href="{fallback}">在此窗口继续</a>
    </div>
  </div>
</main>
<script>
(function () {{
  var payload = {payload};
  try {{ if (window.opener && !window.opener.closed) window.opener.postMessage(payload, window.location.origin); }} catch (e) {{}}
  try {{ if ("BroadcastChannel" in window) {{ var bc = new BroadcastChannel("imagebot-oidc"); bc.postMessage(payload); bc.close(); }} }} catch (e) {{}}
  try {{
    payload.ts = Date.now();
    localStorage.setItem("imagebot-oidc-result", JSON.stringify(payload));
    setTimeout(function () {{ try {{ localStorage.removeItem("imagebot-oidc-result"); }} catch (e) {{}} }}, 1500);
  }} catch (e) {{}}
  setTimeout(function () {{ try {{ window.close(); }} catch (e) {{}} }}, {close_delay});
  setTimeout(function () {{
    document.getElementById("actions").className = "actions show";
    {extra_hint}
  }}, {close_delay} + 600);
}})();
</script>
</body>
</html>"#,
        title = title,
        message = message,
        accent = accent,
        icon = if ok { "&#10003;" } else { "!" },
        payload = payload,
        fallback = if ok { "/" } else { "/welcome?login=1" },
        close_delay = if ok { 250 } else { 2600 },
        extra_hint = if ok {
            r#"document.getElementById("msg").textContent = "登录已完成，可以关闭此窗口返回影像工厂。";"#
        } else {
            ""
        },
    )
}

fn build_oidc_fail(state: &AppState, popup: bool, msg: &str) -> Response {
    if !popup {
        return build_oidc_error_redirect(state, msg);
    }
    let mut resp = (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        build_oidc_popup_result_page(false, Some(msg)),
    )
        .into_response();
    if let Ok(clear_val) = HeaderValue::from_str(&state.oidc_runtime.build_tx_clear_cookie()) {
        resp.headers_mut().append(header::SET_COOKIE, clear_val);
    }
    resp
}

#[derive(Debug, Default, Deserialize)]
struct OidcLoginQuery {
    popup: Option<String>,
}

async fn api_auth_oidc_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(lq): Query<OidcLoginQuery>,
) -> Result<Response, ApiError> {
    let popup = matches!(lq.popup.as_deref().map(str::trim), Some("1" | "true" | "yes"));
    let (cfg, client) = state.oidc_runtime.get_or_discover().await?;
    let origin = resolve_browser_origin(&headers, &state.public_base_url);
    let redirect_uri = format!("{origin}/api/v1/auth/oidc/callback");
    let scopes = if cfg.scopes.trim().is_empty() {
        DEFAULT_OIDC_SCOPES
    } else {
        cfg.scopes.trim()
    };
    let init = client
        .build_authorization_url(cfg.client_id.trim(), &redirect_uri, scopes)
        .map_err(|e| {
            CatalogError::InvalidInput(format!("构造 OIDC 授权跳转地址失败: {e}"))
        })?;
    let tx = OidcBrowserTx {
        state: init.state,
        nonce: init.nonce,
        code_verifier: init.code_verifier,
        redirect_uri,
        exp: Utc::now().timestamp() + OIDC_TX_TTL_SECS,
        popup,
    };
    let tx_cookie = state.oidc_runtime.build_tx_set_cookie(&tx)?;
    let tx_cookie_val = HeaderValue::from_str(&tx_cookie)
        .map_err(|_| CatalogError::Internal("构造 OIDC 事务 Cookie 失败".into()))?;
    let mut resp = Redirect::to(&init.authorization_url).into_response();
    resp.headers_mut().append(header::SET_COOKIE, tx_cookie_val);
    Ok(resp)
}

#[derive(Debug, Deserialize)]
struct OidcCallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

async fn api_auth_oidc_callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<OidcCallbackQuery>,
) -> Response {
    let tx_res = state.oidc_runtime.verify_tx_cookie(&headers);
    let popup = tx_res.as_ref().map(|t| t.popup).unwrap_or(false);
    if let Some(err) = q.error.as_deref() {
        let desc = q.error_description.as_deref().unwrap_or(err);
        return build_oidc_fail(&state, popup, &format!("统一身份授权未通过: {desc}"));
    }
    let Some(code) = q.code.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return build_oidc_fail(&state, popup, "OIDC 回调缺少授权码 (code)");
    };
    let Some(returned_state) = q.state.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return build_oidc_fail(&state, popup, "OIDC 回调缺少防伪状态参数 (state)");
    };

    let tx = match tx_res {
        Ok(t) => t,
        Err(e) => return build_oidc_fail(&state, popup, &e.to_string()),
    };
    if !auth_core::constant_time_eq_str(&tx.state, returned_state) {
        return build_oidc_fail(&state, popup, "OIDC state 校验不匹配，疑似重放或跨站请求");
    }

    let (cfg, client) = match state.oidc_runtime.get_or_discover().await {
        Ok(pair) => pair,
        Err(e) => return build_oidc_fail(&state, popup, &e.to_string()),
    };

    let secret = cfg
        .client_secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let (token_resp, id_claims_opt) = match client
        .exchange_code(
            cfg.client_id.trim(),
            secret,
            code,
            &tx.redirect_uri,
            &tx.code_verifier,
            Some(&tx.nonce),
        )
        .await
    {
        Ok(res) => res,
        Err(e) => {
            tracing::warn!(error = %e, "OIDC 授权码换取令牌失败");
            return build_oidc_fail(&state, popup, &format!("换取统一身份令牌失败: {e}"));
        }
    };

    let (sub, pref_username, display_name, email, roles) = if let Some(idc) = id_claims_opt {
        (
            idc.sub,
            idc.preferred_username,
            idc.name,
            idc.email,
            idc.roles.unwrap_or_default(),
        )
    } else {
        match client.fetch_userinfo(&token_resp.access_token).await {
            Ok(ui) => (
                ui.sub,
                ui.preferred_username,
                ui.name,
                ui.email,
                ui.roles.unwrap_or_default(),
            ),
            Err(e) => {
                return build_oidc_fail(
                    &state,
                    popup,
                    &format!("读取 OIDC UserInfo 用户资料失败: {e}"),
                );
            }
        }
    };

    let candidate_username = sanitize_oidc_username(
        pref_username
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&sub),
    );
    let is_admin = !cfg.admin_role.trim().is_empty()
        && roles.iter().any(|r| r == cfg.admin_role.trim());
    let mapped_role = if is_admin {
        "admin"
    } else {
        cfg.default_role.as_str()
    };

    let effective_username = if let Some(ref repo) = state.repo {
        match repo
            .upsert_oidc_console_user(
                &candidate_username,
                &sub,
                mapped_role,
                cfg.sync_role_on_login,
                display_name.as_deref(),
                email.as_deref(),
            )
            .await
        {
            Ok((uname, _role, _disp, is_disabled)) => {
                if is_disabled {
                    return build_oidc_fail(&state, popup, "该账号已在编目中心被停用");
                }
                uname
            }
            Err(e) => return build_oidc_fail(&state, popup, &e.to_string()),
        }
    } else {
        candidate_username
    };

    let session_token = match state
        .admin_auth
        .issue_external_session(&effective_username)
        .await
    {
        Ok(tok) => tok,
        Err(e) => return build_oidc_fail(&state, popup, &format!("签发本地会话失败: {e}")),
    };

    let session_cookie = state.admin_auth.build_session_set_cookie(&session_token);
    let clear_tx_cookie = state.oidc_runtime.build_tx_clear_cookie();
    let sso_marker = state
        .oidc_runtime
        .build_session_marker_cookie(token_resp.id_token.as_deref().unwrap_or("oidc"));
    let mut resp = if popup {
        (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            build_oidc_popup_result_page(true, None),
        )
            .into_response()
    } else {
        Redirect::to("/?oidc_login=ok").into_response()
    };
    if let Ok(v) = HeaderValue::from_str(&session_cookie) {
        resp.headers_mut().append(header::SET_COOKIE, v);
    }
    if let Ok(mv) = HeaderValue::from_str(&sso_marker) {
        resp.headers_mut().append(header::SET_COOKIE, mv);
    }
    if let Ok(v) = HeaderValue::from_str(&clear_tx_cookie) {
        resp.headers_mut().append(header::SET_COOKIE, v);
    }
    tracing::info!(
        username = %effective_username,
        oidc_sub = %sub,
        mapped_role = %mapped_role,
        "OIDC 单点登录成功并签发编目控制台会话"
    );
    emit_system_log(
        &state,
        "auth",
        "INFO",
        "LOGIN_OIDC",
        &effective_username,
        Some(&effective_username),
        format!("用户「{effective_username}」({mapped_role}) 通过 OIDC 单点登录系统"),
        json!({ "username": effective_username, "oidc_sub": sub, "role": mapped_role }),
    );
    resp
}

fn list_raster_files_shallow(dir: &std::path::Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in rd.flatten().take(128) {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "vrt" | "tif" | "tiff" | "gtx")
            && let Some(name) = p.file_name().and_then(|n| n.to_str())
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    names
}

fn list_admin_region_files(root: &std::path::Path) -> Vec<Value> {
    let mut found = Vec::new();
    for top_name in ["admin.sqlite", "admin.sql", "admin.sql.gz", "admin.db"] {
        let p = root.join(top_name);
        if let Ok(meta) = std::fs::metadata(&p)
            && meta.is_file()
        {
            found.push(json!({
                "name": top_name,
                "rel_path": top_name,
                "size_bytes": meta.len(),
            }));
        }
    }
    let admin_sub = root.join("admin");
    if let Ok(rd) = std::fs::read_dir(&admin_sub) {
        let mut sub_entries: Vec<(String, u64)> = Vec::new();
        for entry in rd.flatten().take(64) {
            let p = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = fname.to_ascii_lowercase();
            if lower.ends_with(".sqlite")
                || lower.ends_with(".sql")
                || lower.ends_with(".sql.gz")
                || lower.ends_with(".db")
                || lower.ends_with(".geojson")
            {
                sub_entries.push((fname.to_string(), meta.len()));
            }
        }
        sub_entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (fname, sz) in sub_entries {
            found.push(json!({
                "name": fname,
                "rel_path": format!("admin/{fname}"),
                "size_bytes": sz,
            }));
        }
    }
    found
}

fn probe_base_data_inventory(
    base_data_dir: &str,
    default_dem: &str,
    default_ref_raster: &str,
    admin_regions: &AdminRegionService,
) -> Value {
    let trimmed = base_data_dir.trim();
    let dem_override_trim = default_dem.trim();
    let ref_override_trim = default_ref_raster.trim();
    let dem_override_exists =
        !dem_override_trim.is_empty() && std::path::Path::new(dem_override_trim).is_file();
    let ref_override_exists =
        !ref_override_trim.is_empty() && std::path::Path::new(ref_override_trim).is_file();
    let admin_active_source = admin_regions.active_source_label();
    let admin_postgis_count = admin_regions.postgis_region_count();
    let admin_mounted_sqlite_path = admin_regions
        .local_sqlite_path()
        .map(|p| p.to_string_lossy().to_string());
    let admin_mounted_sqlite_bytes = admin_regions
        .local_sqlite_path()
        .and_then(|p| std::fs::metadata(p).ok().map(|m| m.len()));

    if trimmed.is_empty() {
        return json!({
            "configured": false,
            "exists": false,
            "dem_ready": dem_override_exists,
            "china_cop30_vrt": false,
            "global_etopo_vrt": false,
            "custom_dem_files": [],
            "geoid_files": [],
            "ref_dom_files": [],
            "admin_files": [],
            "admin_active_source": admin_active_source,
            "admin_postgis_count": admin_postgis_count,
            "admin_mounted_sqlite_path": admin_mounted_sqlite_path,
            "admin_mounted_sqlite_bytes": admin_mounted_sqlite_bytes,
            "dem_override_exists": dem_override_exists,
            "ref_override_exists": ref_override_exists,
        });
    }

    let root = std::path::Path::new(trimmed);
    if !root.is_dir() {
        return json!({
            "configured": true,
            "exists": false,
            "dem_ready": dem_override_exists,
            "china_cop30_vrt": false,
            "global_etopo_vrt": false,
            "custom_dem_files": [],
            "geoid_files": [],
            "ref_dom_files": [],
            "admin_files": [],
            "admin_active_source": admin_active_source,
            "admin_postgis_count": admin_postgis_count,
            "admin_mounted_sqlite_path": admin_mounted_sqlite_path,
            "admin_mounted_sqlite_bytes": admin_mounted_sqlite_bytes,
            "dem_override_exists": dem_override_exists,
            "ref_override_exists": ref_override_exists,
        });
    }

    let dem_dir = root.join("dem");
    let china_cop30 = dem_dir.join("china_cop30.vrt").is_file();
    let global_etopo = dem_dir.join("global_etopo2022.vrt").is_file();
    let custom_dems = list_raster_files_shallow(&dem_dir.join("custom"));
    let geoid_files = list_raster_files_shallow(&root.join("geoid"));
    let ref_dom_files = list_raster_files_shallow(&root.join("ref"));
    let admin_files = list_admin_region_files(root);
    let dem_ready = china_cop30 || global_etopo || !custom_dems.is_empty() || dem_override_exists;

    json!({
        "configured": true,
        "exists": true,
        "dem_ready": dem_ready,
        "china_cop30_vrt": china_cop30,
        "global_etopo_vrt": global_etopo,
        "custom_dem_files": custom_dems,
        "geoid_files": geoid_files,
        "ref_dom_files": ref_dom_files,
        "admin_files": admin_files,
        "admin_active_source": admin_active_source,
        "admin_postgis_count": admin_postgis_count,
        "admin_mounted_sqlite_path": admin_mounted_sqlite_path,
        "admin_mounted_sqlite_bytes": admin_mounted_sqlite_bytes,
        "dem_override_exists": dem_override_exists,
        "ref_override_exists": ref_override_exists,
    })
}

fn measure_earth_cache_stats(data_root: &std::path::Path) -> (u64, u64) {
    let cache_dir = data_root.join("earth_cache");
    let Ok(top_rd) = std::fs::read_dir(&cache_dir) else {
        return (0, 0);
    };
    let mut files = 0u64;
    let mut total_bytes = 0u64;
    for bucket in top_rd.flatten() {
        let bp = bucket.path();
        if bp.is_dir() {
            if let Ok(sub_rd) = std::fs::read_dir(&bp) {
                for f in sub_rd.flatten() {
                    if let Ok(meta) = f.metadata()
                        && meta.is_file()
                    {
                        let name = f.file_name();
                        if !name.to_string_lossy().starts_with('.') {
                            files += 1;
                            total_bytes += meta.len();
                        }
                    }
                }
            }
        } else if let Ok(meta) = bucket.metadata()
            && meta.is_file()
        {
            files += 1;
            total_bytes += meta.len();
        }
    }
    (files, total_bytes)
}

fn build_system_params_public_json(state: &AppState, cfg: &SystemParamsStored) -> Value {
    let probe = probe_base_data_inventory(
        &cfg.base_data.base_data_dir,
        &cfg.base_data.default_dem,
        &cfg.base_data.default_ref_raster,
        &state.admin_regions,
    );
    let (earth_files, earth_bytes) = measure_earth_cache_stats(state.storage.root());
    let has_token = cfg
        .tile_cache
        .auth_token
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_oidc_secret = cfg
        .oidc
        .client_secret
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let oidc_redirect_uri = format!(
        "{}/api/v1/auth/oidc/callback",
        state.public_base_url.trim_end_matches('/')
    );
    let rp_stats = catalog_ingest::remote_pull_runtime_stats();
    json!({
        "base_data": {
            "base_data_dir": cfg.base_data.base_data_dir,
            "default_dem": cfg.base_data.default_dem,
            "default_ref_raster": cfg.base_data.default_ref_raster,
            "inventory": probe,
        },
        "tile_cache": {
            "remote_enabled": cfg.tile_cache.remote_enabled,
            "remote_effective": state.tiles.remote_cache_enabled(),
            "base_url": cfg.tile_cache.base_url,
            "database": cfg.tile_cache.database,
            "has_auth_token": has_token,
            "earth_disk_cache_enabled": cfg.tile_cache.earth_disk_cache_enabled,
            "earth_cache_files": earth_files,
            "earth_cache_bytes": earth_bytes,
            "earth_cache_dir": state.storage.root().join("earth_cache").to_string_lossy(),
        },
        "remote_pull": {
            "max_concurrency": rp_stats.max_concurrency,
            "max_auto_resumes": rp_stats.max_auto_resumes,
            "active_running": rp_stats.active_running,
            "waiting_queued": rp_stats.waiting_queued,
            "min_concurrency": catalog_ingest::MIN_REMOTE_PULL_CONCURRENCY,
            "max_concurrency_limit": catalog_ingest::MAX_REMOTE_PULL_CONCURRENCY,
            "max_auto_resumes_limit": catalog_ingest::MAX_REMOTE_PULL_MAX_RESUMES,
        },
        "oidc": {
            "enabled": cfg.oidc.enabled,
            "effective": cfg.oidc.is_effective(),
            "issuer_url": cfg.oidc.issuer_url,
            "client_id": cfg.oidc.client_id,
            "has_client_secret": has_oidc_secret,
            "scopes": cfg.oidc.scopes,
            "admin_role": cfg.oidc.admin_role,
            "default_role": cfg.oidc.default_role,
            "sync_role_on_login": cfg.oidc.sync_role_on_login,
            "auto_redirect": cfg.oidc.auto_redirect,
            "redirect_uri": oidc_redirect_uri,
        }
    })
}

#[derive(Debug, Deserialize)]
struct UpdateBaseDataParamsInput {
    #[serde(default)]
    base_data_dir: String,
    #[serde(default)]
    default_dem: String,
    #[serde(default)]
    default_ref_raster: String,
}

#[derive(Debug, Deserialize)]
struct UpdateTileCacheParamsInput {
    #[serde(default)]
    remote_enabled: bool,
    #[serde(default)]
    base_url: String,
    #[serde(default)]
    database: String,
    #[serde(default)]
    auth_token: String,
    #[serde(default)]
    clear_auth_token: bool,
    #[serde(default = "default_true_bool")]
    earth_disk_cache_enabled: bool,
}

#[derive(Debug, Deserialize)]
struct UpdateOidcParamsInput {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    issuer_url: String,
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    client_secret: String,
    #[serde(default)]
    clear_client_secret: bool,
    #[serde(default)]
    scopes: String,
    #[serde(default)]
    admin_role: String,
    #[serde(default)]
    default_role: String,
    #[serde(default = "default_true_bool")]
    sync_role_on_login: bool,
    #[serde(default)]
    auto_redirect: bool,
}

#[derive(Debug, Deserialize)]
struct UpdateRemotePullParamsInput {
    #[serde(default = "default_remote_pull_concurrency")]
    max_concurrency: usize,
    #[serde(default = "default_remote_pull_max_resumes")]
    max_auto_resumes: i64,
}

#[derive(Debug, Deserialize)]
struct UpdateSystemParamsRequest {
    base_data: UpdateBaseDataParamsInput,
    tile_cache: UpdateTileCacheParamsInput,
    #[serde(default)]
    remote_pull: Option<UpdateRemotePullParamsInput>,
    #[serde(default)]
    oidc: Option<UpdateOidcParamsInput>,
}

async fn api_get_system_params(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin_read(&headers, &state).await?;
    let cfg = state
        .system_params
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let payload =
        tokio::task::spawn_blocking(move || build_system_params_public_json(&state, &cfg))
            .await
            .map_err(|e| CatalogError::Internal(format!("读取系统参数巡检失败: {e}")))?;
    Ok(Json(payload))
}

async fn api_set_system_params(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateSystemParamsRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;

    let base_url = req.tile_cache.base_url.trim().to_string();
    if req.tile_cache.remote_enabled && base_url.is_empty() {
        return Err(CatalogError::InvalidInput(
            "开启 cangling-tile 远程瓦片缓存时，服务地址不能为空".into(),
        )
        .into());
    }
    if !base_url.is_empty()
        && !(base_url.starts_with("http://") || base_url.starts_with("https://"))
    {
        return Err(CatalogError::InvalidInput(
            "cangling-tile 服务地址必须以 http:// 或 https:// 开头".into(),
        )
        .into());
    }

    let db_name = if req.tile_cache.database.trim().is_empty() {
        "catalog".to_string()
    } else {
        req.tile_cache.database.trim().to_string()
    };
    if !db_name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(CatalogError::InvalidInput(
            "瓦片缓存数据库名称仅允许包含字母、数字、下划线或连字符".into(),
        )
        .into());
    }

    let existing = state
        .system_params
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let next_token = if req.tile_cache.clear_auth_token {
        None
    } else if !req.tile_cache.auth_token.trim().is_empty() {
        Some(req.tile_cache.auth_token.trim().to_string())
    } else {
        existing.tile_cache.auth_token
    };

    let prev_oidc_issuer = existing
        .oidc
        .issuer_url
        .trim()
        .trim_end_matches('/')
        .to_string();
    let next_oidc = if let Some(oidc_in) = req.oidc {
        let next_secret = if oidc_in.clear_client_secret {
            None
        } else if !oidc_in.client_secret.trim().is_empty() {
            Some(oidc_in.client_secret.trim().to_string())
        } else {
            existing.oidc.client_secret
        };
        let scopes = if oidc_in.scopes.trim().is_empty() {
            DEFAULT_OIDC_SCOPES.to_string()
        } else {
            oidc_in.scopes.trim().to_string()
        };
        let default_role = if oidc_in.default_role.trim().is_empty() {
            "user".to_string()
        } else {
            oidc_in.default_role.trim().to_ascii_lowercase()
        };
        let built = OidcParamsStored {
            enabled: oidc_in.enabled,
            issuer_url: oidc_in
                .issuer_url
                .trim()
                .trim_end_matches('/')
                .to_string(),
            client_id: oidc_in.client_id.trim().to_string(),
            client_secret: next_secret,
            scopes,
            admin_role: oidc_in.admin_role.trim().to_string(),
            default_role,
            sync_role_on_login: oidc_in.sync_role_on_login,
            auto_redirect: oidc_in.auto_redirect,
        };
        built.validate()?;
        built
    } else {
        existing.oidc
    };

    let next_remote_pull = if let Some(rp_in) = req.remote_pull {
        if !(catalog_ingest::MIN_REMOTE_PULL_CONCURRENCY
            ..=catalog_ingest::MAX_REMOTE_PULL_CONCURRENCY)
            .contains(&rp_in.max_concurrency)
        {
            return Err(CatalogError::InvalidInput(format!(
                "外部远程拉取最大并发任务数须在 {} ~ {} 之间",
                catalog_ingest::MIN_REMOTE_PULL_CONCURRENCY,
                catalog_ingest::MAX_REMOTE_PULL_CONCURRENCY
            ))
            .into());
        }
        if !(0..=catalog_ingest::MAX_REMOTE_PULL_MAX_RESUMES).contains(&rp_in.max_auto_resumes) {
            return Err(CatalogError::InvalidInput(format!(
                "单任务中断自动恢复重试次数须在 0 ~ {} 之间",
                catalog_ingest::MAX_REMOTE_PULL_MAX_RESUMES
            ))
            .into());
        }
        RemotePullParamsStored {
            max_concurrency: rp_in.max_concurrency,
            max_auto_resumes: rp_in.max_auto_resumes,
        }
    } else {
        existing.remote_pull
    };

    let next_cfg = SystemParamsStored {
        base_data: BaseDataParamsStored {
            base_data_dir: req.base_data.base_data_dir.trim().to_string(),
            default_dem: req.base_data.default_dem.trim().to_string(),
            default_ref_raster: req.base_data.default_ref_raster.trim().to_string(),
        },
        tile_cache: TileCacheParamsStored {
            remote_enabled: req.tile_cache.remote_enabled,
            base_url,
            database: db_name,
            auth_token: next_token,
            earth_disk_cache_enabled: req.tile_cache.earth_disk_cache_enabled,
        },
        remote_pull: next_remote_pull,
        oidc: next_oidc,
    };

    if let Some(ref repo) = state.repo {
        let val = serde_json::to_value(&next_cfg)
            .map_err(|e| CatalogError::Internal(format!("序列化系统参数失败: {e}")))?;
        repo.set_system_setting_json(SYSTEM_PARAMS_SETTING_KEY, &val)
            .await?;
        if !prev_oidc_issuer.is_empty()
            && !next_cfg.oidc.issuer_url.is_empty()
            && prev_oidc_issuer != next_cfg.oidc.issuer_url
        {
            let cleared = repo.clear_all_oidc_subject_bindings().await?;
            tracing::info!(
                prev_issuer = %prev_oidc_issuer,
                next_issuer = %next_cfg.oidc.issuer_url,
                cleared_users = cleared,
                "OIDC Issuer 地址已切换，已自动释放旧认证中心的 oidc_sub 绑定"
            );
        }
    }

    apply_system_params_runtime(&next_cfg, &state.tiles);
    state.oidc_runtime.update_config(next_cfg.oidc.clone()).await;
    if let Ok(mut guard) = state.system_params.write() {
        *guard = next_cfg.clone();
    }
    emit_system_log(
        &state,
        "system",
        "INFO",
        "UPDATE_SYSTEM_PARAMS",
        "admin",
        Some(SYSTEM_PARAMS_SETTING_KEY),
        format!(
            "更新系统运行参数（瓦片远程缓存: {}，OIDC 单点登录: {}，最大并发拉取: {}）",
            if next_cfg.tile_cache.remote_enabled { "开启" } else { "关闭" },
            if next_cfg.oidc.enabled { "开启" } else { "关闭" },
            next_cfg.remote_pull.max_concurrency
        ),
        json!({
            "remote_tile_enabled": next_cfg.tile_cache.remote_enabled,
            "oidc_enabled": next_cfg.oidc.enabled,
            "max_concurrent_pulls": next_cfg.remote_pull.max_concurrency,
        }),
    );

    let payload =
        tokio::task::spawn_blocking(move || build_system_params_public_json(&state, &next_cfg))
            .await
            .map_err(|e| CatalogError::Internal(format!("读取系统参数巡检失败: {e}")))?;
    Ok(Json(payload))
}

async fn api_probe_base_data_dir(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateBaseDataParamsInput>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin_read(&headers, &state).await?;
    let admin_regions = state.admin_regions.clone();
    let probe = tokio::task::spawn_blocking(move || {
        probe_base_data_inventory(
            &req.base_data_dir,
            &req.default_dem,
            &req.default_ref_raster,
            &admin_regions,
        )
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("巡检基础数据目录失败: {e}")))?;
    Ok(Json(probe))
}

async fn api_test_tile_cache(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateTileCacheParamsInput>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let existing = state
        .system_params
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let effective_token = if req.clear_auth_token {
        None
    } else if !req.auth_token.trim().is_empty() {
        Some(req.auth_token.trim().to_string())
    } else {
        existing.tile_cache.auth_token
    };
    let (code, latency_ms) = state
        .tiles
        .probe_remote_cache_service(&req.base_url, &req.database, effective_token.as_deref())
        .await?;
    Ok(Json(json!({
        "ok": true,
        "http_status": code,
        "latency_ms": latency_ms,
        "message": format!("cangling-tile 服务连通正常（HTTP {} · 耗时 {} ms）", code, latency_ms),
    })))
}

#[derive(Debug, Deserialize)]
struct TestOidcParamsInput {
    #[serde(default)]
    issuer_url: String,
}

async fn api_test_oidc_setting(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<TestOidcParamsInput>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let report = probe_oidc_issuer(&req.issuer_url).await?;
    Ok(Json(report))
}

async fn api_clear_earth_cache(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let actor = verify_machine_or_admin(&headers, &state).await?;
    let root = state.storage.root().to_path_buf();
    let (removed_files, removed_bytes) = tokio::task::spawn_blocking(move || {
        let (before_files, before_bytes) = measure_earth_cache_stats(&root);
        let cache_dir = root.join("earth_cache");
        if cache_dir.is_dir() {
            let _ = std::fs::remove_dir_all(&cache_dir);
            let _ = std::fs::create_dir_all(&cache_dir);
        }
        (before_files, before_bytes)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("清理地球本地瓦片缓存失败: {e}")))?;

    emit_system_log(
        &state,
        "system",
        "WARN",
        "CLEAR_EARTH_CACHE",
        &actor.username,
        Some("earth_cache"),
        format!("清理三维地球本地瓦片缓存（共移除 {removed_files} 个文件，释放 {removed_bytes} 字节）"),
        json!({ "removed_files": removed_files, "removed_bytes": removed_bytes }),
    );

    Ok(Json(json!({
        "ok": true,
        "removed_files": removed_files,
        "removed_bytes": removed_bytes,
        "earth_cache_files": 0,
        "earth_cache_bytes": 0,
    })))
}

#[derive(Debug, Deserialize)]
struct AdminChangePasswordRequest {
    current_password: String,
    new_password: String,
}

async fn api_auth_change_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AdminChangePasswordRequest>,
) -> Result<Response, ApiError> {
    let Some(principal) = state.admin_auth.validate_request_cookie(&headers).await? else {
        return Err(CatalogError::Unauthorized("请先登录账号会话后再修改密码".into()).into());
    };
    let Some(new_token) = state
        .admin_auth
        .change_password(
            &principal.username,
            &req.current_password,
            &req.new_password,
        )
        .await?
    else {
        return Err(CatalogError::Unauthorized("当前密码校验不通过".into()).into());
    };
    let cookie = state.admin_auth.build_session_set_cookie(&new_token);
    let cookie_val = HeaderValue::from_str(&cookie)
        .map_err(|_| CatalogError::Internal("生成新会话 Cookie 头失败".into()))?;
    Ok((
        StatusCode::OK,
        [(header::SET_COOKIE, cookie_val)],
        Json(json!({
            "authenticated": true,
            "username": principal.username,
            "role": principal.role,
            "display_name": principal.display_name,
            "password_updated": true,
        })),
    )
        .into_response())
}

async fn api_auth_logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let oidc_marker = state
        .oidc_runtime
        .extract_session_marker(&headers)
        .map(ToOwned::to_owned);
    let prev_principal = state
        .admin_auth
        .validate_request_cookie(&headers)
        .await
        .ok()
        .flatten();

    state.admin_auth.logout_headers(&headers).await?;
    if let Some(ref p) = prev_principal {
        emit_system_log(
            &state,
            "auth",
            "INFO",
            "LOGOUT",
            &p.username,
            Some(&p.username),
            format!("用户「{}」退出控制台登录会话", p.username),
            json!({ "username": p.username, "auth_source": p.auth_source }),
        );
    }

    let should_sso_logout = oidc_marker.as_deref() != Some("local")
        || prev_principal
            .as_ref()
            .is_some_and(|p| p.auth_source == "oidc");
    let sso_logout_url = if should_sso_logout {
        let origin = resolve_browser_origin(&headers, &state.public_base_url);
        let post_logout_uri = format!("{origin}/");
        state
            .oidc_runtime
            .build_rp_logout_url(&post_logout_uri, oidc_marker.as_deref())
            .await
    } else {
        None
    };

    let clear_cookie = state.admin_auth.build_clear_session_cookie();
    let cookie_val = HeaderValue::from_str(&clear_cookie)
        .map_err(|_| CatalogError::Internal("生成注销 Cookie 头失败".into()))?;
    let clear_marker = state.oidc_runtime.build_clear_session_marker_cookie();

    let mut resp = (
        StatusCode::OK,
        Json(json!({
            "authenticated": false,
            "sso_logout_url": sso_logout_url,
        })),
    )
        .into_response();
    resp.headers_mut().append(header::SET_COOKIE, cookie_val);
    if let Ok(mv) = HeaderValue::from_str(&clear_marker) {
        resp.headers_mut().append(header::SET_COOKIE, mv);
    }
    Ok(resp)
}

#[derive(Debug, Deserialize, Default)]
struct UpdateMyProfileRequest {
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
}

async fn api_get_my_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_user(&headers, &state).await?;
    if principal.username == MACHINE_PRINCIPAL {
        return Err(CatalogError::Conflict("机器 Bearer Token 不关联个人用户资料".into()).into());
    }
    let repo = require_repo(&state)?;
    let profile = repo
        .get_user_profile(&principal.username)
        .await?
        .ok_or_else(|| CatalogError::NotFound("当前登录用户不存在或已被停用".into()))?;
    Ok(Json(profile))
}

async fn api_update_my_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateMyProfileRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    if principal.username == MACHINE_PRINCIPAL {
        return Err(CatalogError::Conflict("机器 Bearer Token 不关联个人用户资料".into()).into());
    }
    let repo = require_repo(&state)?;
    let updated = repo
        .update_user_profile(
            &principal.username,
            req.display_name.as_deref(),
            req.email.as_deref(),
        )
        .await?;
    Ok(Json(updated))
}

#[derive(Debug, Deserialize)]
struct CreatePersonalTokenRequest {
    name: String,
    permission: String,
    #[serde(default)]
    expires_in_days: Option<i64>,
}

async fn api_list_my_tokens(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_user(&headers, &state).await?;
    if principal.username == MACHINE_PRINCIPAL {
        return Err(
            CatalogError::Conflict("机器 Bearer Token 不关联个人用户令牌列表".into()).into(),
        );
    }
    let repo = require_repo(&state)?;
    let personal_tokens = repo.list_user_personal_tokens(&principal.username).await?;
    let dataset_tokens = repo
        .list_user_issued_dataset_tokens(&principal.username)
        .await?;
    Ok(Json(json!({
        "personal_tokens": personal_tokens,
        "dataset_tokens": dataset_tokens,
    })))
}

async fn api_create_my_personal_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreatePersonalTokenRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    if principal.username == MACHINE_PRINCIPAL {
        return Err(CatalogError::Conflict("请使用个人账号会话创建个人访问令牌".into()).into());
    }
    let repo = require_repo(&state)?;
    let perm = req.permission.trim().to_ascii_lowercase();
    let expires_at = match req.expires_in_days {
        Some(days) if days > 0 => {
            if days > 3650 {
                return Err(CatalogError::InvalidInput(
                    "个人访问令牌有效期最长不超过 3650 天".into(),
                )
                .into());
            }
            Some(Utc::now() + chrono::Duration::days(days))
        }
        _ => None,
    };
    let u1 = Uuid::new_v4().simple().to_string();
    let u2 = Uuid::new_v4().simple().to_string();
    let raw_token = format!("clpat_{u1}{}", &u2[..12]);
    let token_prefix = format!(
        "{}...{}",
        &raw_token[..13],
        &raw_token[raw_token.len() - 4..]
    );
    let token_hash = hex_encode(&Sha256::digest(raw_token.as_bytes()));

    let view = repo
        .create_user_personal_token(
            &principal.username,
            &req.name,
            &token_prefix,
            &token_hash,
            &perm,
            expires_at,
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "token": view,
            "plainToken": raw_token,
        })),
    ))
}

async fn api_revoke_my_personal_token(
    State(state): State<AppState>,
    Path(token_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    repo.revoke_user_personal_token(&principal.username, token_id)
        .await?;
    Ok(Json(json!({ "revoked": true, "tokenId": token_id })))
}

async fn api_revoke_my_issued_dataset_token(
    State(state): State<AppState>,
    Path(token_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    repo.revoke_user_issued_dataset_token(&principal.username, principal.is_admin(), token_id)
        .await?;
    Ok(Json(json!({ "revoked": true, "tokenId": token_id })))
}

#[derive(Debug, Deserialize)]
struct CreateConsoleUserRequest {
    username: String,
    password: String,
    #[serde(default = "default_user_role")]
    role: String,
    display_name: Option<String>,
}

fn default_user_role() -> String {
    "user".into()
}

async fn api_list_users(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin_read(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let users = repo.list_console_users().await?;
    Ok(Json(users))
}

#[derive(Debug, Deserialize, Default)]
struct UserDirectoryQuery {
    q: Option<String>,
}

async fn api_search_user_directory(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<UserDirectoryQuery>,
) -> Result<impl IntoResponse, ApiError> {
    verify_authenticated_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let users = repo.search_user_directory(q.q.as_deref()).await?;
    Ok(Json(users))
}

#[allow(clippy::too_many_arguments)]
fn emit_system_log(
    state: &AppState,
    module: &str,
    level: &str,
    action: &str,
    actor: &str,
    target_id: Option<&str>,
    summary: impl Into<String>,
    details: Value,
) {
    let Some(repo) = state.repo.clone() else {
        return;
    };
    let m = module.to_string();
    let l = level.to_string();
    let act = action.to_string();
    let who = actor.to_string();
    let tgt = target_id.map(ToString::to_string);
    let sum = summary.into();
    tokio::spawn(async move {
        repo.append_system_log_quiet(&m, &l, &act, &who, tgt.as_deref(), &sum, &details)
            .await;
    });
}

#[derive(Debug, Deserialize, Default)]
struct AdminSystemLogsQuery {
    module: Option<String>,
    level: Option<String>,
    q: Option<String>,
    page: Option<i64>,
    page_size: Option<i64>,
}

async fn api_admin_list_system_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AdminSystemLogsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let resp = repo
        .query_system_logs(&SystemLogQueryFilter {
            module: q.module,
            level: q.level,
            q: q.q,
            page: q.page.unwrap_or(1),
            page_size: q.page_size.unwrap_or(20),
        })
        .await?;
    Ok(Json(resp))
}

async fn api_create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateConsoleUserRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let actor = verify_machine_or_admin(&headers, &state).await?;
    let role = req.role.trim().to_ascii_lowercase();
    state
        .admin_auth
        .create_user(
            &req.username,
            &req.password,
            &role,
            req.display_name.as_deref(),
        )
        .await?;
    emit_system_log(
        &state,
        "auth",
        "INFO",
        "CREATE_USER",
        &actor.username,
        Some(req.username.trim()),
        format!("管理员创建本地用户账号「{}」（角色: {role}）", req.username.trim()),
        json!({ "username": req.username.trim(), "role": role, "display_name": req.display_name }),
    );
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "created": true,
            "username": req.username.trim(),
            "role": role,
            "display_name": req.display_name.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })),
    ))
}

#[derive(Debug, Deserialize)]
struct AdminResetUserPasswordRequest {
    new_password: String,
}

async fn api_admin_reset_user_password(
    State(state): State<AppState>,
    Path(username): Path<String>,
    headers: HeaderMap,
    Json(req): Json<AdminResetUserPasswordRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let actor = verify_machine_or_admin(&headers, &state).await?;
    state
        .admin_auth
        .set_user_password(username.trim(), &req.new_password)
        .await?;
    emit_system_log(
        &state,
        "auth",
        "WARN",
        "ADMIN_RESET_PASSWORD",
        &actor.username,
        Some(username.trim()),
        format!("管理员重置了账号「{}」的本地登录密码", username.trim()),
        json!({ "target_username": username.trim() }),
    );
    Ok(Json(json!({
        "updated": true,
        "username": username.trim(),
    })))
}

#[derive(Debug, Deserialize)]
struct AdminSetUserDisabledRequest {
    disabled: bool,
}

async fn api_admin_set_user_disabled(
    State(state): State<AppState>,
    Path(username): Path<String>,
    headers: HeaderMap,
    Json(req): Json<AdminSetUserDisabledRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let actor = verify_machine_or_admin(&headers, &state).await?;
    let uname = username.trim();
    if req.disabled && uname == ADMIN_USERNAME {
        return Err(CatalogError::InvalidInput("内置 admin 管理员账号不允许停用".into()).into());
    }
    if req.disabled && uname == actor.username {
        return Err(CatalogError::InvalidInput("不能停用当前正在登录的自身账号".into()).into());
    }
    let repo = require_repo(&state)?;
    repo.set_console_user_disabled(uname, req.disabled).await?;
    emit_system_log(
        &state,
        "auth",
        if req.disabled { "WARN" } else { "INFO" },
        if req.disabled { "DISABLE_USER" } else { "ENABLE_USER" },
        &actor.username,
        Some(uname),
        format!(
            "管理员{}了账号「{uname}」",
            if req.disabled { "停用" } else { "重新启用" }
        ),
        json!({ "target_username": uname, "disabled": req.disabled }),
    );
    Ok(Json(json!({
        "updated": true,
        "username": uname,
        "disabled": req.disabled,
    })))
}

// ---------------- STAC API v1 ----------------

async fn stac_landing(State(state): State<AppState>) -> impl IntoResponse {
    let base = state.public_base_url.trim_end_matches('/');
    Json(json!({
        "type": "Catalog",
        "stac_version": "1.0.0",
        "id": "cangling-catalog",
        "title": "Cangling Global Geospatial Asset Catalog",
        "description": "全局多源商业与开源遥感空间数据管理与编目中心",
        "conformsTo": [
            "https://api.stacspec.org/v1.0.0/core",
            "https://api.stacspec.org/v1.0.0/item-search"
        ],
        "links": [
            {"rel": "self", "type": "application/json", "href": format!("{base}/stac/v1")},
            {"rel": "root", "type": "application/json", "href": format!("{base}/stac/v1")},
            {"rel": "data", "type": "application/json", "href": format!("{base}/stac/v1/collections")},
            {"rel": "search", "type": "application/geo+json", "href": format!("{base}/stac/v1/search")}
        ]
    }))
}

async fn stac_collections(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let list = repo.list_constellations().await?;
    let base = state.public_base_url.trim_end_matches('/');
    let collections: Vec<Value> = list
        .into_iter()
        .map(|c| {
            json!({
                "type": "Collection",
                "stac_version": "1.0.0",
                "id": c.code,
                "title": c.name,
                "description": c.description.unwrap_or_default(),
                "license": if c.is_commercial { "proprietary" } else { "open" },
                "extent": {
                    "spatial": {"bbox": [[-180.0, -90.0, 180.0, 90.0]]},
                    "temporal": {"interval": [[null, null]]}
                },
                "links": [
                    {"rel": "self", "href": format!("{base}/stac/v1/collections/{}", c.code)}
                ]
            })
        })
        .collect();
    Ok(Json(json!({"collections": collections, "links": []})))
}

async fn stac_search(
    State(state): State<AppState>,
    Json(filter): Json<CatalogSearchFilter>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let hits = repo.search_items(&filter).await?;
    let features: Vec<Value> = hits
        .into_iter()
        .map(|h| {
            serde_json::to_value(h.item.to_stac_item(&state.public_base_url, &[]))
                .unwrap_or(Value::Null)
        })
        .collect();
    Ok(Json(json!({
        "type": "FeatureCollection",
        "features": features,
        "numberReturned": features.len()
    })))
}

async fn stac_get_item(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到 STAC Item: {id}")))?;
    let assets = repo.list_assets(item.id).await?;
    Ok(Json(item.to_stac_item(&state.public_base_url, &assets)))
}

// ---------------- 核心 REST API ----------------

#[derive(Debug, Deserialize, Default)]
struct AdminRegionSearchQuery {
    #[serde(default)]
    q: String,
    level: Option<i64>,
    limit: Option<u32>,
}

#[derive(Debug, Deserialize, Default)]
struct AdminRegionBoundaryQuery {
    revision: Option<String>,
}

async fn api_search_admin_regions(
    State(state): State<AppState>,
    Query(query): Query<AdminRegionSearchQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let limit = query.limit.unwrap_or(15).clamp(1, 30);
    let resp = state
        .admin_regions
        .search(&query.q, query.level, limit)
        .await?;
    Ok(Json(resp))
}

#[derive(Debug, Deserialize)]
struct AdminRegionLocateQuery {
    lon: f64,
    lat: f64,
    #[serde(default)]
    level: Option<i64>,
}

async fn api_locate_admin_region(
    State(state): State<AppState>,
    Query(query): Query<AdminRegionLocateQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let prefer_level = query.level.unwrap_or(6);
    let region = state
        .admin_regions
        .locate_by_point(query.lon, query.lat, prefer_level)
        .await?;
    Ok(Json(json!({
        "available": true,
        "lon": query.lon,
        "lat": query.lat,
        "prefer_level": prefer_level,
        "region": region,
    })))
}

async fn api_get_admin_region_boundary(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<AdminRegionBoundaryQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let resp = state
        .admin_regions
        .get_boundary(id, query.revision.as_deref())
        .await?;
    Ok(Json(resp))
}

#[derive(Debug, Deserialize)]
struct ImportAdminRegionsBatchRequest {
    #[serde(default)]
    truncate_first: bool,
    #[serde(default)]
    rebuild_subdivided: bool,
    revision: Option<String>,
    items: Vec<AdminRegionImportItem>,
}

async fn api_get_admin_region_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    Ok(Json(state.admin_regions.stats().await?))
}

async fn api_import_admin_regions_batch(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ImportAdminRegionsBatchRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let report = state
        .admin_regions
        .import_batch_to_postgis(
            &req.items,
            req.revision.as_deref(),
            req.truncate_first,
            req.rebuild_subdivided,
        )
        .await?;
    Ok(Json(report))
}

async fn api_rebuild_admin_regions_subdivided(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let subdivided_tiles = state.admin_regions.rebuild_postgis_subdivided().await?;
    Ok(Json(json!({
        "status": "ok",
        "subdivided_tiles": subdivided_tiles,
        "active_source": state.admin_regions.active_source_label(),
    })))
}

async fn list_constellations(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    Ok(Json(repo.list_constellations().await?))
}

async fn list_satellites(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    Ok(Json(repo.list_satellites().await?))
}

// ---------------- 卫星轨道预报（TLE 缓存 + SGP4） ----------------

/// TLE 缓存有效期：超过该时长且允许联网时自动刷新
const TLE_REFRESH_HOURS: i64 = 6;

fn jd_epoch_to_utc(tle: &catalog_geo::orbit::TwoLineElements) -> chrono::DateTime<Utc> {
    Utc.timestamp_millis_opt(tle.epoch_unix_ms())
        .single()
        .unwrap_or_else(Utc::now)
}

#[derive(Debug, Deserialize)]
struct OrbitQuery {
    before_min: Option<f64>,
    after_min: Option<f64>,
    step_sec: Option<f64>,
}

async fn api_satellite_orbit(
    State(state): State<AppState>,
    Path(satellite_id): Path<String>,
    Query(q): Query<OrbitQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let mut rec = repo
        .get_satellite_tle(satellite_id.trim())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到卫星 '{satellite_id}'")))?;

    let network_allowed = state.online_policy.deployment_allowed
        && state.online_policy.runtime_enabled.load(Ordering::Relaxed);
    let has_cache = rec.tle_line1.is_some() && rec.tle_line2.is_some();
    let cache_fresh = rec
        .tle_fetched_at
        .is_some_and(|t| Utc::now() - t < chrono::Duration::hours(TLE_REFRESH_HOURS));
    let mut refresh_error: Option<String> = None;

    if !(has_cache && cache_fresh) && network_allowed {
        match rec.norad_id {
            Some(norad) => match catalog_ingest::fetch_tle_online(norad).await {
                Ok(f) => {
                    let parsed = catalog_geo::orbit::parse_tle(&f.line1, &f.line2)?;
                    let epoch = jd_epoch_to_utc(&parsed);
                    repo.update_satellite_tle(
                        &rec.satellite_id,
                        norad,
                        f.name.as_deref(),
                        &f.line1,
                        &f.line2,
                        epoch,
                        f.source,
                    )
                    .await?;
                    rec.tle_name = f.name;
                    rec.tle_line1 = Some(f.line1);
                    rec.tle_line2 = Some(f.line2);
                    rec.tle_epoch = Some(epoch);
                    rec.tle_source = Some(f.source.to_string());
                    rec.tle_fetched_at = Some(Utc::now());
                }
                Err(e) => refresh_error = Some(e.to_string()),
            },
            None => refresh_error = Some("该卫星未登记 NORAD 编号".into()),
        }
    }

    let (Some(l1), Some(l2)) = (rec.tle_line1.clone(), rec.tle_line2.clone()) else {
        let reason = if !network_allowed {
            "当前系统禁止联网且尚未导入该卫星的轨道根数（TLE），请管理员手工导入".to_string()
        } else {
            format!(
                "暂无该卫星的轨道根数（{}），可由管理员手工导入 TLE",
                refresh_error.unwrap_or_else(|| "未知原因".into())
            )
        };
        return Err(CatalogError::Conflict(reason).into());
    };

    let tle = catalog_geo::orbit::parse_tle(&l1, &l2)?;
    let period = tle.period_minutes();
    let inclination = tle.inclination_deg;
    let ecc = tle.eccentricity;
    let mean_motion = tle.mean_motion_rev_day;
    let epoch_utc = jd_epoch_to_utc(&tle);
    let prop = catalog_geo::orbit::Sgp4Propagator::new(tle)?;

    let now_ms = Utc::now().timestamp_millis();
    let before = q.before_min.unwrap_or(period * 0.5).clamp(0.0, 720.0);
    let after = q.after_min.unwrap_or(period * 1.5).clamp(5.0, 1440.0);
    let mut step = q.step_sec.unwrap_or(30.0).clamp(10.0, 300.0);
    let span_sec = (before + after) * 60.0;
    if span_sec / step > 2000.0 {
        step = span_sec / 2000.0;
    }
    let step_ms = (step * 1000.0) as i64;
    let start_ms = now_ms - (before * 60_000.0) as i64;
    let end_ms = now_ms + (after * 60_000.0) as i64;

    let mut samples: Vec<[f64; 4]> = Vec::new();
    let mut t = start_ms;
    while t <= end_ms {
        let p = prop.sub_satellite_point(t)?;
        samples.push([
            t as f64,
            (p.lon_deg * 1e5).round() / 1e5,
            (p.lat_deg * 1e5).round() / 1e5,
            (p.alt_km * 100.0).round() / 100.0,
        ]);
        t += step_ms;
    }
    let now_pt = prop.sub_satellite_point(now_ms)?;
    let track_pts: Vec<[f64; 2]> = samples.iter().map(|s| [s[1], s[2]]).collect();
    let ground_track = catalog_geo::orbit::split_track_at_antimeridian(&track_pts);

    // 近地点 / 远地点高度（半长轴由平均运动推算）
    let n_rad_s = mean_motion * 2.0 * std::f64::consts::PI / 86_400.0;
    let a_km = (398_600.441_8 / (n_rad_s * n_rad_s)).cbrt();
    let age_hours = (Utc::now() - epoch_utc).num_minutes() as f64 / 60.0;

    Ok(Json(json!({
        "satellite_id": rec.satellite_id,
        "constellation": rec.constellation,
        "norad_id": rec.norad_id,
        "sensor_type": rec.sensor_type,
        "swath_width_km": rec.swath_width_km,
        "tle": {
            "name": rec.tle_name,
            "line1": l1,
            "line2": l2,
            "epoch": epoch_utc,
            "source": rec.tle_source,
            "fetched_at": rec.tle_fetched_at,
            "epoch_age_hours": (age_hours * 10.0).round() / 10.0,
            "stale": refresh_error.is_some(),
            "refresh_error": refresh_error,
        },
        "orbit": {
            "period_min": (period * 100.0).round() / 100.0,
            "inclination_deg": inclination,
            "eccentricity": ecc,
            "mean_motion_rev_day": mean_motion,
            "perigee_km": ((a_km * (1.0 - ecc) - 6378.137) * 10.0).round() / 10.0,
            "apogee_km": ((a_km * (1.0 + ecc) - 6378.137) * 10.0).round() / 10.0,
        },
        "now": {
            "time_ms": now_ms,
            "lon": now_pt.lon_deg,
            "lat": now_pt.lat_deg,
            "alt_km": now_pt.alt_km,
            "speed_km_s": now_pt.speed_km_s,
        },
        "step_sec": step,
        "samples": samples,
        "ground_track": { "type": "MultiLineString", "coordinates": ground_track },
    })))
}

#[derive(Debug, Deserialize)]
struct ImportTleRequest {
    line1: String,
    line2: String,
    name: Option<String>,
}

/// 管理员手工导入 TLE（适用于纯内网离线部署）
async fn api_import_satellite_tle(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(satellite_id): Path<String>,
    Json(req): Json<ImportTleRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let rec = repo
        .get_satellite_tle(satellite_id.trim())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到卫星 '{satellite_id}'")))?;
    let l1 = req.line1.trim().to_string();
    let l2 = req.line2.trim().to_string();
    let tle = catalog_geo::orbit::parse_tle(&l1, &l2)?;
    if let Some(existing) = rec.norad_id
        && existing != tle.norad_id as i32
    {
        return Err(CatalogError::InvalidInput(format!(
            "TLE 卫星编号 {} 与该卫星登记的 NORAD 编号 {existing} 不一致",
            tle.norad_id
        ))
        .into());
    }
    catalog_geo::orbit::Sgp4Propagator::new(tle.clone())?;
    let name = req
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(64).collect::<String>());
    let epoch = jd_epoch_to_utc(&tle);
    repo.update_satellite_tle(
        &rec.satellite_id,
        tle.norad_id as i32,
        name.as_deref(),
        &l1,
        &l2,
        epoch,
        "MANUAL",
    )
    .await?;
    Ok(Json(
        json!({ "satellite_id": rec.satellite_id, "norad_id": tle.norad_id, "tle_epoch": epoch }),
    ))
}

async fn api_search_items(
    State(state): State<AppState>,
    Json(filter): Json<CatalogSearchFilter>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    Ok(Json(repo.search_items(&filter).await?))
}

#[derive(Debug, Deserialize)]
struct UpdateOnlineSearchSettingRequest {
    enabled: bool,
}

#[derive(Debug, Deserialize)]
struct UpsertPublicStacSourceRequest {
    id: Option<String>,
    name: String,
    vendor_code: String,
    search_url: String,
    collections: Vec<String>,
    #[serde(default = "default_true_flag")]
    enabled: bool,
}

fn default_true_flag() -> bool {
    true
}

fn build_online_settings_payload(policy: &OnlineSearchPolicy) -> Value {
    let sources = policy.snapshot_sources();
    let active_count = sources.iter().filter(|s| s.enabled).count();
    json!({
        "deployment_allowed": policy.deployment_allowed,
        "runtime_enabled": policy.runtime_enabled.load(Ordering::Relaxed),
        "effective_enabled": policy.effective_enabled(),
        "active_source_count": active_count,
        "provider_vendor": policy.active_vendor_summary(),
        "sources": sources,
    })
}

async fn api_get_online_search_setting(State(state): State<AppState>) -> impl IntoResponse {
    Json(build_online_settings_payload(&state.online_policy))
}

async fn api_set_online_search_setting(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateOnlineSearchSettingRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    if !state.online_policy.deployment_allowed && req.enabled {
        return Err(CatalogError::Conflict(
            "当前实例在部署时已通过 CATALOG_ALLOW_ONLINE_SEARCH=false 锁定为纯内网离线模式，无法开启在线搜索".into(),
        )
        .into());
    }
    if let Some(ref repo) = state.repo {
        repo.set_system_setting_bool("online_search_enabled", req.enabled)
            .await?;
    }
    state
        .online_policy
        .runtime_enabled
        .store(req.enabled, Ordering::Relaxed);
    tracing::info!(
        online_search_enabled = req.enabled,
        "管理员已更新全局在线搜索策略"
    );
    Ok(Json(build_online_settings_payload(&state.online_policy)))
}

async fn api_upsert_public_stac_source(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpsertPublicStacSourceRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;

    let name = req.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(
            CatalogError::InvalidInput("数据源名称不能为空且长度不超过 80 个字符".into()).into(),
        );
    }
    let validated_url = validate_stac_search_url(req.search_url.trim())?;
    let vendor_code = normalize_public_vendor_code(&req.vendor_code);
    let mut collections = Vec::new();
    for raw_c in &req.collections {
        for part in raw_c.split(',') {
            let c = part.trim();
            if c.is_empty() {
                continue;
            }
            if c.len() > 64
                || !c
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
            {
                return Err(CatalogError::InvalidInput(format!(
                    "集合名称 '{c}' 非法（仅允许字母、数字、连字符、下划线与点号）"
                ))
                .into());
            }
            if !collections.iter().any(|existing: &String| existing == c) {
                collections.push(c.to_string());
            }
        }
    }
    if collections.is_empty() || collections.len() > 16 {
        return Err(CatalogError::InvalidInput(
            "请至少填写 1 个有效的 STAC 集合名（最多 16 个）".into(),
        )
        .into());
    }

    let source_id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                .take(48)
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            format!(
                "src-{}-{}",
                vendor_code.to_ascii_lowercase(),
                &Uuid::new_v4().simple().to_string()[..6]
            )
        });

    let entry = PublicStacSource {
        id: source_id.clone(),
        name,
        vendor_code,
        search_url: validated_url.to_string(),
        collections,
        enabled: req.enabled,
    };

    let updated_list = {
        let mut guard = state
            .online_policy
            .sources
            .write()
            .map_err(|_| CatalogError::Internal("更新公开数据源读写锁异常".into()))?;
        if let Some(existing) = guard.iter_mut().find(|s| s.id == source_id) {
            *existing = entry;
        } else {
            if guard.len() >= 16 {
                return Err(CatalogError::InvalidInput("公开数据源数量上限为 16 个".into()).into());
            }
            guard.push(entry);
        }
        guard.clone()
    };

    if let Some(ref repo) = state.repo {
        repo.set_system_setting_json("public_stac_sources", &json!({ "sources": updated_list }))
            .await?;
    }
    emit_system_log(
        &state,
        "system",
        "INFO",
        "UPSERT_PUBLIC_SOURCE",
        "admin",
        Some(&source_id),
        format!("保存外部公开 STAC 目录数据源（ID: {source_id}）"),
        json!({ "source_id": source_id, "total_sources": updated_list.len() }),
    );

    Ok(Json(build_online_settings_payload(&state.online_policy)))
}

async fn api_delete_public_stac_source(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(source_id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let target = source_id.trim();
    if target.is_empty() {
        return Err(CatalogError::InvalidInput("数据源 ID 不能为空".into()).into());
    }

    let updated_list = {
        let mut guard = state
            .online_policy
            .sources
            .write()
            .map_err(|_| CatalogError::Internal("更新公开数据源读写锁异常".into()))?;
        let before = guard.len();
        guard.retain(|s| s.id != target);
        if guard.len() == before {
            return Err(CatalogError::NotFound(format!("未找到公开数据源 '{target}'")).into());
        }
        guard.clone()
    };

    if let Some(ref repo) = state.repo {
        repo.set_system_setting_json("public_stac_sources", &json!({ "sources": updated_list }))
            .await?;
    }
    emit_system_log(
        &state,
        "system",
        "WARN",
        "DELETE_PUBLIC_SOURCE",
        "admin",
        Some(target),
        format!("移除外部公开 STAC 目录数据源（ID: {target}）"),
        json!({ "source_id": target, "total_sources": updated_list.len() }),
    );

    Ok(Json(build_online_settings_payload(&state.online_policy)))
}

fn select_source_stac_collections(
    source: &PublicStacSource,
    filter: &CatalogSearchFilter,
) -> Vec<String> {
    let is_planetary = source
        .search_url
        .to_ascii_lowercase()
        .contains("planetarycomputer.microsoft.com");
    let default_s1_col = if is_planetary {
        "sentinel-1-rtc"
    } else {
        "sentinel-1-grd"
    };

    if let Some(ref c) = filter.constellation {
        let up = c.trim().to_ascii_uppercase();
        let keyword = if up.contains("SENTINEL-2") {
            Some(("sentinel-2", "sentinel-2-l2a"))
        } else if up.contains("LANDSAT") {
            Some(("landsat", "landsat-c2-l2"))
        } else if up.contains("SENTINEL-1") {
            Some(("sentinel-1", default_s1_col))
        } else {
            None
        };
        let Some((kw, fallback)) = keyword else {
            return Vec::new();
        };
        let matched: Vec<String> = source
            .collections
            .iter()
            .filter(|col| col.to_ascii_lowercase().contains(kw))
            .cloned()
            .collect();
        if !matched.is_empty() {
            return matched;
        }
        return vec![fallback.to_string()];
    }
    if filter.sensor_type == Some(SensorType::Sar) {
        let sar_cols: Vec<String> = source
            .collections
            .iter()
            .filter(|col| {
                let lc = col.to_ascii_lowercase();
                lc.contains("sentinel-1") || lc.contains("sar") || lc.contains("palsar")
            })
            .cloned()
            .collect();
        if !sar_cols.is_empty() {
            return sar_cols;
        }
        if is_planetary {
            return vec!["sentinel-1-rtc".into()];
        }
        return Vec::new();
    }
    if filter.sensor_type == Some(SensorType::Optical) {
        let opt_cols: Vec<String> = source
            .collections
            .iter()
            .filter(|col| {
                let lc = col.to_ascii_lowercase();
                !lc.contains("sentinel-1") && !lc.contains("sar") && !lc.contains("palsar")
            })
            .cloned()
            .collect();
        if !opt_cols.is_empty() {
            return opt_cols;
        }
    }
    source.collections.clone()
}

async fn api_online_discover_items(
    State(state): State<AppState>,
    Json(filter): Json<CatalogSearchFilter>,
) -> Result<impl IntoResponse, ApiError> {
    if !state.online_policy.effective_enabled() {
        return Err(CatalogError::Conflict(
            "当前系统未启用在线搜索或无已启用的公开卫星数据源".into(),
        )
        .into());
    }
    let repo = require_repo(&state)?;

    if filter.availability_status == Some(AvailabilityStatus::LocalArchive) {
        return Ok(Json(json!({
            "synced_count": 0,
            "fetched_count": 0,
            "hits": Vec::<catalog_core::CatalogSearchHit>::new(),
        })));
    }

    let query_bbox = if let Some(region_id) = filter.admin_region_id
        && let Some(b) = state.admin_regions.get_region_bbox(region_id).await?
    {
        b
    } else if let Some(ref geom) = filter.intersects {
        NormalizedFootprint::from_geojson(geom)?.bbox
    } else if let Some(b) = filter.bbox {
        b
    } else {
        return Err(CatalogError::InvalidInput(
            "按需在线搜索必须先指定行政区划或经纬度范围".into(),
        )
        .into());
    };

    let lon_span = (query_bbox[2] - query_bbox[0]).abs();
    let lat_span = (query_bbox[3] - query_bbox[1]).abs();
    if lon_span > 25.0 || lat_span > 25.0 {
        return Err(CatalogError::InvalidInput(
            "单次在线搜索跨度过大（经纬度跨度须 ≤ 25°），请缩小至省/市/区县级范围".into(),
        )
        .into());
    }

    let datetime = match (filter.start_datetime, filter.end_datetime) {
        (Some(s), Some(e)) => Some(format!("{}/{}", s.to_rfc3339(), e.to_rfc3339())),
        (Some(s), None) => Some(format!("{}/..", s.to_rfc3339())),
        (None, Some(e)) => Some(format!("../{}", e.to_rfc3339())),
        (None, None) => None,
    };

    let active_sources = state.online_policy.active_sources();
    let per_source_limit = filter.clamped_limit().clamp(12, 35);
    let mut total_synced = 0usize;
    let mut total_fetched = 0usize;
    let mut any_attempted = false;
    let mut any_succeeded = false;
    let mut last_err: Option<CatalogError> = None;

    for src in active_sources.iter().take(4) {
        let collections = select_source_stac_collections(src, &filter);
        if collections.is_empty() {
            continue;
        }
        any_attempted = true;
        let stac_req = StacSyncRequest {
            search_url: src.search_url.clone(),
            vendor_code: src.vendor_code.clone(),
            collections,
            bbox: Some(query_bbox),
            datetime: datetime.clone(),
            limit: per_source_limit,
            default_constellation: None,
            default_satellite_id: None,
            max_cloud_cover: filter.max_cloud_cover,
        };
        match sync_external_stac_search_quiet(repo, &stac_req).await {
            Ok(report) => {
                any_succeeded = true;
                total_synced += report.synced_count;
                total_fetched += report.fetched_features;
            }
            Err(err) => {
                tracing::warn!(
                    source_id = %src.id,
                    vendor = %src.vendor_code,
                    error = %err,
                    "公开 STAC 数据源在线检索失败"
                );
                last_err = Some(err);
            }
        }
    }

    if any_attempted
        && !any_succeeded
        && let Some(err) = last_err
    {
        return Err(err.into());
    }

    let hits = repo.search_items(&filter).await?;

    Ok(Json(json!({
        "synced_count": total_synced,
        "fetched_count": total_fetched,
        "vendor_code": state.online_policy.active_vendor_summary(),
        "hits": hits,
    })))
}

async fn api_get_item(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id}")))?;
    let mut assets = repo.list_assets(item.id).await?;

    // 对尚未记录逐波段元数据的历史受管 GeoTIFF / COG 资产自动探测 TIFF IFD 头部并异步回填数据库
    for asset in &mut assets {
        let is_managed = matches!(
            asset.storage_backend,
            catalog_core::StorageBackendKind::PosixShared
                | catalog_core::StorageBackendKind::S3Internal
        );
        let mime_low = asset.mime_type.to_ascii_lowercase();
        let href_low = asset.href.to_ascii_lowercase();
        let is_tiff =
            mime_low.contains("tiff") || href_low.ends_with(".tif") || href_low.ends_with(".tiff");
        let has_bands_detail = asset
            .extra_metadata
            .get("bands")
            .and_then(Value::as_array)
            .is_some_and(|arr| !arr.is_empty());
        if is_managed
            && is_tiff
            && !has_bands_detail
            && let Ok(gdal_path) = state.storage.resolve_gdal_dataset_path(&asset.href)
            && let Ok(Ok((probed_rm, probed_dt, probed_bands, probed_cangling))) =
                tokio::task::spawn_blocking(move || {
                    catalog_ingest::probe_raster_file_cangling_meta(&gdal_path)
                })
                .await
        {
            if asset.raster_meta.is_none() {
                asset.raster_meta = Some(probed_rm);
            }
            if !asset.extra_metadata.is_object() {
                asset.extra_metadata = json!({});
            }
            if let Some(obj) = asset.extra_metadata.as_object_mut() {
                obj.insert("data_type".into(), Value::String(probed_dt));
                obj.insert("bands".into(), Value::Array(probed_bands));
                if let Some(cg) = probed_cangling {
                    obj.insert("cangling".into(), cg);
                }
            }
            let repo_bg = repo.clone();
            let aid = asset.asset_id;
            let rm_clone = asset.raster_meta.clone();
            let extra_clone = asset.extra_metadata.clone();
            tokio::spawn(async move {
                let _ = repo_bg
                    .update_asset_raster_and_extra_meta(aid, rm_clone.as_ref(), &extra_clone)
                    .await;
            });
        }
    }

    let offerings = repo.list_offerings(item.id).await?;
    Ok(Json(
        json!({"item": item, "assets": assets, "offerings": offerings}),
    ))
}

#[derive(Debug, Deserialize, Default)]
struct EarthOverlayPngQuery {
    bbox: Option<String>,
    max_side: Option<u32>,
    bands: Option<String>,
    stretch: Option<String>,
    format: Option<String>,
}

async fn api_item_earth_overlay_meta(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id}")))?;
    let assets = repo.list_assets(item.id).await?;
    let has_local_raster = select_primary_raster_asset(&assets).is_ok();
    let [w, s, e, n] = item.bbox;
    let crosses_antimeridian = (e - w) > 180.0;
    let supports_image_overlay = has_local_raster && !crosses_antimeridian;
    let base = state.public_base_url.trim_end_matches('/');

    let center_lon = if crosses_antimeridian {
        180.0
    } else {
        0.5 * (w + e)
    };
    let center_lat = 0.5 * (s + n);
    let span_deg = (e - w).abs().min(360.0 - (e - w).abs()).max((n - s).abs());
    let camera_height_m = (span_deg * 111_320.0 * 2.2).clamp(3_500.0, 12_000_000.0);

    Ok(Json(json!({
        "itemId": item.id,
        "stacId": item.stac_id,
        "crs": "EPSG:4326",
        "northUpReprojected": true,
        "crossesAntimeridian": crosses_antimeridian,
        "supportsImageOverlay": supports_image_overlay,
        "bbox": item.bbox,
        "earthImagePolygon": if supports_image_overlay {
            json!([[w, n], [e, n], [e, s], [w, s]])
        } else {
            Value::Null
        },
        "overlayPngUrl": if supports_image_overlay {
            Some(format!("{base}/api/v1/items/{}/earth-overlay.png", item.id))
        } else {
            None
        },
        "overlayWebpUrl": if item.has_quicklook && !crosses_antimeridian {
            Some(format!("{base}/api/v1/items/{}/quicklook.webp", item.id))
        } else {
            None
        },
        "footprintGeojsonUrl": format!("{base}/api/v1/items/{}/footprint.geojson", item.id),
        "recommendedCamera": {
            "longitude": center_lon,
            "latitude": center_lat,
            "height": (camera_height_m * 10.0).round() / 10.0,
            "heading": 0.0,
            "tilt": 0.0
        }
    })))
}

async fn api_item_earth_overlay_png(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<EarthOverlayPngQuery>,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id}")))?;
    let [item_w, item_s, item_e, item_n] = item.bbox;
    if (item_e - item_w) > 180.0 {
        return Err(CatalogError::Conflict(
            "跨 ±180° 反子午线影像不支持北向上矩形贴图，请使用 footprint.geojson 矢量层".into(),
        )
        .into());
    }
    let bbox = if let Some(raw_bbox) = q.bbox.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let parts: Vec<f64> = raw_bbox
            .split(',')
            .map(|p| {
                p.trim()
                    .parse::<f64>()
                    .map_err(|_| CatalogError::InvalidInput(format!("非法 bbox 坐标分量: {p}")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if parts.len() != 4 || parts.iter().any(|v| !v.is_finite()) {
            return Err(
                CatalogError::InvalidInput("bbox 必须包含 4 个有效逗号分隔经纬度".into()).into(),
            );
        }
        let w = parts[0].max(item_w);
        let s = parts[1].max(item_s);
        let e = parts[2].min(item_e);
        let n = parts[3].min(item_n);
        if e <= w || n <= s {
            return Err(CatalogError::NotFound("请求窗口与影像空间范围无交集".into()).into());
        }
        [w, s, e, n]
    } else {
        item.bbox
    };
    let [w, s, e, n] = bbox;
    let assets = repo.list_assets(item.id).await?;
    let raster_asset = select_primary_raster_asset(&assets)?;
    let raster_path = state
        .storage
        .resolve_gdal_dataset_path(&raster_asset.href)?;

    let mut max_side = q.max_side.unwrap_or(1024).clamp(128, 2048);
    let lon_span = (e - w).abs().max(1e-6);
    let lat_span = (n - s).abs().max(1e-6);
    // 按影像原始地面分辨率上限自适应限制目标像素数，避免在极近距离无意义过采样放大
    if item.gsd.is_finite() && item.gsd > 0.05 {
        let gsd_m = item.gsd;
        let center_lat_rad = (0.5 * (s + n)).to_radians();
        let width_m = lon_span * 111_320.0 * center_lat_rad.cos().abs().max(0.15);
        let height_m = lat_span * 111_320.0;
        let native_max_px = ((width_m.max(height_m) / gsd_m) * 1.25).ceil() as u32;
        max_side = max_side.min(native_max_px.max(128));
    }
    let (width, height) = if lon_span >= lat_span {
        let h = ((max_side as f64) * (lat_span / lon_span)).round() as u32;
        (max_side, h.clamp(64, max_side))
    } else {
        let w_px = ((max_side as f64) * (lon_span / lat_span)).round() as u32;
        (w_px.clamp(64, max_side), max_side)
    };

    let want_webp = q
        .format
        .as_deref()
        .is_some_and(|f| f.trim().eq_ignore_ascii_case("webp"));
    let style = RasterStyleSpec::parse(q.bands.as_deref(), q.stretch.as_deref())?;
    let (img_bytes, content_type) =
        tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, HeaderValue), CatalogError> {
            let primary_fmt = if want_webp {
                OutputTileFormat::Webp
            } else {
                OutputTileFormat::Png
            };
            let bytes = render_mosaic_window_in_process(
                &[raster_path.clone()],
                "EPSG:4326",
                bbox,
                width,
                height,
                primary_fmt,
                &style,
            )?;
            // cangling-earth keeper_image 单图层字节上限为 4 MiB；当 2048px PNG 超过 3.8 MiB 时自动无损透明降级为 RGBA WebP
            if !want_webp && bytes.len() > 3_800_000 {
                let webp_bytes = render_mosaic_window_in_process(
                    &[raster_path],
                    "EPSG:4326",
                    bbox,
                    width,
                    height,
                    OutputTileFormat::Webp,
                    &style,
                )?;
                return Ok((webp_bytes, HeaderValue::from_static("image/webp")));
            }
            let ct = if want_webp {
                HeaderValue::from_static("image/webp")
            } else {
                HeaderValue::from_static("image/png")
            };
            Ok((bytes, ct))
        })
        .await
        .map_err(|err| CatalogError::Internal(format!("渲染 Earth 叠加贴图线程异常: {err}")))??;

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, content_type)],
        img_bytes,
    )
        .into_response())
}

async fn api_item_quicklook_webp(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id}")))?;
    let assets = repo.list_assets(item.id).await?;
    let (bytes, etag_val) = if let Some(ql_asset) = assets
        .iter()
        .find(|a| a.asset_key == "quicklook" && a.storage_backend.is_managed())
    {
        let needs_cloudy_stretch_upgrade = item.availability_status == AvailabilityStatus::LocalArchive
            && ql_asset
                .extra_metadata
                .get("stretch_version")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                < 2
            && (item
                .properties
                .get("cangling:cloud_mask_source")
                .and_then(Value::as_str)
                == Some("SCL")
                || item.cloud_cover.unwrap_or(0.0) >= 8.0);

        if needs_cloudy_stretch_upgrade
            && (item.bbox[2] - item.bbox[0]).abs() <= 180.0
            && let Ok(raster_asset) = select_primary_raster_asset(&assets)
            && let Ok(raster_path) = state.storage.resolve_gdal_dataset_path(&raster_asset.href)
            && let Ok(fresh_webp) =
                catalog_ingest::generate_webp_quicklook(raster_path, item.bbox, 512).await
        {
            let date_prefix = item.acquisition_time.format("%Y/%m").to_string();
            let ql_rel = format!("quicklooks/{date_prefix}/{}.webp", item.id);
            if let Ok((ql_href, ql_size, ql_sha256)) =
                state.storage.write_managed_bytes(&ql_rel, &fresh_webp).await
            {
                let mut next_extra = if ql_asset.extra_metadata.is_object() {
                    ql_asset.extra_metadata.clone()
                } else {
                    json!({ "bbox": item.bbox })
                };
                if let Some(obj) = next_extra.as_object_mut() {
                    obj.insert("stretch_version".into(), json!(2));
                }
                let upgraded_ql = catalog_core::ImageryAsset {
                    asset_id: ql_asset.asset_id,
                    item_id: item.id,
                    item_acq_time: item.acquisition_time,
                    asset_key: "quicklook".into(),
                    asset_role: "overview".into(),
                    storage_backend: state.storage.active_backend_kind(),
                    href: ql_href,
                    mime_type: "image/webp".into(),
                    file_size_bytes: Some(ql_size as i64),
                    checksum_sha256: Some(ql_sha256.clone()),
                    raster_meta: None,
                    extra_metadata: next_extra,
                };
                let _ = repo
                    .save_cached_quicklook_asset(item.id, item.acquisition_time, &upgraded_ql)
                    .await;
                (fresh_webp, ql_sha256)
            } else {
                let sha = hex_encode(&Sha256::digest(&fresh_webp));
                (fresh_webp, sha)
            }
        } else {
            if let Some(ref sha) = ql_asset.checksum_sha256 {
                let etag = format!("\"{sha}\"");
                if let Some(inm) = headers
                    .get(header::IF_NONE_MATCH)
                    .and_then(|v| v.to_str().ok())
                    && inm.trim() == etag
                {
                    return Ok(StatusCode::NOT_MODIFIED.into_response());
                }
            }
            let data = state.storage.read_all(&ql_asset.href).await?;
            let sha = ql_asset
                .checksum_sha256
                .clone()
                .unwrap_or_else(|| hex_encode(&Sha256::digest(&data)));
            (data, sha)
        }
    } else {
        let allow_loopback = std::env::var("CATALOG_ALLOW_LOOPBACK_REMOTE_PULL")
            .ok()
            .as_deref()
            == Some("1");
        let data = fetch_and_cache_remote_quicklook_webp(
            repo,
            &state.storage,
            &item,
            &assets,
            allow_loopback,
        )
        .await?;
        let sha = hex_encode(&Sha256::digest(&data));
        (data, sha)
    };
    let etag_hdr = format!("\"{etag_val}\"");

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("image/webp")),
            (
                header::ETAG,
                HeaderValue::from_str(&etag_hdr)
                    .unwrap_or_else(|_| HeaderValue::from_static("\"0\"")),
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn api_item_footprint_geojson(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id}")))?;

    let fc = json!({
        "type": "FeatureCollection",
        "features": [{
            "type": "Feature",
            "id": item.stac_id,
            "geometry": item.footprint_geojson,
            "properties": {
                "itemId": item.id,
                "satelliteId": item.satellite_id,
                "acquisitionTime": item.acquisition_time.to_rfc3339(),
                "gsd": item.gsd
            }
        }]
    });
    let body = serde_json::to_vec(&fc).unwrap_or_default();
    let etag = format!("\"{}\"", hex_encode(&Sha256::digest(&body)));

    if let Some(inm) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        && inm.trim() == etag
    {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }

    Ok((
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/geo+json"),
            ),
            (
                header::ETAG,
                HeaderValue::from_str(&etag).unwrap_or_else(|_| HeaderValue::from_static("\"0\"")),
            ),
        ],
        body,
    )
        .into_response())
}

async fn api_ingest_scene_metadata(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(meta): Json<IngestSceneMetadata>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let item = normalize_scene_to_item(meta)?;
    let item_id = repo.upsert_item_and_asset(&item, None).await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "itemId": item_id,
            "stacId": item.stac_id,
            "canonicalHash": item.canonical_hash,
            "areaKm2": item.area_km2
        })),
    ))
}

// ---------------- Keeper 断点续传分片上传协议 ----------------

#[derive(Debug, Deserialize)]
struct CreateUploadRequest {
    file_name: String,
    expected_bytes: Option<u64>,
    expected_sha256: Option<String>,
}

#[derive(Debug, Serialize)]
struct CreateUploadResponse {
    job_id: Uuid,
    upload_lease: String,
    received_offset: u64,
    lease_expires_at: i64,
}

async fn create_upload_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateUploadRequest>,
) -> Result<Response, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    if req.file_name.trim().is_empty()
        || req.file_name.contains('/')
        || req.file_name.contains('\\')
    {
        return Err(CatalogError::InvalidInput("file_name 必须为单层合法文件名".into()).into());
    }

    // 秒传去重：若已配置数据库且存在相同 SHA-256 的归档资产，直接返回既有影像 ID
    if let (Some(repo), Some(sha)) = (state.repo.as_ref(), req.expected_sha256.as_deref())
        && let Some(existing_item_id) = repo.find_item_by_asset_sha256(sha).await?
    {
        return Ok((
            StatusCode::OK,
            Json(json!({
                "deduplicated": true,
                "item_id": existing_item_id
            })),
        )
            .into_response());
    }

    let job_id = Uuid::new_v4();
    let now = Utc::now();
    let expires_at = now.timestamp() + 3600;
    let lease = state.lease_signer.issue(job_id, "upload", expires_at)?;

    if let Some(ref repo) = state.repo {
        let staging_path = state
            .storage
            .staging_path(job_id)
            .to_string_lossy()
            .into_owned();
        let job = IngestJob {
            job_id,
            source_kind: "KEEPER_UPLOAD".into(),
            source_ref: None,
            file_name: req.file_name,
            expected_bytes: req.expected_bytes.map(|v| v as i64),
            received_bytes: 0,
            expected_sha256: req.expected_sha256,
            staging_path: Some(staging_path),
            status: IngestJobStatus::Uploading,
            target_item_id: None,
            error_message: None,
            review_context: json!({}),
            lease_expires_at: Utc.timestamp_opt(expires_at, 0).single(),
            created_at: now,
            updated_at: now,
        };
        repo.create_ingest_job(&job).await?;
    } else {
        state.upload_sessions.write().await.insert(
            job_id,
            UploadSessionMem {
                file_name: req.file_name,
                expected_bytes: req.expected_bytes,
                expected_sha256: req.expected_sha256,
                received_bytes: 0,
            },
        );
    }

    Ok((
        StatusCode::CREATED,
        Json(CreateUploadResponse {
            job_id,
            upload_lease: lease,
            received_offset: 0,
            lease_expires_at: expires_at,
        }),
    )
        .into_response())
}

async fn get_upload_session(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    if let Some(ref repo) = state.repo {
        let job = repo
            .get_ingest_job(job_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到入库任务: {job_id}")))?;
        return Ok(Json(json!(job)));
    }
    let guard = state.upload_sessions.read().await;
    let sess = guard
        .get(&job_id)
        .ok_or_else(|| CatalogError::NotFound(format!("未找到入库任务: {job_id}")))?;
    Ok(Json(json!({
        "job_id": job_id,
        "file_name": sess.file_name,
        "expected_bytes": sess.expected_bytes,
        "received_bytes": sess.received_bytes,
        "status": "UPLOADING"
    })))
}

async fn upload_session_chunk(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    headers: HeaderMap,
    chunk: Bytes,
) -> Result<Response, ApiError> {
    let lease = headers
        .get("x-upload-lease")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| CatalogError::Unauthorized("缺少 X-Upload-Lease 请求头".into()))?;
    state
        .lease_signer
        .verify(lease, job_id, "upload", Utc::now().timestamp())?;

    let offset: u64 = headers
        .get("x-upload-offset")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("0")
        .parse()
        .map_err(|_| CatalogError::InvalidInput("X-Upload-Offset 非法整数".into()))?;

    let new_offset = state
        .storage
        .write_staging_chunk(job_id, offset, &chunk)
        .await?;

    if let Some(ref repo) = state.repo {
        repo.update_ingest_job_offset(job_id, new_offset as i64)
            .await?;
    } else if let Some(sess) = state.upload_sessions.write().await.get_mut(&job_id) {
        sess.received_bytes = new_offset;
    }

    Ok((
        StatusCode::NO_CONTENT,
        [("x-upload-offset", new_offset.to_string())],
    )
        .into_response())
}

#[derive(Debug, Default, Deserialize)]
struct CompleteUploadQuery {
    #[serde(rename = "async", default)]
    async_mode: Option<String>,
}

async fn cancel_upload_session(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let lease_ok = headers
        .get("x-upload-lease")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|lease| {
            state
                .lease_signer
                .verify(lease, job_id, "upload", Utc::now().timestamp())
                .is_ok()
        });
    if !lease_ok {
        verify_machine_or_admin(&headers, &state).await?;
    }

    let _ = tokio::fs::remove_file(state.storage.staging_path(job_id)).await;
    if let Some(ref repo) = state.repo {
        if let Some(job) = repo.get_ingest_job(job_id).await?
            && matches!(
                job.status,
                IngestJobStatus::Uploading | IngestJobStatus::Verifying
            )
        {
            repo.update_ingest_job_status(
                job_id,
                IngestJobStatus::Rejected,
                None,
                Some("客户端已取消上传"),
            )
            .await?;
        }
    } else {
        state.upload_sessions.write().await.remove(&job_id);
    }

    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn complete_upload_session(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<CompleteUploadQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let lease = headers
        .get("x-upload-lease")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| CatalogError::Unauthorized("缺少 X-Upload-Lease 请求头".into()))?;
    state
        .lease_signer
        .verify(lease, job_id, "upload", Utc::now().timestamp())?;

    let async_pipeline = query.async_mode.as_deref().is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    });

    let opts: LocalRasterIngestOptions = if body.iter().all(|b| b.is_ascii_whitespace()) {
        LocalRasterIngestOptions::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| CatalogError::InvalidInput(format!("解析入库附加选项 JSON 失败: {e}")))?
    };

    if let Some(ref repo) = state.repo {
        let job = repo
            .get_ingest_job(job_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("上传会话不存在: {job_id}")))?;
        if job.status != IngestJobStatus::Uploading {
            return Err(CatalogError::Conflict(format!(
                "任务当前状态为 {:?}，无法重复提交",
                job.status
            ))
            .into());
        }
        if let Some(exp_len) = job.expected_bytes
            && job.received_bytes != exp_len
        {
            return Err(CatalogError::InvalidInput(format!(
                "上传总字节数不完整：期望 {exp_len}，实际已收 {}",
                job.received_bytes
            ))
            .into());
        }

        repo.update_ingest_job_status(job_id, IngestJobStatus::Verifying, None, None)
            .await?;

        let gf_settings = GfPreprocSettings::from_env();
        let staging_file = state.storage.staging_path(job_id);
        let mut is_gf_pkg = should_route_to_gf_preproc(&staging_file, &job.file_name);
        let mut extracted_zip_raster_tmp: Option<(PathBuf, String)> = None;
        let mut extracted_multiband_zip = false;

        let staging_probe_res = if is_gf_pkg {
            Ok(None)
        } else if catalog_ingest::is_zip_archive_name(&job.file_name) {
            let zip_for_unpack = staging_file.clone();
            let staging_root = state.storage.root().join("staging");
            let file_name_for_err = job.file_name.clone();
            let inspect_zip = tokio::task::spawn_blocking(
                move || -> Result<
                    (
                        bool,
                        bool,
                        Option<(PathBuf, String)>,
                        Option<catalog_ingest::RasterReviewRequirement>,
                    ),
                    CatalogError,
                > {
                    let temp_dir = staging_root.join(format!("zip_unpack_{job_id}"));
                    let _ = std::fs::remove_dir_all(&temp_dir);
                    std::fs::create_dir_all(&temp_dir).map_err(|e| {
                        CatalogError::Internal(format!("创建上传 ZIP 解包临时目录失败: {e}"))
                    })?;
                    let unpack_res = (|| -> Result<
                        (
                            bool,
                            bool,
                            Option<(PathBuf, String)>,
                            Option<catalog_ingest::RasterReviewRequirement>,
                        ),
                        CatalogError,
                    > {
                        catalog_ingest::safe_unpack_zip_to_dir(&zip_for_unpack, &temp_dir)?;
                        let unpacked_root = catalog_ingest::unwrap_single_subdir_chain(&temp_dir);
                        if catalog_ingest::detect_multiband_scene_dir(&unpacked_root).is_some() {
                            return Ok((false, true, None, None));
                        }
                        if catalog_ingest::is_unpacked_gf_scene_dir(&unpacked_root) {
                            return Ok((true, false, None, None));
                        }
                        let Some(primary) =
                            catalog_ingest::find_primary_raster_in_unpacked_dir(&unpacked_root)
                        else {
                            return Err(CatalogError::InvalidInput(format!(
                                "ZIP 压缩包 {file_name_for_err} 内未找到有效的 GeoTIFF / JP2 影像文件"
                            )));
                        };
                        if catalog_ingest::has_rpc_camera_model(&primary) {
                            return Ok((true, false, None, None));
                        }
                        let inner_name = primary
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("scene.tif")
                            .to_string();
                        let extracted_copy =
                            staging_root.join(format!("zip_primary_{job_id}_{inner_name}"));
                        std::fs::copy(&primary, &extracted_copy).map_err(|e| {
                            CatalogError::Internal(format!("暂存 ZIP 内主影像文件失败: {e}"))
                        })?;
                        Ok((false, false, Some((extracted_copy, inner_name)), None))
                    })();
                    let _ = std::fs::remove_dir_all(&temp_dir);
                    unpack_res
                },
            )
            .await
            .map_err(|e| CatalogError::Internal(format!("ZIP 预检线程异常退出: {e}")))?;

            match inspect_zip {
                Ok((rpc_pkg, mb_pkg, single_opt, _)) => {
                    if rpc_pkg {
                        is_gf_pkg = true;
                        Ok(None)
                    } else if mb_pkg {
                        extracted_multiband_zip = true;
                        if gf_settings.bin_path.is_file() {
                            is_gf_pkg = true;
                        }
                        Ok(None)
                    } else if let Some((ext_path, inner_name)) = single_opt {
                        let probe = probe_raster_review_requirement(ext_path.clone()).await;
                        extracted_zip_raster_tmp = Some((ext_path, inner_name));
                        probe
                    } else {
                        Ok(None)
                    }
                }
                Err(err) => Err(err),
            }
        } else {
            probe_raster_review_requirement(staging_file).await
        };

        let date_prefix = Utc::now().format("%Y/%m");
        let target_rel = format!("raw/{date_prefix}/{job_id}_{}", job.file_name);
        let (raw_href, raw_size, raw_sha256) = match state
            .storage
            .finalize_staging(job_id, job.expected_sha256.as_deref(), &target_rel)
            .await
        {
            Ok(v) => v,
            Err(err) => {
                if let Some((ref p, _)) = extracted_zip_raster_tmp {
                    let _ = tokio::fs::remove_file(p).await;
                }
                let msg = err.to_string();
                let _ = repo
                    .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                    .await;
                return Err(err.into());
            }
        };

        // 服务端流式落盘后二次 SHA-256 幂等去重（免浏览器预算超大文件哈希）
        if job.expected_sha256.is_none()
            && let Some(existing_item_id) = repo.find_item_by_asset_sha256(&raw_sha256).await?
            && repo.get_item(&existing_item_id.to_string()).await?.is_some()
        {
            if let Some((ref p, _)) = extracted_zip_raster_tmp {
                let _ = tokio::fs::remove_file(p).await;
            }
            let _ = state.storage.delete_managed_href(&raw_href).await;
            let _ = repo
                .update_ingest_job_progress(
                    job_id,
                    raw_size as i64,
                    Some(raw_size as i64),
                    &json!({
                        "deduplicated": true,
                        "progress_pct": 100,
                        "progress_stage": "SHA-256 校验命中已归档影像，自动幂等跳过",
                    }),
                )
                .await;
            repo.update_ingest_job_status(
                job_id,
                IngestJobStatus::Completed,
                Some(existing_item_id),
                None,
            )
            .await?;
            return Ok((
                StatusCode::OK,
                Json(json!({
                    "jobId": job_id,
                    "status": "COMPLETED",
                    "deduplicated": true,
                    "itemId": existing_item_id,
                })),
            )
                .into_response());
        }

        if !is_gf_pkg && !extracted_multiband_zip {
            match staging_probe_res {
                Ok(Some(review_req)) => {
                    let review_raw_href = if let Some((ref ext_p, ref inner_name)) =
                        extracted_zip_raster_tmp
                    {
                        let ext_rel = format!("raw/{date_prefix}/{job_id}_{inner_name}");
                        let promoted = state
                            .storage
                            .copy_external_file_to_managed(ext_p, &ext_rel)
                            .await
                            .ok()
                            .map(|(h, _, _)| h);
                        let _ = tokio::fs::remove_file(ext_p).await;
                        promoted.unwrap_or_else(|| raw_href.clone())
                    } else {
                        raw_href.clone()
                    };
                    let review_ctx = json!({
                        "raw_href": review_raw_href,
                        "raw_size_bytes": raw_size,
                        "raw_sha256": raw_sha256,
                        "missing_fields": review_req.missing_fields,
                        "detected_width": review_req.detected_width,
                        "detected_height": review_req.detected_height,
                        "detected_bands": review_req.detected_bands,
                        "detected_crs": review_req.detected_crs,
                        "detected_geotransform": review_req.detected_geotransform,
                        "suggested_satellite_id": opts.satellite_id,
                        "suggested_constellation": opts.constellation,
                    });
                    repo.mark_ingest_job_needs_review(job_id, &review_req.reason, &review_ctx)
                        .await?;
                    return Ok((
                        StatusCode::ACCEPTED,
                        Json(json!({
                            "jobId": job_id,
                            "status": "NEEDS_REVIEW",
                            "reason": review_req.reason,
                            "reviewContext": review_ctx,
                        })),
                    )
                        .into_response());
                }
                Ok(None) => {}
                Err(corrupt_err) => {
                    if let Some((ref p, _)) = extracted_zip_raster_tmp {
                        let _ = tokio::fs::remove_file(p).await;
                    }
                    let msg = corrupt_err.to_string();
                    let _ = repo
                        .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                        .await;
                    return Err(corrupt_err.into());
                }
            }
        }

        if is_gf_pkg || gf_settings.bin_path.is_file() {
            let (local_raw_path, effective_name, cleanup_tmp) =
                if let Some((ext_p, inner_name)) = extracted_zip_raster_tmp.take() {
                    (ext_p.clone(), inner_name, Some(ext_p))
                } else {
                    match state.storage.resolve_gdal_dataset_path(&raw_href) {
                        Ok(p) if p.exists() => (p, job.file_name.clone(), None),
                        _ => {
                            // S3 归档模式下将原包临时落盘供 cangling-data 读取
                            let tmp_in = state
                                .storage
                                .root()
                                .join("staging")
                                .join(format!("gf_in_{job_id}_{}", job.file_name));
                            let bytes = state.storage.read_all(&raw_href).await?;
                            tokio::fs::write(&tmp_in, &bytes).await.map_err(|e| {
                                CatalogError::Internal(format!(
                                    "写入 cangling-data 预处理临时原包失败: {e}"
                                ))
                            })?;
                            (tmp_in.clone(), job.file_name.clone(), Some(tmp_in))
                        }
                    }
                };

            if gf_settings.mode == GfDispatchMode::Worker
                || state.gf_workers.external_online_count() > 0
            {
                let queue_msg = if is_gf_pkg {
                    "已加入 cangling-data 预处理队列 (L1 RPC 正射精校正)"
                } else {
                    "已加入 cangling-data 统一预处理队列"
                };
                let queue_ctx = json!({
                    "data_queue": true,
                    "gf_queue": true,
                    "gf_input_path": local_raw_path.to_string_lossy(),
                    "raw_href": raw_href,
                    "raw_size_bytes": raw_size,
                    "raw_sha256": raw_sha256,
                    "progress_pct": 1,
                    "progress_stage": queue_msg,
                    "ingest_opts": opts,
                });
                repo.update_ingest_job_progress(
                    job_id,
                    raw_size as i64,
                    Some(raw_size as i64),
                    &queue_ctx,
                )
                .await?;
                repo.update_ingest_job_status(job_id, IngestJobStatus::Pending, None, None)
                    .await?;
                ensure_gf_fallback_processor(&state);
                return Ok((
                    StatusCode::ACCEPTED,
                    Json(json!({
                        "jobId": job_id,
                        "status": "PENDING",
                        "mode": if state.gf_workers.external_online_count() > 0 { "worker" } else { "local-fallback" },
                        "message": queue_msg,
                    })),
                )
                    .into_response());
            }

            repo.update_ingest_job_status(job_id, IngestJobStatus::Normalizing, None, None)
                .await?;
            let _ = repo
                .update_ingest_job_progress(
                    job_id,
                    raw_size as i64,
                    Some(raw_size as i64),
                    &json!({
                        "progress_pct": 2,
                        "progress_stage": "上传完毕，已进入自动标准化入库流水线",
                        "gf_engine": "local-subprocess"
                    }),
                )
                .await;

            if async_pipeline {
                let state_bg = state.clone();
                let repo_bg = repo.clone();
                let job_file_name = job.file_name.clone();
                tokio::spawn(async move {
                    let host = std::env::var("HOSTNAME").unwrap_or_else(|_| "localhost".into());
                    state_bg.gf_workers.record_heartbeat(
                        "local-auto-proc",
                        &host,
                        &["本机按需预处理进程".into()],
                        Some((job_id, job_file_name)),
                        true,
                    );
                    let gf_reg = state_bg.gf_workers.clone();
                    let bundle_res = run_local_gf_preproc_with_overrides(
                        Some(&repo_bg),
                        &state_bg.storage,
                        Some(job_id),
                        &local_raw_path,
                        None,
                        None,
                        &raw_href,
                        raw_size,
                        &raw_sha256,
                        &effective_name,
                        opts,
                        |pct, stage| {
                            gf_reg.record_progress("local-auto-proc", job_id, pct, stage);
                        },
                    )
                    .await;
                    state_bg.gf_workers.remove_worker("local-auto-proc");
                    if let Some(tmp_p) = cleanup_tmp {
                        let _ = tokio::fs::remove_file(tmp_p).await;
                    }
                    match bundle_res {
                        Ok(bundle) => {
                            match upsert_item_assets_and_gc_storage(
                                &repo_bg,
                                &state_bg.storage,
                                &bundle.item,
                                &bundle.assets,
                            )
                            .await
                            {
                                Ok(final_item_id) => {
                                    let _ = repo_bg
                                        .update_ingest_job_status(
                                            job_id,
                                            IngestJobStatus::Completed,
                                            Some(final_item_id),
                                            None,
                                        )
                                        .await;
                                }
                                Err(err) => {
                                    let msg = err.to_string();
                                    let _ = repo_bg
                                        .update_ingest_job_status(
                                            job_id,
                                            IngestJobStatus::Failed,
                                            None,
                                            Some(&msg),
                                        )
                                        .await;
                                }
                            }
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            let _ = repo_bg
                                .update_ingest_job_status(
                                    job_id,
                                    IngestJobStatus::Failed,
                                    None,
                                    Some(&msg),
                                )
                                .await;
                        }
                    }
                });
                return Ok((
                    StatusCode::ACCEPTED,
                    Json(json!({
                        "jobId": job_id,
                        "status": "NORMALIZING",
                        "mode": "async-local",
                        "message": "上传完毕，已进入自动标准化入库流水线",
                    })),
                )
                    .into_response());
            }

            let host = std::env::var("HOSTNAME").unwrap_or_else(|_| "localhost".into());
            state.gf_workers.record_heartbeat(
                "local-auto-proc",
                &host,
                &["本机按需预处理进程".into()],
                Some((job_id, job.file_name.clone())),
                true,
            );
            let gf_reg = state.gf_workers.clone();
            let bundle_res = run_local_gf_preproc_with_overrides(
                Some(repo),
                &state.storage,
                Some(job_id),
                &local_raw_path,
                None,
                None,
                &raw_href,
                raw_size,
                &raw_sha256,
                &effective_name,
                opts,
                |pct, stage| {
                    gf_reg.record_progress("local-auto-proc", job_id, pct, stage);
                },
            )
            .await;
            state.gf_workers.remove_worker("local-auto-proc");
            if let Some(tmp_p) = cleanup_tmp {
                let _ = tokio::fs::remove_file(tmp_p).await;
            }

            let bundle = match bundle_res {
                Ok(b) => b,
                Err(err) => {
                    let msg = err.to_string();
                    let _ = repo
                        .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                        .await;
                    return Err(err.into());
                }
            };

            let final_item_id = upsert_item_assets_and_gc_storage(
                repo,
                &state.storage,
                &bundle.item,
                &bundle.assets,
            )
            .await?;
            repo.update_ingest_job_status(
                job_id,
                IngestJobStatus::Completed,
                Some(final_item_id),
                None,
            )
            .await?;

            let base = state.public_base_url.trim_end_matches('/');
            return Ok((
                StatusCode::CREATED,
                Json(json!({
                    "jobId": job_id,
                    "status": "COMPLETED",
                    "itemId": final_item_id,
                    "stacId": bundle.item.stac_id,
                    "areaKm2": bundle.item.area_km2,
                    "gsdMeters": bundle.item.gsd,
                    "bbox": bundle.item.bbox,
                    "quicklookUrl": format!("{base}/api/v1/items/{final_item_id}/quicklook.webp"),
                    "rasterTileUrlTemplate": format!("{base}/tiles/raster/{final_item_id}/{{z}}/{{x}}/{{y}}.webp")
                })),
            )
                .into_response());
        }

        repo.update_ingest_job_status(job_id, IngestJobStatus::Normalizing, None, None)
            .await?;

        if async_pipeline {
            let state_bg = state.clone();
            let repo_bg = repo.clone();
            let job_file_name = job.file_name.clone();
            tokio::spawn(async move {
                let bundle_res = if let Some((ref ext_p, ref inner_name)) = extracted_zip_raster_tmp
                {
                    catalog_ingest::prepare_local_raster_archive_with_source(
                        &state_bg.storage,
                        &raw_href,
                        Some(ext_p),
                        raw_size,
                        &raw_sha256,
                        inner_name,
                        opts,
                    )
                    .await
                } else if extracted_multiband_zip {
                    match state_bg.storage.resolve_gdal_dataset_path(&raw_href) {
                        Ok(zip_p) if zip_p.exists() => {
                            let temp_dir = state_bg
                                .storage
                                .root()
                                .join("staging")
                                .join(format!("zip_mb_{job_id}"));
                            let temp_for_unpack = temp_dir.clone();
                            let unpack_res = tokio::task::spawn_blocking(
                                move || -> Result<catalog_ingest::DiscoveredMultibandScene, CatalogError> {
                                    let _ = std::fs::remove_dir_all(&temp_for_unpack);
                                    std::fs::create_dir_all(&temp_for_unpack).map_err(|e| {
                                        CatalogError::Internal(format!("创建临时目录失败: {e}"))
                                    })?;
                                    catalog_ingest::safe_unpack_zip_to_dir(&zip_p, &temp_for_unpack)?;
                                    let root =
                                        catalog_ingest::unwrap_single_subdir_chain(&temp_for_unpack);
                                    catalog_ingest::detect_multiband_scene_dir(&root).ok_or_else(
                                        || {
                                            CatalogError::InvalidInput(
                                                "未检测到有效多波段目录结构".into(),
                                            )
                                        },
                                    )
                                },
                            )
                            .await
                            .map_err(|e| CatalogError::Internal(format!("解包线程异常: {e}")))
                            .and_then(|r| r);
                            let res = match unpack_res {
                                Ok(mb_scene) => {
                                    catalog_ingest::ingest_multiband_scene_dir(
                                        Some(&repo_bg),
                                        &state_bg.storage,
                                        Some(job_id),
                                        &mb_scene,
                                        raw_size,
                                        &raw_sha256,
                                        opts,
                                    )
                                    .await
                                }
                                Err(e) => Err(e),
                            };
                            let _ = tokio::fs::remove_dir_all(&temp_dir).await;
                            res
                        }
                        _ => Err(CatalogError::Internal(
                            "读取归档多波段 ZIP 本地路径失败".into(),
                        )),
                    }
                } else {
                    prepare_local_raster_archive(
                        &state_bg.storage,
                        &raw_href,
                        raw_size,
                        &raw_sha256,
                        &job_file_name,
                        opts,
                    )
                    .await
                };
                if let Some((ref p, _)) = extracted_zip_raster_tmp {
                    let _ = tokio::fs::remove_file(p).await;
                }
                match bundle_res {
                    Ok(bundle) => {
                        match upsert_item_assets_and_gc_storage(
                            &repo_bg,
                            &state_bg.storage,
                            &bundle.item,
                            &bundle.assets,
                        )
                        .await
                        {
                            Ok(final_item_id) => {
                                let _ = repo_bg
                                    .update_ingest_job_status(
                                        job_id,
                                        IngestJobStatus::Completed,
                                        Some(final_item_id),
                                        None,
                                    )
                                    .await;
                            }
                            Err(err) => {
                                let msg = err.to_string();
                                let _ = repo_bg
                                    .update_ingest_job_status(
                                        job_id,
                                        IngestJobStatus::Failed,
                                        None,
                                        Some(&msg),
                                    )
                                    .await;
                            }
                        }
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        let _ = repo_bg
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Failed,
                                None,
                                Some(&msg),
                            )
                            .await;
                    }
                }
            });
            return Ok((
                StatusCode::ACCEPTED,
                Json(json!({
                    "jobId": job_id,
                    "status": "NORMALIZING",
                    "mode": "async-gdal",
                    "message": "上传完毕，已进入自动标准化入库流水线",
                })),
            )
                .into_response());
        }

        let sync_res = if let Some((ref ext_p, ref inner_name)) = extracted_zip_raster_tmp {
            catalog_ingest::prepare_local_raster_archive_with_source(
                &state.storage,
                &raw_href,
                Some(ext_p),
                raw_size,
                &raw_sha256,
                inner_name,
                opts,
            )
            .await
        } else {
            prepare_local_raster_archive(
                &state.storage,
                &raw_href,
                raw_size,
                &raw_sha256,
                &job.file_name,
                opts,
            )
            .await
        };
        if let Some((ref p, _)) = extracted_zip_raster_tmp {
            let _ = tokio::fs::remove_file(p).await;
        }

        let bundle = match sync_res {
            Ok(b) => b,
            Err(err) => {
                let msg = err.to_string();
                let _ = repo
                    .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                    .await;
                return Err(err.into());
            }
        };

        let final_item_id =
            upsert_item_assets_and_gc_storage(repo, &state.storage, &bundle.item, &bundle.assets)
                .await?;
        repo.update_ingest_job_status(
            job_id,
            IngestJobStatus::Completed,
            Some(final_item_id),
            None,
        )
        .await?;

        let base = state.public_base_url.trim_end_matches('/');
        return Ok((
            StatusCode::CREATED,
            Json(json!({
                "jobId": job_id,
                "status": "COMPLETED",
                "itemId": final_item_id,
                "stacId": bundle.item.stac_id,
                "areaKm2": bundle.item.area_km2,
                "gsdMeters": bundle.item.gsd,
                "bbox": bundle.item.bbox,
                "quicklookUrl": format!("{base}/api/v1/items/{final_item_id}/quicklook.webp"),
                "rasterTileUrlTemplate": format!("{base}/tiles/raster/{final_item_id}/{{z}}/{{x}}/{{y}}.webp")
            })),
        )
            .into_response());
    }

    // 无数据库降级模式（仅供离线分片协议单元测试验证）
    let sess = state
        .upload_sessions
        .write()
        .await
        .remove(&job_id)
        .ok_or_else(|| CatalogError::NotFound(format!("上传会话不存在或已提交: {job_id}")))?;

    if let Some(exp_len) = sess.expected_bytes
        && sess.received_bytes != exp_len
    {
        return Err(CatalogError::InvalidInput(format!(
            "上传总字节数不完整：期望 {exp_len}，实际已收 {}",
            sess.received_bytes
        ))
        .into());
    }

    let date_prefix = Utc::now().format("%Y/%m");
    let target_rel = format!("raw/{date_prefix}/{job_id}_{}", sess.file_name);
    let (href, size, sha256) = state
        .storage
        .finalize_staging(job_id, sess.expected_sha256.as_deref(), &target_rel)
        .await?;

    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "jobId": job_id,
            "status": "COMPLETED",
            "href": href,
            "fileSizeBytes": size,
            "checksumSha256": sha256
        })),
    )
        .into_response())
}

// ---------------- 自有动态瓦片与 MVT 景框服务 ----------------

#[derive(Debug, Deserialize, Default)]
struct RasterTileStyleQuery {
    bands: Option<String>,
    stretch: Option<String>,
    decloud: Option<String>,
    /// 可选：逗号分隔的隐藏景 UUID 列表（用于在数据集「影像」面板按景勾选控制显隐）
    exclude_items: Option<String>,
    /// 可选：设为 1/true 时按数据集关联的行政区划边界透明裁剪瓦片
    clip_region: Option<String>,
    access_token: Option<String>,
    token: Option<String>,
}

async fn tile_raster_xyz(
    State(state): State<AppState>,
    Path((item_id, z, x, y_ext)): Path<(String, u32, u32, String)>,
    Query(style): Query<RasterTileStyleQuery>,
) -> Result<Response, ApiError> {
    let (y_str, ext) = y_ext.rsplit_once('.').ok_or_else(|| {
        CatalogError::InvalidInput("瓦片路径须包含扩展名 (.webp/.png/.jpg)".into())
    })?;
    let y: u32 = y_str
        .parse()
        .map_err(|_| CatalogError::InvalidInput(format!("非法瓦片 Y 坐标: {y_str}")))?;
    let fmt = OutputTileFormat::parse_ext(ext)?;

    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&item_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {item_id}")))?;
    let assets = repo.list_assets(item.id).await?;
    let raster_asset = select_primary_raster_asset(&assets)?;
    let raster_path = state
        .storage
        .resolve_gdal_dataset_path(&raster_asset.href)?;

    let spec = RasterStyleSpec::parse(style.bands.as_deref(), style.stretch.as_deref())?;
    let tile_cache_prefix = match raster_asset.checksum_sha256.as_deref() {
        Some(sha) if sha.len() >= 8 => format!("{}_{}", item.id, &sha[..8]),
        _ => item.id.to_string(),
    };
    let bytes = state
        .tiles
        .get_or_render_styled_xyz_tile(
            &tile_cache_prefix,
            raster_path,
            XyzTileCoord { z, x, y },
            fmt,
            spec,
        )
        .await?;

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, fmt.content_type())],
        bytes,
    )
        .into_response())
}


async fn tile_dataset_mosaic_xyz(
    State(state): State<AppState>,
    Path((code_or_id, z, x, y_ext)): Path<(String, u32, u32, String)>,
    headers: HeaderMap,
    Query(style): Query<RasterTileStyleQuery>,
) -> Result<Response, ApiError> {
    let (y_str, ext) = y_ext.rsplit_once('.').ok_or_else(|| {
        CatalogError::InvalidInput("镶嵌瓦片路径须包含扩展名 (.webp/.png/.jpg)".into())
    })?;
    let y: u32 = y_str
        .parse()
        .map_err(|_| CatalogError::InvalidInput(format!("非法瓦片 Y 坐标: {y_str}")))?;
    let fmt = OutputTileFormat::parse_ext(ext)?;
    let spec = RasterStyleSpec::parse_with_decloud(
        style.bands.as_deref(),
        style.stretch.as_deref(),
        style.decloud.as_deref(),
    )?;

    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = style.access_token.as_deref().or(style.token.as_deref());
    authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;

    let exclude_ids: Vec<Uuid> = style
        .exclude_items
        .as_deref()
        .map(|raw| {
            raw.split(',')
                .filter_map(|s| Uuid::parse_str(s.trim()).ok())
                .collect()
        })
        .unwrap_or_default();

    let coord = XyzTileCoord { z, x, y };
    let want_clip_region = matches!(
        style.clip_region.as_deref(),
        Some("1") | Some("true") | Some("yes")
    );
    if want_clip_region {
        if let Some(ref aoi) = ds.aoi_geojson {
            if !catalog_tile::tile_intersects_geojson_bbox(coord, aoi) {
                let empty = catalog_tile::empty_tile_bytes(fmt)?;
                return Ok((
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, fmt.content_type())],
                    empty,
                )
                    .into_response());
            }
        }
    }

    let (cache_prefix, hrefs) = repo
        .resolve_dataset_mosaic_tile_sources(&code_or_id, z, x, y, &exclude_ids)
        .await?;

    let mut paths = Vec::with_capacity(hrefs.len());
    for href in &hrefs {
        if let Ok(p) = state.storage.resolve_gdal_dataset_path(href) {
            paths.push(p);
        }
    }

    let mut bytes = state
        .tiles
        .get_or_render_mosaic_xyz_tile(&cache_prefix, paths, coord, fmt, spec)
        .await?;

    if want_clip_region {
        if let Some(ref aoi) = ds.aoi_geojson {
            let aoi_owned = aoi.clone();
            let raw_bytes = bytes;
            bytes = tokio::task::spawn_blocking(move || {
                catalog_tile::clip_tile_bytes_to_geojson(&raw_bytes, coord, fmt, &aoi_owned)
            })
            .await
            .map_err(|e| CatalogError::Internal(format!("区划瓦片裁剪线程异常: {e}")))??;
        }
    }

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, fmt.content_type())],
        bytes,
    )
        .into_response())
}


async fn tile_footprints_mvt(
    State(state): State<AppState>,
    Path((z, x, y_pbf)): Path<(u32, u32, String)>,
) -> Result<Response, ApiError> {
    let y_str = y_pbf.strip_suffix(".pbf").unwrap_or(&y_pbf);
    let y: u32 = y_str
        .parse()
        .map_err(|_| CatalogError::InvalidInput(format!("非法 MVT Y 坐标: {y_str}")))?;
    let repo = require_repo(&state)?;
    let mvt = repo.render_footprints_mvt(z, x, y).await?;
    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/vnd.mapbox-vector-tile")],
        mvt,
    )
        .into_response())
}

// ---------------- AI 模型供数与 cangling-daemon 接口 ----------------

async fn model_raster_source(
    State(state): State<AppState>,
    Path(item_id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&item_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {item_id}")))?;
    let assets = repo.list_assets(item.id).await?;
    let raster_asset = select_primary_raster_asset(&assets)?;
    let src = export_daemon_raster_source(raster_asset, &state.storage)?;
    Ok(Json(src))
}

async fn model_extract_patch(
    State(state): State<AppState>,
    Path(item_id): Path<String>,
    Query(query): Query<ModelPatchQuery>,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&item_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {item_id}")))?;
    let assets = repo.list_assets(item.id).await?;
    let raster_asset = select_primary_raster_asset(&assets)?;
    let (bytes, fmt) =
        extract_model_patch(&state.tiles, &state.storage, raster_asset, &query).await?;
    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, fmt.content_type())],
        bytes,
    )
        .into_response())
}


#[derive(Debug, Deserialize, Default)]
struct JobsListQuery {
    limit: Option<u32>,
    status: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct IngestStatsQuery {
    days: Option<u32>,
}

async fn build_auto_watch_status_json(state: &AppState, is_privileged: bool) -> Value {
    let last_run = state.auto_watch.last_run.read().await.clone();
    let cur_dir = state.auto_watch.current_watch_dir();
    let watch_dir_display = cur_dir.as_ref().map(|p| p.to_string_lossy().into_owned());
    let worker_url = format!(
        "{}/api/v1/ingest/gf-preproc",
        state.public_base_url.trim_end_matches('/')
    );
    let watch_allowed_roots_view: Vec<String> = if is_privileged {
        parse_watch_allowed_roots_env()
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    } else {
        Vec::new()
    };
    let custom_proc_view = if is_privileged {
        state
            .auto_watch
            .custom_processed_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        String::new()
    };
    let effective_proc_view = state.auto_watch.effective_processed_dir().map(|p| {
        if is_privileged {
            p.to_string_lossy().into_owned()
        } else {
            p.file_name()
                .map(|n| format!(".../{}", n.to_string_lossy()))
                .unwrap_or_else(|| ".../processed".into())
        }
    });
    let gf_settings = GfPreprocSettings::from_env();
    json!({
        "configured": cur_dir.is_some() && state.repo.is_some(),
        "enabled": state.auto_watch.enabled.load(Ordering::Relaxed),
        "running_sweep": state.auto_watch.running_sweep.load(Ordering::Relaxed),
        "interval_secs": state.auto_watch.current_interval_secs(),
        "watch_dir": watch_dir_display,
        "move_to_processed": state.auto_watch.move_to_processed.load(Ordering::Relaxed),
        "processed_dir": custom_proc_view,
        "effective_processed_dir": effective_proc_view,
        "gf_emit_visual_cog": gf_settings.emit_visual_cog,
        "gf_cog_compress": gf_settings.cog_compress,
        "gf_pan_sharpen": gf_settings.pan_sharpen,
        "gf_target_crs": gf_settings.target_crs,
        "worker_url": worker_url,
        "allowed_roots": watch_allowed_roots_view,
        "last_run": last_run,
    })
}

fn parse_watch_allowed_roots_env() -> Vec<PathBuf> {
    std::env::var("CATALOG_WATCH_ALLOWED_ROOTS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn expand_server_tilde_path(raw_dir: &str) -> PathBuf {
    let trimmed = raw_dir.trim();
    if let Some(rest) = trimmed.strip_prefix("~/")
        && let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home).join(rest);
    }
    if trimmed == "~"
        && let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home);
    }
    PathBuf::from(trimmed)
}

fn is_forbidden_system_watch_dir(canon_path: &std::path::Path) -> bool {
    if canon_path.parent().is_none() {
        return true;
    }
    const FORBIDDEN_SYSTEM_PREFIXES: &[&str] = &[
        "/etc", "/proc", "/sys", "/dev", "/boot", "/bin", "/sbin", "/usr", "/lib", "/lib64",
        "/run", "/var/run",
    ];
    if FORBIDDEN_SYSTEM_PREFIXES
        .iter()
        .any(|p| canon_path.starts_with(p))
    {
        return true;
    }
    canon_path
        .components()
        .any(|c| c.as_os_str() == ".ssh" || c.as_os_str() == ".gnupg")
}

async fn resolve_and_prepare_watch_dir(
    raw_dir: &str,
    storage_root: &std::path::Path,
) -> Result<PathBuf, CatalogError> {
    let candidate = expand_server_tilde_path(raw_dir);
    if !candidate.is_absolute() {
        return Err(CatalogError::InvalidInput(
            "监听目录必须填写服务端绝对路径（如 /data/incoming_watch 或 ~/data）".into(),
        ));
    }
    if candidate
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(CatalogError::InvalidInput(
            "监听目录路径禁止包含上级跳转段 '..'".into(),
        ));
    }

    // 仅当运维显式设置了 CATALOG_WATCH_ALLOWED_ROOTS 时才限制监听目录前缀；默认允许管理员指定任意常规数据目录
    let explicit_watch_roots = parse_watch_allowed_roots_env();
    let mut permitted_bases: Vec<PathBuf> = Vec::new();
    if !explicit_watch_roots.is_empty() {
        if let Ok(cs) = std::fs::canonicalize(storage_root) {
            permitted_bases.push(cs);
        }
        for r in &explicit_watch_roots {
            if let Ok(cr) = std::fs::canonicalize(r)
                && !permitted_bases.contains(&cr)
            {
                permitted_bases.push(cr);
            }
        }
    }

    let mut anc = Some(candidate.as_path());
    let mut canon_anc: Option<PathBuf> = None;
    while let Some(p) = anc {
        if p.exists() {
            canon_anc = std::fs::canonicalize(p).ok();
            break;
        }
        anc = p.parent();
    }
    let Some(existing_anc) = canon_anc else {
        return Err(CatalogError::InvalidInput(
            "监听目录的父级路径不存在或无权限访问".into(),
        ));
    };

    if !permitted_bases.is_empty()
        && !permitted_bases
            .iter()
            .any(|base| existing_anc.starts_with(base))
    {
        let hints = permitted_bases
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(CatalogError::InvalidInput(format!(
            "当前服务配置了 CATALOG_WATCH_ALLOWED_ROOTS，监听目录需位于以下目录内: {hints}"
        )));
    }

    tokio::fs::create_dir_all(&candidate)
        .await
        .map_err(|e| CatalogError::InvalidInput(format!("创建或访问监听目录失败: {e}")))?;
    let canon_final = std::fs::canonicalize(&candidate)
        .map_err(|e| CatalogError::InvalidInput(format!("规范化监听目录路径失败: {e}")))?;

    if is_forbidden_system_watch_dir(&canon_final) {
        return Err(CatalogError::InvalidInput(
            "禁止将操作系统核心目录设为自动监听入库目录".into(),
        ));
    }

    if !permitted_bases.is_empty()
        && !permitted_bases
            .iter()
            .any(|base| canon_final.starts_with(base))
    {
        return Err(CatalogError::InvalidInput(
            "监听目录软链接解析后超出 CATALOG_WATCH_ALLOWED_ROOTS 允许范围".into(),
        ));
    }

    Ok(canon_final)
}

async fn run_auto_watch_sweep_once(state: &AppState) -> Result<DirectoryScanReport, CatalogError> {
    run_watch_sweep_with_kind(state, "AUTO_WATCH_DIR", false).await
}

async fn run_immediate_reimport_sweep_once(
    state: &AppState,
) -> Result<DirectoryScanReport, CatalogError> {
    run_watch_sweep_with_kind(state, "SHARED_DIR_SCAN", true).await
}

async fn run_watch_sweep_with_kind(
    state: &AppState,
    source_kind: &str,
    force_reimport: bool,
) -> Result<DirectoryScanReport, CatalogError> {
    let repo = require_repo(state)?;
    let watch_dir = state.auto_watch.current_watch_dir().ok_or_else(|| {
        CatalogError::InvalidInput(
            "服务端未配置后台盯盘目录（请点击流水线“配置”按钮或设置 CATALOG_WATCH_DIR）".into(),
        )
    })?;
    tokio::fs::create_dir_all(&watch_dir)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建后台盯盘目录失败: {e}")))?;

    let move_target = state.auto_watch.active_move_target_dir();
    let _guard = state.auto_watch.sweep_lock.lock().await;
    state
        .auto_watch
        .running_sweep
        .store(true, Ordering::Relaxed);
    let res = scan_shared_directory_and_ingest_with_reimport(
        repo,
        &state.storage,
        &watch_dir,
        None,
        LocalRasterIngestOptions::default(),
        200,
        source_kind,
        move_target.as_deref(),
        force_reimport,
    )
    .await;
    state
        .auto_watch
        .running_sweep
        .store(false, Ordering::Relaxed);

    let now = Utc::now();
    match res {
        Ok(report) => {
            ensure_gf_fallback_processor(state);
            *state.auto_watch.last_run.write().await = AutoWatchLastRun {
                last_scan_at: Some(now),
                scanned_files: report.scanned_files,
                ingested_count: report.ingested_count,
                deduplicated_count: report.deduplicated_count,
                moved_processed_count: report.moved_processed_count,
                skipped_transferring_count: report.skipped_transferring_count,
                needs_review_count: report.needs_review_count,
                failed_count: report.failed_count,
                last_error: None,
            };
            if report.ingested_count > 0
                || report.moved_processed_count > 0
                || report.skipped_transferring_count > 0
                || report.needs_review_count > 0
                || report.failed_count > 0
            {
                tracing::info!(
                    watch_dir = %watch_dir.display(),
                    ingested = report.ingested_count,
                    moved_processed = report.moved_processed_count,
                    skipped_transferring = report.skipped_transferring_count,
                    needs_review = report.needs_review_count,
                    failed = report.failed_count,
                    "自动盯盘巡检处理完成"
                );
                state.realtime.notify_ingest_pipeline("auto_watch_sweep", true);
            }
            Ok(report)
        }
        Err(err) => {
            state.auto_watch.last_run.write().await.last_scan_at = Some(now);
            state.auto_watch.last_run.write().await.last_error = Some(err.to_string());
            Err(err)
        }
    }
}

async fn api_get_ingest_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<IngestStatsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let days = q.days.unwrap_or(14).clamp(3, 60);
    let stats = if let Some(ref repo) = state.repo {
        repo.get_ingest_stats(days).await?
    } else {
        IngestStatsResponse {
            days,
            timezone: "Asia/Shanghai".into(),
            summary: IngestJobQueueSummary::default(),
            daily: Vec::new(),
        }
    };
    let is_priv = verify_machine_or_admin_read(&headers, &state).await.is_ok();
    let auto_watch = build_auto_watch_status_json(&state, is_priv).await;
    let gf_workers = state.gf_workers.snapshot_json();
    let pipeline_live = if let Some(ref repo) = state.repo {
        match repo.get_pipeline_live_telemetry().await {
            Ok(v) => v,
            Err(err) => {
                tracing::warn!(error = %err, "读取流水线实时拓扑统计失败");
                json!({})
            }
        }
    } else {
        json!({
            "total_jobs_count": 0,
            "queue_jobs_count": 0,
            "active_watch_jobs": 0,
            "active_client_jobs": 0,
            "active_remote_pull_jobs": 0,
            "catalog_local_items_count": 0,
            "catalog_total_items_count": 0,
            "catalog_today_local_items_count": 0,
            "catalog_storage_bytes": 0,
            "active_local_job": null,
        })
    };
    let active_client_jobs = pipeline_live
        .get("active_client_jobs")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let active_upload_sessions = state.upload_sessions.read().await.len();
    let clients = state
        .client_presence
        .snapshot(active_upload_sessions, active_client_jobs);
    Ok(Json(json!({
        "summary": stats.summary,
        "daily": stats.daily,
        "auto_watch": auto_watch,
        "gf_workers": gf_workers,
        "clients": clients,
        "pipeline_live": pipeline_live,
        "storage_backend": state.storage.active_backend_kind().as_db_str(),
        "s3_bucket": state.storage.s3().map(|s| s.bucket()),
    })))
}

async fn api_get_auto_watch_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let is_priv = verify_machine_or_admin_read(&headers, &state).await.is_ok();
    Ok(Json(build_auto_watch_status_json(&state, is_priv).await))
}

#[derive(Debug, Deserialize, Default)]
struct UpdateAutoWatchRequest {
    enabled: Option<bool>,
    watch_dir: Option<String>,
    move_to_processed: Option<bool>,
    processed_dir: Option<String>,
    interval_secs: Option<u64>,
    gf_emit_visual_cog: Option<bool>,
    gf_cog_compress: Option<String>,
    gf_pan_sharpen: Option<String>,
    gf_target_crs: Option<String>,
    #[serde(default)]
    run_now: bool,
}

async fn api_update_auto_watch(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateAutoWatchRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;

    let mut cfg_changed = false;

    if let Some(iv) = req.interval_secs {
        if !(5..=86_400).contains(&iv) {
            return Err(
                CatalogError::InvalidInput("监听处理的间隔需在 5 ~ 86400 秒之间".into()).into(),
            );
        }
        state.auto_watch.interval_secs.store(iv, Ordering::Relaxed);
        cfg_changed = true;
    }

    if let Some(ref raw_dir) = req.watch_dir {
        let trimmed = raw_dir.trim();
        if trimmed.is_empty() {
            *state.auto_watch.watch_dir.write().expect("watch_dir lock") = None;
            state.auto_watch.enabled.store(false, Ordering::Relaxed);
            repo.set_system_setting_bool("auto_watch_ingest_enabled", false)
                .await?;
        } else {
            let prepared = resolve_and_prepare_watch_dir(trimmed, state.storage.root()).await?;
            *state.auto_watch.watch_dir.write().expect("watch_dir lock") = Some(prepared);
        }
        cfg_changed = true;
    }

    if let Some(mv) = req.move_to_processed {
        state
            .auto_watch
            .move_to_processed
            .store(mv, Ordering::Relaxed);
        cfg_changed = true;
    }

    if let Some(ref raw_proc) = req.processed_dir {
        let trimmed = raw_proc.trim();
        if trimmed.is_empty() {
            *state
                .auto_watch
                .processed_dir
                .write()
                .expect("processed_dir lock") = None;
        } else {
            let prepared_proc =
                resolve_and_prepare_watch_dir(trimmed, state.storage.root()).await?;
            if let Some(cur_w) = state.auto_watch.current_watch_dir()
                && prepared_proc == cur_w
            {
                return Err(CatalogError::InvalidInput(
                    "已完成目录不能与监听目录完全相同（留空默认使用 <监听目录>/processed）".into(),
                )
                .into());
            }
            *state
                .auto_watch
                .processed_dir
                .write()
                .expect("processed_dir lock") = Some(prepared_proc);
        }
        cfg_changed = true;
    }

    if let Some(ref comp) = req.gf_cog_compress {
        let norm = comp.trim().to_ascii_lowercase();
        if !matches!(norm.as_str(), "zstd" | "lzw" | "deflate") {
            return Err(CatalogError::InvalidInput(
                "高分 COG 压缩算法仅支持 zstd、lzw 或 deflate".into(),
            )
            .into());
        }
    }
    if let Some(ref ps) = req.gf_pan_sharpen {
        let norm = ps.trim().to_ascii_lowercase();
        if !matches!(norm.as_str(), "gram-schmidt" | "none") {
            return Err(CatalogError::InvalidInput(
                "高分全色融合模式仅支持 gram-schmidt 或 none".into(),
            )
            .into());
        }
    }
    let validated_target_crs = match req.gf_target_crs.as_deref() {
        Some(raw) => Some(catalog_ingest::normalize_gf_target_crs(raw)?),
        None => None,
    };
    if req.gf_emit_visual_cog.is_some()
        || req.gf_cog_compress.is_some()
        || req.gf_pan_sharpen.is_some()
        || validated_target_crs.is_some()
    {
        catalog_ingest::update_gf_runtime_overrides(
            req.gf_emit_visual_cog,
            req.gf_cog_compress.as_deref(),
            req.gf_pan_sharpen.as_deref(),
            validated_target_crs.as_deref(),
        );
        cfg_changed = true;
    }

    if cfg_changed {
        let cur_dir_str = state
            .auto_watch
            .current_watch_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let cur_proc_str = state
            .auto_watch
            .custom_processed_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let cur_mv = state.auto_watch.move_to_processed.load(Ordering::Relaxed);
        let cur_iv = state.auto_watch.current_interval_secs();
        let cur_gf = GfPreprocSettings::from_env();
        repo.set_system_setting_json(
            "auto_watch_config",
            &json!({
                "watch_dir": cur_dir_str,
                "processed_dir": cur_proc_str,
                "move_to_processed": cur_mv,
                "interval_secs": cur_iv,
                "gf_emit_visual_cog": cur_gf.emit_visual_cog,
                "gf_cog_compress": cur_gf.cog_compress,
                "gf_pan_sharpen": cur_gf.pan_sharpen,
                "gf_target_crs": cur_gf.target_crs,
            }),
        )
        .await?;
    }

    if let Some(en) = req.enabled {
        if en && state.auto_watch.current_watch_dir().is_none() {
            return Err(
                CatalogError::InvalidInput("未配置后台盯盘目录，无法开启自动盯盘".into()).into(),
            );
        }
        state.auto_watch.enabled.store(en, Ordering::Relaxed);
        repo.set_system_setting_bool("auto_watch_ingest_enabled", en)
            .await?;
        cfg_changed = true;
    }

    if cfg_changed {
        state.auto_watch.wake_notify.notify_one();
    }

    let report = if req.run_now {
        Some(run_auto_watch_sweep_once(&state).await?)
    } else {
        None
    };
    let status = build_auto_watch_status_json(&state, true).await;
    Ok(Json(json!({
        "auto_watch": status,
        "scan_report": report,
    })))
}

async fn api_list_ingest_jobs(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<JobsListQuery>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin_read(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let jobs = repo
        .list_recent_ingest_jobs_filtered(q.limit.unwrap_or(60), q.status.as_deref())
        .await?;
    Ok(Json(jobs))
}

async fn api_get_ingest_job(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin_read(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let job = repo
        .get_ingest_job(job_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到入库任务: {job_id}")))?;
    Ok(Json(job))
}

async fn api_reimport_ingest_job(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let job = repo
        .get_ingest_job(job_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到入库任务: {job_id}")))?;

    if matches!(
        job.status,
        IngestJobStatus::Uploading
            | IngestJobStatus::Verifying
            | IngestJobStatus::Normalizing
            | IngestJobStatus::Pending
    ) {
        return Err(CatalogError::Conflict(format!(
            "任务当前处于 {} 状态，请等待当前处理完成后再重新导入",
            job.status.as_db_str()
        ))
        .into());
    }

    let watch_dir = state.auto_watch.current_watch_dir().ok_or_else(|| {
        CatalogError::InvalidInput("尚未配置自动监听目录，无法定位原始影像文件".into())
    })?;
    let processed_dir = state
        .auto_watch
        .effective_processed_dir()
        .unwrap_or_else(|| watch_dir.join("processed"));

    let raw_name = PathBuf::from(&job.file_name)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| CatalogError::InvalidInput(format!("任务文件名非法: {}", job.file_name)))?;

    let target_in_watch = watch_dir.join(&raw_name);
    let mut restored_from_processed = false;

    if !target_in_watch.exists() {
        let mut found_in_processed: Option<PathBuf> = None;
        let exact = processed_dir.join(&raw_name);
        if exact.exists() {
            found_in_processed = Some(exact);
        } else if let Ok(mut rd) = tokio::fs::read_dir(&processed_dir).await {
            // 兼容防冲突重命名（例如原文件名 stem_20261221...tar.gz）
            let stem_prefix = raw_name
                .strip_suffix(".tar.gz")
                .or_else(|| raw_name.strip_suffix(".tgz"))
                .or_else(|| raw_name.rsplit_once('.').map(|(s, _)| s))
                .unwrap_or(&raw_name);
            let mut candidates: Vec<PathBuf> = Vec::new();
            while let Ok(Some(entry)) = rd.next_entry().await {
                let name = entry.file_name().to_string_lossy().to_string();
                if name == raw_name || name.starts_with(&format!("{stem_prefix}_")) {
                    candidates.push(entry.path());
                }
            }
            candidates.sort();
            found_in_processed = candidates.pop();
        }

        let src_path = found_in_processed.ok_or_else(|| {
            CatalogError::NotFound(format!(
                "在已完成目录 ({}) 与监听目录 ({}) 中均未找到原文件 {}",
                processed_dir.display(),
                watch_dir.display(),
                raw_name
            ))
        })?;

        tokio::fs::create_dir_all(&watch_dir).await.map_err(|e| {
            CatalogError::Internal(format!(
                "确保监听目录 {} 存在失败: {e}",
                watch_dir.display()
            ))
        })?;

        if tokio::fs::rename(&src_path, &target_in_watch)
            .await
            .is_err()
        {
            tokio::fs::copy(&src_path, &target_in_watch)
                .await
                .map_err(|e| {
                    CatalogError::Internal(format!(
                        "从已完成目录复制 {} 至监听目录失败: {e}",
                        src_path.display()
                    ))
                })?;
            let _ = tokio::fs::remove_file(&src_path).await;
        }
        restored_from_processed = true;
    }

    let canonical_watch_file =
        std::fs::canonicalize(&target_in_watch).unwrap_or_else(|_| target_in_watch.clone());
    let canonical_watch_str = canonical_watch_file.to_string_lossy().into_owned();

    // 保留既有编目主表记录（不删除 cc_imagery_items，确保影像 UUID、模型数据集关联 cc_model_dataset_items
    // 与商业渠道引用保持不变；待重新预处理完成后由 upsert_item_and_assets_with_gc 原子覆盖新资产并回收旧物理文件）
    let linked_items = repo
        .find_linked_item_ids_for_reimport(
            job.job_id,
            Some(&canonical_watch_str),
            job.expected_sha256.as_deref(),
        )
        .await?;
    let reused_item_id = job.target_item_id.or_else(|| linked_items.first().copied());

    // 清理同源历史终态任务记录（COMPLETED / FAILED / REJECTED / NEEDS_REVIEW），使任务队列保持整洁
    let purged_jobs = repo
        .purge_historical_jobs_for_reimport(
            job.job_id,
            Some(&canonical_watch_str),
            job.expected_sha256.as_deref(),
        )
        .await?;

    // 立即在后台以强制重导模式（force_reimport=true）触发扫描入库
    let bg_state = state.clone();
    tokio::spawn(async move {
        if let Err(err) = run_immediate_reimport_sweep_once(&bg_state).await {
            tracing::warn!("强制重新导入触发后台扫描失败: {err}");
        }
    });

    // 等待新入库任务（VERIFYING / PENDING / NORMALIZING）落库后再返回，确保前端刷新列表时立即可见
    let mut new_job_id: Option<Uuid> = None;
    for _ in 0..20 {
        if let Ok(Some((jid, _))) = repo
            .find_active_or_review_job_by_source_ref(&canonical_watch_str)
            .await
        {
            new_job_id = Some(jid);
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    Ok(Json(json!({
        "reimported": true,
        "jobId": job.job_id,
        "newJobId": new_job_id,
        "reusedItemId": reused_item_id,
        "purgedHistoricalJobs": purged_jobs,
        "fileName": raw_name,
        "restoredFromProcessed": restored_from_processed,
        "status": "QUEUED",
    })))
}

#[derive(Debug, Deserialize)]
struct ResolveReviewJobRequest {
    /// `"approve"`（人工补全并转码入库）或 `"reject"`（驳回该异常任务）
    action: String,
    #[serde(default)]
    reject_reason: Option<String>,
    #[serde(flatten)]
    approve: ManualReviewApproveRequest,
}

async fn api_resolve_review_ingest_job(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<ResolveReviewJobRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let action = req.action.trim().to_ascii_lowercase();
    if action == "reject" {
        let job = repo
            .get_ingest_job(job_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到入库任务: {job_id}")))?;
        if job.status != IngestJobStatus::NeedsReview {
            return Err(CatalogError::Conflict(format!(
                "任务当前状态为 {}，仅待人工审核任务可驳回",
                job.status.as_db_str()
            ))
            .into());
        }
        let reason = req
            .reject_reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("管理员人工审核驳回");
        repo.update_ingest_job_status(job_id, IngestJobStatus::Rejected, None, Some(reason))
            .await?;
        return Ok(Json(json!({
            "jobId": job_id,
            "status": "REJECTED",
            "reason": reason,
        })));
    }
    if action != "approve" {
        return Err(
            CatalogError::InvalidInput("action 仅支持 'approve' 或 'reject'".into()).into(),
        );
    }

    let prior_job = repo.get_ingest_job(job_id).await?;
    let bundle = resolve_review_job_and_ingest(repo, &state.storage, job_id, req.approve).await?;
    if let Some(ref pj) = prior_job
        && pj.source_kind == "AUTO_WATCH_DIR"
        && let Some(src_str) = pj
            .review_context
            .get("source_file")
            .and_then(Value::as_str)
            .or(pj.source_ref.as_deref())
        && let (Some(w_root), Some(p_root)) = (
            state.auto_watch.current_watch_dir(),
            state.auto_watch.active_move_target_dir(),
        )
    {
        let _ = move_completed_watch_entry(std::path::Path::new(src_str), &w_root, &p_root).await;
    }
    let base = state.public_base_url.trim_end_matches('/');
    let final_item_id = bundle.item.id;
    Ok(Json(json!({
        "jobId": job_id,
        "status": "COMPLETED",
        "itemId": final_item_id,
        "stacId": bundle.item.stac_id,
        "areaKm2": bundle.item.area_km2,
        "gsdMeters": bundle.item.gsd,
        "bbox": bundle.item.bbox,
        "quicklookUrl": format!("{base}/api/v1/items/{final_item_id}/quicklook.webp"),
        "rasterTileUrlTemplate": format!("{base}/tiles/raster/{final_item_id}/{{z}}/{{x}}/{{y}}.webp")
    })))
}

async fn api_pull_remote_item(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?.clone();
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到目标影像条目: {id}")))?;
    let assets = repo.list_assets(item.id).await?;

    let req: RemotePullRequest = if body.iter().all(|b| b.is_ascii_whitespace()) {
        RemotePullRequest::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| CatalogError::InvalidInput(format!("解析远程拉取请求参数失败: {e}")))?
    };

    let allow_loopback = std::env::var("CATALOG_ALLOW_LOOPBACK_REMOTE_PULL")
        .ok()
        .as_deref()
        == Some("1");
    let job = start_remote_pull_job(
        repo,
        state.storage.clone(),
        item,
        assets,
        req,
        allow_loopback,
    )
    .await?;

    Ok((StatusCode::ACCEPTED, Json(job)))
}

/// 远程拉取任务心跳超时阈值：心跳每 20 秒一次，超过 90 秒无心跳视为所属进程已退出
const REMOTE_PULL_STALE_SECS: i64 = 90;
/// 其他服务端处理任务（无心跳）超过 30 分钟无进展视为已中断
const PROCESSING_STALE_SECS: i64 = 30 * 60;

/// 恢复服务重启/崩溃后遗留的“进行中”任务：远程拉取按原参数自动重新拉取，
/// 其他服务端处理任务标记失败（自动盯盘目录中的源文件会在下次巡检时重新入库）。
async fn recover_orphaned_ingest_jobs(state: &AppState) {
    let Some(repo) = state.repo.clone() else {
        return;
    };
    let allow_loopback = std::env::var("CATALOG_ALLOW_LOOPBACK_REMOTE_PULL")
        .ok()
        .as_deref()
        == Some("1");
    let resume_batch = (catalog_ingest::remote_pull_runtime_stats().max_concurrency * 4).max(8) as i64;
    match repo
        .claim_stale_remote_pull_jobs(REMOTE_PULL_STALE_SECS, resume_batch)
        .await
    {
        Ok(jobs) => {
            for job in jobs {
                let job_id = job.job_id;
                let name = job.file_name.clone();
                match catalog_ingest::resume_remote_pull_job(
                    repo.clone(),
                    state.storage.clone(),
                    job,
                    allow_loopback,
                )
                .await
                {
                    Ok(outcome) => tracing::info!(
                        %job_id,
                        file_name = %name,
                        ?outcome,
                        "已处理服务重启后中断的远程拉取任务"
                    ),
                    Err(err) => tracing::warn!(
                        %job_id,
                        error = %err,
                        "恢复中断的远程拉取任务失败"
                    ),
                }
            }
        }
        Err(err) => tracing::warn!(error = %err, "查询中断的远程拉取任务失败"),
    }
    match repo.fail_stale_processing_jobs(PROCESSING_STALE_SECS).await {
        Ok(n) if n > 0 => tracing::info!(count = n, "已将长时间无进展的中断入库任务标记为失败"),
        Ok(_) => {}
        Err(err) => tracing::warn!(error = %err, "清理中断的入库任务失败"),
    }
}

#[derive(Debug, Deserialize)]
struct ScanDirectoryRequest {
    directory: String,
    #[serde(default)]
    options: LocalRasterIngestOptions,
    #[serde(default = "default_scan_max_files")]
    max_files: usize,
}

fn default_scan_max_files() -> usize {
    200
}

async fn api_scan_shared_directory(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ScanDirectoryRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let report = scan_shared_directory_and_ingest(
        repo,
        &state.storage,
        std::path::Path::new(req.directory.trim()),
        Some(&state.scan_allowed_roots),
        req.options,
        req.max_files,
    )
    .await?;
    ensure_gf_fallback_processor(&state);
    Ok(Json(report))
}

#[derive(Debug, Deserialize)]
struct GfEnqueueRequest {
    input_path: String,
    #[serde(default)]
    dem_path: Option<String>,
    #[serde(default)]
    ref_raster_path: Option<String>,
    #[serde(default)]
    options: LocalRasterIngestOptions,
}

#[derive(Debug, Deserialize)]
struct GfWorkerClaimRequest {
    worker_id: String,
    #[serde(default)]
    hostname: String,
    #[serde(default)]
    gpu_adapters: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct GfWorkerProgressRequest {
    worker_id: String,
    stage: String,
    percent: f32,
    message: String,
}

#[derive(Debug, Deserialize)]
struct GfWorkerCompleteRequest {
    worker_id: String,
    success: bool,
    #[serde(default)]
    report: Option<Value>,
    #[serde(default)]
    error: Option<String>,
}

fn validate_path_in_allowed_roots(
    raw_path: &std::path::Path,
    allowed_roots: &[PathBuf],
    storage_root: &std::path::Path,
) -> Result<PathBuf, CatalogError> {
    let canon = std::fs::canonicalize(raw_path).map_err(|e| {
        CatalogError::NotFound(format!("路径不存在或不可访问 {}: {e}", raw_path.display()))
    })?;
    if let Ok(canon_storage) = std::fs::canonicalize(storage_root)
        && canon.starts_with(&canon_storage)
    {
        return Ok(canon);
    }
    if allowed_roots.is_empty() {
        return Err(CatalogError::Unauthorized(
            "服务端未配置 CATALOG_SCAN_ALLOWED_ROOTS 白名单目录".into(),
        ));
    }
    let permitted = allowed_roots.iter().any(|r| {
        std::fs::canonicalize(r)
            .map(|cr| canon.starts_with(&cr))
            .unwrap_or(false)
    });
    if !permitted {
        return Err(CatalogError::Unauthorized(format!(
            "路径 {} 不在允许扫描的白名单根目录范围内",
            canon.display()
        )));
    }
    Ok(canon)
}

async fn api_enqueue_gf_preproc(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GfEnqueueRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;

    let canon_input = validate_path_in_allowed_roots(
        std::path::Path::new(req.input_path.trim()),
        &state.scan_allowed_roots,
        state.storage.root(),
    )?;
    let canon_dem = match req
        .dem_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(p) => Some(validate_path_in_allowed_roots(
            std::path::Path::new(p),
            &state.scan_allowed_roots,
            state.storage.root(),
        )?),
        None => None,
    };
    let canon_ref = match req
        .ref_raster_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(p) => Some(validate_path_in_allowed_roots(
            std::path::Path::new(p),
            &state.scan_allowed_roots,
            state.storage.root(),
        )?),
        None => None,
    };

    let (file_size, file_sha256) = compute_gf_input_sha256(&canon_input).await?;
    if let Some(existing_item_id) = repo.find_item_by_asset_sha256(&file_sha256).await? {
        return Ok((
            StatusCode::OK,
            Json(json!({
                "status": "DEDUPLICATED",
                "itemId": existing_item_id,
                "sha256": file_sha256,
            })),
        ));
    }

    let file_name = canon_input
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("GF_SCENE.tar.gz")
        .to_string();
    let job_id = uuid::Uuid::new_v4();
    let now = Utc::now();
    let date_prefix = now.format("%Y/%m");
    let target_rel = format!("raw/{date_prefix}/{job_id}_{file_name}");

    let (raw_href, worker_input) = if canon_input.is_file() {
        let (href, _, _) = state
            .storage
            .copy_external_file_to_managed(&canon_input, &target_rel)
            .await?;
        let resolved = state
            .storage
            .resolve_gdal_dataset_path(&href)
            .ok()
            .filter(|p| p.exists())
            .unwrap_or_else(|| canon_input.clone());
        (href, resolved)
    } else {
        (canon_input.to_string_lossy().into_owned(), canon_input)
    };

    let job = IngestJob {
        job_id,
        source_kind: "GF_PREPROC".into(),
        source_ref: Some(worker_input.to_string_lossy().into_owned()),
        file_name,
        expected_bytes: Some(file_size as i64),
        received_bytes: file_size as i64,
        expected_sha256: Some(file_sha256.clone()),
        staging_path: None,
        status: IngestJobStatus::Pending,
        target_item_id: None,
        error_message: None,
        review_context: json!({
            "data_queue": true,
            "gf_queue": true,
            "gf_input_path": worker_input.to_string_lossy(),
            "gf_dem_path": canon_dem.map(|p| p.to_string_lossy().into_owned()),
            "gf_ref_raster_path": canon_ref.map(|p| p.to_string_lossy().into_owned()),
            "raw_href": raw_href,
            "raw_size_bytes": file_size,
            "raw_sha256": file_sha256,
            "progress_pct": 1,
            "progress_stage": "已加入高分 GPU 分布式预处理队列，等待 Worker 节点认领",
            "ingest_opts": req.options,
        }),
        lease_expires_at: None,
        created_at: now,
        updated_at: now,
    };
    repo.create_ingest_job(&job).await?;
    ensure_gf_fallback_processor(&state);

    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "jobId": job_id,
            "status": "PENDING",
            "mode": if state.gf_workers.external_online_count() > 0 { "worker" } else { "local-fallback" },
            "sha256": file_sha256,
        })),
    ))
}

async fn api_claim_gf_preproc_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GfWorkerClaimRequest>,
) -> Result<Response, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;

    let Some(job) = repo
        .claim_next_gf_preproc_job(&req.worker_id, &req.hostname, &req.gpu_adapters)
        .await?
    else {
        state.gf_workers.record_heartbeat(
            &req.worker_id,
            &req.hostname,
            &req.gpu_adapters,
            None,
            false,
        );
        return Ok(StatusCode::NO_CONTENT.into_response());
    };

    state.gf_workers.record_heartbeat(
        &req.worker_id,
        &req.hostname,
        &req.gpu_adapters,
        Some((job.job_id, job.file_name.clone())),
        false,
    );

    let ctx = &job.review_context;
    let mut input_path = ctx
        .get("gf_input_path")
        .and_then(Value::as_str)
        .or(job.source_ref.as_deref())
        .ok_or_else(|| CatalogError::Internal("待处理高分任务缺少 gf_input_path".into()))?
        .to_string();

    // 若原包已归档至 S3（路径为 /vsis3/... 或本地路径已清理），自动从受管存储物化至共享 staging 目录供 Worker 读取
    if (input_path.starts_with("/vsis3/") || !std::path::Path::new(&input_path).exists())
        && let Some(raw_href) = ctx.get("raw_href").and_then(Value::as_str)
    {
        let mat_name = materialized_worker_input_name(raw_href, &job.file_name);
        let staged_in = state
            .storage
            .root()
            .join("staging")
            .join(format!("gf_worker_in_{}_{}", job.job_id, mat_name));
        if !staged_in.exists() {
            let bytes = state.storage.read_all(raw_href).await?;
            tokio::fs::write(&staged_in, &bytes).await.map_err(|e| {
                CatalogError::Internal(format!("从 S3 物化待处理原始包供 Worker 读取失败: {e}"))
            })?;
        }
        input_path = staged_in.to_string_lossy().into_owned();
    }

    let out_dir = state
        .storage
        .root()
        .join("staging")
        .join(format!("gf_worker_out_{}", job.job_id));
    tokio::fs::create_dir_all(&out_dir)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建 Worker 输出暂存目录失败: {e}")))?;

    let gf_settings = GfPreprocSettings::from_env();
    let dem_path = ctx
        .get("gf_dem_path")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .or_else(|| {
            gf_settings
                .default_dem
                .map(|p| p.to_string_lossy().into_owned())
        });
    let ref_raster_path = ctx
        .get("gf_ref_raster_path")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .or_else(|| {
            gf_settings
                .default_ref_raster
                .map(|p| p.to_string_lossy().into_owned())
        });

    let patch = json!({
        "gf_output_dir": out_dir.to_string_lossy(),
    });
    repo.update_ingest_job_progress(job.job_id, job.received_bytes, job.expected_bytes, &patch)
        .await?;

    Ok((
        StatusCode::OK,
        Json(json!({
            "job_id": job.job_id.to_string(),
            "input_path": input_path,
            "output_dir": out_dir.to_string_lossy(),
            "dem_path": dem_path,
            "ref_raster_path": ref_raster_path,
            "pan_sharpen": gf_settings.pan_sharpen,
            "radiometric": "auto-dos",
            "cog_compression": gf_settings.cog_compress,
            "target_crs": gf_settings.target_crs,
            "target_gsd_m": null,
            "emit_visual_cog": gf_settings.emit_visual_cog,
            "base_data_dir": gf_settings.base_data_dir.map(|p| p.to_string_lossy().into_owned()),
        })),
    )
        .into_response())
}

async fn api_progress_gf_preproc_job(
    State(state): State<AppState>,
    Path(job_id): Path<uuid::Uuid>,
    headers: HeaderMap,
    Json(req): Json<GfWorkerProgressRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let Some(job) = repo.get_ingest_job(job_id).await? else {
        return Err(CatalogError::NotFound(format!("未找到入库任务: {job_id}")).into());
    };

    let stage_plain = translate_gf_stage_cn(&req.stage, &req.message);
    let pct_u8 = req.percent.round().clamp(1.0, 99.0) as u8;
    state
        .gf_workers
        .record_progress(&req.worker_id, job_id, pct_u8, &stage_plain);

    let stage_cn = format!("[{}] {}", req.worker_id, stage_plain);
    let patch = json!({
        "gf_worker_id": req.worker_id,
        "progress_pct": pct_u8 as i64,
        "progress_stage": stage_cn,
    });
    repo.update_ingest_job_progress(job_id, job.received_bytes, job.expected_bytes, &patch)
        .await?;

    Ok(Json(json!({ "ok": true })))
}

async fn api_complete_gf_preproc_job(
    State(state): State<AppState>,
    Path(job_id): Path<uuid::Uuid>,
    headers: HeaderMap,
    Json(req): Json<GfWorkerCompleteRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let job = repo
        .get_ingest_job(job_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到入库任务: {job_id}")))?;

    let ctx = &job.review_context;
    let out_dir = ctx
        .get("gf_output_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            state
                .storage
                .root()
                .join("staging")
                .join(format!("gf_worker_out_{job_id}"))
        });

    let raw_href_for_cleanup = ctx
        .get("raw_href")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mat_name = materialized_worker_input_name(raw_href_for_cleanup, &job.file_name);
    let staged_in = state
        .storage
        .root()
        .join("staging")
        .join(format!("gf_worker_in_{job_id}_{mat_name}"));
    let upload_tmp_in = state
        .storage
        .root()
        .join("staging")
        .join(format!("gf_in_{job_id}_{}", job.file_name));
    let staged_cleanup_dir = ctx
        .get("staged_cleanup_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from);

    if !req.success {
        state.gf_workers.record_complete(&req.worker_id, false);
        let msg = req
            .error
            .unwrap_or_else(|| format!("Worker {} 报告数据预处理失败", req.worker_id));
        repo.update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
            .await?;
        let _ = tokio::fs::remove_dir_all(&out_dir).await;
        let _ = tokio::fs::remove_file(&staged_in).await;
        let _ = tokio::fs::remove_file(&upload_tmp_in).await;
        if let Some(ref cdir) = staged_cleanup_dir {
            let _ = tokio::fs::remove_dir_all(cdir).await;
        }
        return Ok(Json(json!({
            "jobId": job_id,
            "status": "FAILED",
            "error": msg,
        })));
    }

    let raw_href = ctx
        .get("raw_href")
        .and_then(Value::as_str)
        .or(job.source_ref.as_deref())
        .unwrap_or_default()
        .to_string();
    let raw_size = ctx
        .get("raw_size_bytes")
        .and_then(Value::as_u64)
        .unwrap_or(job.received_bytes.max(0) as u64);
    let raw_sha = ctx
        .get("raw_sha256")
        .and_then(Value::as_str)
        .or(job.expected_sha256.as_deref())
        .unwrap_or_default()
        .to_string();
    let opts: LocalRasterIngestOptions = ctx
        .get("ingest_opts")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();

    if let Some(ref rep_val) = req.report {
        let rep_path = out_dir.join("preprocess_report.json");
        if !rep_path.is_file()
            && let Ok(rep_bytes) = serde_json::to_vec_pretty(rep_val)
        {
            let _ = tokio::fs::write(&rep_path, rep_bytes).await;
        }
    }
    let bundle_res = finalize_gf_output_dir_to_bundle(
        &state.storage,
        &out_dir,
        &raw_href,
        raw_size,
        &raw_sha,
        &job.file_name,
        opts,
    )
    .await;
    let _ = tokio::fs::remove_dir_all(&out_dir).await;
    let _ = tokio::fs::remove_file(&staged_in).await;
    let _ = tokio::fs::remove_file(&upload_tmp_in).await;
    if let Some(ref cdir) = staged_cleanup_dir {
        let _ = tokio::fs::remove_dir_all(cdir).await;
    }

    let bundle = match bundle_res {
        Ok(b) => b,
        Err(err) => {
            state.gf_workers.record_complete(&req.worker_id, false);
            let msg = err.to_string();
            let _ = repo
                .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                .await;
            return Err(err.into());
        }
    };

    let final_id = persist_or_upgrade_completed_bundle(
        repo,
        &state.storage,
        &job,
        ctx,
        &bundle.item,
        &bundle.assets,
    )
    .await?;
    repo.update_ingest_job_status(job_id, IngestJobStatus::Completed, Some(final_id), None)
        .await?;
    state.gf_workers.record_complete(&req.worker_id, true);
    maybe_move_watch_source_from_ctx(ctx).await;

    Ok(Json(json!({
        "jobId": job_id,
        "status": "COMPLETED",
        "itemId": final_id,
        "stacId": bundle.item.stac_id,
    })))
}

fn materialized_worker_input_name(raw_href: &str, fallback_file_name: &str) -> String {
    if let Some(tail) = raw_href.rsplit('/').next().filter(|s| !s.is_empty()) {
        let lower = tail.to_ascii_lowercase();
        if lower.ends_with(".zip")
            || lower.ends_with(".tar.gz")
            || lower.ends_with(".tgz")
            || lower.ends_with(".tar")
            || lower.ends_with(".tif")
            || lower.ends_with(".tiff")
            || lower.ends_with(".jp2")
        {
            return tail.to_string();
        }
    }
    fallback_file_name.to_string()
}

async fn persist_or_upgrade_completed_bundle(
    repo: &CatalogRepository,
    storage: &PosixStorage,
    job: &IngestJob,
    ctx: &Value,
    item: &catalog_core::ImageryItem,
    assets: &[ImageryAsset],
) -> Result<uuid::Uuid, CatalogError> {
    let upgrade_id_opt = ctx
        .get("upgrade_existing_item_id")
        .and_then(Value::as_str)
        .and_then(|s| uuid::Uuid::parse_str(s).ok())
        .or_else(|| {
            if job.source_kind == "REMOTE_PULL" {
                job.target_item_id
            } else {
                None
            }
        });
    if let Some(orig_id) = upgrade_id_opt
        && let Some(orig_item) = repo.get_item(&orig_id.to_string()).await?
    {
        repo.upgrade_item_with_local_archive(orig_item.id, orig_item.acquisition_time, item, assets)
            .await?;
        return Ok(orig_item.id);
    }
    upsert_item_assets_and_gc_storage(repo, storage, item, assets).await
}

async fn maybe_move_watch_source_from_ctx(ctx: &Value) {
    let Some(mv) = ctx.get("watch_move_on_complete") else {
        return;
    };
    let (Some(src), Some(w_root), Some(p_root)) = (
        mv.get("source_path").and_then(Value::as_str),
        mv.get("watch_root").and_then(Value::as_str),
        mv.get("processed_dir").and_then(Value::as_str),
    ) else {
        return;
    };
    let _ = move_completed_watch_entry(
        std::path::Path::new(src),
        std::path::Path::new(w_root),
        std::path::Path::new(p_root),
    )
    .await;
}

async fn api_list_gf_preproc_workers(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin_read(&headers, &state).await?;
    let snapshot = state.gf_workers.snapshot_json();
    let history = if let Some(ref repo) = state.repo {
        repo.list_active_gf_workers().await.unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(Json(json!({
        "registry": snapshot,
        "history": history,
    })))
}

/// 当没有任何外部常驻 `cangling-data worker` 在线时，自动按需拉起本机 `cangling-data` 子进程消费队列中的高分预处理任务；
/// 队列排空或有外部常驻 Worker 上线后立即退出并释放 `local-auto-proc` 虚拟节点，保持空闲零内存/零显存开销。
fn ensure_gf_fallback_processor(state: &AppState) {
    let Some(repo) = state.repo.clone() else {
        return;
    };
    if state.gf_workers.external_online_count() > 0 {
        return;
    }
    let gf_settings = GfPreprocSettings::from_env();
    if !gf_settings.bin_path.is_file() {
        return;
    }
    if state
        .gf_workers
        .local_fallback_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    struct LocalFallbackGuard(Arc<GfWorkerRegistry>);
    impl Drop for LocalFallbackGuard {
        fn drop(&mut self) {
            self.0.remove_worker("local-auto-proc");
            self.0.local_fallback_running.store(false, Ordering::SeqCst);
        }
    }

    let storage = state.storage.clone();
    let gf_workers = state.gf_workers.clone();

    tokio::spawn(async move {
        let _guard = LocalFallbackGuard(gf_workers.clone());
        let host = std::env::var("HOSTNAME").unwrap_or_else(|_| "localhost".into());
        let gpus = vec!["本机按需预处理进程".to_string()];

        loop {
            if gf_workers.external_online_count() > 0 {
                break;
            }
            let claimed = match repo
                .claim_next_gf_preproc_job("local-auto-proc", &host, &gpus)
                .await
            {
                Ok(Some(j)) => j,
                Ok(None) => break,
                Err(err) => {
                    tracing::warn!("本机按需预处理守护检查队列失败: {err}");
                    break;
                }
            };

            let job_id = claimed.job_id;
            gf_workers.record_heartbeat(
                "local-auto-proc",
                &host,
                &gpus,
                Some((job_id, claimed.file_name.clone())),
                true,
            );

            let ctx = &claimed.review_context;
            let raw_input_str = ctx
                .get("gf_input_path")
                .and_then(Value::as_str)
                .or(claimed.source_ref.as_deref())
                .unwrap_or_default()
                .to_string();

            let mut temp_materialized: Option<PathBuf> = None;
            let mut input_path = PathBuf::from(&raw_input_str);

            if (raw_input_str.is_empty()
                || raw_input_str.starts_with("/vsis3/")
                || !input_path.exists())
                && let Some(raw_href) = ctx.get("raw_href").and_then(Value::as_str)
            {
                let mat_name = materialized_worker_input_name(raw_href, &claimed.file_name);
                let staged_in = storage
                    .root()
                    .join("staging")
                    .join(format!("gf_worker_in_{job_id}_{mat_name}"));
                if !staged_in.exists() {
                    match storage.read_all(raw_href).await {
                        Ok(bytes) => {
                            if let Err(e) = tokio::fs::write(&staged_in, &bytes).await {
                                let msg = format!("本机按需进程物化原包失败: {e}");
                                let _ = repo
                                    .update_ingest_job_status(
                                        job_id,
                                        IngestJobStatus::Failed,
                                        None,
                                        Some(&msg),
                                    )
                                    .await;
                                gf_workers.record_complete("local-auto-proc", false);
                                continue;
                            }
                        }
                        Err(e) => {
                            let msg = format!("本机按需进程读取原包失败: {e}");
                            let _ = repo
                                .update_ingest_job_status(
                                    job_id,
                                    IngestJobStatus::Failed,
                                    None,
                                    Some(&msg),
                                )
                                .await;
                            gf_workers.record_complete("local-auto-proc", false);
                            continue;
                        }
                    }
                }
                input_path = staged_in.clone();
                temp_materialized = Some(staged_in);
            }

            let dem_override = ctx
                .get("gf_dem_path")
                .and_then(Value::as_str)
                .map(PathBuf::from);
            let ref_override = ctx
                .get("gf_ref_raster_path")
                .and_then(Value::as_str)
                .map(PathBuf::from);
            let raw_href = ctx
                .get("raw_href")
                .and_then(Value::as_str)
                .or(claimed.source_ref.as_deref())
                .unwrap_or(&raw_input_str)
                .to_string();
            let raw_size = ctx
                .get("raw_size_bytes")
                .and_then(Value::as_u64)
                .unwrap_or(claimed.received_bytes.max(0) as u64);
            let raw_sha = ctx
                .get("raw_sha256")
                .and_then(Value::as_str)
                .or(claimed.expected_sha256.as_deref())
                .unwrap_or_default()
                .to_string();
            let opts: LocalRasterIngestOptions = ctx
                .get("ingest_opts")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();

            let gf_reg_cb = gf_workers.clone();
            let run_res = run_local_gf_preproc_with_overrides(
                Some(&repo),
                &storage,
                Some(job_id),
                &input_path,
                dem_override.as_deref(),
                ref_override.as_deref(),
                &raw_href,
                raw_size,
                &raw_sha,
                &claimed.file_name,
                opts,
                |pct, stage| {
                    gf_reg_cb.record_progress("local-auto-proc", job_id, pct, stage);
                },
            )
            .await;

            if let Some(tmp) = temp_materialized {
                let _ = tokio::fs::remove_file(&tmp).await;
            }
            if let Some(cdir) = ctx.get("staged_cleanup_dir").and_then(Value::as_str) {
                let _ = tokio::fs::remove_dir_all(cdir).await;
            }

            match run_res {
                Ok(bundle) => match persist_or_upgrade_completed_bundle(
                    &repo,
                    &storage,
                    &claimed,
                    ctx,
                    &bundle.item,
                    &bundle.assets,
                )
                .await
                {
                    Ok(item_id) => {
                        let _ = repo
                            .update_ingest_job_status(
                                job_id,
                                IngestJobStatus::Completed,
                                Some(item_id),
                                None,
                            )
                            .await;
                        gf_workers.record_complete("local-auto-proc", true);
                        maybe_move_watch_source_from_ctx(ctx).await;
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
                        gf_workers.record_complete("local-auto-proc", false);
                    }
                },
                Err(err) => {
                    let msg = err.to_string();
                    let _ = repo
                        .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                        .await;
                    gf_workers.record_complete("local-auto-proc", false);
                }
            }
        }
    });
}

async fn api_sync_external_stac(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<StacSyncRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    if !state.online_policy.deployment_allowed {
        return Err(CatalogError::Conflict(
            "当前实例已通过 CATALOG_ALLOW_ONLINE_SEARCH=false 锁定为纯内网离线模式，禁止外部目录联网同步".into(),
        )
        .into());
    }
    let repo = require_repo(&state)?;
    let report = sync_external_stac_search(repo, &req).await?;
    Ok(Json(report))
}

#[derive(Debug, Deserialize)]
struct RegisterDerivedAssetRequest {
    /// 资产键名，如 `derived_mask`、`buildings_mask`、`farmland_geojson`
    asset_key: String,
    /// STAC role，默认 `labels`
    #[serde(default = "default_derived_role")]
    asset_role: String,
    /// 如 `image/png`（推荐无损分类掩膜）或 `application/geo+json`
    #[serde(default = "default_derived_mime")]
    mime_type: String,
    /// Base64 编码的衍生资产内容（适用于中小型掩膜 PNG / GeoJSON）
    #[serde(default)]
    data_base64: Option<String>,
    /// 或位于受允许共享目录下的源文件路径（适用于大型 Mask COG）
    #[serde(default)]
    source_file_path: Option<String>,
    #[serde(default)]
    extra_metadata: Option<Value>,
}

fn default_derived_role() -> String {
    "labels".into()
}

fn default_derived_mime() -> String {
    "image/png".into()
}

async fn api_register_derived_asset(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<RegisterDerivedAssetRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let key = req.asset_key.trim();
    if key.is_empty()
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(CatalogError::InvalidInput(
            "asset_key 仅允许字母、数字、下划线与连字符".into(),
        )
        .into());
    }
    if req.mime_type.to_ascii_lowercase().contains("webp") && req.asset_role == "labels" {
        return Err(CatalogError::InvalidInput(
            "分类标签与解译掩膜 (role=labels) 严禁使用有损 WebP，请使用无损 image/png 或 COG"
                .into(),
        )
        .into());
    }

    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到目标影像条目: {id}")))?;

    let ext = if req.mime_type.contains("png") {
        "png"
    } else if req.mime_type.contains("tiff") {
        "tif"
    } else if req.mime_type.contains("json") {
        "geojson"
    } else {
        "bin"
    };
    let date_prefix = item.acquisition_time.format("%Y/%m");
    let target_rel = format!("derived/{date_prefix}/{}_{key}.{ext}", item.id);

    let (href, size, sha256) = if let Some(ref b64) = req.data_base64 {
        let bytes = BASE64
            .decode(b64.trim())
            .map_err(|_| CatalogError::InvalidInput("data_base64 解码失败".into()))?;
        state
            .storage
            .write_managed_bytes(&target_rel, &bytes)
            .await?
    } else if let Some(ref src_path_str) = req.source_file_path {
        let src_path = std::path::Path::new(src_path_str.trim());
        if let Some(parent) = src_path.parent() {
            let _ =
                catalog_ingest::validate_scan_directory(parent, Some(&state.scan_allowed_roots))?;
        }
        state
            .storage
            .copy_external_file_to_managed(src_path, &target_rel)
            .await?
    } else {
        return Err(CatalogError::InvalidInput(
            "请提供 data_base64 或 source_file_path 之一".into(),
        )
        .into());
    };

    let asset = ImageryAsset {
        asset_id: Uuid::new_v4(),
        item_id: item.id,
        item_acq_time: item.acquisition_time,
        asset_key: key.to_string(),
        asset_role: req.asset_role,
        storage_backend: state.storage.active_backend_kind(),
        href,
        mime_type: req.mime_type,
        file_size_bytes: Some(size as i64),
        checksum_sha256: Some(sha256),
        raster_meta: None,
        extra_metadata: req.extra_metadata.unwrap_or_else(|| json!({})),
    };
    repo.upsert_derived_asset(&asset).await?;

    Ok((StatusCode::CREATED, Json(asset)))
}

async fn api_download_item_asset(
    State(state): State<AppState>,
    Path((id, asset_key)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id}")))?;
    let assets = repo.list_assets(item.id).await?;
    let asset = assets
        .iter()
        .find(|a| a.asset_key == asset_key && a.storage_backend.is_managed())
        .ok_or_else(|| CatalogError::NotFound(format!("未找到已归档资产: {asset_key}")))?;
    let ct = HeaderValue::from_str(&asset.mime_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    let is_html_report = asset.mime_type.trim().starts_with("text/html");
    let html_csp = "sandbox allow-scripts allow-downloads allow-modals; default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'";

    if is_html_report {
        let raw_bytes = state.storage.read_all(&asset.href).await?;
        let patched = if raw_bytes.is_empty() {
            raw_bytes
        } else {
            let norm = catalog_ingest::normalize_accuracy_report_html_bytes(raw_bytes.clone());
            if norm.is_empty() { raw_bytes } else { norm }
        };
        return Ok((
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, ct),
                (
                    header::CONTENT_DISPOSITION,
                    HeaderValue::from_static("inline; filename=\"accuracy_report.html\""),
                ),
                (
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static(html_csp),
                ),
            ],
            patched,
        )
            .into_response());
    }

    if asset.href.trim().starts_with("s3://") {
        let s3 = state.storage.s3().ok_or_else(|| {
            CatalogError::Internal("服务当前未配置 S3 引擎，无法流式读取 S3 资产".into())
        })?;
        let range_hdr = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
        let (status_u16, content_range, content_len, stream) =
            s3.open_byte_stream(&asset.href, range_hdr).await?;
        let status = StatusCode::from_u16(status_u16).unwrap_or(StatusCode::OK);
        let mut builder = Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, ct)
            .header(header::ACCEPT_RANGES, "bytes");
        if is_html_report {
            builder = builder
                .header(
                    header::CONTENT_DISPOSITION,
                    "inline; filename=\"accuracy_report.html\"",
                )
                .header(header::CONTENT_SECURITY_POLICY, html_csp);
        }
        if let Some(cr) = content_range {
            builder = builder.header(header::CONTENT_RANGE, cr);
        }
        if let Some(cl) = content_len {
            builder = builder.header(header::CONTENT_LENGTH, cl.to_string());
        }
        return builder
            .body(Body::from_stream(stream))
            .map_err(|e| CatalogError::Internal(format!("构造 S3 流式下载响应失败: {e}")).into());
    }

    let bytes = state.storage.read_all(&asset.href).await?;
    if is_html_report {
        return Ok((
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, ct),
                (
                    header::CONTENT_DISPOSITION,
                    HeaderValue::from_static("inline; filename=\"accuracy_report.html\""),
                ),
                (
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static(html_csp),
                ),
            ],
            bytes,
        )
            .into_response());
    }
    Ok((StatusCode::OK, [(header::CONTENT_TYPE, ct)], bytes).into_response())
}

#[derive(Debug, Deserialize, Default)]
struct PresignAssetQuery {
    expires_secs: Option<u64>,
}

async fn api_presign_item_asset(
    State(state): State<AppState>,
    Path((id, asset_key)): Path<(String, String)>,
    Query(q): Query<PresignAssetQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id}")))?;
    let assets = repo.list_assets(item.id).await?;
    let asset = assets
        .iter()
        .find(|a| a.asset_key == asset_key && a.storage_backend.is_managed())
        .ok_or_else(|| CatalogError::NotFound(format!("未找到已归档资产: {asset_key}")))?;
    let expires = q.expires_secs.unwrap_or(900).clamp(60, 86_400);

    if asset.href.trim().starts_with("s3://") {
        let s3 = state.storage.s3().ok_or_else(|| {
            CatalogError::Internal("服务当前未配置 S3 引擎，无法签发预签名直链".into())
        })?;
        let url = s3.presign_get_href(&asset.href, expires)?;
        return Ok(Json(json!({
            "itemId": item.id,
            "assetKey": asset.asset_key,
            "storageBackend": asset.storage_backend.as_db_str(),
            "url": url,
            "expiresInSecs": expires,
        })));
    }

    let base = state.public_base_url.trim_end_matches('/');
    Ok(Json(json!({
        "itemId": item.id,
        "assetKey": asset.asset_key,
        "storageBackend": asset.storage_backend.as_db_str(),
        "url": format!("{base}/api/v1/items/{}/assets/{}", item.id, asset.asset_key),
        "expiresInSecs": null,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct ListDatasetsQuery {
    /// `mine` = 仅本人创建；`appendable` = 本人创建 + 开放共享数据集（供“加入已有数据集”搜索，管理员亦不混入他人私有集）；默认：管理员看全库，普通用户看本人 + 开放共享
    scope: Option<String>,
    /// 可选关键字，匹配名称、编码、用途、创建人或备注
    q: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct DatasetAccessTokenQuery {
    access_token: Option<String>,
    token: Option<String>,
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    cell_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
struct DatasetAccessGrant {
    actor_username: String,
    /// `"owner"` | `"public_append"` | 规范化五维权限点字符串（如 `"read"`、`"read,sample_edit,sample_export"`）
    effective_permission: String,
    perms: DatasetPermissionSet,
    can_manage_security: bool,
}

impl DatasetAccessGrant {
    fn can_edit_imagery(&self) -> bool {
        self.can_manage_security || self.perms.can_edit_imagery()
    }

    fn can_edit_samples(&self) -> bool {
        self.can_manage_security || self.perms.can_edit_samples()
    }

    fn can_review_samples(&self) -> bool {
        self.can_manage_security || self.perms.can_review_samples()
    }

    fn can_export_samples(&self) -> bool {
        self.can_manage_security || self.perms.can_export_samples()
    }
}

fn extract_user_personal_token(headers: &HeaderMap, query_token: Option<&str>) -> Option<String> {
    if let Some(auth_hdr) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        && let Some(bearer) = auth_hdr.strip_prefix("Bearer ").map(str::trim)
        && bearer.starts_with("clpat_")
    {
        return Some(bearer.to_string());
    }
    for hdr_name in ["x-personal-token", "x-access-token"] {
        if let Some(val) = headers
            .get(hdr_name)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| s.starts_with("clpat_"))
        {
            return Some(val.to_string());
        }
    }
    query_token
        .map(str::trim)
        .filter(|s| s.starts_with("clpat_"))
        .map(str::to_string)
}

fn extract_dataset_access_token(headers: &HeaderMap, query_token: Option<&str>) -> Option<String> {
    for hdr_name in ["x-dataset-token", "x-access-token"] {
        if let Some(val) = headers
            .get(hdr_name)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with("clpat_"))
        {
            return Some(val.to_string());
        }
    }
    if let Some(auth_hdr) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        && let Some(bearer) = auth_hdr.strip_prefix("Bearer ").map(str::trim)
        && bearer.starts_with("clds_")
    {
        return Some(bearer.to_string());
    }
    query_token
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with("clpat_"))
        .map(str::to_string)
}

async fn authorize_dataset_access(
    state: &AppState,
    repo: &CatalogRepository,
    ds: &ModelDataset,
    headers: &HeaderMap,
    query_token: Option<&str>,
    need_write: bool,
) -> Result<DatasetAccessGrant, CatalogError> {
    if let Some(raw_token) = extract_dataset_access_token(headers, query_token) {
        let token_hash = hex_encode(&Sha256::digest(raw_token.as_bytes()));
        let Some((_token_id, token_name, perm)) = repo
            .verify_and_touch_dataset_access_token(ds.dataset_id, &token_hash)
            .await?
        else {
            return Err(CatalogError::Unauthorized(
                "数据集 AccessToken 无效、不属于该数据集或已过期".into(),
            ));
        };
        let pset = DatasetPermissionSet::from_effective_str(&perm);
        if need_write && !pset.has_any_write() {
            return Err(CatalogError::Forbidden(
                "该数据集 AccessToken 未授予「影像编辑 (01)」权限，无权执行修改操作".into(),
            ));
        }
        return Ok(DatasetAccessGrant {
            actor_username: format!("token:{token_name}"),
            effective_permission: pset.to_canonical_string(),
            perms: pset,
            can_manage_security: false,
        });
    }

    if let Some(principal) =
        try_resolve_request_principal_with_query(headers, query_token, state).await?
    {
        if need_write && !principal.allows_write() {
            return Err(CatalogError::Forbidden(
                "当前个人访问令牌仅为可读权限 (read)，无权执行数据集修改或锁定操作".into(),
            ));
        }
        let pat_can_write = principal.allows_write();
        if principal.is_admin() || ds.created_by.as_deref() == Some(principal.username.as_str()) {
            let perms = if pat_can_write {
                DatasetPermissionSet::full()
            } else {
                DatasetPermissionSet::read_only()
            };
            return Ok(DatasetAccessGrant {
                actor_username: principal.username,
                effective_permission: if pat_can_write {
                    "owner".into()
                } else {
                    "10".into()
                },
                perms,
                can_manage_security: pat_can_write,
            });
        }
        if let Some(collab_perm) = repo
            .get_dataset_collaborator_permission(ds.dataset_id, &principal.username)
            .await?
        {
            let mut pset = DatasetPermissionSet::from_effective_str(&collab_perm);
            if !pat_can_write {
                pset.imagery_edit = false;
                pset.sample_edit = false;
                pset.sample_review = false;
            }
            if !need_write || pset.has_any_write() {
                return Ok(DatasetAccessGrant {
                    actor_username: principal.username,
                    effective_permission: pset.to_canonical_string(),
                    perms: pset,
                    can_manage_security: false,
                });
            }
            if !ds.is_public {
                return Err(CatalogError::Forbidden(
                    "您在该数据集中未获授对应的编辑权限点，无权修改数据集内容".into(),
                ));
            }
        }
        if ds.is_public {
            return Ok(DatasetAccessGrant {
                actor_username: principal.username,
                effective_permission: if need_write {
                    "public_append".into()
                } else {
                    "10".into()
                },
                perms: DatasetPermissionSet::read_only(),
                can_manage_security: false,
            });
        }
        if !need_write
            && repo
                .user_has_readonly_via_sample_project(ds.dataset_id, &principal.username)
                .await?
        {
            return Ok(DatasetAccessGrant {
                actor_username: principal.username,
                effective_permission: "10".into(),
                perms: DatasetPermissionSet::read_only(),
                can_manage_security: false,
            });
        }
        return Err(CatalogError::Forbidden(
            "无权查看或编辑其他用户的私有数据集".into(),
        ));
    }

    if !need_write && ds.is_public {
        return Ok(DatasetAccessGrant {
            actor_username: "anonymous".into(),
            effective_permission: "10".into(),
            perms: DatasetPermissionSet::read_only(),
            can_manage_security: false,
        });
    }

    Err(CatalogError::Unauthorized(
        "私有数据集需登录授权账号或携带有效的 AccessToken 访问".into(),
    ))
}

async fn api_list_model_datasets(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ListDatasetsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let Some(principal) = try_resolve_request_principal(&headers, &state).await? else {
        // 未登录访客不返回用户数据集列表
        return Ok(Json(Vec::<ModelDataset>::new()));
    };
    let scope_mode = match q.scope.as_deref() {
        Some("mine") => "mine",
        Some("appendable") => "appendable",
        _ => {
            if principal.is_admin() {
                "all"
            } else {
                "visible"
            }
        }
    };
    Ok(Json(
        repo.list_model_datasets_filtered(
            Some(principal.username.as_str()),
            scope_mode,
            q.q.as_deref(),
        )
        .await?,
    ))
}

/// 当创建数据集或向数据集追加影像时，自动检测其中尚未下载原图的外部目录影像（`REMOTE_CATALOG`），
/// 在后台幂等派发**整景**（`crop_bbox: None`）远程原图下载与标准 COG 转码入库任务。
/// 返回 `(新派发任务数, 已在队列进行中的任务数)`。
async fn auto_enqueue_dataset_full_scene_pulls(
    state: &AppState,
    item_ids: &[String],
) -> (usize, usize) {
    if !state.online_policy.deployment_allowed || item_ids.is_empty() {
        return (0, 0);
    }
    let Some(repo) = state.repo.clone() else {
        return (0, 0);
    };
    let allow_loopback = std::env::var("CATALOG_ALLOW_LOOPBACK_REMOTE_PULL")
        .ok()
        .as_deref()
        == Some("1");

    let mut seen = std::collections::HashSet::with_capacity(item_ids.len());
    let mut queued_count = 0_usize;
    let mut already_active_count = 0_usize;

    for raw_id in item_ids {
        let clean_id = raw_id.trim();
        if clean_id.is_empty() || !seen.insert(clean_id.to_string()) {
            continue;
        }
        let Ok(Some(item)) = repo.get_item(clean_id).await else {
            continue;
        };
        if item.availability_status == AvailabilityStatus::LocalArchive {
            continue;
        }
        match repo.find_active_remote_pull_job(item.id).await {
            Ok(Some(_)) => {
                already_active_count += 1;
                continue;
            }
            Ok(None) => {}
            Err(err) => {
                tracing::warn!(item_id = %item.id, error = %err, "检查活动远程拉取任务失败");
                continue;
            }
        }
        let Ok(assets) = repo.list_assets(item.id).await else {
            continue;
        };
        match start_remote_pull_job(
            repo.clone(),
            state.storage.clone(),
            item.clone(),
            assets,
            RemotePullRequest {
                crop_bbox: None,
                prefer_multispectral: true,
            },
            allow_loopback,
        )
        .await
        {
            Ok(job) => {
                tracing::info!(
                    item_id = %item.id,
                    stac_id = %item.stac_id,
                    job_id = %job.job_id,
                    "影像加入数据集，已自动派发整景原图后台拉取与 COG 转码任务"
                );
                queued_count += 1;
            }
            Err(err) => {
                tracing::info!(
                    item_id = %item.id,
                    stac_id = %item.stac_id,
                    reason = %err,
                    "影像加入数据集，跳过自动远程拉取（无公开直链或已是本地原图）"
                );
            }
        }
    }

    (queued_count, already_active_count)
}

async fn api_create_model_dataset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(mut req): Json<CreateModelDatasetRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    if req.aoi_geojson.is_none()
        && let Some(rid) = req.region_id
    {
        let b = state
            .admin_regions
            .get_boundary(rid, req.region_revision.as_deref())
            .await?;
        if req.region_code.is_none() {
            req.region_code = b.adcode.or_else(|| Some(rid.to_string()));
        }
        if req.region_name.is_none() {
            req.region_name = Some(b.display_name);
        }
        req.aoi_geojson = Some(b.geometry);
    }
    let mut ds = repo.create_model_dataset(&req, &principal.username).await?;
    let (queued, active) = auto_enqueue_dataset_full_scene_pulls(&state, &req.item_ids).await;
    ds.auto_pull_queued = queued;
    ds.auto_pull_active = active;
    Ok((StatusCode::CREATED, Json(ds)))
}

async fn api_get_model_dataset_detail(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let (mut ds, local_cog_bbox, full_bbox, scenes) =
        repo.list_dataset_mosaic_scenes(&code_or_id).await?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;
    ds.my_permission = Some(grant.effective_permission.to_string());
    let activity_logs = repo
        .list_dataset_activity_logs(ds.dataset_id, 60)
        .await
        .unwrap_or_default();
    Ok(Json(json!({
        "dataset": ds,
        "bbox": local_cog_bbox.or(full_bbox),
        "scenes": scenes,
        "activityLogs": activity_logs,
        "myPermission": grant.effective_permission,
        "canManageSecurity": grant.can_manage_security,
    })))
}

async fn api_update_model_dataset(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(mut req): Json<UpdateModelDatasetRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let existing = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_dataset_access(&state, repo, &existing, &headers, q_tok, true).await?;

    if !grant.can_edit_imagery() {
        if grant.effective_permission != "public_append" {
            return Err(CatalogError::Forbidden(
                "当前账号或令牌未授予「影像编辑 (imagery_edit)」权限，无权修改数据集信息或增删影像"
                    .into(),
            )
            .into());
        }
        let has_restricted_edit = req.name.is_some()
            || req.task_type.is_some()
            || req.description.is_some()
            || req.patch_spec.is_some()
            || req.is_public.is_some()
            || req.region_code.is_some()
            || req.region_name.is_some()
            || req.region_id.is_some()
            || req.aoi_geojson.is_some()
            || req.clear_region
            || !req.remove_item_ids.is_empty()
            || req.is_frozen == Some(true);
        if has_restricted_edit {
            return Err(CatalogError::Forbidden(
                "开放共享数据集仅允许非协作用户追加新影像，修改参数、移除影像、切换共享状态或锁定版本需「影像编辑」权限"
                    .into(),
            )
            .into());
        }
        if existing.is_frozen {
            return Err(CatalogError::Conflict(
                "该开放共享数据集已锁定版本，需切换为草稿后方可加入新影像".into(),
            )
            .into());
        }
    }
    if !req.clear_region
        && req.aoi_geojson.is_none()
        && let Some(rid) = req.region_id
    {
        let b = state
            .admin_regions
            .get_boundary(rid, req.region_revision.as_deref())
            .await?;
        if req.region_code.is_none() {
            req.region_code = b.adcode.or_else(|| Some(rid.to_string()));
        }
        if req.region_name.is_none() {
            req.region_name = Some(b.display_name);
        }
        req.aoi_geojson = Some(b.geometry);
    }
    let mut updated = repo
        .update_model_dataset(&code_or_id, &req, &grant.actor_username)
        .await?;
    let (queued, active) = auto_enqueue_dataset_full_scene_pulls(&state, &req.add_item_ids).await;
    updated.auto_pull_queued = queued;
    updated.auto_pull_active = active;
    updated.my_permission = Some(grant.effective_permission.to_string());
    Ok(Json(updated))
}

async fn api_freeze_model_dataset(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let existing = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_dataset_access(&state, repo, &existing, &headers, q_tok, true).await?;
    if !grant.can_edit_imagery() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「影像编辑 (imagery_edit)」权限的协作者/令牌可锁定该数据集".into(),
        )
        .into());
    }
    let mut ds = repo
        .freeze_model_dataset(&code_or_id, Some(&grant.actor_username))
        .await?;
    ds.my_permission = Some(grant.effective_permission.clone());
    Ok(Json(ds))
}

async fn api_unfreeze_model_dataset(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let existing = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_dataset_access(&state, repo, &existing, &headers, q_tok, true).await?;
    if !grant.can_edit_imagery() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「影像编辑 (imagery_edit)」权限的协作者/令牌可解锁该数据集".into(),
        )
        .into());
    }
    let mut ds = repo
        .unfreeze_model_dataset(&code_or_id, Some(&grant.actor_username))
        .await?;
    ds.my_permission = Some(grant.effective_permission.clone());
    Ok(Json(ds))
}

#[derive(Debug, Deserialize, Default)]
struct DeleteDatasetInput {
    confirm_code: Option<String>,
}

async fn api_delete_model_dataset(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DeleteDatasetInput>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    if !principal.is_admin() && ds.created_by.as_deref() != Some(principal.username.as_str()) {
        return Err(CatalogError::Forbidden("仅数据集创建人或管理员可删除该数据集".into()).into());
    }

    let body_confirm = if body.iter().all(|b| b.is_ascii_whitespace()) {
        None
    } else {
        serde_json::from_slice::<DeleteDatasetInput>(&body)
            .map_err(|e| CatalogError::InvalidInput(format!("解析删除确认参数失败: {e}")))?
            .confirm_code
    };
    let confirm_code = body_confirm.or(q.confirm_code);

    if ds.is_frozen {
        let provided = confirm_code.as_deref().map(str::trim).unwrap_or("");
        if provided != ds.code {
            return Err(CatalogError::InvalidInput(format!(
                "数据集 {} 已锁定版本，删除前须输入完整数据集编码进行二次确认",
                ds.code
            ))
            .into());
        }
    }

    let ds_assets = repo
        .list_dataset_assets(ds.dataset_id, None)
        .await
        .unwrap_or_default();
    repo.delete_model_dataset(ds.dataset_id).await?;
    let mut removed_asset_files = 0usize;
    for da in &ds_assets {
        if let Ok(true) = state.storage.delete_managed_href(&da.href).await {
            removed_asset_files += 1;
        }
    }
    emit_system_log(
        &state,
        "dataset",
        "WARN",
        "DELETE_DATASET",
        &principal.username,
        Some(&ds.code),
        format!("删除数据集「{}」({})", ds.name, ds.code),
        json!({ "dataset_id": ds.dataset_id, "code": ds.code, "name": ds.name, "removed_assets": removed_asset_files }),
    );
    Ok(Json(json!({
        "deleted": true,
        "datasetId": ds.dataset_id,
        "code": ds.code,
        "wasFrozen": ds.is_frozen,
        "removedDatasetAssetFiles": removed_asset_files,
    })))
}

async fn api_delete_item(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    if !principal.is_admin() {
        return Err(CatalogError::Forbidden("仅管理员可删除编目影像".into()).into());
    }
    let repo = require_repo(&state)?;
    let (item_id, stac_id, deleted_assets, affected_datasets) =
        repo.delete_imagery_item(&id).await?;

    let mut removed_files = 0usize;
    let mut failed_files = 0usize;
    for asset in &deleted_assets {
        match state.storage.delete_managed_href(&asset.href).await {
            Ok(true) => removed_files += 1,
            Ok(false) => {}
            Err(err) => {
                failed_files += 1;
                tracing::warn!(
                    "管理员 {} 删除影像 {} 时清理物理文件 {} 失败: {err}",
                    principal.username,
                    stac_id,
                    asset.href
                );
            }
        }
    }

    emit_system_log(
        &state,
        "ingest",
        "WARN",
        "DELETE_IMAGERY_ITEM",
        &principal.username,
        Some(&stac_id),
        format!("删除编目影像「{stac_id}」（清理物理文件 {removed_files} 个，影响数据集 {} 个）", affected_datasets.len()),
        json!({ "item_id": item_id, "stac_id": stac_id, "removed_files": removed_files, "affected_datasets": affected_datasets.len() }),
    );
    Ok(Json(json!({
        "deleted": true,
        "itemId": item_id,
        "stacId": stac_id,
        "removedAssetsCount": deleted_assets.len(),
        "removedFilesCount": removed_files,
        "failedFilesCount": failed_files,
        "affectedDatasetsCount": affected_datasets.len(),
    })))
}

async fn api_list_dataset_collaborators(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let grant = authorize_dataset_access(&state, repo, &ds, &headers, None, false).await?;
    let collaborators = repo.list_dataset_collaborators(ds.dataset_id).await?;
    Ok(Json(json!({
        "owner": ds.created_by.as_deref().unwrap_or(ADMIN_USERNAME),
        "canManage": grant.can_manage_security,
        "collaborators": collaborators,
    })))
}

#[derive(Debug, Deserialize)]
struct UpsertDatasetCollaboratorsRequest {
    #[serde(default)]
    usernames: Vec<String>,
    #[serde(default)]
    username: Option<String>,
    permission: String,
}

async fn api_upsert_dataset_collaborators(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<UpsertDatasetCollaboratorsRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    if !principal.is_admin() && ds.created_by.as_deref() != Some(principal.username.as_str()) {
        return Err(CatalogError::Forbidden("仅数据集创建人或管理员可管理协作者".into()).into());
    }
    let mut targets = req.usernames;
    if let Some(single) = req.username {
        targets.push(single);
    }
    if targets.iter().all(|u| u.trim().is_empty()) {
        return Err(CatalogError::InvalidInput("请至少选择一位协作者用户".into()).into());
    }
    let perm = req.permission.trim().to_ascii_lowercase();
    let collaborators = repo
        .upsert_dataset_collaborators(
            ds.dataset_id,
            ds.created_by.as_deref(),
            &targets,
            &perm,
            &principal.username,
        )
        .await?;
    Ok(Json(json!({
        "owner": ds.created_by.as_deref().unwrap_or(ADMIN_USERNAME),
        "canManage": true,
        "collaborators": collaborators,
    })))
}

async fn api_remove_dataset_collaborator(
    State(state): State<AppState>,
    Path((code_or_id, username)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    if !principal.is_admin() && ds.created_by.as_deref() != Some(principal.username.as_str()) {
        return Err(CatalogError::Forbidden("仅数据集创建人或管理员可移除协作者".into()).into());
    }
    repo.remove_dataset_collaborator(ds.dataset_id, &username)
        .await?;
    Ok(Json(json!({ "removed": true, "username": username })))
}

async fn api_list_dataset_tokens(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    if !principal.is_admin() && ds.created_by.as_deref() != Some(principal.username.as_str()) {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人或管理员可查看与管理 AccessToken".into(),
        )
        .into());
    }
    let tokens = repo.list_dataset_access_tokens(ds.dataset_id).await?;
    Ok(Json(json!({ "tokens": tokens })))
}

#[derive(Debug, Deserialize)]
struct CreateDatasetTokenRequest {
    name: String,
    permission: String,
    #[serde(default)]
    expires_in_days: Option<i64>,
}

async fn api_create_dataset_token(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<CreateDatasetTokenRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    if !principal.is_admin() && ds.created_by.as_deref() != Some(principal.username.as_str()) {
        return Err(
            CatalogError::Forbidden("仅数据集创建人或管理员可签发 AccessToken".into()).into(),
        );
    }
    let perm = req.permission.trim().to_ascii_lowercase();
    let expires_at = match req.expires_in_days {
        Some(days) if days > 0 => {
            if days > 3650 {
                return Err(CatalogError::InvalidInput(
                    "AccessToken 有效期最长不超过 3650 天".into(),
                )
                .into());
            }
            Some(Utc::now() + chrono::Duration::days(days))
        }
        _ => None,
    };
    let u1 = Uuid::new_v4().simple().to_string();
    let u2 = Uuid::new_v4().simple().to_string();
    let raw_token = format!("clds_{u1}{}", &u2[..12]);
    let token_prefix = format!(
        "{}...{}",
        &raw_token[..12],
        &raw_token[raw_token.len() - 4..]
    );
    let token_hash = hex_encode(&Sha256::digest(raw_token.as_bytes()));

    let view = repo
        .create_dataset_access_token(
            ds.dataset_id,
            &req.name,
            &token_prefix,
            &token_hash,
            &perm,
            expires_at,
            &principal.username,
        )
        .await?;
    let base = state.public_base_url.trim_end_matches('/');
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "token": view,
            "plainToken": raw_token,
            "manifestUrl": format!("{base}/api/v1/model/datasets/{}/manifest?access_token={raw_token}", ds.code),
            "mosaicTileUrlTemplate": format!("{base}/tiles/dataset/{}/{{z}}/{{x}}/{{y}}.webp?access_token={raw_token}", ds.code),
        })),
    ))
}

#[derive(Debug, Deserialize)]
struct UpdateDatasetTokenRequest {
    permission: String,
}

async fn api_update_dataset_token(
    State(state): State<AppState>,
    Path((code_or_id, token_id)): Path<(String, Uuid)>,
    headers: HeaderMap,
    Json(req): Json<UpdateDatasetTokenRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    if !principal.is_admin() && ds.created_by.as_deref() != Some(principal.username.as_str()) {
        return Err(
            CatalogError::Forbidden("仅数据集创建人或管理员可修改 AccessToken 权限".into()).into(),
        );
    }
    let perm = req.permission.trim().to_ascii_lowercase();
    let token = repo
        .update_dataset_access_token_permission(ds.dataset_id, token_id, &perm)
        .await?;
    Ok(Json(json!({ "token": token })))
}

async fn api_revoke_dataset_token(
    State(state): State<AppState>,
    Path((code_or_id, token_id)): Path<(String, Uuid)>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    if !principal.is_admin() && ds.created_by.as_deref() != Some(principal.username.as_str()) {
        return Err(
            CatalogError::Forbidden("仅数据集创建人或管理员可吊销 AccessToken".into()).into(),
        );
    }
    repo.revoke_dataset_access_token(ds.dataset_id, token_id)
        .await?;
    Ok(Json(json!({ "revoked": true, "tokenId": token_id })))
}

async fn api_get_model_dataset_manifest(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;

    let manifest = repo.get_model_dataset_manifest(&code_or_id).await?;
    let etag = format!("\"{}\"", manifest.manifest_sha256);
    if let Some(inm) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        && inm.trim() == etag
    {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }
    let body = serde_json::to_vec(&manifest).unwrap_or_default();
    Ok((
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            ),
            (
                header::ETAG,
                HeaderValue::from_str(&etag).unwrap_or_else(|_| HeaderValue::from_static("\"0\"")),
            ),
        ],
        body,
    )
        .into_response())
}

async fn api_get_dataset_mosaic_info(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let (ds, local_cog_bbox, full_bbox, scenes) =
        repo.list_dataset_mosaic_scenes(&code_or_id).await?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;

    let bbox = local_cog_bbox.or(full_bbox);
    let local_cog_count = scenes.iter().filter(|s| s.has_local_cog).count();
    let remote_only_count = scenes.len().saturating_sub(local_cog_count);
    let pulling_count = scenes
        .iter()
        .filter(|s| !s.has_local_cog && s.pull_job_status.is_some())
        .count();
    let base = state.public_base_url.trim_end_matches('/');
    let earth_polygon = bbox.and_then(|[w, s, e, n]| {
        if (e - w) <= 180.0 {
            Some(json!([[w, n], [e, n], [e, s], [w, s]]))
        } else {
            None
        }
    });
    let tok_suffix = q_tok
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| format!("?access_token={t}"))
        .unwrap_or_default();
    let activity_logs = repo
        .list_dataset_activity_logs(ds.dataset_id, 60)
        .await
        .unwrap_or_default();
    Ok(Json(json!({
        "datasetId": ds.dataset_id,
        "code": ds.code,
        "name": ds.name,
        "taskType": ds.task_type,
        "itemCount": ds.item_count,
        "isFrozen": ds.is_frozen,
        "isPublic": ds.is_public,
        "patchSpec": ds.patch_spec,
        "manifestSha256": ds.manifest_sha256,
        "createdAt": ds.created_at,
        "createdBy": ds.created_by,
        "lockedBy": ds.locked_by,
        "lockedAt": ds.locked_at,
        "description": ds.description,
        "aoiGeojson": ds.aoi_geojson,
        "regionCode": ds.region_code,
        "regionName": ds.region_name,
        "regionAreaKm2": ds.region_area_km2,
        "coveragePct": ds.coverage_pct,
        "overlapPct": ds.overlap_pct,
        "totalSizeBytes": ds.total_size_bytes,
        "labelClasses": ds.label_classes,
        "sampleCount": ds.sample_count,
        "inferenceCount": ds.inference_count,
        "myPermission": grant.effective_permission,
        "canManageSecurity": grant.can_manage_security,
        "bbox": bbox,
        "localCogBbox": local_cog_bbox,
        "fullBbox": full_bbox,
        "localCogCount": local_cog_count,
        "remoteOnlyCount": remote_only_count,
        "pullingCount": pulling_count,
        "scenes": scenes,
        "activityLogs": activity_logs,
        "earthImagePolygon": earth_polygon,
        "earthOverlayPngUrl": format!("{base}/api/v1/model/datasets/{}/earth-overlay.png{tok_suffix}", ds.code),
        "mosaicTileUrlTemplate": format!("{base}/tiles/dataset/{}/{{z}}/{{x}}/{{y}}.webp{tok_suffix}", ds.code)
    })))
}

#[derive(Debug, Deserialize, Default)]
struct ReorderDatasetItemsRequest {
    #[serde(default)]
    auto_sort: bool,
    #[serde(default)]
    item_ids: Vec<Uuid>,
}

async fn api_reorder_model_dataset_items(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<ReorderDatasetItemsRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let existing = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_dataset_access(&state, repo, &existing, &headers, q_tok, true).await?;
    if !grant.can_edit_imagery() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「影像编辑 (imagery_edit)」权限的成员可调整影像镶嵌叠加顺序".into(),
        )
        .into());
    }
    if !req.auto_sort && req.item_ids.is_empty() {
        return Err(CatalogError::InvalidInput(
            "调整镶嵌顺序需指定 item_ids 序列或设置 auto_sort = true".into(),
        )
        .into());
    }

    let changed = repo
        .reorder_model_dataset_items(
            &code_or_id,
            &req.item_ids,
            req.auto_sort,
            &grant.actor_username,
        )
        .await?;
    Ok(Json(json!({
        "ok": true,
        "changedCount": changed,
        "autoSort": req.auto_sort,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct DatasetActivityLogQuery {
    limit: Option<i64>,
    access_token: Option<String>,
    token: Option<String>,
}

async fn api_list_dataset_activity_logs(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetActivityLogQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;
    let logs = repo
        .list_dataset_activity_logs(ds.dataset_id, q.limit.unwrap_or(100))
        .await?;
    Ok(Json(json!({
        "datasetId": ds.dataset_id,
        "code": ds.code,
        "logs": logs,
    })))
}

// ---------------- 数据集交互样本 (cc_dataset_samples)、样本工程上下文解析与版本化解译成果资产 (cc_dataset_assets) 接口 ----------------

struct ResolvedSampleProjectContext {
    project: Option<SampleProject>,
    project_id: Option<Uuid>,
    source_id: Option<Uuid>,
    anchor_dataset: ModelDataset,
    classes: Vec<DatasetLabelClass>,
    is_frozen: bool,
}

async fn resolve_sample_project_context(
    repo: &CatalogRepository,
    ds: &ModelDataset,
    project_id: Option<Uuid>,
    source_id: Option<Uuid>,
) -> Result<ResolvedSampleProjectContext, CatalogError> {
    let Some(pid) = project_id else {
        return Ok(ResolvedSampleProjectContext {
            project: None,
            project_id: None,
            source_id: None,
            anchor_dataset: ds.clone(),
            classes: ds.label_classes.clone(),
            is_frozen: ds.is_frozen,
        });
    };
    let proj = repo
        .get_sample_project(&pid.to_string())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {pid}")))?;

    let matched_src = if let Some(sid) = source_id {
        proj.sources.iter().find(|s| s.source_id == sid)
    } else {
        proj.sources.iter().find(|s| {
            s.dataset_id == ds.dataset_id || s.compare_dataset_id == Some(ds.dataset_id)
        })
    };

    let (resolved_source_id, anchor_dataset) = if let Some(src) = matched_src {
        let anchor = if src.dataset_id == ds.dataset_id {
            ds.clone()
        } else {
            repo.get_model_dataset(&src.dataset_code)
                .await?
                .unwrap_or_else(|| ds.clone())
        };
        (Some(src.source_id), anchor)
    } else {
        (source_id, ds.clone())
    };

    let classes = proj.label_classes.clone();
    let is_frozen = proj.is_frozen;
    Ok(ResolvedSampleProjectContext {
        project: Some(proj),
        project_id: Some(pid),
        source_id: resolved_source_id,
        anchor_dataset,
        classes,
        is_frozen,
    })
}

#[derive(Debug, Deserialize)]
struct UpdateDatasetClassesRequest {
    classes: Vec<DatasetLabelClass>,
    #[serde(default)]
    project_id: Option<Uuid>,
}

async fn api_update_dataset_classes(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<UpdateDatasetClassesRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if req.project_id.or(q.project_id).is_some() {
        if !grant.can_manage_security {
            return Err(CatalogError::Forbidden(
                "仅样本工程负责人、创建人或管理员可修改样本类别体系".into(),
            )
            .into());
        }
    } else if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「样本编辑 / 样本审核」权限的成员可修改样本类别体系".into(),
        )
        .into());
    }

    if let Some(pid) = req.project_id.or(q.project_id) {
        let proj = repo
            .get_sample_project(&pid.to_string())
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {pid}")))?;
        if proj.is_frozen {
            return Err(CatalogError::Conflict(
                "当前样本工程已锁定版本，需先解锁后方可修改类别体系".into(),
            )
            .into());
        }
        let updated_proj = repo
            .update_sample_project(
                &pid.to_string(),
                &UpdateSampleProjectInput {
                    label_classes: Some(req.classes),
                    ..Default::default()
                },
            )
            .await?;
        return Ok(Json(json!({
            "datasetId": ds.dataset_id,
            "projectId": updated_proj.project_id,
            "code": ds.code,
            "labelClasses": updated_proj.label_classes,
        })));
    }

    if ds.is_frozen {
        return Err(CatalogError::Conflict(
            "数据集已锁定版本，需先解锁后方可修改样本类别字典".into(),
        )
        .into());
    }

    let updated_classes = repo
        .update_dataset_label_classes(ds.dataset_id, &req.classes)
        .await?;
    let summary = format!("更新样本类别体系（共 {} 类）", updated_classes.len());
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "UPDATE_CLASSES",
            &grant.actor_username,
            0,
            &summary,
            &json!({ "class_count": updated_classes.len(), "classes": updated_classes }),
        )
        .await;

    Ok(Json(json!({
        "datasetId": ds.dataset_id,
        "code": ds.code,
        "labelClasses": updated_classes,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct ListDatasetSamplesQuery {
    bbox: Option<String>,
    #[serde(default)]
    cell_id: Option<Uuid>,
    #[serde(default)]
    export: bool,
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    access_token: Option<String>,
    token: Option<String>,
}

fn parse_csv_bbox_4326(raw: &str) -> Result<[f64; 4], CatalogError> {
    let parts: Vec<f64> = raw
        .split(',')
        .map(|p| {
            p.trim()
                .parse::<f64>()
                .map_err(|_| CatalogError::InvalidInput(format!("非法 bbox 分量: {p}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if parts.len() != 4 {
        return Err(CatalogError::InvalidInput(
            "bbox 必须包含 4 个逗号分隔经纬度 (west,south,east,north)".into(),
        ));
    }
    let [w, s, e, n] = [parts[0], parts[1], parts[2], parts[3]];
    if !(w.is_finite() && s.is_finite() && e.is_finite() && n.is_finite()) || w >= e || s >= n {
        return Err(CatalogError::InvalidInput(
            "bbox 须满足 west < east 且 south < north".into(),
        ));
    }
    Ok([w, s, e, n])
}

fn sample_to_geojson_feature(s: &DatasetSampleFeature) -> Value {
    let mut props = match &s.properties {
        Value::Object(m) => m.clone(),
        _ => serde_json::Map::new(),
    };
    props.insert("sample_id".into(), json!(s.sample_id));
    props.insert("feature_kind".into(), json!(s.feature_kind));
    props.insert("class_id".into(), json!(s.class_id));
    props.insert("class_name".into(), json!(s.class_name));
    props.insert("class_color".into(), json!(s.class_color));
    props.insert("sample_split".into(), json!(s.sample_split));
    props.insert("area_m2".into(), json!(s.area_m2));
    if let Some(ref notes) = s.notes {
        props.insert("notes".into(), json!(notes));
    }
    if let Some(src_id) = s.source_item_id {
        props.insert("source_item_id".into(), json!(src_id));
    }
    props.insert("created_by".into(), json!(s.created_by));
    props.insert("created_at".into(), json!(s.created_at));
    json!({
        "type": "Feature",
        "id": s.sample_id,
        "bbox": s.bbox,
        "geometry": s.geometry,
        "properties": Value::Object(props),
    })
}

async fn api_list_dataset_samples(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<ListDatasetSamplesQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_or_dataset_access(&state, repo, &ds, q.project_id, &headers, q_tok, false)
            .await?;
    if q.export && !grant.can_export_samples() {
        return Err(CatalogError::Forbidden(
            "当前账号或 AccessToken 未授予「样本导出 (sample_export)」权限，无权导出样本矢量".into(),
        )
        .into());
    }

    let bbox_filter = match q.bbox.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(parse_csv_bbox_4326(raw)?),
        _ => None,
    };
    let ctx = resolve_sample_project_context(repo, &ds, q.project_id, q.source_id).await?;
    let effective_cell_id = if q.export { None } else { q.cell_id };
    let samples = repo
        .list_dataset_samples_for_cell_or_bbox_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            ctx.source_id,
            effective_cell_id,
            bbox_filter,
        )
        .await?;
    let roi_count = samples.iter().filter(|s| s.feature_kind == "ROI_BOX").count();
    let annotation_count = samples.len().saturating_sub(roi_count);
    let features: Vec<Value> = samples.iter().map(sample_to_geojson_feature).collect();

    Ok(Json(json!({
        "datasetId": ctx.anchor_dataset.dataset_id,
        "projectId": ctx.project_id,
        "sourceId": ctx.source_id,
        "code": ds.code,
        "isFrozen": ctx.is_frozen,
        "classes": ctx.classes,
        "totalCount": samples.len(),
        "annotationCount": annotation_count,
        "roiCount": roi_count,
        "samples": samples,
        "featureCollection": {
            "type": "FeatureCollection",
            "features": features,
        }
    })))
}

#[derive(Debug, Deserialize)]
struct CreateDatasetSamplesPayload {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    cell_id: Option<Uuid>,
    /// 单条标绘几何（与 `samples` / `feature_collection` 三选一）
    #[serde(default)]
    geometry: Option<Value>,
    #[serde(default)]
    feature_kind: Option<String>,
    #[serde(default)]
    class_id: Option<i32>,
    #[serde(default)]
    class_name: Option<String>,
    #[serde(default)]
    class_color: Option<String>,
    #[serde(default)]
    sample_split: Option<String>,
    #[serde(default)]
    source_item_id: Option<Uuid>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    properties: Option<Value>,
    /// 批量结构化样本数组
    #[serde(default)]
    samples: Vec<NewDatasetSampleInput>,
    /// 外部导入的标准 GeoJSON FeatureCollection 或 Feature
    #[serde(default)]
    feature_collection: Option<Value>,
    /// 是否开启多边形拓扑避让（`true` 时新绘多边形自动通过 PostGIS `ST_Difference` 减去已有相交图斑，生成零重叠共边）
    #[serde(default)]
    avoid_overlap: bool,
    /// 是否在绘制结束存在重叠时自动将各个重叠多边形相互平面分割为独立子多边形（当 `avoid_overlap == false` 时生效）
    #[serde(default)]
    split_overlaps: bool,
}

fn match_geojson_feature_to_sample_input(
    feat: &Value,
    classes: &[DatasetLabelClass],
    fallback_class_id: i32,
    fallback_split: &str,
    fallback_kind: &str,
) -> Option<NewDatasetSampleInput> {
    let geom = feat.get("geometry").filter(|g| g.is_object())?.clone();
    let props = feat.get("properties").and_then(Value::as_object);

    let kind = props
        .and_then(|p| p.get("feature_kind").and_then(Value::as_str))
        .unwrap_or(fallback_kind)
        .to_string();

    let split = props
        .and_then(|p| {
            p.get("sample_split")
                .or_else(|| p.get("split"))
                .and_then(Value::as_str)
        })
        .unwrap_or(fallback_split)
        .to_string();

    let explicit_cid = props.and_then(|p| {
        p.get("class_id")
            .or_else(|| p.get("category_id"))
            .and_then(Value::as_i64)
            .map(|v| v as i32)
    });
    let raw_label_str = props.and_then(|p| {
        p.get("class_name")
            .or_else(|| p.get("class"))
            .or_else(|| p.get("label"))
            .or_else(|| p.get("category"))
            .or_else(|| p.get("name"))
            .and_then(Value::as_str)
    });

    let mut cid = explicit_cid.unwrap_or(fallback_class_id);
    let mut cname: Option<String> = None;
    let mut ccolor: Option<String> = None;

    if let Some(lbl) = raw_label_str.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(found) = classes.iter().find(|c| {
            c.name.eq_ignore_ascii_case(lbl) || c.key.eq_ignore_ascii_case(lbl)
        }) {
            cid = found.id;
            cname = Some(found.name.clone());
            ccolor = Some(found.color.clone());
        } else if explicit_cid.is_none() {
            cname = Some(lbl.to_string());
        }
    }
    if let Some(raw_color) = props
        .and_then(|p| p.get("class_color").or_else(|| p.get("color")))
        .and_then(Value::as_str)
        .filter(|s| s.trim().starts_with('#'))
    {
        ccolor = Some(raw_color.trim().to_string());
    }

    let notes = props
        .and_then(|p| p.get("notes").and_then(Value::as_str))
        .map(ToString::to_string);

    let mut clean_props = serde_json::Map::new();
    if let Some(p) = props {
        for (k, v) in p {
            if !matches!(
                k.as_str(),
                "sample_id"
                    | "feature_kind"
                    | "class_id"
                    | "class_name"
                    | "class_color"
                    | "sample_split"
                    | "area_m2"
            ) {
                clean_props.insert(k.clone(), v.clone());
            }
        }
    }

    Some(NewDatasetSampleInput {
        feature_kind: kind,
        class_id: cid,
        class_name: cname,
        class_color: ccolor,
        sample_split: split,
        geometry: geom,
        source_item_id: None,
        notes,
        properties: Some(Value::Object(clean_props)),
    })
}

async fn ensure_grid_cell_editable_if_specified(
    repo: &CatalogRepository,
    dataset_id: Uuid,
    project_id: Option<Uuid>,
    cell_id: Option<Uuid>,
    grant: &DatasetAccessGrant,
) -> Result<Option<DatasetGridCell>, CatalogError> {
    let Some(cid) = cell_id else {
        return Ok(None);
    };
    let cell = repo
        .get_dataset_grid_cell_scoped(dataset_id, project_id, cid)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到当前选中的责任格: {cid}")))?;
    if cell.status == "APPROVED" {
        return Err(CatalogError::Conflict(format!(
            "责任格 {} 已质检审核通过锁定，请由审核员退回待审状态后再编辑样本",
            cell.cell_code
        )));
    }
    if !grant.can_review_samples() {
        if let Some(ref assignee) = cell.assignee.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
            if *assignee != grant.actor_username {
                return Err(CatalogError::Forbidden(format!(
                    "责任格 {} 已分配给 @{}，您当前仅可只读浏览",
                    cell.cell_code, assignee
                )));
            }
        }
    }
    let _ = repo
        .touch_dataset_grid_cell_updated_at(dataset_id, project_id, cid)
        .await;
    Ok(Some(cell))
}

async fn api_create_dataset_samples(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<CreateDatasetSamplesPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「样本编辑 (sample_edit)」权限的成员可新增标注样本".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可新增或导入标注样本".into(),
        )
        .into());
    }
    ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        req.cell_id.or(q.cell_id),
        &grant,
    )
    .await?;

    let default_cid = req.class_id.unwrap_or_else(|| {
        ctx.classes
            .iter()
            .find(|c| c.id > 0)
            .map(|c| c.id)
            .unwrap_or(1)
    });
    let default_split = req.sample_split.as_deref().unwrap_or("train");
    let default_kind = req.feature_kind.as_deref().unwrap_or("ANNOTATION");

    let mut batch: Vec<NewDatasetSampleInput> = Vec::new();
    if !req.samples.is_empty() {
        batch.extend(req.samples);
    } else if let Some(ref fc) = req.feature_collection {
        let ftype = fc.get("type").and_then(Value::as_str).unwrap_or("");
        if ftype == "FeatureCollection" {
            if let Some(arr) = fc.get("features").and_then(Value::as_array) {
                for feat in arr {
                    if let Some(item) = match_geojson_feature_to_sample_input(
                        feat,
                        &ctx.classes,
                        default_cid,
                        default_split,
                        default_kind,
                    ) {
                        batch.push(item);
                    }
                }
            }
        } else if ftype == "Feature" {
            if let Some(item) = match_geojson_feature_to_sample_input(
                fc,
                &ctx.classes,
                default_cid,
                default_split,
                default_kind,
            ) {
                batch.push(item);
            }
        } else if fc.get("coordinates").is_some() {
            batch.push(NewDatasetSampleInput {
                feature_kind: default_kind.to_string(),
                class_id: default_cid,
                class_name: req.class_name.clone(),
                class_color: req.class_color.clone(),
                sample_split: default_split.to_string(),
                geometry: fc.clone(),
                source_item_id: req.source_item_id,
                notes: req.notes.clone(),
                properties: req.properties.clone(),
            });
        } else {
            return Err(CatalogError::InvalidInput(
                "feature_collection 须为标准 GeoJSON FeatureCollection 或 Feature".into(),
            )
            .into());
        }
    } else if let Some(geom) = req.geometry {
        batch.push(NewDatasetSampleInput {
            feature_kind: default_kind.to_string(),
            class_id: default_cid,
            class_name: req.class_name,
            class_color: req.class_color,
            sample_split: default_split.to_string(),
            geometry: geom,
            source_item_id: req.source_item_id,
            notes: req.notes,
            properties: req.properties,
        });
    } else {
        return Err(CatalogError::InvalidInput(
            "请提供单条 geometry、批量 samples 或 feature_collection".into(),
        )
        .into());
    }

    if batch.is_empty() {
        return Err(CatalogError::InvalidInput("未解析到任何有效空间样本要素".into()).into());
    }

    let (inserted, replaced_samples, clipped_count) = repo
        .insert_dataset_samples_batch_scoped_full(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            ctx.source_id,
            &ctx.classes,
            &batch,
            &grant.actor_username,
            req.avoid_overlap,
            req.split_overlaps,
        )
        .await?;

    let summary = if !replaced_samples.is_empty() {
        format!(
            "绘制重叠多边形自动平面分割为 {} 个独立子多边形（替换原图斑 {} 个）",
            inserted.len(),
            replaced_samples.len()
        )
    } else if inserted.len() == 1 {
        let s = &inserted[0];
        if s.feature_kind == "ROI_BOX" {
            "标绘新增 1 个采集样方框 (ROI)".to_string()
        } else if clipped_count > 0 {
            format!("标绘新增 1 条「{}」样本（已自动拓扑裁边防重叠）", s.class_name)
        } else {
            format!("标绘新增 1 条「{}」样本", s.class_name)
        }
    } else {
        format!("批量导入 {} 条空间标注样本", inserted.len())
    };
    let delta = (inserted.len() as i32) - (replaced_samples.len() as i32);
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "ADD_SAMPLES",
            &grant.actor_username,
            delta,
            &summary,
            &json!({
                "added_count": inserted.len(),
                "replaced_count": replaced_samples.len(),
                "clipped_count": clipped_count,
            }),
        )
        .await;

    let features: Vec<Value> = inserted.iter().map(sample_to_geojson_feature).collect();
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "addedCount": inserted.len(),
            "clippedCount": clipped_count,
            "splitTriggered": !replaced_samples.is_empty(),
            "replacedSamples": replaced_samples,
            "samples": inserted,
            "features": features,
        })),
    ))
}

async fn api_update_dataset_sample(
    State(state): State<AppState>,
    Path((code_or_id, sample_id)): Path<(String, Uuid)>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<UpdateDatasetSampleInput>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_or_dataset_access(&state, repo, &ds, q.project_id, &headers, q_tok, true)
            .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「样本编辑 (sample_edit)」权限的成员可编辑标注样本".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(repo, &ds, q.project_id, q.source_id).await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可编辑样本几何或属性".into(),
        )
        .into());
    }
    ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        q.cell_id,
        &grant,
    )
    .await?;

    let (created_samples, replaced_samples) = repo
        .update_dataset_sample_with_split(
            ctx.anchor_dataset.dataset_id,
            sample_id,
            &ctx.classes,
            &req,
            &grant.actor_username,
        )
        .await?;
    let primary = created_samples.first().cloned();
    let feature = primary.as_ref().map(sample_to_geojson_feature);
    Ok(Json(json!({
        "sample": primary,
        "feature": feature,
        "splitTriggered": !replaced_samples.is_empty(),
        "createdSamples": created_samples,
        "replacedSamples": replaced_samples,
    })))
}

async fn api_delete_dataset_sample(
    State(state): State<AppState>,
    Path((code_or_id, sample_id)): Path<(String, Uuid)>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_or_dataset_access(&state, repo, &ds, q.project_id, &headers, q_tok, true)
            .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「样本编辑 (sample_edit)」权限的成员可删除标注样本".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(repo, &ds, q.project_id, q.source_id).await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可删除标注样本".into(),
        )
        .into());
    }
    ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        q.cell_id,
        &grant,
    )
    .await?;

    repo.delete_dataset_sample(ctx.anchor_dataset.dataset_id, sample_id)
        .await?;
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "DELETE_SAMPLES",
            &grant.actor_username,
            -1,
            "删除 1 条标注样本",
            &json!({ "sample_id": sample_id }),
        )
        .await;
    Ok(Json(json!({ "deleted": true, "sampleId": sample_id })))
}

#[derive(Debug, Deserialize, Default)]
struct ClearDatasetSamplesQuery {
    #[serde(default)]
    clear: bool,
    #[serde(default)]
    project_id: Option<Uuid>,
    access_token: Option<String>,
    token: Option<String>,
}

async fn api_clear_dataset_samples(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<ClearDatasetSamplesQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    if !q.clear {
        return Err(CatalogError::InvalidInput(
            "清空全部样本需显式携带查询参数 ?clear=true".into(),
        )
        .into());
    }
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_or_dataset_access(&state, repo, &ds, q.project_id, &headers, q_tok, true)
            .await?;
    if !grant.can_review_samples() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「样本审核 (sample_review)」权限的成员可清空全部标注样本".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(repo, &ds, q.project_id, None).await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可清空标注样本".into(),
        )
        .into());
    }

    let removed = repo
        .clear_dataset_samples_scoped(ctx.anchor_dataset.dataset_id, ctx.project_id)
        .await?;
    if removed > 0 {
        let summary = format!("清空全部交互标注样本（共 {removed} 条）");
        let _ = repo
            .append_dataset_activity_log(
                ds.dataset_id,
                "DELETE_SAMPLES",
                &grant.actor_username,
                -(removed as i32),
                &summary,
                &json!({ "removed_count": removed }),
            )
            .await;
    }
    Ok(Json(json!({ "cleared": true, "removedCount": removed })))
}

#[derive(Debug, Deserialize)]
struct CreateRoadBufferSampleRequest {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    cell_id: Option<Uuid>,
    geometry: Value,
    width_m: f64,
    #[serde(default)]
    class_id: Option<i32>,
    #[serde(default)]
    sample_split: Option<String>,
    #[serde(default)]
    avoid_overlap: bool,
    #[serde(default)]
    split_overlaps: bool,
}

async fn api_create_road_buffer_dataset_sample(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<CreateRoadBufferSampleRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「样本编辑 (sample_edit)」权限的成员可新增道路缓冲样本".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可新增道路缓冲样本".into(),
        )
        .into());
    }
    ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        req.cell_id.or(q.cell_id),
        &grant,
    )
    .await?;

    let cid = req.class_id.unwrap_or_else(|| {
        ctx.classes
            .iter()
            .find(|c| c.id > 0)
            .map(|c| c.id)
            .unwrap_or(1)
    });
    let split = req.sample_split.as_deref().unwrap_or("train");
    let (created_samples, replaced_samples) = repo
        .insert_road_buffer_dataset_sample_scoped_full(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            ctx.source_id,
            &ctx.classes,
            &req.geometry,
            req.width_m,
            cid,
            split,
            &grant.actor_username,
            req.avoid_overlap,
            req.split_overlaps,
        )
        .await?;
    let primary = created_samples
        .first()
        .cloned()
        .ok_or_else(|| CatalogError::Internal("未生成有效的道路缓冲样本".into()))?;

    let summary = if !replaced_samples.is_empty() {
        format!(
            "定宽 ({:.1}m) 道路缓冲并与重叠多边形自动分割为 {} 个独立子多边形",
            req.width_m,
            created_samples.len()
        )
    } else {
        format!(
            "按中心线定宽 ({:.1}m) 生成 1 条「{}」带状样本",
            req.width_m, primary.class_name
        )
    };
    let delta = (created_samples.len() as i32) - (replaced_samples.len() as i32);
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "ADD_SAMPLES",
            &grant.actor_username,
            delta,
            &summary,
            &json!({
                "sample_id": primary.sample_id,
                "width_m": req.width_m,
                "created_count": created_samples.len(),
                "replaced_count": replaced_samples.len(),
            }),
        )
        .await;

    let feat = sample_to_geojson_feature(&primary);
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "addedCount": created_samples.len(),
            "sample": primary,
            "feature": feat,
            "splitTriggered": !replaced_samples.is_empty(),
            "createdSamples": created_samples,
            "replacedSamples": replaced_samples,
        })),
    ))
}

#[derive(Debug, Deserialize)]
struct SplitDatasetSamplesRequest {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    cell_id: Option<Uuid>,
    blade_line: Value,
    #[serde(default)]
    target_sample_ids: Option<Vec<Uuid>>,
}

async fn api_split_dataset_samples(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<SplitDatasetSamplesRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「样本编辑 (sample_edit)」权限的成员可切分标注样本".into(),
        )
        .into());
    }
    let ctx =
        resolve_sample_project_context(repo, &ds, req.project_id.or(q.project_id), q.source_id)
            .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可切分样本图斑".into(),
        )
        .into());
    }
    ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        req.cell_id.or(q.cell_id),
        &grant,
    )
    .await?;

    let (replaced, created) = repo
        .split_dataset_samples_by_line_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            &req.blade_line,
            req.target_sample_ids.as_deref(),
            &grant.actor_username,
        )
        .await?;

    let delta = created.len() as i32 - replaced.len() as i32;
    let summary = format!(
        "拓扑切分 {} 个样本图斑为 {} 个共边子图斑",
        replaced.len(),
        created.len()
    );
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "ADD_SAMPLES",
            &grant.actor_username,
            delta,
            &summary,
            &json!({
                "replaced_count": replaced.len(),
                "created_count": created.len(),
            }),
        )
        .await;

    Ok(Json(json!({
        "replacedSamples": replaced,
        "createdSamples": created,
    })))
}

#[derive(Debug, Deserialize)]
struct EraseDatasetSamplesRequest {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    cell_id: Option<Uuid>,
    eraser_polygon: Value,
    #[serde(default)]
    target_sample_ids: Option<Vec<Uuid>>,
}

async fn api_erase_dataset_samples(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<EraseDatasetSamplesRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「样本编辑 (sample_edit)」权限的成员可挖洞或擦除样本".into(),
        )
        .into());
    }
    let ctx =
        resolve_sample_project_context(repo, &ds, req.project_id.or(q.project_id), q.source_id)
            .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可挖洞或擦除样本".into(),
        )
        .into());
    }
    ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        req.cell_id.or(q.cell_id),
        &grant,
    )
    .await?;

    let (before_samples, updated_samples, deleted_ids) = repo
        .erase_dataset_samples_by_polygon_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            &req.eraser_polygon,
            req.target_sample_ids.as_deref(),
        )
        .await?;

    let summary = format!(
        "拓扑挖洞/擦除影响 {} 个样本图斑（更新 {} 个，移除 {} 个）",
        before_samples.len(),
        updated_samples.len(),
        deleted_ids.len()
    );
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "UPDATE_META",
            &grant.actor_username,
            -(deleted_ids.len() as i32),
            &summary,
            &json!({
                "affected_count": before_samples.len(),
                "updated_count": updated_samples.len(),
                "deleted_count": deleted_ids.len(),
            }),
        )
        .await;

    Ok(Json(json!({
        "beforeSamples": before_samples,
        "updatedSamples": updated_samples,
        "deletedIds": deleted_ids,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct ResolveSampleOverlapsRequest {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    cell_id: Option<Uuid>,
    #[serde(default)]
    target_sample_ids: Option<Vec<Uuid>>,
}

async fn api_resolve_dataset_sample_overlaps(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<ResolveSampleOverlapsRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅样本工程创建人、管理员或具备「编辑」权限的成员可执行重叠图斑拓扑裁齐".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程已锁定版本，需先解锁后方可修齐重叠多边形".into(),
        )
        .into());
    }
    let checked_cell = ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        req.cell_id.or(q.cell_id),
        &grant,
    )
    .await?;
    let cell_bbox_filter = checked_cell.map(|c| {
        if c.patch_bbox[2] > c.patch_bbox[0] && c.patch_bbox[3] > c.patch_bbox[1] {
            c.patch_bbox
        } else {
            c.core_bbox
        }
    });

    let (before_samples, updated_samples, deleted_ids) = repo
        .resolve_dataset_sample_overlaps_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            ctx.source_id,
            req.target_sample_ids.as_deref(),
            cell_bbox_filter,
        )
        .await?;

    if !before_samples.is_empty() {
        let summary = format!(
            "拓扑去重叠自动裁齐 {} 个样本图斑（更新 {} 个，移除完全重复 {} 个）",
            before_samples.len(),
            updated_samples.len(),
            deleted_ids.len()
        );
        let _ = repo
            .append_dataset_activity_log(
                ds.dataset_id,
                "UPDATE_META",
                &grant.actor_username,
                -(deleted_ids.len() as i32),
                &summary,
                &json!({
                    "affected_count": before_samples.len(),
                    "updated_count": updated_samples.len(),
                    "deleted_count": deleted_ids.len(),
                }),
            )
            .await;
    }

    Ok(Json(json!({
        "affectedCount": before_samples.len(),
        "updatedCount": updated_samples.len(),
        "deletedCount": deleted_ids.len(),
        "beforeSamples": before_samples,
        "updatedSamples": updated_samples,
        "deletedIds": deleted_ids,
    })))
}

#[derive(Debug, Deserialize)]
struct BreakDatasetSamplesRequest {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    cell_id: Option<Uuid>,
    target_sample_ids: Vec<Uuid>,
    cutter_sample_id: Uuid,
    #[serde(default)]
    keep_cutter: bool,
}

async fn api_break_dataset_samples_by_cutter(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<BreakDatasetSamplesRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅样本工程创建人、管理员或具备「编辑」权限的成员可执行多对象 Break 分割".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程已锁定版本，需先解锁后方可执行 Break 分割".into(),
        )
        .into());
    }
    ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        req.cell_id.or(q.cell_id),
        &grant,
    )
    .await?;

    let (replaced_samples, created_samples) = repo
        .break_dataset_samples_by_cutter_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            ctx.source_id,
            &req.target_sample_ids,
            req.cutter_sample_id,
            req.keep_cutter,
            &grant.actor_username,
        )
        .await?;

    let delta = (created_samples.len() as i32) - (replaced_samples.len() as i32);
    let mode_label = if req.keep_cutter {
        "Break All（保留切割对象）"
    } else {
        "Break（不保留切割对象）"
    };
    let summary = format!(
        "{mode_label}：分割生成 {} 个子图斑（替换原图斑 {} 个）",
        created_samples.len(),
        replaced_samples.len()
    );
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "UPDATE_META",
            &grant.actor_username,
            delta,
            &summary,
            &json!({
                "keep_cutter": req.keep_cutter,
                "cutter_sample_id": req.cutter_sample_id,
                "replaced_count": replaced_samples.len(),
                "created_count": created_samples.len(),
            }),
        )
        .await;

    Ok(Json(json!({
        "keepCutter": req.keep_cutter,
        "cutterSampleId": req.cutter_sample_id,
        "replacedSamples": replaced_samples,
        "createdSamples": created_samples,
    })))
}

#[derive(Debug, Deserialize)]
struct MergeDatasetSamplesRequest {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    cell_id: Option<Uuid>,
    sample_ids: Vec<Uuid>,
    #[serde(default)]
    class_id: Option<i32>,
}

async fn api_merge_dataset_samples(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<MergeDatasetSamplesRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅样本工程创建人、管理员或具备「编辑」权限的成员可执行多边形合并".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程已锁定版本，需先解锁后方可执行多边形合并".into(),
        )
        .into());
    }
    ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        req.cell_id.or(q.cell_id),
        &grant,
    )
    .await?;

    let (replaced_samples, merged_sample) = repo
        .merge_dataset_samples_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            ctx.source_id,
            &req.sample_ids,
            req.class_id,
            &ctx.classes,
            &grant.actor_username,
        )
        .await?;

    let delta = 1_i32 - (replaced_samples.len() as i32);
    let summary = format!(
        "将 {} 个多选多边形合并为 1 个「{}」整体样本",
        replaced_samples.len(),
        merged_sample.class_name
    );
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "UPDATE_META",
            &grant.actor_username,
            delta,
            &summary,
            &json!({
                "merged_sample_id": merged_sample.sample_id,
                "replaced_count": replaced_samples.len(),
            }),
        )
        .await;

    Ok(Json(json!({
        "mergedSample": merged_sample,
        "createdSamples": [merged_sample],
        "replacedSamples": replaced_samples,
    })))
}

#[derive(Debug, Deserialize)]
struct BatchUpdateSamplesClassRequest {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    cell_id: Option<Uuid>,
    sample_ids: Vec<Uuid>,
    class_id: i32,
}

async fn api_batch_update_dataset_samples_class(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<BatchUpdateSamplesClassRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅样本工程创建人、管理员或具备「编辑」权限的成员可批量修改样本类型".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程已锁定版本，需先解锁后方可修改样本类型".into(),
        )
        .into());
    }
    ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        req.cell_id.or(q.cell_id),
        &grant,
    )
    .await?;

    let (previous, updated_samples) = repo
        .batch_update_dataset_samples_class_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            ctx.source_id,
            &req.sample_ids,
            req.class_id,
            &ctx.classes,
        )
        .await?;

    if let Some(first) = updated_samples.first() {
        let summary = format!(
            "批量将 {} 个选中样本统一设为「{}」",
            updated_samples.len(),
            first.class_name
        );
        let _ = repo
            .append_dataset_activity_log(
                ds.dataset_id,
                "UPDATE_META",
                &grant.actor_username,
                0,
                &summary,
                &json!({
                    "updated_count": updated_samples.len(),
                    "class_id": first.class_id,
                    "class_name": first.class_name,
                }),
            )
            .await;
    }

    let prev_json: Vec<Value> = previous
        .into_iter()
        .map(|(sid, cid)| json!({ "sample_id": sid, "class_id": cid }))
        .collect();

    Ok(Json(json!({
        "updatedCount": updated_samples.len(),
        "previousClasses": prev_json,
        "updatedSamples": updated_samples,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct DatasetSampleMaskQuery {
    bbox: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    roi_ignore: Option<bool>,
    #[serde(default)]
    boundary: bool,
    #[serde(default)]
    project_id: Option<Uuid>,
    access_token: Option<String>,
    token: Option<String>,
}

async fn api_get_dataset_samples_mask_png(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetSampleMaskQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_or_dataset_access(&state, repo, &ds, q.project_id, &headers, q_tok, false)
            .await?;
    if !grant.can_export_samples() {
        return Err(CatalogError::Forbidden(
            "当前账号或 AccessToken 未授予「样本导出 (sample_export)」权限，无权导出无损训练掩膜".into(),
        )
        .into());
    }

    let bbox = match q.bbox.as_deref() {
        Some(raw) if !raw.trim().is_empty() => parse_csv_bbox_4326(raw)?,
        _ => repo
            .get_dataset_mosaic_extent(&code_or_id)
            .await?
            .1
            .ok_or_else(|| {
                CatalogError::InvalidInput(
                    "数据集尚无影像范围，请通过 ?bbox=west,south,east,north 指定目标地理窗口".into(),
                )
            })?,
    };
    let width = q.width.unwrap_or(512).clamp(16, 4096);
    let height = q.height.unwrap_or(512).clamp(16, 4096);
    let roi_ignore = q.roi_ignore.unwrap_or(true);

    let ctx = resolve_sample_project_context(repo, &ds, q.project_id, None).await?;
    let samples = repo
        .list_dataset_samples_scoped(ctx.anchor_dataset.dataset_id, ctx.project_id, Some(bbox))
        .await?;
    let completed_grid_boxes: Vec<[f64; 4]> = repo
        .list_dataset_grid_cells_scoped(ctx.anchor_dataset.dataset_id, ctx.project_id)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.status == "COMPLETED" || c.status == "APPROVED")
        .map(|c| c.core_bbox)
        .collect();
    let want_boundary = q.boundary;

    let png_bytes = tokio::task::spawn_blocking(move || {
        if want_boundary && width == height {
            rasterize_grid_patch_boundary_mask_png(&completed_grid_boxes, &samples, bbox, width)
        } else if roi_ignore && !completed_grid_boxes.is_empty() && width == height {
            rasterize_grid_patch_mask_png(&completed_grid_boxes, &samples, bbox, width)
        } else {
            rasterize_samples_mask_png(&samples, bbox, width, height, roi_ignore)
        }
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("样本栅格化线程异常: {e}")))??;

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        png_bytes,
    )
        .into_response())
}

#[derive(Debug, Deserialize, Default)]
struct ListDatasetAssetsQuery {
    category: Option<String>,
    access_token: Option<String>,
    token: Option<String>,
}

fn enrich_dataset_asset_json(
    asset: &DatasetAsset,
    dataset_code: &str,
    base_url: &str,
    tok_suffix: &str,
) -> Value {
    let mut obj = serde_json::to_value(asset).unwrap_or_else(|_| json!({}));
    if let Some(map) = obj.as_object_mut() {
        map.insert(
            "downloadUrl".into(),
            json!(format!(
                "{base_url}/api/v1/model/datasets/{dataset_code}/assets/{}/download{tok_suffix}",
                asset.asset_id
            )),
        );
        map.insert(
            "presignUrl".into(),
            json!(format!(
                "{base_url}/api/v1/model/datasets/{dataset_code}/assets/{}/presign{tok_suffix}",
                asset.asset_id
            )),
        );
        if asset.data_format == "RASTER_MASK" {
            map.insert(
                "tileUrlTemplate".into(),
                json!(format!(
                    "{base_url}/tiles/dataset-asset/{dataset_code}/{}/{{z}}/{{x}}/{{y}}.png{tok_suffix}",
                    asset.asset_id
                )),
            );
        }
    }
    obj
}

async fn api_list_dataset_assets(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<ListDatasetAssetsQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;

    let assets = repo
        .list_dataset_assets(ds.dataset_id, q.category.as_deref())
        .await?;
    let base = state.public_base_url.trim_end_matches('/');
    let tok_suffix = q_tok
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| format!("?access_token={t}"))
        .unwrap_or_default();
    let views: Vec<Value> = assets
        .iter()
        .map(|a| enrich_dataset_asset_json(a, &ds.code, base, &tok_suffix))
        .collect();

    Ok(Json(json!({
        "datasetId": ds.dataset_id,
        "code": ds.code,
        "isFrozen": ds.is_frozen,
        "totalCount": views.len(),
        "assets": views,
    })))
}

#[derive(Debug, Deserialize)]
struct CreateDatasetAssetPayload {
    #[serde(default)]
    asset_category: Option<String>,
    #[serde(default)]
    asset_key: Option<String>,
    title: String,
    /// `"VECTOR"` | `"RASTER_MASK"` | `"ARCHIVE"`（省略时自动按载荷推断）
    #[serde(default)]
    data_format: Option<String>,
    #[serde(default)]
    model_name: Option<String>,
    #[serde(default)]
    source_item_id: Option<Uuid>,
    #[serde(default)]
    mime_type: Option<String>,
    #[serde(default)]
    file_name: Option<String>,
    #[serde(default)]
    bbox: Option<[f64; 4]>,
    #[serde(default)]
    footprint_geojson: Option<Value>,
    #[serde(default)]
    extra_metadata: Option<Value>,
    /// 方式 1：直接提交 GeoJSON JSON 对象（FeatureCollection 或 Feature）
    #[serde(default)]
    geojson: Option<Value>,
    /// 方式 2：Base64 编码文件内容（GeoJSON / FlatGeobuf / 无损 PNG / COG / ZIP）
    #[serde(default)]
    data_base64: Option<String>,
    /// 方式 3：受允许目录下的本地/共享文件路径（适用于大型解译掩膜 COG）
    #[serde(default)]
    source_file_path: Option<String>,
}

fn collect_geojson_coords_bbox(val: &Value, bounds: &mut [f64; 4], found: &mut bool) {
    let Some(arr) = val.as_array() else { return };
    if arr.len() >= 2 && arr[0].is_number() && arr[1].is_number() {
        if let (Some(lon), Some(lat)) = (arr[0].as_f64(), arr[1].as_f64())
            && lon.is_finite()
            && lat.is_finite()
            && (-180.0..=180.0).contains(&lon)
            && (-90.0..=90.0).contains(&lat)
        {
            bounds[0] = bounds[0].min(lon);
            bounds[1] = bounds[1].min(lat);
            bounds[2] = bounds[2].max(lon);
            bounds[3] = bounds[3].max(lat);
            *found = true;
        }
    } else {
        for sub in arr {
            collect_geojson_coords_bbox(sub, bounds, found);
        }
    }
}

fn inspect_geojson_summary(gj: &Value) -> Result<(i32, Option<[f64; 4]>), CatalogError> {
    let gtype = gj
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| CatalogError::InvalidInput("GeoJSON 缺少 type 字段".into()))?;
    let mut bounds = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut found = false;
    let count = match gtype {
        "FeatureCollection" => {
            let feats = gj
                .get("features")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    CatalogError::InvalidInput("FeatureCollection 缺少 features 数组".into())
                })?;
            for f in feats {
                if let Some(coords) = f.get("geometry").and_then(|g| g.get("coordinates")) {
                    collect_geojson_coords_bbox(coords, &mut bounds, &mut found);
                }
            }
            feats.len() as i32
        }
        "Feature" => {
            if let Some(coords) = gj.get("geometry").and_then(|g| g.get("coordinates")) {
                collect_geojson_coords_bbox(coords, &mut bounds, &mut found);
            }
            1
        }
        _ => {
            if let Some(coords) = gj.get("coordinates") {
                collect_geojson_coords_bbox(coords, &mut bounds, &mut found);
                1
            } else {
                return Err(CatalogError::InvalidInput(format!(
                    "不支持的 GeoJSON 顶层类型: {gtype}"
                )));
            }
        }
    };
    let bbox = if found && bounds[0] <= bounds[2] && bounds[1] <= bounds[3] {
        // 对单点要素适度外扩极小包络框以便生成有效 MultiPolygon footprint
        let eps = 1e-5;
        let w = if (bounds[2] - bounds[0]).abs() < 1e-9 {
            (bounds[0] - eps).max(-180.0)
        } else {
            bounds[0]
        };
        let e = if (bounds[2] - bounds[0]).abs() < 1e-9 {
            (bounds[2] + eps).min(180.0)
        } else {
            bounds[2]
        };
        let s = if (bounds[3] - bounds[1]).abs() < 1e-9 {
            (bounds[1] - eps).max(-90.0)
        } else {
            bounds[1]
        };
        let n = if (bounds[3] - bounds[1]).abs() < 1e-9 {
            (bounds[3] + eps).min(90.0)
        } else {
            bounds[3]
        };
        Some([w, s, e, n])
    } else {
        None
    };
    Ok((count, bbox))
}

async fn api_create_dataset_asset(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<CreateDatasetAssetPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_dataset_access(&state, repo, &ds, &headers, q_tok, true).await?;
    if !(grant.can_edit_imagery() || grant.can_edit_samples()) {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「影像编辑 (01)」权限的协作者/令牌可上传解译成果".into(),
        )
        .into());
    }

    let category = req
        .asset_category
        .as_deref()
        .unwrap_or("INFERENCE")
        .trim()
        .to_ascii_uppercase();
    if category == "SAMPLE_ARCHIVE" && ds.is_frozen {
        return Err(CatalogError::Conflict(
            "数据集已锁定版本，禁止覆盖样本归档资产（仍可追加 INFERENCE 模型解译结果）".into(),
        )
        .into());
    }

    let asset_id = Uuid::new_v4();
    let asset_key = req
        .asset_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("infer_{}", &asset_id.simple().to_string()[..10]));

    let fname_lower = req
        .file_name
        .as_deref()
        .or(req.source_file_path.as_deref())
        .unwrap_or("")
        .to_ascii_lowercase();
    let inferred_format = if let Some(ref fmt) = req.data_format {
        fmt.trim().to_ascii_uppercase()
    } else if req.geojson.is_some()
        || fname_lower.ends_with(".geojson")
        || fname_lower.ends_with(".json")
        || fname_lower.ends_with(".fgb")
    {
        "VECTOR".to_string()
    } else if fname_lower.ends_with(".zip") || fname_lower.ends_with(".tar.gz") {
        "ARCHIVE".to_string()
    } else {
        "RASTER_MASK".to_string()
    };

    let mime_raw = req.mime_type.as_deref().unwrap_or("").to_ascii_lowercase();
    if inferred_format == "RASTER_MASK"
        && (mime_raw.contains("webp")
            || mime_raw.contains("jpeg")
            || mime_raw.contains("jpg")
            || fname_lower.ends_with(".webp")
            || fname_lower.ends_with(".jpg")
            || fname_lower.ends_with(".jpeg"))
    {
        return Err(CatalogError::InvalidInput(
            "栅格分类解译掩膜 (RASTER_MASK) 严禁使用 WebP 或 JPEG 等有损压缩格式，请上传无损 PNG 或 ZSTD/DEFLATE COG (.tif)"
                .into(),
        )
        .into());
    }

    let (ext, mime_type) = match inferred_format.as_str() {
        "VECTOR" => {
            if fname_lower.ends_with(".fgb") || mime_raw.contains("flatgeobuf") {
                ("fgb", "application/flatgeobuf".to_string())
            } else {
                ("geojson", "application/geo+json".to_string())
            }
        }
        "ARCHIVE" => ("zip", "application/zip".to_string()),
        _ => {
            if fname_lower.ends_with(".tif")
                || fname_lower.ends_with(".tiff")
                || mime_raw.contains("tiff")
            {
                ("tif", "image/tiff; application=geotiff".to_string())
            } else {
                ("png", "image/png".to_string())
            }
        }
    };

    let safe_key: String = asset_key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    let subdir = if category == "SAMPLE_ARCHIVE" {
        "samples"
    } else {
        "inferences"
    };
    let target_rel = format!("datasets/{}/{subdir}/{asset_id}_{safe_key}.{ext}", ds.dataset_id);

    let mut auto_feature_count: Option<i32> = None;
    let mut auto_bbox: Option<[f64; 4]> = req.bbox;
    let mut auto_raster_meta = None;

    let (href, size_bytes, sha256) = if let Some(ref gj) = req.geojson {
        let (cnt, gj_bbox) = inspect_geojson_summary(gj)?;
        auto_feature_count = Some(cnt);
        if auto_bbox.is_none() {
            auto_bbox = gj_bbox;
        }
        let payload = serde_json::to_vec(gj)
            .map_err(|e| CatalogError::InvalidInput(format!("序列化 GeoJSON 失败: {e}")))?;
        state
            .storage
            .write_managed_bytes(&target_rel, &payload)
            .await?
    } else if let Some(ref b64) = req.data_base64 {
        let raw_b64 = b64
            .trim()
            .split_once(";base64,")
            .map(|(_, tail)| tail)
            .unwrap_or_else(|| b64.trim());
        let bytes = BASE64
            .decode(raw_b64)
            .map_err(|_| CatalogError::InvalidInput("data_base64 解码失败".into()))?;
        if inferred_format == "VECTOR" && ext == "geojson" {
            let parsed: Value = serde_json::from_slice(&bytes).map_err(|e| {
                CatalogError::InvalidInput(format!("上传的文件不是合法的 UTF-8 GeoJSON: {e}"))
            })?;
            let (cnt, gj_bbox) = inspect_geojson_summary(&parsed)?;
            auto_feature_count = Some(cnt);
            if auto_bbox.is_none() {
                auto_bbox = gj_bbox;
            }
        }
        state
            .storage
            .write_managed_bytes(&target_rel, &bytes)
            .await?
    } else if let Some(ref src_path_str) = req.source_file_path {
        let src_path = std::path::Path::new(src_path_str.trim());
        if let Some(parent) = src_path.parent() {
            let _ =
                catalog_ingest::validate_scan_directory(parent, Some(&state.scan_allowed_roots))?;
        }
        if inferred_format == "VECTOR" && ext == "geojson" {
            let bytes = tokio::fs::read(src_path).await.map_err(|e| {
                CatalogError::NotFound(format!("读取源 GeoJSON 文件失败: {e}"))
            })?;
            let parsed: Value = serde_json::from_slice(&bytes).map_err(|e| {
                CatalogError::InvalidInput(format!("源文件不是合法的 GeoJSON: {e}"))
            })?;
            let (cnt, gj_bbox) = inspect_geojson_summary(&parsed)?;
            auto_feature_count = Some(cnt);
            if auto_bbox.is_none() {
                auto_bbox = gj_bbox;
            }
        }
        state
            .storage
            .copy_external_file_to_managed(src_path, &target_rel)
            .await?
    } else {
        return Err(CatalogError::InvalidInput(
            "请提供 geojson、data_base64 或 source_file_path 之一".into(),
        )
        .into());
    };

    if inferred_format == "RASTER_MASK" {
        if let Ok(gdal_path) = state.storage.resolve_gdal_dataset_path(&href) {
            match tokio::task::spawn_blocking(move || probe_raster_mask_metadata(&gdal_path)).await
            {
                Ok(Ok((rm, probed_bbox))) => {
                    auto_raster_meta = Some(rm);
                    if auto_bbox.is_none() {
                        auto_bbox = probed_bbox;
                    }
                }
                Ok(Err(err)) => {
                    let _ = state.storage.delete_managed_href(&href).await;
                    return Err(err.into());
                }
                Err(join_err) => {
                    let _ = state.storage.delete_managed_href(&href).await;
                    return Err(
                        CatalogError::Internal(format!("GDAL 掩膜探测异常: {join_err}")).into(),
                    );
                }
            }
        }
        // 若上传的是无地理参考的纯 PNG 分类掩膜且未显式给 bbox，则回退绑定数据集整体镶嵌范围
        if auto_bbox.is_none() {
            auto_bbox = repo.get_dataset_mosaic_extent(&code_or_id).await?.1;
        }
    }

    let upsert_input = UpsertDatasetAssetInput {
        asset_id,
        dataset_id: ds.dataset_id,
        asset_category: category,
        asset_key,
        title: req.title.clone(),
        data_format: inferred_format,
        model_name: req.model_name.clone(),
        source_item_id: req.source_item_id,
        footprint_geojson: req.footprint_geojson,
        bbox: auto_bbox,
        feature_count: auto_feature_count,
        storage_backend: state.storage.active_backend_kind(),
        href,
        mime_type,
        file_size_bytes: Some(size_bytes as i64),
        checksum_sha256: Some(sha256),
        raster_meta: auto_raster_meta,
        extra_metadata: req.extra_metadata.unwrap_or_else(|| json!({})),
        created_by: Some(grant.actor_username.clone()),
    };

    let (saved, stale_href) = repo.upsert_dataset_asset(&upsert_input).await?;
    if let Some(old) = stale_href {
        let _ = state.storage.delete_managed_href(&old).await;
    }

    let summary = if let Some(ref m) = saved.model_name {
        format!("写入模型解译成果「{}」（{m}）", saved.title)
    } else {
        format!("上传数据集解译资产「{}」", saved.title)
    };
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "ADD_ASSET",
            &grant.actor_username,
            0,
            &summary,
            &json!({
                "asset_id": saved.asset_id,
                "asset_key": saved.asset_key,
                "data_format": saved.data_format,
                "model_name": saved.model_name,
                "feature_count": saved.feature_count,
            }),
        )
        .await;

    let base = state.public_base_url.trim_end_matches('/');
    let tok_suffix = q_tok
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| format!("?access_token={t}"))
        .unwrap_or_default();
    let view = enrich_dataset_asset_json(&saved, &ds.code, base, &tok_suffix);
    Ok((StatusCode::CREATED, Json(view)))
}

async fn api_download_dataset_asset(
    State(state): State<AppState>,
    Path((code_or_id, asset_id)): Path<(String, Uuid)>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_or_dataset_access(&state, repo, &ds, q.project_id, &headers, q_tok, false)
            .await?;

    let asset = repo
        .get_dataset_asset(ds.dataset_id, asset_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集资产: {asset_id}")))?;
    if asset.asset_category.eq_ignore_ascii_case("SAMPLE_ARCHIVE") && !grant.can_export_samples() {
        return Err(CatalogError::Forbidden(
            "当前账号未授予样本工程「导出」权限，无权下载样本归档资产".into(),
        )
        .into());
    }
    let ct = HeaderValue::from_str(&asset.mime_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));

    if asset.href.trim().starts_with("s3://") {
        let s3 = state.storage.s3().ok_or_else(|| {
            CatalogError::Internal("服务未配置 S3 引擎，无法流式读取 S3 资产".into())
        })?;
        let range_hdr = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
        let (status_u16, content_range, content_len, stream) =
            s3.open_byte_stream(&asset.href, range_hdr).await?;
        let status = StatusCode::from_u16(status_u16).unwrap_or(StatusCode::OK);
        let mut builder = Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, ct)
            .header(header::ACCEPT_RANGES, "bytes");
        if let Some(cr) = content_range {
            builder = builder.header(header::CONTENT_RANGE, cr);
        }
        if let Some(cl) = content_len {
            builder = builder.header(header::CONTENT_LENGTH, cl.to_string());
        }
        return builder
            .body(Body::from_stream(stream))
            .map_err(|e| CatalogError::Internal(format!("构造 S3 流式下载响应失败: {e}")).into());
    }

    let bytes = state.storage.read_all(&asset.href).await?;
    Ok((StatusCode::OK, [(header::CONTENT_TYPE, ct)], bytes).into_response())
}

#[derive(Debug, Deserialize, Default)]
struct PresignDatasetAssetQuery {
    project_id: Option<Uuid>,
    expires_secs: Option<u64>,
    access_token: Option<String>,
    token: Option<String>,
}

async fn api_presign_dataset_asset(
    State(state): State<AppState>,
    Path((code_or_id, asset_id)): Path<(String, Uuid)>,
    Query(q): Query<PresignDatasetAssetQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_or_dataset_access(&state, repo, &ds, q.project_id, &headers, q_tok, false)
            .await?;

    let asset = repo
        .get_dataset_asset(ds.dataset_id, asset_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集资产: {asset_id}")))?;
    if asset.asset_category.eq_ignore_ascii_case("SAMPLE_ARCHIVE") && !grant.can_export_samples() {
        return Err(CatalogError::Forbidden(
            "当前账号未授予样本工程「导出」权限，无权签发样本归档下载直链".into(),
        )
        .into());
    }
    let expires = q.expires_secs.unwrap_or(900).clamp(60, 86_400);

    if asset.href.trim().starts_with("s3://") {
        let s3 = state.storage.s3().ok_or_else(|| {
            CatalogError::Internal("服务未配置 S3 引擎，无法签发预签名直链".into())
        })?;
        let url = s3.presign_get_href(&asset.href, expires)?;
        return Ok(Json(json!({
            "datasetId": ds.dataset_id,
            "assetId": asset.asset_id,
            "assetKey": asset.asset_key,
            "storageBackend": asset.storage_backend.as_db_str(),
            "url": url,
            "expiresInSecs": expires,
        })));
    }

    let base = state.public_base_url.trim_end_matches('/');
    let tok_suffix = q_tok
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| format!("?access_token={t}"))
        .unwrap_or_default();
    Ok(Json(json!({
        "datasetId": ds.dataset_id,
        "assetId": asset.asset_id,
        "assetKey": asset.asset_key,
        "storageBackend": asset.storage_backend.as_db_str(),
        "url": format!("{base}/api/v1/model/datasets/{}/assets/{}/download{tok_suffix}", ds.code, asset.asset_id),
        "expiresInSecs": null,
    })))
}

async fn api_delete_dataset_asset(
    State(state): State<AppState>,
    Path((code_or_id, asset_id)): Path<(String, Uuid)>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_dataset_access(&state, repo, &ds, &headers, q_tok, true).await?;
    if !(grant.can_edit_imagery() || grant.can_edit_samples()) {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「影像编辑 (01)」权限的协作者/令牌可删除解译资产".into(),
        )
        .into());
    }
    if ds.is_frozen && !grant.can_manage_security {
        return Err(CatalogError::Conflict(
            "数据集已锁定版本，仅创建人或管理员可清理历史解译结果".into(),
        )
        .into());
    }

    let deleted = repo.delete_dataset_asset(ds.dataset_id, asset_id).await?;
    let removed_file = state
        .storage
        .delete_managed_href(&deleted.href)
        .await
        .unwrap_or(false);
    let summary = format!("删除解译资产「{}」", deleted.title);
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "DELETE_ASSET",
            &grant.actor_username,
            0,
            &summary,
            &json!({ "asset_id": deleted.asset_id, "asset_key": deleted.asset_key }),
        )
        .await;

    Ok(Json(json!({
        "deleted": true,
        "assetId": deleted.asset_id,
        "removedFile": removed_file,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct PromoteAssetToSamplesRequest {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    /// 可选：仅采纳指定序号（0-based）的要素；为空则按过滤条件采纳全部
    #[serde(default)]
    feature_indices: Option<Vec<usize>>,
    /// 可选：最低置信度过滤（匹配要素 `properties.confidence` 或 `properties.score`）
    #[serde(default)]
    min_confidence: Option<f64>,
    /// 可选：强制指定目标类别 ID（为空则按要素属性与数据集类别字典自动匹配）
    #[serde(default)]
    target_class_id: Option<i32>,
    #[serde(default)]
    sample_split: Option<String>,
    #[serde(default)]
    max_features: Option<usize>,
}

async fn api_promote_dataset_asset_to_samples(
    State(state): State<AppState>,
    Path((code_or_id, asset_id)): Path<(String, Uuid)>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    let req: PromoteAssetToSamplesRequest = if body.iter().all(|b| b.is_ascii_whitespace()) {
        PromoteAssetToSamplesRequest::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| CatalogError::InvalidInput(format!("解析转入样本参数失败: {e}")))?
    };

    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_dataset_access(&state, repo, &ds, &headers, q_tok, true).await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「样本编辑 (sample_edit)」权限的成员可将解译结果转入样本库".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可回流新增样本".into(),
        )
        .into());
    }

    let asset = repo
        .get_dataset_asset(ds.dataset_id, asset_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集资产: {asset_id}")))?;
    if asset.data_format != "VECTOR" || !asset.mime_type.contains("json") {
        return Err(CatalogError::InvalidInput(
            "仅矢量 GeoJSON 解译结果支持一键转入交互样本库".into(),
        )
        .into());
    }

    let raw_bytes = state.storage.read_all(&asset.href).await?;
    let gj: Value = serde_json::from_slice(&raw_bytes)
        .map_err(|e| CatalogError::Internal(format!("解析解译 GeoJSON 资产失败: {e}")))?;
    let features_vec: Vec<Value> = match gj.get("type").and_then(Value::as_str) {
        Some("FeatureCollection") => gj
            .get("features")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        Some("Feature") => vec![gj],
        _ => Vec::new(),
    };

    let fallback_cid = req.target_class_id.unwrap_or_else(|| {
        ctx.classes
            .iter()
            .find(|c| c.id > 0)
            .map(|c| c.id)
            .unwrap_or(1)
    });
    let split = req.sample_split.as_deref().unwrap_or("train");
    let cap = req.max_features.unwrap_or(2_000).clamp(1, 10_000);
    let idx_filter: Option<std::collections::HashSet<usize>> = req
        .feature_indices
        .as_ref()
        .map(|v| v.iter().copied().collect());

    let mut inputs = Vec::new();
    for (idx, feat) in features_vec.iter().enumerate() {
        if let Some(ref set) = idx_filter
            && !set.contains(&idx)
        {
            continue;
        }
        if let Some(min_conf) = req.min_confidence {
            let conf = feat
                .get("properties")
                .and_then(|p| p.get("confidence").or_else(|| p.get("score")))
                .and_then(Value::as_f64);
            if let Some(c) = conf
                && c < min_conf
            {
                continue;
            }
        }
        if let Some(mut item) = match_geojson_feature_to_sample_input(
            feat,
            &ctx.classes,
            fallback_cid,
            split,
            "ANNOTATION",
        ) {
            if let Some(forced_cid) = req.target_class_id {
                item.class_id = forced_cid;
                item.class_name = None;
                item.class_color = None;
            }
            item.source_item_id = asset.source_item_id;
            inputs.push(item);
            if inputs.len() >= cap {
                break;
            }
        }
    }

    if inputs.is_empty() {
        return Err(
            CatalogError::InvalidInput("解译结果中无符合筛选条件的有效矢量图斑".into()).into(),
        );
    }

    let promoted = repo
        .insert_dataset_samples_batch_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            ctx.source_id,
            &ctx.classes,
            &inputs,
            &grant.actor_username,
        )
        .await?;

    let summary = format!(
        "从解译成果「{}」采纳转入 {} 条标注样本",
        asset.title,
        promoted.len()
    );
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "PROMOTE_ASSET",
            &grant.actor_username,
            promoted.len() as i32,
            &summary,
            &json!({
                "asset_id": asset.asset_id,
                "asset_title": asset.title,
                "promoted_count": promoted.len(),
            }),
        )
        .await;

    let features: Vec<Value> = promoted.iter().map(sample_to_geojson_feature).collect();
    Ok(Json(json!({
        "promotedCount": promoted.len(),
        "samples": promoted,
        "features": features,
    })))
}

async fn tile_dataset_asset_xyz(
    State(state): State<AppState>,
    Path((code_or_id, asset_id, z, x, y_ext)): Path<(String, Uuid, u32, u32, String)>,
    headers: HeaderMap,
    Query(q): Query<DatasetAccessTokenQuery>,
) -> Result<Response, ApiError> {
    let (y_str, ext) = y_ext.rsplit_once('.').ok_or_else(|| {
        CatalogError::InvalidInput("解译掩膜瓦片路径须包含扩展名 (.png/.webp)".into())
    })?;
    let y: u32 = y_str
        .parse()
        .map_err(|_| CatalogError::InvalidInput(format!("非法瓦片 Y 坐标: {y_str}")))?;
    let fmt = OutputTileFormat::parse_ext(ext)?;

    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;

    let asset = repo
        .get_dataset_asset(ds.dataset_id, asset_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集资产: {asset_id}")))?;
    if asset.data_format != "RASTER_MASK" {
        return Err(CatalogError::InvalidInput("该数据集资产不是栅格分类掩膜".into()).into());
    }

    let gdal_path = state.storage.resolve_gdal_dataset_path(&asset.href)?;
    let fallback_bbox = asset.bbox;
    let classes = ds.label_classes;
    let bytes = tokio::task::spawn_blocking(move || {
        render_raster_mask_xyz_tile(
            &gdal_path,
            fallback_bbox,
            &classes,
            XyzTileCoord { z, x, y },
            fmt,
        )
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("解译掩膜瓦片渲染线程异常: {e}")))??;

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, fmt.content_type())],
        bytes,
    )
        .into_response())
}

// ---------------- 数据集规则网格分包标绘 (Grid Tasking) 与标准 512/1024 含缓冲切片包导出接口 ----------------

fn grid_cell_to_geojson_feature(c: &DatasetGridCell) -> Value {
    let [w, s, e, n] = c.core_bbox;
    json!({
        "type": "Feature",
        "id": c.cell_id,
        "bbox": c.core_bbox,
        "geometry": {
            "type": "Polygon",
            "coordinates": [[[w, s], [e, s], [e, n], [w, n], [w, s]]],
        },
        "properties": {
            "cell_id": c.cell_id,
            "project_id": c.project_id,
            "source_id": c.source_id,
            "class_ids": c.class_ids,
            "cell_code": c.cell_code,
            "quad_level": c.quad_level,
            "block_px": c.block_px,
            "grid_row": c.grid_row,
            "grid_col": c.grid_col,
            "status": c.status,
            "sample_split": c.sample_split,
            "assignee": c.assignee,
            "estimated_targets": c.estimated_targets,
            "annotation_count": c.annotation_count,
            "patch_bbox": c.patch_bbox,
        }
    })
}

/// 计算单个已完成大责任格在目标模型导出参数 `(patch_size, overlap)` 下滑窗切分出的子窗口列表 `(sub_row, sub_col, sub_patch_bbox)`。
fn compute_sliding_windows_for_cell(
    cell: &DatasetGridCell,
    gsd_m: f64,
    patch_size: u32,
    overlap: u32,
) -> Vec<(usize, usize, [f64; 4])> {
    let [cw, cs, ce, cn] = cell.core_bbox;
    let mid_lat = 0.5 * (cs + cn);
    let meters_per_deg_lat = 111_132.0_f64;
    let meters_per_deg_lon = (111_320.0 * mid_lat.to_radians().cos()).max(1_000.0);

    let safe_gsd = gsd_m.clamp(0.05, 500.0);
    let patch_span_m = (patch_size as f64) * safe_gsd;
    let patch_lon = patch_span_m / meters_per_deg_lon;
    let patch_lat = patch_span_m / meters_per_deg_lat;

    let pad_px = overlap / 2;
    let pad_lon = ((pad_px as f64) * safe_gsd) / meters_per_deg_lon;
    let pad_lat = ((pad_px as f64) * safe_gsd) / meters_per_deg_lat;

    let dom_w = cw - pad_lon;
    let dom_e = ce + pad_lon;
    let dom_s = cs - pad_lat;
    let dom_n = cn + pad_lat;

    let stride_px = patch_size
        .saturating_sub(overlap)
        .max(patch_size / 4)
        .max(32);
    let stride_lon = ((stride_px as f64) * safe_gsd) / meters_per_deg_lon;
    let stride_lat = ((stride_px as f64) * safe_gsd) / meters_per_deg_lat;

    let x_starts: Vec<f64> = if (dom_e - dom_w) <= patch_lon * 1.03 {
        vec![0.5 * (cw + ce) - 0.5 * patch_lon]
    } else {
        let mut xs = Vec::new();
        let mut cur = dom_w;
        while cur + patch_lon < dom_e - 1e-9 && xs.len() < 64 {
            xs.push(cur);
            cur += stride_lon;
        }
        let last = dom_e - patch_lon;
        if xs.last().is_none_or(|&prev| (last - prev).abs() > patch_lon * 0.05) {
            xs.push(last);
        }
        xs
    };

    let y_tops: Vec<f64> = if (dom_n - dom_s) <= patch_lat * 1.03 {
        vec![0.5 * (cs + cn) + 0.5 * patch_lat]
    } else {
        let mut ys = Vec::new();
        let mut cur = dom_n;
        while cur - patch_lat > dom_s + 1e-9 && ys.len() < 64 {
            ys.push(cur);
            cur -= stride_lat;
        }
        let last = dom_s + patch_lat;
        if ys.last().is_none_or(|&prev| (prev - last).abs() > patch_lat * 0.05) {
            ys.push(last);
        }
        ys
    };

    let mut windows = Vec::with_capacity(x_starts.len() * y_tops.len());
    for (r_idx, &top) in y_tops.iter().enumerate() {
        for (c_idx, &left) in x_starts.iter().enumerate() {
            windows.push((r_idx, c_idx, [left, top - patch_lat, left + patch_lon, top]));
        }
    }
    windows
}

async fn api_get_dataset_grid(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let raw_ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &raw_ds,
        q.project_id,
        &headers,
        q_tok,
        false,
    )
    .await?;
    let ctx = resolve_sample_project_context(repo, &raw_ds, q.project_id, q.source_id).await?;
    let (ds, spec_opt) = if let Some(ref proj) = ctx.project {
        repo.compute_dataset_grid_spec_full(
            &ctx.anchor_dataset.code,
            Some(&proj.grid_config),
            proj.target_gsd_m,
            Some(proj.default_patch_size),
            Some(proj.default_overlap),
        )
        .await?
    } else {
        repo.compute_dataset_grid_spec(&code_or_id).await?
    };

    let cells = if let Some(ref proj) = ctx.project {
        repo.list_sample_project_grid_cells(proj.project_id).await?
    } else {
        repo.list_dataset_grid_cells_scoped(ds.dataset_id, ctx.project_id)
            .await?
    };
    let assets = repo
        .list_dataset_assets(ds.dataset_id, Some("INFERENCE"))
        .await
        .unwrap_or_default();
    let has_vector_density = assets.iter().any(|a| a.data_format == "VECTOR");

    let (assignable_users, project_members) = if let Some(ref proj) = ctx.project {
        let members = repo
            .list_sample_project_members(proj.project_id)
            .await
            .unwrap_or_default();
        let mut users = vec![proj.created_by.clone()];
        for m in &members {
            if SampleProjectPermissionSet::from_effective_str(&m.permission).can_work_on_cells()
                && !users.contains(&m.username)
            {
                users.push(m.username.clone());
            }
        }
        (users, members)
    } else {
        let collaborators = repo
            .list_dataset_collaborators(ds.dataset_id)
            .await
            .unwrap_or_default();
        let owner_name = ds
            .created_by
            .clone()
            .unwrap_or_else(|| ADMIN_USERNAME.to_string());
        let mut users = vec![owner_name];
        for col in &collaborators {
            if DatasetPermissionSet::from_effective_str(&col.permission).can_edit_imagery()
                && !users.contains(&col.username)
            {
                users.push(col.username.clone());
            }
        }
        (users, Vec::new())
    };

    let total_active = cells.len();
    let completed_cells: Vec<&DatasetGridCell> = cells
        .iter()
        .filter(|c| c.status == "COMPLETED" || c.status == "APPROVED")
        .collect();
    let completed_count = completed_cells.len();
    let approved_count = cells.iter().filter(|c| c.status == "APPROVED").count();
    let my_assigned_count = cells
        .iter()
        .filter(|c| c.assignee.as_deref() == Some(grant.actor_username.as_str()))
        .count();
    let my_completed_count = cells
        .iter()
        .filter(|c| {
            c.assignee.as_deref() == Some(grant.actor_username.as_str())
                && (c.status == "COMPLETED" || c.status == "APPROVED")
        })
        .count();

    let estimated_export_patches: usize = if let Some(ref sp) = spec_opt {
        completed_cells
            .iter()
            .map(|c| compute_sliding_windows_for_cell(c, sp.gsd_m, sp.tile_size, sp.overlap).len())
            .sum()
    } else {
        0
    };

    let total_sample_count = if let Some(ref proj) = ctx.project {
        proj.total_sample_count
    } else {
        repo.count_dataset_annotations_scoped(ds.dataset_id, ctx.project_id, ctx.source_id)
            .await
            .unwrap_or(0)
    };
    let features: Vec<Value> = cells.iter().map(grid_cell_to_geojson_feature).collect();

    Ok(Json(json!({
        "datasetId": ds.dataset_id,
        "projectId": ctx.project_id,
        "sourceId": ctx.source_id,
        "code": ds.code,
        "isFrozen": ctx.is_frozen,
        "classes": ctx.classes,
        "totalSampleCount": total_sample_count,
        "myUsername": grant.actor_username,
        "myPermission": grant.effective_permission,
        "canManageAll": grant.can_review_samples(),
        "canManageMembers": grant.can_manage_security,
        "assignableUsers": assignable_users,
        "projectMembers": project_members,
        "hasVectorDensitySource": has_vector_density,
        "spec": spec_opt,
        "summary": {
            "activeCount": total_active,
            "completedCount": completed_count,
            "approvedCount": approved_count,
            "pendingCount": total_active.saturating_sub(completed_count),
            "myAssignedCount": my_assigned_count,
            "myCompletedCount": my_completed_count,
            "estimatedExportPatches": estimated_export_patches,
        },
        "cells": cells,
        "featureCollection": {
            "type": "FeatureCollection",
            "features": features,
        }
    })))
}

async fn api_update_dataset_grid_config(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(cfg): Json<DatasetWorkGridConfig>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_or_dataset_access(&state, repo, &ds, q.project_id, &headers, q_tok, true)
            .await?;
    if !grant.can_manage_security {
        return Err(CatalogError::Forbidden(
            "仅样本工程负责人、创建人或管理员可配置作业责任格策略".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(repo, &ds, q.project_id, q.source_id).await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可修改责任格策略".into(),
        )
        .into());
    }

    let (saved_cfg, spec_opt) = if let Some(ref proj) = ctx.project {
        let updated_proj = repo
            .update_sample_project(
                &proj.project_id.to_string(),
                &UpdateSampleProjectInput {
                    grid_config: Some(cfg),
                    ..Default::default()
                },
            )
            .await?;
        let (_, sp) = repo
            .compute_dataset_grid_spec_full(
                &ctx.anchor_dataset.code,
                Some(&updated_proj.grid_config),
                updated_proj.target_gsd_m,
                Some(updated_proj.default_patch_size),
                Some(updated_proj.default_overlap),
            )
            .await?;
        (updated_proj.grid_config, sp)
    } else {
        let saved = repo
            .update_dataset_work_grid_config(ds.dataset_id, &cfg)
            .await?;
        let (_, sp) = repo
            .compute_dataset_grid_spec_with_override(&code_or_id, Some(&saved))
            .await?;
        (saved, sp)
    };
    Ok(Json(json!({
        "gridConfig": saved_cfg,
        "spec": spec_opt,
    })))
}

#[derive(Debug, Deserialize)]
struct ActivateDatasetGridRequest {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    /// `"sample"`（空间均匀分层抽样）| `"point"`（按地图点选经纬度激活单格）| `"cells"`（显式行列数组）| `"all"`（全格激活）
    #[serde(default = "default_grid_activate_mode")]
    mode: String,
    /// 可选：本次激活同时更新作业网格划分模式 `"fixed"` | `"quadtree"`
    #[serde(default)]
    grid_mode: Option<String>,
    /// 可选：固定大尺度责任格像素边长（如 `2048` / `4096` / `8192`）
    #[serde(default)]
    block_px: Option<u32>,
    /// 可选：四叉树模式下期望每格包含的大致地物目标数量（如 `20`）
    #[serde(default)]
    target_objects_per_cell: Option<u32>,
    /// `mode = "sample"` 时的抽样格数（默认 16，1..=300）
    #[serde(default = "default_grid_sample_count")]
    count: usize,
    /// `mode = "point"` 时的经纬度 `[lon, lat]`
    #[serde(default)]
    lonlat: Option<[f64; 2]>,
    /// `mode = "cells"` 时的行列列表 `[[row, col], ...]`
    #[serde(default)]
    coords: Vec<[i32; 2]>,
    /// 参与均衡分包的标注员用户名列表
    #[serde(default)]
    assignees: Vec<String>,
    /// 是否自动按 `80% train / 20% val` 分配划分（默认 `true`）
    #[serde(default = "default_true_bool")]
    auto_split: bool,
    #[serde(default)]
    sample_split: Option<String>,
}

fn default_grid_activate_mode() -> String {
    "sample".into()
}

fn default_grid_sample_count() -> usize {
    16
}

/// 收集数据集用于四叉树密度估算的目标中心点：
/// 1. 优先提取已挂载的 `VECTOR` GeoJSON AI 预解译图斑重心 + 已标 `ANNOTATION` 样本重心；
/// 2. 对尚无矢量覆盖的区域，自动补充镶嵌底图低分梯度纹理边缘能量点，使村庄/大棚密集区自动细分为小责任格、平坦大田保持大责任格。
async fn collect_dataset_target_density_points(
    state: &AppState,
    repo: &CatalogRepository,
    ds: &ModelDataset,
    spec: &DatasetGridSpec,
) -> Vec<[f64; 2]> {
    let mut vector_pts: Vec<[f64; 2]> = Vec::new();
    if let Ok(samples) = repo.list_dataset_samples(ds.dataset_id, None).await {
        for s in samples {
            if s.feature_kind == "ANNOTATION" {
                let [w, s_lat, e, n] = s.bbox;
                vector_pts.push([0.5 * (w + e), 0.5 * (s_lat + n)]);
            }
        }
    }
    if let Ok(assets) = repo.list_dataset_assets(ds.dataset_id, Some("INFERENCE")).await {
        for a in assets {
            if a.data_format != "VECTOR" || !a.mime_type.contains("json") {
                continue;
            }
            if let Ok(bytes) = state.storage.read_all(&a.href).await
                && let Ok(gj) = serde_json::from_slice::<Value>(&bytes)
                && let Some(feats) = gj.get("features").and_then(Value::as_array)
            {
                for f in feats.iter().take(50_000) {
                    if let Some(coords) = f.get("geometry").and_then(|g| g.get("coordinates")) {
                        let mut bounds = [
                            f64::INFINITY,
                            f64::INFINITY,
                            f64::NEG_INFINITY,
                            f64::NEG_INFINITY,
                        ];
                        let mut found = false;
                        collect_geojson_coords_bbox(coords, &mut bounds, &mut found);
                        if found {
                            vector_pts
                                .push([0.5 * (bounds[0] + bounds[2]), 0.5 * (bounds[1] + bounds[3])]);
                        }
                    }
                }
            }
        }
    }

    // 检查是否需要为无矢量覆盖的根格补充影像纹理边缘密度点
    let mut texture_pts: Vec<[f64; 2]> = Vec::new();
    if let Ok((ext_bbox, hrefs)) = repo
        .resolve_dataset_mosaic_window_sources(&ds.code, Some(spec.extent_bbox))
        .await
    {
        let mut paths = Vec::new();
        for h in &hrefs {
            if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
                paths.push(p);
            }
        }
        if !paths.is_empty() {
            texture_pts = tokio::task::spawn_blocking(move || {
                estimate_mosaic_texture_density_points(&paths, ext_bbox)
            })
            .await
            .unwrap_or_default();
        }
    }

    if vector_pts.is_empty() {
        return texture_pts;
    }
    if texture_pts.is_empty() {
        return vector_pts;
    }

    // 混合策略：已有矢量预解译覆盖的根格直接使用精确矢量计数；无矢量的根格采用影像纹理估计点
    for tp in texture_pts {
        if let Some((rr, rc)) = spec.lonlat_to_row_col(tp[0], tp[1]) {
            let (cb, _) = spec.cell_bboxes(rr, rc);
            let has_vec_in_root = vector_pts
                .iter()
                .any(|vp| vp[0] >= cb[0] && vp[0] <= cb[2] && vp[1] >= cb[1] && vp[1] <= cb[3]);
            if !has_vec_in_root {
                vector_pts.push(tp);
            }
        }
    }
    vector_pts
}

#[derive(Debug, Clone)]
struct RawQuadLeaf {
    quad_level: i32,
    grid_row: i32,
    grid_col: i32,
    block_px: u32,
    core_bbox: [f64; 4],
    patch_bbox: [f64; 4],
    estimated_targets: i32,
}

fn subdivide_quadtree_cell(
    spec: &DatasetGridSpec,
    quad_level: i32,
    row: i32,
    col: i32,
    pts: &[[f64; 2]],
    out: &mut Vec<RawQuadLeaf>,
) {
    let (cur_px, core_bbox, patch_bbox) = spec.quad_cell_bboxes(quad_level, row, col);
    let target = spec.grid_config.target_objects_per_cell.max(3);
    let split_threshold = (target * 135 / 100).max(target + 4) as usize;
    let can_split_further =
        cur_px >= spec.grid_config.min_block_px.saturating_mul(2) && quad_level < 5;

    if pts.len() > split_threshold && can_split_further {
        let mid_lon = 0.5 * (core_bbox[0] + core_bbox[2]);
        let mid_lat = 0.5 * (core_bbox[1] + core_bbox[3]);
        let mut nw = Vec::new();
        let mut ne = Vec::new();
        let mut sw = Vec::new();
        let mut se = Vec::new();
        for &p in pts {
            match (p[0] >= mid_lon, p[1] < mid_lat) {
                (false, false) => nw.push(p),
                (true, false) => ne.push(p),
                (false, true) => sw.push(p),
                (true, true) => se.push(p),
            }
        }
        subdivide_quadtree_cell(spec, quad_level + 1, row * 2, col * 2, &nw, out);
        subdivide_quadtree_cell(spec, quad_level + 1, row * 2, col * 2 + 1, &ne, out);
        subdivide_quadtree_cell(spec, quad_level + 1, row * 2 + 1, col * 2, &sw, out);
        subdivide_quadtree_cell(spec, quad_level + 1, row * 2 + 1, col * 2 + 1, &se, out);
    } else {
        out.push(RawQuadLeaf {
            quad_level,
            grid_row: row,
            grid_col: col,
            block_px: cur_px,
            core_bbox,
            patch_bbox,
            estimated_targets: pts.len() as i32,
        });
    }
}

async fn api_activate_dataset_grid(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<ActivateDatasetGridRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    let mode_norm = req.mode.trim().to_ascii_lowercase();
    if !grant.can_manage_security {
        return Err(CatalogError::Forbidden(
            "仅样本工程负责人、创建人或管理员可创建或添加作业责任格".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    let anchor_ds = ctx.anchor_dataset.clone();
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可新增网格标注任务".into(),
        )
        .into());
    }

    // 若本次请求附带了责任格尺度/四叉树参数更新：
    // - 点选加格 (mode == "point") 允许任何具备样本编辑权限的作业员按所选下拉尺寸即时生成该格；
    // - 若调用者同时具备样本审核/所有者权限，则将最新规格同步持久化至样本工程或数据集的 grid_config。
    let mut cfg = if let Some(ref proj) = ctx.project {
        proj.grid_config.clone()
    } else {
        repo.get_dataset_work_grid_config(anchor_ds.dataset_id)
            .await?
    };
    if grant.can_manage_security {
        let mut cfg_changed = false;
        if let Some(ref gm) = req.grid_mode
            && !gm.trim().eq_ignore_ascii_case(&cfg.grid_mode)
        {
            cfg.grid_mode = gm.clone();
            cfg_changed = true;
        }
        if let Some(bpx) = req.block_px
            && bpx != cfg.block_px
        {
            cfg.block_px = bpx;
            cfg_changed = true;
        }
        if let Some(tcnt) = req.target_objects_per_cell
            && tcnt != cfg.target_objects_per_cell
        {
            cfg.target_objects_per_cell = tcnt;
            cfg_changed = true;
        }
        if cfg_changed && grant.can_review_samples() {
            if let Some(ref proj) = ctx.project {
                let updated = repo
                    .update_sample_project(
                        &proj.project_id.to_string(),
                        &UpdateSampleProjectInput {
                            grid_config: Some(cfg.clone()),
                            ..Default::default()
                        },
                    )
                    .await?;
                cfg = updated.grid_config;
            } else {
                cfg = repo
                    .update_dataset_work_grid_config(anchor_ds.dataset_id, &cfg)
                    .await?;
            }
        }
    }

    let (_, spec_opt) = if let Some(ref proj) = ctx.project {
        repo.compute_dataset_grid_spec_full(
            &anchor_ds.code,
            Some(&cfg),
            proj.target_gsd_m,
            Some(proj.default_patch_size),
            Some(proj.default_overlap),
        )
        .await?
    } else {
        repo.compute_dataset_grid_spec_with_override(&anchor_ds.code, Some(&cfg))
            .await?
    };
    let spec = spec_opt.ok_or_else(|| {
        CatalogError::InvalidInput("数据集尚无有效空间范围或关联影像，无法生成规则网格".into())
    })?;

    let clean_assignees: Vec<String> = req
        .assignees
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if !grant.can_review_samples()
        && clean_assignees
            .iter()
            .any(|u| u != grant.actor_username.as_str())
    {
        return Err(CatalogError::Forbidden(
            "无「样本审核」权限的协作者仅可点选激活并认领给本人的责任格，批量派单他人需「样本审核」或创建人权限".into(),
        )
        .into());
    }

    let is_quadtree = spec.grid_config.grid_mode == "quadtree";
    let mode = req.mode.trim().to_ascii_lowercase();

    let mut chosen_leaves: Vec<RawQuadLeaf> = Vec::new();
    if is_quadtree {
        let density_pts =
            collect_dataset_target_density_points(&state, repo, &anchor_ds, &spec).await;
        if mode == "point" {
            let [lon, lat] = req.lonlat.ok_or_else(|| {
                CatalogError::InvalidInput("点选激活网格需提供 lonlat: [lon, lat]".into())
            })?;
            let (rr, rc) = spec.lonlat_to_row_col(lon, lat).ok_or_else(|| {
                CatalogError::InvalidInput("点击位置超出当前数据集网格有效范围".into())
            })?;
            let (root_box, _) = spec.cell_bboxes(rr, rc);
            let pts_in_root: Vec<[f64; 2]> = density_pts
                .into_iter()
                .filter(|p| {
                    p[0] >= root_box[0]
                        && p[0] <= root_box[2]
                        && p[1] >= root_box[1]
                        && p[1] <= root_box[3]
                })
                .collect();
            let mut leaves = Vec::new();
            subdivide_quadtree_cell(&spec, 0, rr, rc, &pts_in_root, &mut leaves);
            if let Some(hit) = leaves.into_iter().find(|lf| {
                lon >= lf.core_bbox[0]
                    && lon <= lf.core_bbox[2]
                    && lat >= lf.core_bbox[1]
                    && lat <= lf.core_bbox[3]
            }) {
                chosen_leaves.push(hit);
            }
        } else {
            let valid_roots = repo
                .filter_valid_coverage_grid_coords_scoped(
                    anchor_ds.dataset_id,
                    ctx.project_id,
                    &spec,
                )
                .await?;
            if valid_roots.is_empty() {
                return Err(CatalogError::Conflict(
                    "当前数据集有效影像范围内已无剩余未激活的候选网格".into(),
                )
                .into());
            }
            let mut all_leaves = Vec::new();
            for (rr, rc) in valid_roots {
                let (root_box, _) = spec.cell_bboxes(rr, rc);
                let pts_in_root: Vec<[f64; 2]> = density_pts
                    .iter()
                    .copied()
                    .filter(|p| {
                        p[0] >= root_box[0]
                            && p[0] <= root_box[2]
                            && p[1] >= root_box[1]
                            && p[1] <= root_box[3]
                    })
                    .collect();
                subdivide_quadtree_cell(&spec, 0, rr, rc, &pts_in_root, &mut all_leaves);
            }
            // 过滤掉无地物纹理空白边角后按空间均匀分层抽样
            let non_empty: Vec<RawQuadLeaf> = all_leaves
                .iter()
                .filter(|lf| lf.estimated_targets > 0)
                .cloned()
                .collect();
            let pool = if non_empty.len() >= req.count.min(4) {
                non_empty
            } else {
                all_leaves
            };
            if mode == "all" {
                if pool.len() > 300 {
                    return Err(CatalogError::InvalidInput(format!(
                        "四叉树细分后共有 {} 个候选责任格（超过单批上限 300 格），请选择抽样格数分批派单",
                        pool.len()
                    ))
                    .into());
                }
                chosen_leaves = pool;
            } else {
                let want = req.count.clamp(1, 300);
                if pool.len() <= want {
                    chosen_leaves = pool;
                } else {
                    let total = pool.len();
                    for i in 0..want {
                        let idx = ((i * total + total / 2) / want).min(total - 1);
                        chosen_leaves.push(pool[idx].clone());
                    }
                }
            }
        }
    } else {
        // 固定大尺度责任格模式 (如 2048 / 4096 / 8192 px)
        let selected_rc: Vec<(i32, i32)> = match mode.as_str() {
            "point" => {
                let [lon, lat] = req.lonlat.ok_or_else(|| {
                    CatalogError::InvalidInput("点选激活网格需提供 lonlat: [lon, lat]".into())
                })?;
                let rc = spec.lonlat_to_row_col(lon, lat).ok_or_else(|| {
                    CatalogError::InvalidInput("点击位置超出当前数据集网格有效范围".into())
                })?;
                vec![rc]
            }
            "cells" => {
                if req.coords.is_empty() {
                    return Err(CatalogError::InvalidInput("coords 列表不能为空".into()).into());
                }
                req.coords.iter().map(|&[r, c]| (r, c)).collect()
            }
            "all" => {
                let valid = repo
                    .filter_valid_coverage_grid_coords_scoped(
                        anchor_ds.dataset_id,
                        ctx.project_id,
                        &spec,
                    )
                    .await?;
                if valid.len() > 300 {
                    return Err(CatalogError::InvalidInput(format!(
                        "当前尺度下有效覆盖责任格共 {} 格（超过单批上限 300 格），请调大责任格尺寸或使用均匀抽样",
                        valid.len()
                    ))
                    .into());
                }
                valid
            }
            _ => {
                let want = req.count.clamp(1, 300);
                let valid = repo
                    .filter_valid_coverage_grid_coords_scoped(
                        anchor_ds.dataset_id,
                        ctx.project_id,
                        &spec,
                    )
                    .await?;
                if valid.is_empty() {
                    return Err(CatalogError::Conflict(
                        "当前数据集有效影像范围内已无剩余未激活的候选责任格".into(),
                    )
                    .into());
                }
                if valid.len() <= want {
                    valid
                } else {
                    let mut picked = Vec::with_capacity(want);
                    let total = valid.len();
                    for i in 0..want {
                        let idx = ((i * total + total / 2) / want).min(total - 1);
                        picked.push(valid[idx]);
                    }
                    picked
                }
            }
        };
        for (r, c) in selected_rc {
            let (cb, pb) = spec.cell_bboxes(r, c);
            chosen_leaves.push(RawQuadLeaf {
                quad_level: 0,
                grid_row: r,
                grid_col: c,
                block_px: spec.core_px,
                core_bbox: cb,
                patch_bbox: pb,
                estimated_targets: 0,
            });
        }
    }

    if chosen_leaves.is_empty() {
        return Err(CatalogError::InvalidInput("未匹配到任何可激活的有效责任格".into()).into());
    }

    let fixed_split = req
        .sample_split
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("train");

    // 按预估地物工作量贪心均衡分配给各协作者
    let mut user_workloads: Vec<i64> = vec![0; clean_assignees.len()];
    let mut candidates = Vec::with_capacity(chosen_leaves.len());
    for (idx, lf) in chosen_leaves.into_iter().enumerate() {
        let assignee = if !clean_assignees.is_empty() {
            let best_u_idx = user_workloads
                .iter()
                .enumerate()
                .min_by_key(|&(_, &w)| w)
                .map(|(i, _)| i)
                .unwrap_or(0);
            let weight = i64::from(lf.estimated_targets.max(5)) + 5;
            user_workloads[best_u_idx] += weight;
            Some(clean_assignees[best_u_idx].clone())
        } else {
            None
        };

        let split = if req.auto_split && req.sample_split.is_none() && idx % 5 == 4 {
            "val".to_string()
        } else {
            fixed_split.to_string()
        };
        let cell_code = if is_quadtree {
            format!("Q{}_R{:03}_C{:03}", lf.quad_level, lf.grid_row, lf.grid_col)
        } else {
            format!("B{}_R{:03}_C{:03}", lf.block_px, lf.grid_row, lf.grid_col)
        };
        candidates.push(CandidateWorkGridCell {
            quad_level: lf.quad_level,
            grid_row: lf.grid_row,
            grid_col: lf.grid_col,
            cell_code,
            block_px: lf.block_px,
            core_bbox: lf.core_bbox,
            patch_bbox: lf.patch_bbox,
            estimated_targets: if lf.estimated_targets > 0 {
                Some(lf.estimated_targets)
            } else {
                None
            },
            assignee,
            sample_split: split,
        });
    }

    let saved = repo
        .upsert_dataset_work_grid_cells_scoped(
            anchor_ds.dataset_id,
            ctx.project_id,
            ctx.source_id,
            &candidates,
            &grant.actor_username,
        )
        .await?;

    if mode_norm == "point" && saved.is_empty() {
        return Err(CatalogError::Conflict(
            "所点位置与已有不同规格的责任格发生空间重叠，请点击空白区域或调整责任格大小".into(),
        )
        .into());
    }

    let mode_desc = if is_quadtree {
        format!(
            "四叉树自适应（目标 ~{} 地物/格）",
            spec.grid_config.target_objects_per_cell
        )
    } else {
        format!("固定 {}px 大责任格", spec.core_px)
    };
    let assign_note = if !clean_assignees.is_empty() {
        format!(" · 均衡分派给 {}", clean_assignees.join(", "))
    } else {
        String::new()
    };
    let summary = format!(
        "激活 {} 个作业责任格（{mode_desc}{assign_note}）",
        saved.len()
    );
    let _ = repo
        .append_dataset_activity_log(
            ds.dataset_id,
            "ACTIVATE_GRID",
            &grant.actor_username,
            0,
            &summary,
            &json!({
                "activated_count": saved.len(),
                "grid_mode": spec.grid_config.grid_mode,
                "root_block_px": spec.core_px,
                "target_objects_per_cell": spec.grid_config.target_objects_per_cell,
                "assignees": clean_assignees,
            }),
        )
        .await;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "activatedCount": saved.len(),
            "spec": spec,
            "cells": saved,
        })),
    ))
}

#[derive(Debug, Deserialize)]
struct UpdateDatasetGridCellsPayload {
    #[serde(default)]
    project_id: Option<Uuid>,
    cell_ids: Vec<Uuid>,
    #[serde(default)]
    status: Option<String>,
    /// `Some("username")` 指派给某人，`Some("")` 取消指派，`None` 保持原指派不变
    #[serde(default)]
    assignee: Option<String>,
    #[serde(default)]
    sample_split: Option<String>,
    /// 面向 `classification` 场景分类任务：批量为指定切片格赋类别标签 ID 数组
    #[serde(default)]
    class_ids: Option<Vec<i32>>,
}

async fn api_update_dataset_grid_cells(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<UpdateDatasetGridCellsPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅数据集创建人、管理员或具备「样本编辑 / 样本审核」权限的成员可更新网格任务状态".into(),
        )
        .into());
    }
    if (req.sample_split.is_some() || req.assignee.is_some()) && !grant.can_manage_security {
        return Err(CatalogError::Forbidden(
            "仅样本工程负责人、创建人或管理员可修改责任格类型或指派人员".into(),
        )
        .into());
    }
    let ctx =
        resolve_sample_project_context(repo, &ds, req.project_id.or(q.project_id), q.source_id)
            .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可变更网格标注状态".into(),
        )
        .into());
    }

    let assignee_opt = req.assignee.as_deref().map(|s| {
        let t = s.trim();
        if t.is_empty() { None } else { Some(t) }
    });
    let updated = repo
        .update_dataset_grid_cells_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            &req.cell_ids,
            req.status.as_deref(),
            assignee_opt,
            req.sample_split.as_deref(),
            req.class_ids.as_deref(),
            &grant.actor_username,
            grant.can_review_samples(),
        )
        .await?;

    if !updated.is_empty() {
        let summary = if let Some(ref st) = req.status {
            let st_cn = match st.trim().to_ascii_uppercase().as_str() {
                "COMPLETED" => "已完成",
                "APPROVED" => "已质检通过",
                "IN_PROGRESS" => "标注中",
                _ => "待标注",
            };
            if updated.len() == 1 {
                format!("网格 {} 标记为「{st_cn}」", updated[0].cell_code)
            } else {
                format!("批量将 {} 个网格标记为「{st_cn}」", updated.len())
            }
        } else {
            format!("更新 {} 个网格任务指派/属性", updated.len())
        };
        let _ = repo
            .append_dataset_activity_log(
                ds.dataset_id,
                "UPDATE_GRID",
                &grant.actor_username,
                0,
                &summary,
                &json!({ "updated_count": updated.len(), "status": req.status, "assignee": req.assignee }),
            )
            .await;
    }

    Ok(Json(json!({
        "updatedCount": updated.len(),
        "cells": updated,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct AiExtractGridCellPayload {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    class_id: Option<i32>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    sensitivity: Option<f64>,
    #[serde(default)]
    replace_existing: bool,
    #[serde(default)]
    decloud: Option<bool>,
    #[serde(default)]
    t1_stretch: Option<String>,
    #[serde(default)]
    t2_stretch: Option<String>,
    #[serde(default)]
    bands: Option<String>,
}

async fn api_ai_extract_dataset_grid_cell(
    State(state): State<AppState>,
    Path((code_or_id, cell_id)): Path<(String, Uuid)>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<AiExtractGridCellPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let t_start = std::time::Instant::now();
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_edit_samples() {
        return Err(CatalogError::Forbidden(
            "仅样本工程/数据集创建人、管理员或具备「样本编辑 (sample_edit)」权限的成员可执行 AI 自动提取".into(),
        )
        .into());
    }

    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可执行 AI 自动提取".into(),
        )
        .into());
    }

    let cell = ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        Some(cell_id),
        &grant,
    )
    .await?
    .ok_or_else(|| CatalogError::NotFound(format!("未找到目标责任格: {cell_id}")))?;

    let effective_source_id = cell.source_id.or(ctx.source_id);
    let matched_source = ctx.project.as_ref().and_then(|p| {
        if let Some(sid) = effective_source_id {
            p.sources.iter().find(|s| s.source_id == sid)
        } else {
            p.sources
                .iter()
                .find(|s| s.dataset_id == ctx.anchor_dataset.dataset_id)
        }
    });

    let task_type = ctx
        .project
        .as_ref()
        .map(|p| p.task_type.as_str())
        .unwrap_or(ctx.anchor_dataset.task_type.as_str())
        .trim()
        .to_ascii_lowercase();

    let t1_code = matched_source
        .map(|s| s.dataset_code.clone())
        .unwrap_or_else(|| ctx.anchor_dataset.code.clone());
    let t2_code = matched_source
        .and_then(|s| s.compare_dataset_code.clone())
        .or_else(|| {
            if ds.code != t1_code {
                Some(ds.code.clone())
            } else {
                None
            }
        });

    let active_cid = req
        .class_id
        .filter(|&id| (1..=254).contains(&id))
        .unwrap_or_else(|| {
            ctx.classes
                .iter()
                .find(|c| c.id > 0)
                .map(|c| c.id)
                .unwrap_or(1)
        });
    let active_cname = ctx
        .classes
        .iter()
        .find(|c| c.id == active_cid)
        .map(|c| c.name.clone())
        .unwrap_or_else(|| format!("类别 {active_cid}"));
    let sensitivity = req.sensitivity.unwrap_or(0.5).clamp(0.05, 0.95);
    let model_pref = req
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("auto")
        .to_ascii_lowercase();

    let [cw, cs, ce, cn] = cell.core_bbox;
    if !(cw.is_finite() && cs.is_finite() && ce.is_finite() && cn.is_finite())
        || cw >= ce
        || cs >= cn
    {
        return Err(CatalogError::InvalidInput("责任格空间范围 core_bbox 非法".into()).into());
    }
    let mid_lat = 0.5 * (cs + cn);
    let cell_width_m = (ce - cw).abs() * 111_320.0 * mid_lat.to_radians().cos().max(0.15);
    let gsd_m = (cell_width_m / (cell.block_px.max(64) as f64)).clamp(0.1, 100.0);

    let (_, hrefs_t1) = repo
        .resolve_dataset_mosaic_window_sources(&t1_code, Some(cell.core_bbox))
        .await?;
    let mut paths_t1 = Vec::with_capacity(hrefs_t1.len());
    for h in &hrefs_t1 {
        if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
            paths_t1.push(p);
        }
    }
    if paths_t1.is_empty() {
        return Err(CatalogError::NotFound(format!(
            "责任格 {} 覆盖范围内未找到可用的本地归档 COG 影像（数据集 {}）",
            cell.cell_code, t1_code
        ))
        .into());
    }

    let mut paths_t2 = Vec::new();
    if task_type == "change_detection" {
        let cmp_code = t2_code.as_deref().ok_or_else(|| {
            CatalogError::InvalidInput(
                "当前变化检测样本工程采区尚未配置后时相 (T2) 对比数据集".into(),
            )
        })?;
        let (_, hrefs_t2) = repo
            .resolve_dataset_mosaic_window_sources(cmp_code, Some(cell.core_bbox))
            .await?;
        for h in &hrefs_t2 {
            if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
                paths_t2.push(p);
            }
        }
        if paths_t2.is_empty() {
            return Err(CatalogError::NotFound(format!(
                "责任格 {} 覆盖范围内未找到对比时相 (T2: {}) 的本地归档 COG 影像",
                cell.cell_code, cmp_code
            ))
            .into());
        }
    }

    let decloud_flag = if req.decloud.unwrap_or(true) {
        "1"
    } else {
        "0"
    };
    let default_cd_stretch = if task_type == "change_detection" && gsd_m >= 5.0 {
        Some("s2")
    } else {
        None
    };
    let style_t1 = RasterStyleSpec::parse_with_decloud(
        req.bands.as_deref(),
        req.t1_stretch
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(default_cd_stretch),
        Some(decloud_flag),
    )?;
    let style_t2 = RasterStyleSpec::parse_with_decloud(
        req.bands.as_deref(),
        req.t2_stretch
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(default_cd_stretch),
        Some(decloud_flag),
    )?;

    let render_px = (cell.block_px.clamp(384, 768)) as u32;
    let core_bbox = cell.core_bbox;
    let p1_for_render = paths_t1.clone();
    let p2_for_render = paths_t2.clone();
    let need_t2 = task_type == "change_detection";
    let (t1_png, t2_png) = tokio::task::spawn_blocking(
        move || -> Result<(Vec<u8>, Option<Vec<u8>>), CatalogError> {
            let png1 = render_mosaic_window_in_process(
                &p1_for_render,
                "EPSG:4326",
                core_bbox,
                render_px,
                render_px,
                OutputTileFormat::Png,
                &style_t1,
            )?;
            let png2 = if need_t2 {
                Some(render_mosaic_window_in_process(
                    &p2_for_render,
                    "EPSG:4326",
                    core_bbox,
                    render_px,
                    render_px,
                    OutputTileFormat::Png,
                    &style_t2,
                )?)
            } else {
                None
            };
            Ok((png1, png2))
        },
    )
    .await
    .map_err(|e| CatalogError::Internal(format!("渲染责任格影像窗口线程异常: {e}")))??;

    let mut engine_used = String::new();
    let mut model_used = String::new();
    let mut inference_ms: f64 = 0.0;
    let mut extracted_class_ids: Vec<i32> = Vec::new();
    let mut extracted_features: Vec<Value> = Vec::new();
    let mut sidecar_succeeded = false;

    if model_pref != "builtin_rust"
        && let Some(ref base_url) = state.ai_extract_url
    {
        let cog_t1_strs: Vec<String> = paths_t1
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let cog_t2_strs: Vec<String> = paths_t2
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let mut published_model_spec = Value::Null;
        if let Some(id_or_code) = model_pref.strip_prefix("model:").or_else(|| {
            if model_pref != "auto"
                && model_pref != "sam2"
                && model_pref != "ftw"
                && model_pref != "yolo_obb"
                && model_pref != "cva_sam"
            {
                Some(model_pref.as_str())
            } else {
                None
            }
        }) && let Ok(Some(pm)) = repo.get_ai_model(id_or_code).await
        {
            let full_w = if pm.weights_path.starts_with("builtin://") {
                pm.weights_path.clone()
            } else {
                training_api::resolve_safe_shared_subpath(&state.ai_shared_dir, &pm.weights_path)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| pm.weights_path.clone())
            };
            published_model_spec = json!({
                "model_id": pm.model_id,
                "code": pm.code,
                "version": pm.version,
                "name": pm.name,
                "task_type": pm.task_type,
                "arch_id": pm.arch_id,
                "weights_path": full_w,
                "input_spec": pm.input_spec,
                "label_classes": pm.label_classes,
            });
        }
        let sidecar_body = json!({
            "task_type": task_type,
            "model": model_pref,
            "published_model": published_model_spec,
            "bbox": core_bbox,
            "gsd_m": gsd_m,
            "sensitivity": sensitivity,
            "active_class_id": active_cid,
            "active_class_name": active_cname,
            "label_classes": ctx.classes,
            "t1_cog_paths": cog_t1_strs,
            "t2_cog_paths": cog_t2_strs,
            "image_t1_png_b64": BASE64.encode(&t1_png),
            "image_t2_png_b64": t2_png.as_ref().map(|b| BASE64.encode(b)),
        });
        let endpoint = format!("{base_url}/v1/extract");
        match state
            .ai_http_client
            .post(&endpoint)
            .json(&sidecar_body)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
                Ok(val) if val.get("ok").and_then(Value::as_bool) == Some(true) => {
                    engine_used = val
                        .get("engine")
                        .and_then(Value::as_str)
                        .unwrap_or("gpu_sidecar")
                        .to_string();
                    model_used = val
                        .get("model_used")
                        .and_then(Value::as_str)
                        .unwrap_or("AI-Sidecar")
                        .to_string();
                    inference_ms = val
                        .get("inference_ms")
                        .and_then(Value::as_f64)
                        .unwrap_or_else(|| t_start.elapsed().as_secs_f64() * 1000.0);
                    if let Some(arr) = val.get("class_ids").and_then(Value::as_array) {
                        for item in arr {
                            if let Some(id) = item.as_i64()
                                && (1..=254).contains(&id)
                            {
                                extracted_class_ids.push(id as i32);
                            }
                        }
                    }
                    if let Some(arr) = val.get("features").and_then(Value::as_array) {
                        extracted_features = arr.clone();
                    }
                    sidecar_succeeded = true;
                }
                Ok(other) => {
                    tracing::warn!(
                        endpoint = %endpoint,
                        body = %other,
                        "外部 AI 提取服务返回非预期载荷，自动回退至内置纯 Rust 提取引擎"
                    );
                }
                Err(err) => {
                    tracing::warn!(
                        endpoint = %endpoint,
                        error = %err,
                        "解析外部 AI 提取服务响应失败，自动回退至内置纯 Rust 提取引擎"
                    );
                }
            },
            Ok(resp) => {
                let status = resp.status();
                let err_txt = resp.text().await.unwrap_or_default();
                tracing::warn!(
                    endpoint = %endpoint,
                    status = %status,
                    detail = %err_txt,
                    "外部 AI 提取服务响应非 2xx，自动回退至内置纯 Rust 提取引擎"
                );
            }
            Err(err) => {
                tracing::warn!(
                    endpoint = %endpoint,
                    error = %err,
                    "外部 GPU AI 提取微服务未在线，自动回退至内置纯 Rust 提取引擎"
                );
            }
        }
    }

    if !sidecar_succeeded {
        let t0_fb = std::time::Instant::now();
        let task_clone = task_type.clone();
        let cname_clone = active_cname.clone();
        let classes_clone = ctx.classes.clone();
        let fb_res = tokio::task::spawn_blocking(move || {
            catalog_tile::extract_cell_features_builtin_from_png(&catalog_tile::BuiltinExtractRequest {
                task_type: &task_clone,
                bbox: core_bbox,
                gsd_m,
                sensitivity,
                active_class_id: active_cid,
                active_class_name: &cname_clone,
                label_classes: &classes_clone,
                t1_png: &t1_png,
                t2_png: t2_png.as_deref(),
            })
        })
        .await
        .map_err(|e| CatalogError::Internal(format!("内置 AI 提取线程异常: {e}")))??;

        engine_used = fb_res.engine;
        model_used = fb_res.model_used;
        inference_ms = (t0_fb.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
        extracted_class_ids = fb_res.class_ids;
        extracted_features = fb_res.features;
    }

    if task_type == "classification" {
        let mut merged_cids = if req.replace_existing {
            Vec::new()
        } else {
            cell.class_ids.clone()
        };
        let next_ids = if extracted_class_ids.is_empty() {
            vec![active_cid]
        } else {
            extracted_class_ids
        };
        for cid in next_ids {
            if !merged_cids.contains(&cid) {
                merged_cids.push(cid);
            }
        }
        let next_status = if cell.status == "PENDING" {
            Some("IN_PROGRESS")
        } else {
            None
        };
        let updated_cells = repo
            .update_dataset_grid_cells_scoped(
                ctx.anchor_dataset.dataset_id,
                ctx.project_id,
                &[cell.cell_id],
                next_status,
                None,
                None,
                Some(&merged_cids),
                &grant.actor_username,
                grant.can_review_samples(),
            )
            .await?;
        let summary = format!(
            "责任格 {} AI 场景自动分类 ({model_used}) 识别 {} 个标签",
            cell.cell_code,
            merged_cids.len()
        );
        let _ = repo
            .append_dataset_activity_log(
                ds.dataset_id,
                "UPDATE_GRID",
                &grant.actor_username,
                0,
                &summary,
                &json!({
                    "cell_id": cell.cell_id,
                    "cell_code": cell.cell_code,
                    "engine": engine_used,
                    "model_used": model_used,
                    "class_ids": merged_cids,
                }),
            )
            .await;
        emit_system_log(
            &state,
            "sample",
            "INFO",
            "AI_EXTRACT_CELL",
            &grant.actor_username,
            Some(&cell.cell_code),
            summary,
            json!({
                "dataset_code": ds.code,
                "project_id": ctx.project_id,
                "cell_id": cell.cell_id,
                "task_type": task_type,
                "engine": engine_used,
                "model_used": model_used,
                "inference_ms": inference_ms,
                "class_ids": merged_cids,
            }),
        );
        return Ok(Json(json!({
            "ok": true,
            "taskType": task_type,
            "cellId": cell.cell_id,
            "cellCode": cell.cell_code,
            "engine": engine_used,
            "modelUsed": model_used,
            "inferenceMs": inference_ms,
            "extractedCount": merged_cids.len(),
            "clippedCount": 0,
            "classIds": merged_cids,
            "updatedCell": updated_cells.first(),
            "samples": [],
            "featureCollection": {
                "type": "FeatureCollection",
                "features": [],
            }
        })));
    }

    let mut replaced_before_samples = Vec::new();
    let mut replaced_updated_samples = Vec::new();
    let mut replaced_deleted_ids = Vec::new();
    if req.replace_existing {
        let cell_box_poly = json!({
            "type": "Polygon",
            "coordinates": [[[cw, cs], [ce, cs], [ce, cn], [cw, cn], [cw, cs]]],
        });
        let (before_s, updated_s, del_ids) = repo
            .erase_dataset_samples_by_polygon_scoped(
                ctx.anchor_dataset.dataset_id,
                ctx.project_id,
                &cell_box_poly,
                None,
            )
            .await?;
        replaced_before_samples = before_s;
        replaced_updated_samples = updated_s;
        replaced_deleted_ids = del_ids;
    }

    let mut batch: Vec<NewDatasetSampleInput> = Vec::with_capacity(extracted_features.len());
    for feat in &extracted_features {
        if let Some(mut item) = match_geojson_feature_to_sample_input(
            feat,
            &ctx.classes,
            active_cid,
            &cell.sample_split,
            "ANNOTATION",
        ) {
            let mut props_map = match item.properties.take() {
                Some(Value::Object(m)) => m,
                _ => serde_json::Map::new(),
            };
            props_map.insert("ai_extracted".into(), json!(true));
            props_map.insert("ai_model".into(), json!(&model_used));
            props_map.insert("ai_engine".into(), json!(&engine_used));
            props_map.insert("cell_code".into(), json!(&cell.cell_code));
            item.properties = Some(Value::Object(props_map));
            batch.push(item);
        }
    }

    let (inserted, clipped_count) = if batch.is_empty() {
        (Vec::new(), 0_usize)
    } else {
        match repo
            .insert_dataset_samples_batch_scoped_full(
                ctx.anchor_dataset.dataset_id,
                ctx.project_id,
                effective_source_id,
                &ctx.classes,
                &batch,
                &grant.actor_username,
                true,
                false,
            )
            .await
        {
            Ok((ins, _rep, clipped)) => (ins, clipped),
            Err(CatalogError::InvalidInput(msg))
                if batch.len() == 1 && msg.contains("完全位于已有图斑内部") =>
            {
                (Vec::new(), 0_usize)
            }
            Err(err) => return Err(err.into()),
        }
    };

    let mut updated_cell = None;
    if !inserted.is_empty() && cell.status == "PENDING" {
        if let Ok(mut cells) = repo
            .update_dataset_grid_cells_scoped(
                ctx.anchor_dataset.dataset_id,
                ctx.project_id,
                &[cell.cell_id],
                Some("IN_PROGRESS"),
                None,
                None,
                None,
                &grant.actor_username,
                grant.can_review_samples(),
            )
            .await
        {
            updated_cell = cells.pop();
        }
    }

    let delta = (inserted.len() as i32) - (replaced_deleted_ids.len() as i32);
    let summary = format!(
        "责任格 {} AI 自动提取 ({model_used}) 新增 {} 个「{}」对象",
        cell.cell_code,
        inserted.len(),
        active_cname
    );
    if !inserted.is_empty() || !replaced_deleted_ids.is_empty() {
        let _ = repo
            .append_dataset_activity_log(
                ds.dataset_id,
                "ADD_SAMPLES",
                &grant.actor_username,
                delta,
                &summary,
                &json!({
                    "cell_id": cell.cell_id,
                    "cell_code": cell.cell_code,
                    "engine": engine_used,
                    "model_used": model_used,
                    "inference_ms": inference_ms,
                    "added_count": inserted.len(),
                    "clipped_count": clipped_count,
                    "replaced_deleted_count": replaced_deleted_ids.len(),
                }),
            )
            .await;
    }
    emit_system_log(
        &state,
        "sample",
        "INFO",
        "AI_EXTRACT_CELL",
        &grant.actor_username,
        Some(&cell.cell_code),
        &summary,
        json!({
            "dataset_code": ds.code,
            "project_id": ctx.project_id,
            "cell_id": cell.cell_id,
            "task_type": task_type,
            "engine": engine_used,
            "model_used": model_used,
            "inference_ms": inference_ms,
            "extracted_count": inserted.len(),
            "clipped_count": clipped_count,
        }),
    );

    let features: Vec<Value> = inserted.iter().map(sample_to_geojson_feature).collect();
    Ok(Json(json!({
        "ok": true,
        "taskType": task_type,
        "cellId": cell.cell_id,
        "cellCode": cell.cell_code,
        "engine": engine_used,
        "modelUsed": model_used,
        "inferenceMs": inference_ms,
        "extractedCount": inserted.len(),
        "clippedCount": clipped_count,
        "replacedBeforeSamples": replaced_before_samples,
        "replacedUpdatedSamples": replaced_updated_samples,
        "replacedDeletedIds": replaced_deleted_ids,
        "updatedCell": updated_cell,
        "samples": inserted,
        "featureCollection": {
            "type": "FeatureCollection",
            "features": features,
        }
    })))
}

#[derive(Debug, Deserialize)]
struct AssignUnassignedGridCellsPayload {
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    assignees: Vec<String>,
}

async fn api_assign_unassigned_dataset_grid(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<AssignUnassignedGridCellsPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    if !grant.can_manage_security {
        return Err(CatalogError::Forbidden(
            "仅样本工程负责人、创建人或管理员可分配责任格".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程已锁定版本，需先解锁后方可分配责任格".into(),
        )
        .into());
    }

    let assign_source_filter = if ctx.project_id.is_some() {
        None
    } else {
        ctx.source_id
    };
    let updated = repo
        .assign_unassigned_grid_cells_evenly_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            assign_source_filter,
            &req.assignees,
            &grant.actor_username,
        )
        .await?;

    if !updated.is_empty() {
        let summary = format!(
            "将 {} 个未分配责任格平均分配给 {}",
            updated.len(),
            req.assignees.join(", ")
        );
        let _ = repo
            .append_dataset_activity_log(
                ds.dataset_id,
                "ASSIGN_GRID",
                &grant.actor_username,
                0,
                &summary,
                &json!({
                    "assigned_count": updated.len(),
                    "assignees": req.assignees,
                }),
            )
            .await;
    }

    Ok(Json(json!({
        "assignedCount": updated.len(),
        "cells": updated,
    })))
}

#[derive(Debug, Deserialize)]
struct MlAssistKMeansRequest {
    cell_id: Uuid,
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    k: Option<usize>,
    #[serde(default)]
    include_texture: Option<bool>,
    #[serde(default)]
    min_area_m2: Option<f64>,
    #[serde(default)]
    max_dim: Option<usize>,
    #[serde(default)]
    sensor_hint: Option<String>,
    #[serde(default)]
    imagery_source: Option<String>,
    #[serde(default)]
    basemap_url: Option<String>,
    #[serde(default)]
    basemap_image_base64: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MlAssistScribbleInput {
    class_id: i32,
    geometry: Value,
}

#[derive(Debug, Deserialize)]
struct MlAssistRfTrainPredictRequest {
    cell_id: Uuid,
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    scribbles: Vec<MlAssistScribbleInput>,
    #[serde(default)]
    n_trees: Option<usize>,
    #[serde(default)]
    min_confidence: Option<f32>,
    #[serde(default)]
    min_area_m2: Option<f64>,
    #[serde(default)]
    max_dim: Option<usize>,
    #[serde(default)]
    include_texture: Option<bool>,
    #[serde(default)]
    sensor_hint: Option<String>,
    #[serde(default)]
    imagery_source: Option<String>,
    #[serde(default)]
    basemap_url: Option<String>,
    #[serde(default)]
    basemap_image_base64: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MlAssistRfPredictCellsRequest {
    model_token: Uuid,
    cell_ids: Vec<Uuid>,
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    source_id: Option<Uuid>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    min_confidence: Option<f32>,
    #[serde(default)]
    min_area_m2: Option<f64>,
    #[serde(default)]
    max_dim: Option<usize>,
    #[serde(default)]
    include_texture: Option<bool>,
    #[serde(default)]
    sensor_hint: Option<String>,
    #[serde(default)]
    imagery_source: Option<String>,
    #[serde(default)]
    basemap_url: Option<String>,
    #[serde(default)]
    basemap_images_base64: Option<std::collections::HashMap<String, String>>,
}

fn build_ml_sensor_hint(explicit: Option<&str>, ds: &ModelDataset) -> String {
    let mut parts = Vec::new();
    if let Some(s) = explicit
        && !s.trim().is_empty()
    {
        parts.push(s.trim().to_string());
    }
    if !ds.name.trim().is_empty() {
        parts.push(ds.name.clone());
    }
    if let Some(ref desc) = ds.description
        && !desc.trim().is_empty()
    {
        parts.push(desc.clone());
    }
    parts.join(" ")
}

async fn resolve_ml_cell_raster_paths(
    state: &AppState,
    repo: &CatalogRepository,
    ds: &ModelDataset,
    ctx: &ResolvedSampleProjectContext,
    cell: &DatasetGridCell,
) -> Result<(Vec<PathBuf>, Vec<PathBuf>, String, f64), CatalogError> {
    let [cw, cs, ce, cn] = cell.core_bbox;
    if !(cw.is_finite() && cs.is_finite() && ce.is_finite() && cn.is_finite())
        || cw >= ce
        || cs >= cn
    {
        return Err(CatalogError::InvalidInput("责任格空间范围 core_bbox 非法".into()));
    }
    let mid_lat = 0.5 * (cs + cn);
    let cell_width_m = (ce - cw).abs() * 111_320.0 * mid_lat.to_radians().cos().max(0.15);
    let gsd_m = (cell_width_m / (cell.block_px.max(64) as f64)).clamp(0.1, 100.0);

    let effective_source_id = cell.source_id.or(ctx.source_id);
    let matched_source = ctx.project.as_ref().and_then(|p| {
        if let Some(sid) = effective_source_id {
            p.sources.iter().find(|s| s.source_id == sid)
        } else {
            p.sources
                .iter()
                .find(|s| s.dataset_id == ctx.anchor_dataset.dataset_id)
        }
    });
    let task_type = ctx
        .project
        .as_ref()
        .map(|p| p.task_type.as_str())
        .unwrap_or(ctx.anchor_dataset.task_type.as_str())
        .trim()
        .to_ascii_lowercase();
    let t1_code = matched_source
        .map(|s| s.dataset_code.clone())
        .unwrap_or_else(|| ctx.anchor_dataset.code.clone());
    let t2_code = matched_source
        .and_then(|s| s.compare_dataset_code.clone())
        .or_else(|| {
            if ds.code != t1_code {
                Some(ds.code.clone())
            } else {
                None
            }
        });

    let (_, hrefs_t1) = repo
        .resolve_dataset_mosaic_window_sources(&t1_code, Some(cell.core_bbox))
        .await?;
    let mut paths_t1 = Vec::with_capacity(hrefs_t1.len());
    for h in &hrefs_t1 {
        if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
            paths_t1.push(p);
        }
    }
    if paths_t1.is_empty() {
        return Err(CatalogError::NotFound(format!(
            "责任格 {} 覆盖范围内未找到可用的本地归档 COG 影像（数据集 {}）",
            cell.cell_code, t1_code
        )));
    }

    let mut paths_t2 = Vec::new();
    if task_type == "change_detection"
        && let Some(cmp_code) = t2_code.as_deref()
        && let Ok((_, hrefs_t2)) = repo
            .resolve_dataset_mosaic_window_sources(cmp_code, Some(cell.core_bbox))
            .await
    {
        for h in &hrefs_t2 {
            if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
                paths_t2.push(p);
            }
        }
    }

    Ok((paths_t1, paths_t2, task_type, gsd_m))
}

fn bing_quadkey(x: u32, y: u32, z: u32) -> String {
    let mut out = String::with_capacity(z as usize);
    for i in (1..=z).rev() {
        let mask = 1_u32 << (i - 1);
        let mut digit = b'0';
        if (x & mask) != 0 {
            digit += 1;
        }
        if (y & mask) != 0 {
            digit += 2;
        }
        out.push(digit as char);
    }
    out
}

fn lon_lat_to_mercator_tile_f64(lon: f64, lat: f64, z: u32) -> (f64, f64) {
    let n = (1_u64 << z) as f64;
    let x = ((lon + 180.0) / 360.0) * n;
    let lat_rad = lat.clamp(-85.05112878, 85.05112878).to_radians();
    let y = (1.0 - (lat_rad.tan() + 1.0 / lat_rad.cos()).ln() / std::f64::consts::PI) * 0.5 * n;
    (x, y)
}

fn decode_ml_basemap_image_base64(
    b64: &str,
    bbox_4326: [f64; 4],
    max_dim: usize,
) -> Result<(Vec<u8>, usize, usize, f64), CatalogError> {
    let [w_lon, s_lat, e_lon, n_lat] = bbox_4326;
    if !(w_lon.is_finite() && s_lat.is_finite() && e_lon.is_finite() && n_lat.is_finite())
        || w_lon >= e_lon
        || s_lat >= n_lat
    {
        return Err(CatalogError::InvalidInput("责任格空间范围 core_bbox 非法".into()));
    }
    let trimmed = b64.trim();
    let payload = if let Some(idx) = trimmed.find("base64,") {
        &trimmed[idx + 7..]
    } else {
        trimmed
    };
    if payload.is_empty() {
        return Err(CatalogError::InvalidInput("前端上传的底图影像为空".into()));
    }
    let bytes = BASE64
        .decode(payload)
        .map_err(|e| CatalogError::InvalidInput(format!("前端底图 Base64 解码失败: {e}")))?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| CatalogError::InvalidInput(format!("前端底图图像格式解析失败: {e}")))?
        .to_rgb8();

    let span_lon = (e_lon - w_lon).abs().max(1e-7);
    let span_lat = (n_lat - s_lat).abs().max(1e-7);
    let mid_lat = 0.5 * (s_lat + n_lat);
    let mid_lat_cos = mid_lat.to_radians().cos().abs().max(0.15);
    let aspect = (span_lon * mid_lat_cos) / span_lat;
    let clamped_max = max_dim.clamp(64, 1024);
    let (out_w, out_h) = if aspect >= 1.0 {
        (
            clamped_max,
            ((clamped_max as f64 / aspect).round() as usize).clamp(32, clamped_max),
        )
    } else {
        (
            ((clamped_max as f64 * aspect).round() as usize).clamp(32, clamped_max),
            clamped_max,
        )
    };

    let final_rgb = if img.width() as usize != out_w || img.height() as usize != out_h {
        image::imageops::resize(
            &img,
            out_w as u32,
            out_h as u32,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };

    let cell_width_m = span_lon * 111_320.0 * mid_lat_cos;
    let approx_gsd_m = (cell_width_m / (out_w as f64)).clamp(0.15, 50.0);
    Ok((final_rgb.into_raw(), out_w, out_h, approx_gsd_m))
}

async fn fetch_ml_basemap_cell_rgb(
    state: &AppState,
    bbox_4326: [f64; 4],
    max_dim: usize,
    basemap_url: Option<&str>,
) -> Result<(Vec<u8>, usize, usize, f64), CatalogError> {
    let [w_lon, s_lat, e_lon, n_lat] = bbox_4326;
    if !(w_lon.is_finite() && s_lat.is_finite() && e_lon.is_finite() && n_lat.is_finite())
        || w_lon >= e_lon
        || s_lat >= n_lat
    {
        return Err(CatalogError::InvalidInput("责任格空间范围 core_bbox 非法".into()));
    }

    let tpl = basemap_url
        .map(str::trim)
        .filter(|u| {
            (u.starts_with("http://") || u.starts_with("https://"))
                && ((u.contains("{z}") && u.contains("{x}") && u.contains("{y}"))
                    || u.contains("{q}"))
        })
        .unwrap_or("https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}");

    let span_lon = (e_lon - w_lon).abs().max(1e-7);
    let span_lat = (n_lat - s_lat).abs().max(1e-7);
    let mid_lat = 0.5 * (s_lat + n_lat);
    let mid_lat_cos = mid_lat.to_radians().cos().abs().max(0.15);
    let aspect = (span_lon * mid_lat_cos) / span_lat;
    let clamped_max = max_dim.clamp(64, 1024);
    let (out_w, out_h) = if aspect >= 1.0 {
        (
            clamped_max,
            ((clamped_max as f64 / aspect).round() as usize).clamp(32, clamped_max),
        )
    } else {
        (
            ((clamped_max as f64 * aspect).round() as usize).clamp(32, clamped_max),
            clamped_max,
        )
    };

    // 选择最优瓦片缩放级别（最高 18 级，确保瓦片数 <= 6x6 = 36 块以保证秒级响应）
    let mut best_z = 12_u32;
    for z in (12..=18_u32).rev() {
        let (fx0, fy0) = lon_lat_to_mercator_tile_f64(w_lon, n_lat, z);
        let (fx1, fy1) = lon_lat_to_mercator_tile_f64(e_lon, s_lat, z);
        let tx0 = fx0.floor().max(0.0) as u32;
        let ty0 = fy0.floor().max(0.0) as u32;
        let tx1 = fx1.floor().max(0.0) as u32;
        let ty1 = fy1.floor().max(0.0) as u32;
        let nx = tx1.saturating_sub(tx0) + 1;
        let ny = ty1.saturating_sub(ty0) + 1;
        if nx <= 6 && ny <= 6 {
            best_z = z;
            break;
        }
    }

    let (fx0, fy0) = lon_lat_to_mercator_tile_f64(w_lon, n_lat, best_z);
    let (fx1, fy1) = lon_lat_to_mercator_tile_f64(e_lon, s_lat, best_z);
    let max_tile = (1_u32 << best_z).saturating_sub(1);
    let tx0 = (fx0.floor().max(0.0) as u32).min(max_tile);
    let ty0 = (fy0.floor().max(0.0) as u32).min(max_tile);
    let tx1 = (fx1.floor().max(0.0) as u32).min(max_tile);
    let ty1 = (fy1.floor().max(0.0) as u32).min(max_tile);
    let nx = (tx1.saturating_sub(tx0) + 1) as usize;
    let ny = (ty1.saturating_sub(ty0) + 1) as usize;

    let mut mosaic = image::RgbImage::new((nx * 256) as u32, (ny * 256) as u32);
    let mut fetched_ok = 0usize;

    let mut join_set = tokio::task::JoinSet::new();
    for ty in ty0..=ty1 {
        for tx in tx0..=tx1 {
            let url = tpl
                .replace("{z}", &best_z.to_string())
                .replace("{x}", &tx.to_string())
                .replace("{y}", &ty.to_string())
                .replace("{q}", &bing_quadkey(tx, ty, best_z));
            let client = state.ai_http_client.clone();
            let ix = (tx - tx0) as u32;
            let iy = (ty - ty0) as u32;
            join_set.spawn(async move {
                let resp = client
                    .get(&url)
                    .header(
                        reqwest::header::USER_AGENT,
                        "Mozilla/5.0 (compatible; ImageBot/1.0)",
                    )
                    .timeout(Duration::from_secs(12))
                    .send()
                    .await
                    .ok()?;
                if !resp.status().is_success() {
                    return None;
                }
                let bytes = resp.bytes().await.ok()?;
                let img = image::load_from_memory(&bytes).ok()?.to_rgb8();
                Some((ix, iy, img))
            });
        }
    }

    while let Some(res) = join_set.join_next().await {
        if let Ok(Some((ix, iy, tile_img))) = res {
            let resized = if tile_img.width() != 256 || tile_img.height() != 256 {
                image::imageops::resize(&tile_img, 256, 256, image::imageops::FilterType::Triangle)
            } else {
                tile_img
            };
            image::imageops::overlay(&mut mosaic, &resized, (ix * 256) as i64, (iy * 256) as i64);
            fetched_ok += 1;
        }
    }

    if fetched_ok == 0 {
        return Err(CatalogError::Internal(
            "拉取高清底图瓦片失败（请检查服务端网络是否可访问当前底图源）".into(),
        ));
    }

    let crop_x0 = (((fx0 - tx0 as f64) * 256.0).floor().max(0.0) as u32).min(mosaic.width().saturating_sub(1));
    let crop_y0 = (((fy0 - ty0 as f64) * 256.0).floor().max(0.0) as u32).min(mosaic.height().saturating_sub(1));
    let crop_x1 = (((fx1 - tx0 as f64) * 256.0).ceil().max((crop_x0 + 1) as f64) as u32).min(mosaic.width());
    let crop_y1 = (((fy1 - ty0 as f64) * 256.0).ceil().max((crop_y0 + 1) as f64) as u32).min(mosaic.height());
    let crop_w = crop_x1.saturating_sub(crop_x0).max(1);
    let crop_h = crop_y1.saturating_sub(crop_y0).max(1);

    let sub = image::imageops::crop_imm(&mosaic, crop_x0, crop_y0, crop_w, crop_h).to_image();
    let final_rgb = image::imageops::resize(
        &sub,
        out_w as u32,
        out_h as u32,
        image::imageops::FilterType::Triangle,
    );

    let cell_width_m = span_lon * 111_320.0 * mid_lat_cos;
    let approx_gsd_m = (cell_width_m / (out_w as f64)).clamp(0.15, 50.0);
    Ok((final_rgb.into_raw(), out_w, out_h, approx_gsd_m))
}

async fn api_ml_assist_kmeans(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<MlAssistKMeansRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    let cell = ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        Some(req.cell_id),
        &grant,
    )
    .await?
    .ok_or_else(|| CatalogError::NotFound(format!("未找到目标责任格: {}", req.cell_id)))?;

    let use_basemap = req
        .imagery_source
        .as_deref()
        .map(|s| s.eq_ignore_ascii_case("basemap"))
        .unwrap_or(false);
    let task_type = ctx
        .project
        .as_ref()
        .map(|p| p.task_type.as_str())
        .unwrap_or(ctx.anchor_dataset.task_type.as_str())
        .trim()
        .to_ascii_lowercase();
    let sensor_hint = build_ml_sensor_hint(req.sensor_hint.as_deref(), &ds);
    let max_dim = req.max_dim.unwrap_or(512).clamp(128, 1024);
    let include_texture = req.include_texture.unwrap_or(true);
    let k = req.k.unwrap_or(6).clamp(2, 12);
    let min_area_m2 = req.min_area_m2.unwrap_or(25.0).max(0.0);
    let bbox = cell.core_bbox;
    let as_obb = task_type == "detection";

    let (basemap_rgb_opt, basemap_capture_mode) = if use_basemap {
        if let Some(b64) = req.basemap_image_base64.as_deref()
            && let Ok(decoded) = decode_ml_basemap_image_base64(b64, bbox, max_dim)
        {
            (Some(decoded), Some("client_canvas"))
        } else {
            (
                Some(
                    fetch_ml_basemap_cell_rgb(&state, bbox, max_dim, req.basemap_url.as_deref())
                        .await?,
                ),
                Some("server_fetch"),
            )
        }
    } else {
        (None, None)
    };
    let (paths_t1, paths_t2, gsd_m) = if let Some((_, _, _, bm_gsd)) = &basemap_rgb_opt {
        (Vec::new(), Vec::new(), *bm_gsd)
    } else {
        let (p1, p2, _, g) = resolve_ml_cell_raster_paths(&state, repo, &ds, &ctx, &cell).await?;
        (p1, p2, g)
    };

    let _permit = state
        .ml_assist_sem
        .acquire()
        .await
        .map_err(|e| CatalogError::Internal(format!("获取 ML 计算许可失败: {e}")))?;

    let km_res = tokio::task::spawn_blocking(move || {
        let stack = if let Some((rgb, w, h, _)) = basemap_rgb_opt {
            catalog_tile::extract_rgb_buffer_feature_stack(&rgb, w, h, bbox, include_texture)?
        } else {
            let t2_opt = if paths_t2.is_empty() {
                None
            } else {
                Some(paths_t2.as_slice())
            };
            catalog_tile::extract_cell_feature_stack(
                &paths_t1,
                t2_opt,
                bbox,
                &sensor_hint,
                max_dim,
                include_texture,
            )?
        };
        catalog_tile::run_kmeans_clustering(
            &stack,
            &catalog_tile::KMeansConfig {
                k,
                min_area_m2,
                gsd_m,
                as_obb,
                ..Default::default()
            },
        )
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("K-Means 聚类线程异常: {e}")))??;

    Ok(Json(json!({
        "ok": true,
        "cellId": cell.cell_id,
        "cellCode": cell.cell_code,
        "engine": km_res.engine,
        "modality": km_res.modality,
        "modalityLabel": km_res.modality_label,
        "bandCount": km_res.band_count,
        "bitemporal": km_res.bitemporal,
        "featureNames": km_res.feature_names,
        "k": km_res.k,
        "iterations": km_res.iterations,
        "elapsedMs": km_res.elapsed_ms,
        "basemapCaptureMode": basemap_capture_mode,
        "clusters": km_res.clusters,
        "featureCollection": {
            "type": "FeatureCollection",
            "features": km_res.features,
        }
    })))
}

async fn api_ml_assist_rf_train_predict(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<MlAssistRfTrainPredictRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;
    let cell = ensure_grid_cell_editable_if_specified(
        repo,
        ctx.anchor_dataset.dataset_id,
        ctx.project_id,
        Some(req.cell_id),
        &grant,
    )
    .await?
    .ok_or_else(|| CatalogError::NotFound(format!("未找到目标责任格: {}", req.cell_id)))?;

    let use_basemap = req
        .imagery_source
        .as_deref()
        .map(|s| s.eq_ignore_ascii_case("basemap"))
        .unwrap_or(false);
    let basemap_url_saved = req.basemap_url.clone();
    let task_type = ctx
        .project
        .as_ref()
        .map(|p| p.task_type.as_str())
        .unwrap_or(ctx.anchor_dataset.task_type.as_str())
        .trim()
        .to_ascii_lowercase();
    let existing_samples = repo
        .list_dataset_samples_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            Some(cell.core_bbox),
        )
        .await?;

    let polygons: Vec<(i32, Value)> = existing_samples
        .into_iter()
        .filter(|s| s.feature_kind != "ROI_BOX" && (1..=254).contains(&s.class_id))
        .map(|s| (s.class_id, s.geometry))
        .collect();
    let scribbles: Vec<(i32, Value)> = req
        .scribbles
        .into_iter()
        .filter(|s| (1..=254).contains(&s.class_id))
        .map(|s| (s.class_id, s.geometry))
        .collect();

    let sensor_hint = build_ml_sensor_hint(req.sensor_hint.as_deref(), &ds);
    let max_dim = req.max_dim.unwrap_or(512).clamp(128, 1024);
    let include_texture = req.include_texture.unwrap_or(true);
    let n_trees = req.n_trees.unwrap_or(64).clamp(16, 128);
    let min_confidence = req.min_confidence.unwrap_or(0.50).clamp(0.1, 0.99);
    let min_area_m2 = req.min_area_m2.unwrap_or(25.0).max(0.0);
    let bbox = cell.core_bbox;
    let as_obb = task_type == "detection";

    let (basemap_rgb_opt, basemap_capture_mode) = if use_basemap {
        if let Some(b64) = req.basemap_image_base64.as_deref()
            && let Ok(decoded) = decode_ml_basemap_image_base64(b64, bbox, max_dim)
        {
            (Some(decoded), Some("client_canvas"))
        } else {
            (
                Some(
                    fetch_ml_basemap_cell_rgb(&state, bbox, max_dim, req.basemap_url.as_deref())
                        .await?,
                ),
                Some("server_fetch"),
            )
        }
    } else {
        (None, None)
    };
    let (paths_t1, paths_t2, gsd_m) = if let Some((_, _, _, bm_gsd)) = &basemap_rgb_opt {
        (Vec::new(), Vec::new(), *bm_gsd)
    } else {
        let (p1, p2, _, g) = resolve_ml_cell_raster_paths(&state, repo, &ds, &ctx, &cell).await?;
        (p1, p2, g)
    };

    let _permit = state
        .ml_assist_sem
        .acquire()
        .await
        .map_err(|e| CatalogError::Internal(format!("获取 ML 计算许可失败: {e}")))?;

    let (trained_model, pred_res) = tokio::task::spawn_blocking(move || {
        let stack = if let Some((rgb, w, h, _)) = basemap_rgb_opt {
            catalog_tile::extract_rgb_buffer_feature_stack(&rgb, w, h, bbox, include_texture)?
        } else {
            let t2_opt = if paths_t2.is_empty() {
                None
            } else {
                Some(paths_t2.as_slice())
            };
            catalog_tile::extract_cell_feature_stack(
                &paths_t1,
                t2_opt,
                bbox,
                &sensor_hint,
                max_dim,
                include_texture,
            )?
        };
        let labels = catalog_tile::rasterize_training_labels_on_grid(
            bbox,
            stack.w,
            stack.h,
            &polygons,
            &scribbles,
        );
        let cfg = catalog_tile::RfTrainConfig {
            n_trees,
            min_confidence,
            min_area_m2,
            gsd_m,
            as_obb,
            ..Default::default()
        };
        let (model, train_counts) = catalog_tile::train_random_forest(&stack, &labels, &cfg)?;
        let pred = catalog_tile::predict_with_random_forest(
            &model,
            &stack,
            Some(&train_counts),
            min_confidence,
            min_area_m2,
            gsd_m,
            as_obb,
            false,
        )?;
        Ok::<_, CatalogError>((model, pred))
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("随机森林训练推理线程异常: {e}")))??;

    // 写入会话级 LRU 缓存（上限 32 个模型，TTL 30 分钟）
    let model_token = Uuid::new_v4();
    {
        let mut cache = state.rf_model_cache.write().await;
        let now = std::time::Instant::now();
        cache.retain(|_, v| now.duration_since(v.last_used).as_secs() <= 1800);
        if cache.len() >= 32
            && let Some(oldest_key) = cache
                .iter()
                .min_by_key(|(_, v)| v.last_used)
                .map(|(k, _)| *k)
        {
            cache.remove(&oldest_key);
        }
        cache.insert(
            model_token,
            CachedRfModelEntry {
                model: Arc::new(trained_model),
                use_basemap,
                basemap_url: basemap_url_saved,
                last_used: now,
            },
        );
    }

    Ok(Json(json!({
        "ok": true,
        "modelToken": model_token,
        "cellId": cell.cell_id,
        "cellCode": cell.cell_code,
        "engine": pred_res.engine,
        "modality": pred_res.modality,
        "modalityLabel": pred_res.modality_label,
        "bandCount": pred_res.band_count,
        "bitemporal": pred_res.bitemporal,
        "featureNames": pred_res.feature_names,
        "nTrees": pred_res.n_trees,
        "oobAccuracy": pred_res.oob_accuracy,
        "trainSampleCount": pred_res.train_sample_count,
        "meanConfidence": pred_res.mean_confidence,
        "meanEntropy": pred_res.mean_entropy,
        "elapsedMs": pred_res.elapsed_ms,
        "basemapCaptureMode": basemap_capture_mode,
        "classSummaries": pred_res.class_summaries,
        "featureCollection": {
            "type": "FeatureCollection",
            "features": pred_res.features,
        }
    })))
}

async fn api_ml_assist_rf_predict_cells(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<MlAssistRfPredictCellsRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant = authorize_sample_or_dataset_access(
        &state,
        repo,
        &ds,
        req.project_id.or(q.project_id),
        &headers,
        q_tok,
        true,
    )
    .await?;
    let ctx = resolve_sample_project_context(
        repo,
        &ds,
        req.project_id.or(q.project_id),
        req.source_id.or(q.source_id),
    )
    .await?;

    let (cached_model, model_use_basemap, model_basemap_url) = {
        let mut cache = state.rf_model_cache.write().await;
        let entry = cache.get_mut(&req.model_token).ok_or_else(|| {
            CatalogError::NotFound("随机森林会话模型已过期或不存在，请重新训练".into())
        })?;
        entry.last_used = std::time::Instant::now();
        (entry.model.clone(), entry.use_basemap, entry.basemap_url.clone())
    };
    let use_basemap = req
        .imagery_source
        .as_deref()
        .map(|s| s.eq_ignore_ascii_case("basemap"))
        .unwrap_or(model_use_basemap);
    let eff_basemap_url = req.basemap_url.as_deref().or(model_basemap_url.as_deref());
    let task_type_default = ctx
        .project
        .as_ref()
        .map(|p| p.task_type.as_str())
        .unwrap_or(ctx.anchor_dataset.task_type.as_str())
        .trim()
        .to_ascii_lowercase();

    if req.cell_ids.is_empty() {
        return Err(CatalogError::InvalidInput("请至少指定 1 个待预测责任格".into()).into());
    }
    let sensor_hint = build_ml_sensor_hint(req.sensor_hint.as_deref(), &ds);
    let max_dim = req.max_dim.unwrap_or(512).clamp(128, 1024);
    let include_texture = req.include_texture.unwrap_or(true);
    let min_confidence = req.min_confidence.unwrap_or(0.55).clamp(0.1, 0.99);
    let min_area_m2 = req.min_area_m2.unwrap_or(25.0).max(0.0);
    let uncertainty_only = req.mode.as_deref() == Some("uncertainty_only");

    let _permit = state
        .ml_assist_sem
        .acquire()
        .await
        .map_err(|e| CatalogError::Internal(format!("获取 ML 计算许可失败: {e}")))?;

    let mut results = Vec::new();
    for &cid in req.cell_ids.iter().take(20) {
        let Ok(Some(cell)) = ensure_grid_cell_editable_if_specified(
            repo,
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            Some(cid),
            &grant,
        )
        .await
        else {
            continue;
        };
        let bbox = cell.core_bbox;
        let basemap_rgb_opt = if use_basemap {
            let client_img = req
                .basemap_images_base64
                .as_ref()
                .and_then(|m| m.get(&cid.to_string()))
                .and_then(|b64| decode_ml_basemap_image_base64(b64, bbox, max_dim).ok());
            if let Some(v) = client_img {
                Some(v)
            } else {
                match fetch_ml_basemap_cell_rgb(&state, bbox, max_dim, eff_basemap_url).await {
                    Ok(v) => Some(v),
                    Err(_) => continue,
                }
            }
        } else {
            None
        };
        let (paths_t1, paths_t2, task_type, gsd_m) = if let Some((_, _, _, bm_gsd)) = &basemap_rgb_opt {
            (Vec::new(), Vec::new(), task_type_default.clone(), *bm_gsd)
        } else {
            let Ok(v) = resolve_ml_cell_raster_paths(&state, repo, &ds, &ctx, &cell).await else {
                continue;
            };
            v
        };
        let model_clone = cached_model.clone();
        let hint_clone = sensor_hint.clone();
        let as_obb = task_type == "detection";
        let pred = tokio::task::spawn_blocking(move || {
            let stack = if let Some((rgb, w, h, _)) = basemap_rgb_opt {
                catalog_tile::extract_rgb_buffer_feature_stack(&rgb, w, h, bbox, include_texture)?
            } else {
                let t2_opt = if paths_t2.is_empty() {
                    None
                } else {
                    Some(paths_t2.as_slice())
                };
                catalog_tile::extract_cell_feature_stack(
                    &paths_t1,
                    t2_opt,
                    bbox,
                    &hint_clone,
                    max_dim,
                    include_texture,
                )?
            };
            catalog_tile::predict_with_random_forest(
                &model_clone,
                &stack,
                None,
                min_confidence,
                min_area_m2,
                gsd_m,
                as_obb,
                uncertainty_only,
            )
        })
        .await
        .map_err(|e| CatalogError::Internal(format!("跨格随机森林推理线程异常: {e}")))??;

        results.push(json!({
            "cellId": cell.cell_id,
            "cellCode": cell.cell_code,
            "featureCount": pred.features.len(),
            "meanConfidence": pred.mean_confidence,
            "meanEntropy": pred.mean_entropy,
            "elapsedMs": pred.elapsed_ms,
            "features": pred.features,
        }));
    }

    Ok(Json(json!({
        "ok": true,
        "modelToken": req.model_token,
        "results": results,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct DeleteDatasetGridCellsQuery {
    #[serde(default)]
    clear_all: bool,
    #[serde(default)]
    project_id: Option<Uuid>,
    access_token: Option<String>,
    token: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct DeleteDatasetGridCellsBody {
    #[serde(default)]
    cell_ids: Vec<Uuid>,
}

async fn api_delete_dataset_grid_cells(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<DeleteDatasetGridCellsQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_or_dataset_access(&state, repo, &ds, q.project_id, &headers, q_tok, true)
            .await?;
    if !grant.can_manage_security {
        return Err(CatalogError::Forbidden(
            "仅样本工程负责人、创建人或管理员可移除或重置网格任务计划".into(),
        )
        .into());
    }
    let ctx = resolve_sample_project_context(repo, &ds, q.project_id, None).await?;
    if ctx.is_frozen {
        return Err(CatalogError::Conflict(
            "当前样本工程或数据集已锁定版本，需先解锁后方可移除网格任务".into(),
        )
        .into());
    }

    let parsed_body: DeleteDatasetGridCellsBody = if body.iter().all(|b| b.is_ascii_whitespace()) {
        DeleteDatasetGridCellsBody::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| CatalogError::InvalidInput(format!("解析删除网格参数失败: {e}")))?
    };

    let removed = if q.clear_all {
        repo.delete_dataset_grid_cells_scoped(ctx.anchor_dataset.dataset_id, ctx.project_id, None)
            .await?
    } else if !parsed_body.cell_ids.is_empty() {
        repo.delete_dataset_grid_cells_scoped(
            ctx.anchor_dataset.dataset_id,
            ctx.project_id,
            Some(&parsed_body.cell_ids),
        )
        .await?
    } else {
        return Err(CatalogError::InvalidInput(
            "请传入 cell_ids 列表或设置 ?clear_all=true".into(),
        )
        .into());
    };

    if removed > 0 {
        let summary = format!("移除 {removed} 个网格标注任务单元");
        let _ = repo
            .append_dataset_activity_log(
                ds.dataset_id,
                "CLEAR_GRID",
                &grant.actor_username,
                0,
                &summary,
                &json!({ "removed_count": removed }),
            )
            .await;
    }

    Ok(Json(json!({ "removedCount": removed })))
}

#[derive(Debug, Deserialize, Default)]
struct ExportGridPatchesZipQuery {
    project_id: Option<Uuid>,
    /// 本次目标模型需要的输出样本边长（如 `256` / `512` / `1024`，缺省读取数据集 `patch_spec.tile_size`）
    patch_size: Option<u32>,
    /// 本次导出相邻滑窗样本间的重叠像素（如 `0` / `64` / `128` / `256`，缺省读取数据集 `patch_spec.overlap`）
    overlap: Option<u32>,
    /// 可选：仅导出指定划分（`train` / `val` / `test`），缺省导出全部已完成责任格
    split: Option<String>,
    /// 是否跳过无任何前景目标的纯负样本背景小片（默认 `false`，保留完备负样本）
    skip_empty: Option<bool>,
    /// 单次打包最大切片张数上限（默认 `400`，上限 `2000`）
    max_patches: Option<usize>,
    /// 是否启用镶嵌去云合成（默认 `true`）
    decloud: Option<bool>,
    access_token: Option<String>,
    token: Option<String>,
}

/// 将数据集内所有已完成（`COMPLETED` / `APPROVED`）的大尺度/自适应责任格，
/// 按请求指定的目标模型规格 `(patch_size, overlap)` 执行二维重叠滑窗切块并打包导出为标准 ZIP 训练集。
async fn api_export_dataset_grid_patches_zip(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    Query(q): Query<ExportGridPatchesZipQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let (ds, spec_opt) = repo.compute_dataset_grid_spec(&code_or_id).await?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_or_dataset_access(&state, repo, &ds, q.project_id, &headers, q_tok, false)
            .await?;
    if !grant.can_export_samples() {
        return Err(CatalogError::Forbidden(
            "当前账号或 AccessToken 未授予「样本导出 (sample_export)」权限，无权导出训练切片包".into(),
        )
        .into());
    }

    let spec = spec_opt.ok_or_else(|| {
        CatalogError::InvalidInput("数据集尚无有效空间范围，无法导出网格训练切片".into())
    })?;

    let patch_size = q.patch_size.unwrap_or(spec.tile_size).clamp(128, 2048);
    let max_ovl = (patch_size * 3 / 4).max(1);
    let overlap_raw = q.overlap.unwrap_or(spec.overlap).min(max_ovl);
    let pad_px = overlap_raw / 2;
    let overlap = pad_px * 2;
    let stride_px = patch_size
        .saturating_sub(overlap)
        .max(patch_size / 4)
        .max(32);
    let skip_empty = q.skip_empty.unwrap_or(false);
    let max_patches = q.max_patches.unwrap_or(400).clamp(1, 2000);

    let all_cells = repo.list_dataset_grid_cells(ds.dataset_id).await?;
    let all_completed: Vec<DatasetGridCell> = all_cells
        .into_iter()
        .filter(|c| c.status == "COMPLETED" || c.status == "APPROVED")
        .collect();
    if all_completed.is_empty() {
        return Err(CatalogError::Conflict(
            "当前数据集尚无标记为「已完成」的责任格，请先完成至少 1 个责任格后再导出训练包".into(),
        )
        .into());
    }

    let split_filter = q
        .split
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let target_cells: Vec<DatasetGridCell> = all_completed
        .iter()
        .filter(|c| {
            split_filter
                .as_ref()
                .is_none_or(|sp| c.sample_split.eq_ignore_ascii_case(sp))
        })
        .cloned()
        .collect();
    if target_cells.is_empty() {
        return Err(CatalogError::NotFound("筛选的样本划分下暂无已完成的责任格".into()).into());
    }

    let all_completed_core_boxes: Vec<[f64; 4]> =
        all_completed.iter().map(|c| c.core_bbox).collect();
    let all_samples = repo.list_dataset_samples(ds.dataset_id, None).await?;

    // 为每个已完成责任格生成其内部的重叠滑窗子切片列表，并解析该大格覆盖的本地归档 COG 路径
    let mut cell_jobs = Vec::with_capacity(target_cells.len());
    let mut total_planned_windows = 0usize;
    for cell in target_cells {
        if total_planned_windows >= max_patches {
            break;
        }
        let mut windows =
            compute_sliding_windows_for_cell(&cell, spec.gsd_m, patch_size, overlap);
        if total_planned_windows + windows.len() > max_patches {
            windows.truncate(max_patches - total_planned_windows);
        }
        if windows.is_empty() {
            continue;
        }
        let mut union_win = windows[0].2;
        for &(_, _, b) in &windows[1..] {
            union_win[0] = union_win[0].min(b[0]);
            union_win[1] = union_win[1].min(b[1]);
            union_win[2] = union_win[2].max(b[2]);
            union_win[3] = union_win[3].max(b[3]);
        }
        let (_, hrefs) = repo
            .resolve_dataset_mosaic_window_sources(&ds.code, Some(union_win))
            .await?;
        let mut paths = Vec::with_capacity(hrefs.len());
        for href in &hrefs {
            if let Ok(p) = state.storage.resolve_gdal_dataset_path(href) {
                paths.push(p);
            }
        }
        total_planned_windows += windows.len();
        cell_jobs.push((cell, windows, paths));
    }

    let decloud_on = q.decloud.unwrap_or(true);
    let style = RasterStyleSpec::parse_with_decloud(
        None,
        None,
        Some(if decloud_on { "1" } else { "0" }),
    )?;
    let ds_code = ds.code.clone();
    let ds_name = ds.name.clone();
    let ds_classes = ds.label_classes.clone();
    let gsd_m = spec.gsd_m;

    let zip_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, CatalogError> {
        use std::io::Cursor;
        use zip::write::SimpleFileOptions;

        let cursor = Cursor::new(Vec::new());
        let mut zw = zip::ZipWriter::new(cursor);
        let png_opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let json_opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        let mut exported_manifest = Vec::new();

        for (cell, windows, paths) in &cell_jobs {
            if paths.is_empty() {
                continue;
            }
            let multi_win = windows.len() > 1;
            for &(sub_r, sub_c, win_bbox) in windows {
                let [pw, ps, pe, pn] = win_bbox;
                let window_samples: Vec<DatasetSampleFeature> = all_samples
                    .iter()
                    .filter(|s| {
                        s.feature_kind == "ANNOTATION" && {
                            let [sw, ss, se, sn] = s.bbox;
                            !(se < pw || sw > pe || sn < ps || ss > pn)
                        }
                    })
                    .cloned()
                    .collect();
                if skip_empty && window_samples.is_empty() {
                    continue;
                }

                let neighbor_completed: Vec<[f64; 4]> = all_completed_core_boxes
                    .iter()
                    .copied()
                    .filter(|&[cw, cs, ce, cn]| !(ce <= pw || cw >= pe || cn <= ps || cs >= pn))
                    .collect();

                let img_png = render_mosaic_window_in_process(
                    paths,
                    "EPSG:4326",
                    win_bbox,
                    patch_size,
                    patch_size,
                    OutputTileFormat::Png,
                    &style,
                )?;
                let mask_png = rasterize_grid_patch_mask_png(
                    &neighbor_completed,
                    &window_samples,
                    win_bbox,
                    patch_size,
                )?;

                let stem = if multi_win {
                    format!("{}_r{sub_r:02}_c{sub_c:02}", cell.cell_code)
                } else {
                    cell.cell_code.clone()
                };
                let img_rel = format!("images/{}/{stem}.png", cell.sample_split);
                let mask_rel = format!("masks/{}/{stem}.png", cell.sample_split);

                zw.start_file(&img_rel, png_opts)
                    .map_err(|e| CatalogError::Internal(format!("写入 ZIP 影像条目失败: {e}")))?;
                zw.write_all(&img_png)
                    .map_err(|e| CatalogError::Internal(format!("写入 ZIP 影像字节失败: {e}")))?;

                zw.start_file(&mask_rel, png_opts)
                    .map_err(|e| CatalogError::Internal(format!("写入 ZIP 掩膜条目失败: {e}")))?;
                zw.write_all(&mask_png)
                    .map_err(|e| CatalogError::Internal(format!("写入 ZIP 掩膜字节失败: {e}")))?;

                exported_manifest.push(json!({
                    "patch_id": stem,
                    "parent_cell_code": cell.cell_code,
                    "parent_block_px": cell.block_px,
                    "sub_row": sub_r,
                    "sub_col": sub_c,
                    "split": cell.sample_split,
                    "status": cell.status,
                    "assignee": cell.assignee,
                    "completed_by": cell.completed_by,
                    "image": img_rel,
                    "mask": mask_rel,
                    "width": patch_size,
                    "height": patch_size,
                    "bbox_epsg4326": win_bbox,
                    "parent_core_bbox_epsg4326": cell.core_bbox,
                    "foreground_features_in_window": window_samples.len(),
                }));
            }
        }

        let meta_doc = json!({
            "dataset_code": ds_code,
            "dataset_name": ds_name,
            "ignore_index": 255,
            "background_index": 0,
            "patch_size": patch_size,
            "overlap_px": overlap,
            "stride_px": stride_px,
            "single_side_buffer_px": pad_px,
            "gsd_m": gsd_m,
            "classes": ds_classes,
            "patch_count": exported_manifest.len(),
            "patches": exported_manifest,
        });
        let meta_bytes = serde_json::to_vec_pretty(&meta_doc)
            .map_err(|e| CatalogError::Internal(format!("序列化训练集元数据失败: {e}")))?;
        zw.start_file("dataset_meta.json", json_opts)
            .map_err(|e| CatalogError::Internal(format!("写入 dataset_meta.json 失败: {e}")))?;
        zw.write_all(&meta_bytes)
            .map_err(|e| CatalogError::Internal(format!("写入元数据字节失败: {e}")))?;

        let finished = zw
            .finish()
            .map_err(|e| CatalogError::Internal(format!("封装训练集 ZIP 归档失败: {e}")))?;
        Ok(finished.into_inner())
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("导出训练集线程异常: {e}")))??;

    let cd = format!(
        "attachment; filename=\"{}_patches_{}x{}_ovl{}.zip\"",
        ds.code, patch_size, patch_size, overlap
    );
    let cd_val = HeaderValue::from_str(&cd)
        .unwrap_or_else(|_| HeaderValue::from_static("attachment; filename=\"patches.zip\""));

    Ok((
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/zip"),
            ),
            (header::CONTENT_DISPOSITION, cd_val),
        ],
        zip_bytes,
    )
        .into_response())
}

// ---------------- 独立样本工程（Sample Projects：M:N 解耦多数据集汇聚与四大标注任务原生导出） ----------------

#[derive(Debug, Deserialize, Default)]
struct ListSampleProjectsQuery {
    dataset: Option<String>,
    task_type: Option<String>,
}

async fn api_list_sample_projects(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ListSampleProjectsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let principal_opt = try_resolve_request_principal(&headers, &state).await?;
    let viewer = principal_opt.as_ref().map(|p| p.username.as_str());
    let is_admin = principal_opt.as_ref().is_some_and(Principal::is_admin);

    let ds_filter = if let Some(ref ds_key) = q
        .dataset
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        repo.get_model_dataset(ds_key)
            .await?
            .map(|d| d.dataset_id)
    } else {
        None
    };

    let projects = repo
        .list_sample_projects(ds_filter, q.task_type.as_deref(), viewer, is_admin)
        .await?;
    Ok(Json(json!({
        "totalCount": projects.len(),
        "projects": projects,
    })))
}

async fn authorize_sample_or_dataset_access(
    state: &AppState,
    repo: &CatalogRepository,
    ds: &ModelDataset,
    project_id: Option<Uuid>,
    headers: &HeaderMap,
    q_tok: Option<&str>,
    need_write: bool,
) -> Result<DatasetAccessGrant, CatalogError> {
    if let Some(pid) = project_id {
        let proj = repo
            .get_sample_project(&pid.to_string())
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {pid}")))?;
        return authorize_sample_project_access(state, repo, &proj, headers, q_tok, need_write)
            .await;
    }
    authorize_dataset_access(state, repo, ds, headers, q_tok, need_write).await
}

async fn authorize_sample_project_access(
    state: &AppState,
    repo: &CatalogRepository,
    proj: &SampleProject,
    headers: &HeaderMap,
    q_tok: Option<&str>,
    need_write: bool,
) -> Result<DatasetAccessGrant, CatalogError> {
    if let Some(principal) =
        try_resolve_request_principal_with_query(headers, q_tok, state).await?
    {
        if need_write && !principal.allows_write() {
            return Err(CatalogError::Forbidden(
                "当前个人访问令牌仅为只读权限，无权修改样本工程".into(),
            ));
        }
        let pat_can_write = principal.allows_write();
        if principal.is_admin() || principal.username == proj.created_by {
            let perms = if pat_can_write {
                DatasetPermissionSet::full()
            } else {
                DatasetPermissionSet::read_only()
            };
            return Ok(DatasetAccessGrant {
                actor_username: principal.username,
                effective_permission: if pat_can_write {
                    "owner".into()
                } else {
                    "000".into()
                },
                perms,
                can_manage_security: pat_can_write,
            });
        }
        if let Some(member_perm) = repo
            .get_sample_project_member_permission(proj.project_id, &principal.username)
            .await?
        {
            let mut sp_perm = SampleProjectPermissionSet::from_effective_str(&member_perm);
            if !pat_can_write {
                sp_perm.edit = false;
                sp_perm.review = false;
                sp_perm.manage = false;
            }
            let can_manage = pat_can_write && sp_perm.manage;
            let pset = sp_perm.to_dataset_permission_set();
            if need_write && !pset.has_any_write() && !can_manage {
                return Err(CatalogError::Forbidden(
                    "您在该样本工程中未获授「编辑」、「审核」或「负责人」权限，无权执行修改操作".into(),
                ));
            }
            return Ok(DatasetAccessGrant {
                actor_username: principal.username,
                effective_permission: sp_perm.to_canonical_string(),
                perms: pset,
                can_manage_security: can_manage,
            });
        }
    }
    // 否则按工程首个可访问源数据集校验协作者或令牌权限
    for src in &proj.sources {
        if let Ok(Some(ds)) = repo.get_model_dataset(&src.dataset_code).await
            && let Ok(grant) =
                authorize_dataset_access(state, repo, &ds, headers, q_tok, need_write).await
        {
            return Ok(grant);
        }
    }
    if !need_write && proj.is_public {
        return Ok(DatasetAccessGrant {
            actor_username: "anonymous".into(),
            effective_permission: "000".into(),
            perms: DatasetPermissionSet::read_only(),
            can_manage_security: false,
        });
    }
    Err(CatalogError::Forbidden(
        "当前账号无权访问或编辑该样本工程".into(),
    ))
}

async fn api_list_sample_project_members(
    State(state): State<AppState>,
    Path(project_code_or_id): Path<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let proj = repo
        .get_sample_project(&project_code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {project_code_or_id}")))?;
    let grant =
        authorize_sample_project_access(&state, repo, &proj, &headers, None, false).await?;
    let members = repo.list_sample_project_members(proj.project_id).await?;
    Ok(Json(json!({
        "owner": proj.created_by,
        "canManage": grant.can_manage_security,
        "members": members,
    })))
}

async fn api_upsert_sample_project_members(
    State(state): State<AppState>,
    Path(project_code_or_id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<UpsertDatasetCollaboratorsRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let proj = repo
        .get_sample_project(&project_code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {project_code_or_id}")))?;
    let grant =
        authorize_sample_project_access(&state, repo, &proj, &headers, None, true).await?;
    if !grant.can_manage_security {
        return Err(
            CatalogError::Forbidden("仅样本工程负责人、创建人或管理员可管理作业人员与权限".into())
                .into(),
        );
    }
    let mut targets = req.usernames;
    if let Some(single) = req.username {
        targets.push(single);
    }
    if targets.iter().all(|u| u.trim().is_empty()) {
        return Err(CatalogError::InvalidInput("请至少选择一位作业人员".into()).into());
    }
    let members = repo
        .upsert_sample_project_members(
            proj.project_id,
            Some(proj.created_by.as_str()),
            &targets,
            req.permission.trim(),
            &principal.username,
        )
        .await?;
    Ok(Json(json!({
        "owner": proj.created_by,
        "canManage": true,
        "members": members,
    })))
}

async fn api_remove_sample_project_member(
    State(state): State<AppState>,
    Path((project_code_or_id, username)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let _principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let proj = repo
        .get_sample_project(&project_code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {project_code_or_id}")))?;
    let grant =
        authorize_sample_project_access(&state, repo, &proj, &headers, None, true).await?;
    if !grant.can_manage_security {
        return Err(
            CatalogError::Forbidden("仅样本工程负责人、创建人或管理员可移除作业人员".into()).into(),
        );
    }
    if username.trim() == proj.created_by {
        return Err(
            CatalogError::Forbidden("不能移除样本工程创建人".into()).into(),
        );
    }
    repo.remove_sample_project_member(proj.project_id, &username)
        .await?;
    Ok(Json(json!({ "removed": true, "username": username })))
}

async fn enrich_sample_project_json(
    repo: &CatalogRepository,
    proj: &SampleProject,
    grant: &DatasetAccessGrant,
) -> Value {
    let mut val = serde_json::to_value(proj).unwrap_or_else(|_| json!({}));
    let mut enriched_sources = Vec::with_capacity(proj.sources.len());
    for src in &proj.sources {
        let mut sv = serde_json::to_value(src).unwrap_or_else(|_| json!({}));
        if let Some(map) = sv.as_object_mut() {
            if let Ok((_, bbox_opt)) = repo.get_dataset_mosaic_extent(&src.dataset_code).await {
                map.insert("datasetBbox".into(), json!(bbox_opt));
            }
            if let Some(ref cmp_code) = src.compare_dataset_code
                && let Ok((_, cmp_bbox)) = repo.get_dataset_mosaic_extent(cmp_code).await
            {
                map.insert("compareDatasetBbox".into(), json!(cmp_bbox));
            }
        }
        enriched_sources.push(sv);
    }
    if let Some(top) = val.as_object_mut() {
        top.insert("sources".into(), Value::Array(enriched_sources));
        top.insert("myPermission".into(), json!(grant.effective_permission));
        top.insert("canManageProject".into(), json!(grant.can_manage_security));
    }
    val
}

async fn api_create_sample_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateSampleProjectInput>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    for src in &req.sources {
        let ds1 = repo
            .get_model_dataset(src.dataset_code_or_id.trim())
            .await?
            .ok_or_else(|| {
                CatalogError::NotFound(format!("未找到源数据集: {}", src.dataset_code_or_id))
            })?;
        authorize_dataset_access(&state, repo, &ds1, &headers, None, false).await?;
        if let Some(ref cmp) = src
            .compare_dataset_code_or_id
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            let ds2 = repo
                .get_model_dataset(cmp)
                .await?
                .ok_or_else(|| CatalogError::NotFound(format!("未找到对比数据集 (T2): {cmp}")))?;
            authorize_dataset_access(&state, repo, &ds2, &headers, None, false).await?;
        }
    }
    let created = repo
        .create_sample_project(&req, &principal.username)
        .await?;
    emit_system_log(
        &state,
        "sample",
        "INFO",
        "CREATE_SAMPLE_PROJECT",
        &principal.username,
        Some(&created.code),
        format!("新建样本工程「{}」({}，任务范式: {})", created.name, created.code, created.task_type),
        json!({ "project_id": created.project_id, "code": created.code, "task_type": created.task_type }),
    );
    let grant = DatasetAccessGrant {
        actor_username: principal.username,
        effective_permission: "owner".into(),
        perms: DatasetPermissionSet::full(),
        can_manage_security: true,
    };
    let view = enrich_sample_project_json(repo, &created, &grant).await;
    Ok((StatusCode::CREATED, Json(view)))
}

async fn api_get_sample_project(
    State(state): State<AppState>,
    Path(project_code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let proj = repo
        .get_sample_project(&project_code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {project_code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_project_access(&state, repo, &proj, &headers, q_tok, false).await?;
    let view = enrich_sample_project_json(repo, &proj, &grant).await;
    Ok(Json(view))
}

async fn api_update_sample_project(
    State(state): State<AppState>,
    Path(project_code_or_id): Path<String>,
    Query(q): Query<DatasetAccessTokenQuery>,
    headers: HeaderMap,
    Json(req): Json<UpdateSampleProjectInput>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let proj = repo
        .get_sample_project(&project_code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {project_code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_project_access(&state, repo, &proj, &headers, q_tok, true).await?;
    if !grant.can_manage_security {
        return Err(CatalogError::Forbidden(
            "仅样本工程负责人、创建人或管理员可修改工程配置".into(),
        )
        .into());
    }
    let updated = repo
        .update_sample_project(&project_code_or_id, &req)
        .await?;
    emit_system_log(
        &state,
        "sample",
        "INFO",
        "UPDATE_SAMPLE_PROJECT",
        &grant.actor_username,
        Some(&updated.code),
        format!("更新样本工程「{}」({}) 配置", updated.name, updated.code),
        json!({ "project_id": updated.project_id, "code": updated.code, "is_frozen": updated.is_frozen }),
    );
    let view = enrich_sample_project_json(repo, &updated, &grant).await;
    Ok(Json(view))
}

async fn api_list_global_label_catalog(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let items = repo.list_global_sample_label_catalog().await?;
    let principal = try_resolve_request_principal_with_query(&headers, None, &state)
        .await
        .ok()
        .flatten();
    let is_admin = principal.as_ref().is_some_and(|p| p.is_admin() && p.allows_write());
    let can_add_custom = principal.as_ref().is_some_and(|p| p.allows_write());
    Ok(Json(json!({
        "items": items,
        "customRange": [200, 254],
        "validRange": [1, 254],
        "reserved": {
            "0": "background",
            "255": "ignore_index"
        },
        "canEditAll": is_admin,
        "canEditCustom": can_add_custom,
    })))
}

async fn api_upsert_global_label_catalog(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpsertGlobalSampleLabelInput>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    if !(1..=254).contains(&req.class_id) {
        return Err(CatalogError::InvalidInput(
            "类别编号必须位于 1~254 之间（0 为背景，255 为 ignore_index）".into(),
        )
        .into());
    }
    if !principal.is_admin() {
        if req.class_id < 200 {
            return Err(CatalogError::Forbidden(
                "1~199 为全局标准预定义号段，仅系统管理员可修改；普通用户可在 200~254 自定义扩展号段注册全局类别（或在具体样本工程内自由自定义）".into(),
            )
            .into());
        }
        if let Some(existing) = repo.get_global_sample_label_catalog_item(req.class_id).await?
            && existing.is_builtin
        {
            return Err(CatalogError::Forbidden(
                "系统内置标准类别仅管理员可修改".into(),
            )
            .into());
        }
    }
    let saved = repo.upsert_global_sample_label_catalog_item(&req).await?;
    emit_system_log(
        &state,
        "sample",
        "INFO",
        "UPSERT_GLOBAL_LABEL_CLASS",
        &principal.username,
        Some(&saved.class_id.to_string()),
        format!("维护全局样本分类字典：#{} {} ({})", saved.class_id, saved.name, saved.class_key),
        json!({ "class_id": saved.class_id, "class_key": saved.class_key, "name": saved.name }),
    );
    Ok(Json(saved))
}

async fn api_delete_global_label_catalog(
    State(state): State<AppState>,
    Path(class_id): Path<i32>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let existing = repo
        .get_global_sample_label_catalog_item(class_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到全局类别 ID={class_id}")))?;
    if !principal.is_admin() && (existing.is_builtin || class_id < 200) {
        return Err(CatalogError::Forbidden(
            "仅系统管理员可删除 1~199 标准号段或内置预定义类别".into(),
        )
        .into());
    }
    let deleted = repo.delete_global_sample_label_catalog_item(class_id).await?;
    Ok(Json(json!({
        "deleted": deleted,
        "classId": class_id,
    })))
}

async fn api_delete_sample_project(
    State(state): State<AppState>,
    Path(project_code_or_id): Path<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let proj = repo
        .get_sample_project(&project_code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {project_code_or_id}")))?;
    if !principal.is_admin() && principal.username != proj.created_by {
        return Err(
            CatalogError::Forbidden("仅样本工程创建人或管理员可删除该样本工程".into()).into(),
        );
    }
    let deleted = repo.delete_sample_project(&project_code_or_id).await?;
    emit_system_log(
        &state,
        "sample",
        "WARN",
        "DELETE_SAMPLE_PROJECT",
        &principal.username,
        Some(&deleted.code),
        format!("删除样本工程「{}」({})", deleted.name, deleted.code),
        json!({ "project_id": deleted.project_id, "code": deleted.code, "name": deleted.name }),
    );
    Ok(Json(json!({
        "deleted": true,
        "projectId": deleted.project_id,
        "code": deleted.code,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct ExportSampleProjectZipQuery {
    patch_size: Option<u32>,
    overlap: Option<u32>,
    split: Option<String>,
    skip_empty: Option<bool>,
    /// 分割任务是否同时输出地块边界三值掩膜 `boundaries/`（默认 `true`）
    include_boundary: Option<bool>,
    /// 是否将掩膜中的非连续全局 `class_id (1..254)` 自动紧凑重映射为连续 `1..=K`（默认 `false` 保留全局编号）
    remap_contiguous: Option<bool>,
    max_patches: Option<usize>,
    decloud: Option<bool>,
    access_token: Option<String>,
    token: Option<String>,
}

fn extract_obb_four_corners_wgs84(s: &DatasetSampleFeature) -> [[f64; 2]; 4] {
    if let Some(arr) = s
        .properties
        .get("cangling:obb_corners")
        .and_then(Value::as_array)
        && arr.len() >= 4
    {
        let mut pts = [[0.0_f64; 2]; 4];
        let mut ok = true;
        for (i, item) in arr.iter().take(4).enumerate() {
            if let Some(pair) = item.as_array()
                && pair.len() >= 2
                && let (Some(lon), Some(lat)) = (pair[0].as_f64(), pair[1].as_f64())
            {
                pts[i] = [lon, lat];
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            return pts;
        }
    }
    let ring_opt = match s.geometry.get("type").and_then(Value::as_str) {
        Some("Polygon") => s
            .geometry
            .get("coordinates")
            .and_then(Value::as_array)
            .and_then(|rings| rings.first())
            .and_then(Value::as_array),
        Some("MultiPolygon") => s
            .geometry
            .get("coordinates")
            .and_then(Value::as_array)
            .and_then(|polys| polys.first())
            .and_then(Value::as_array)
            .and_then(|rings| rings.first())
            .and_then(Value::as_array),
        _ => None,
    };
    if let Some(ring) = ring_opt
        && ring.len() >= 5
    {
        let mut pts = [[0.0_f64; 2]; 4];
        let mut ok = true;
        for (i, item) in ring.iter().take(4).enumerate() {
            if let Some(pair) = item.as_array()
                && pair.len() >= 2
                && let (Some(lon), Some(lat)) = (pair[0].as_f64(), pair[1].as_f64())
            {
                pts[i] = [lon, lat];
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            return pts;
        }
    }
    let [w, s_lat, e, n] = s.bbox;
    [[w, n], [e, n], [e, s_lat], [w, s_lat]]
}

struct PreparedSourceExportJob {
    source_prefix: String,
    dataset_code: String,
    compare_dataset_code: Option<String>,
    gsd_m: f64,
    completed_core_boxes: Vec<[f64; 4]>,
    samples: Vec<DatasetSampleFeature>,
    cells: Vec<(
        DatasetGridCell,
        Vec<(usize, usize, [f64; 4])>,
        Vec<PathBuf>,
        Vec<PathBuf>,
    )>,
}

/// 跨多采区、多传感器（支持统一 `target_gsd_m` 重采样）按四大任务原生模型格式打包导出样本工程训练集。
async fn api_export_sample_project_zip(
    State(state): State<AppState>,
    Path(project_code_or_id): Path<String>,
    Query(q): Query<ExportSampleProjectZipQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let proj = repo
        .get_sample_project(&project_code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {project_code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let grant =
        authorize_sample_project_access(&state, repo, &proj, &headers, q_tok, false).await?;
    if !grant.can_export_samples() {
        return Err(CatalogError::Forbidden(
            "当前账号或令牌未授予「样本导出 (sample_export)」权限，无权导出样本工程训练包".into(),
        )
        .into());
    }

    let patch_size = q
        .patch_size
        .unwrap_or(proj.default_patch_size)
        .clamp(128, 2048);
    let max_ovl = (patch_size * 3 / 4).max(1);
    let overlap_raw = if proj.task_type == "classification" {
        q.overlap.unwrap_or(0).min(max_ovl)
    } else {
        q.overlap.unwrap_or(proj.default_overlap).min(max_ovl)
    };
    let pad_px = overlap_raw / 2;
    let overlap = pad_px * 2;
    let stride_px = patch_size
        .saturating_sub(overlap)
        .max(patch_size / 4)
        .max(32);
    let skip_empty = q.skip_empty.unwrap_or(false);
    let include_boundary = q.include_boundary.unwrap_or(true);
    let remap_contiguous = q.remap_contiguous.unwrap_or(false);
    let max_patches = q.max_patches.unwrap_or(600).clamp(1, 2500);
    let split_filter = q
        .split
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    let multi_source = proj.sources.len() > 1;
    let mut source_jobs: Vec<PreparedSourceExportJob> = Vec::new();
    let mut total_planned_windows = 0usize;

    for (src_idx, src) in proj.sources.iter().enumerate() {
        if total_planned_windows >= max_patches {
            break;
        }
        let (_, spec_opt) = repo
            .compute_dataset_grid_spec_full(
                &src.dataset_code,
                Some(&proj.grid_config),
                proj.target_gsd_m,
                Some(patch_size),
                Some(overlap),
            )
            .await?;
        let Some(spec) = spec_opt else {
            continue;
        };
        let all_cells = repo
            .list_dataset_grid_cells_scoped(src.dataset_id, Some(proj.project_id))
            .await?;
        let completed_cells: Vec<DatasetGridCell> = all_cells
            .into_iter()
            .filter(|c| {
                let done = c.status == "COMPLETED" || c.status == "APPROVED";
                if proj.task_type == "classification" {
                    done && !c.class_ids.is_empty()
                } else {
                    done
                }
            })
            .collect();
        if completed_cells.is_empty() {
            continue;
        }

        let target_cells: Vec<DatasetGridCell> = completed_cells
            .iter()
            .filter(|c| {
                split_filter
                    .as_ref()
                    .is_none_or(|sp| c.sample_split.eq_ignore_ascii_case(sp))
            })
            .cloned()
            .collect();
        if target_cells.is_empty() {
            continue;
        }

        let completed_core_boxes: Vec<[f64; 4]> =
            completed_cells.iter().map(|c| c.core_bbox).collect();
        let samples = repo
            .list_dataset_samples_scoped(src.dataset_id, Some(proj.project_id), None)
            .await?;

        let mut prepared_cells = Vec::new();
        for cell in target_cells {
            if total_planned_windows >= max_patches {
                break;
            }
            let mut windows = if proj.task_type == "classification" {
                vec![(0usize, 0usize, cell.core_bbox)]
            } else {
                compute_sliding_windows_for_cell(&cell, spec.gsd_m, patch_size, overlap)
            };
            if total_planned_windows + windows.len() > max_patches {
                windows.truncate(max_patches - total_planned_windows);
            }
            if windows.is_empty() {
                continue;
            }
            let mut union_win = windows[0].2;
            for &(_, _, b) in &windows[1..] {
                union_win[0] = union_win[0].min(b[0]);
                union_win[1] = union_win[1].min(b[1]);
                union_win[2] = union_win[2].max(b[2]);
                union_win[3] = union_win[3].max(b[3]);
            }
            let (_, hrefs_t1) = repo
                .resolve_dataset_mosaic_window_sources(&src.dataset_code, Some(union_win))
                .await?;
            let mut paths_t1 = Vec::with_capacity(hrefs_t1.len());
            for h in &hrefs_t1 {
                if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
                    paths_t1.push(p);
                }
            }

            let mut paths_t2 = Vec::new();
            if proj.task_type == "change_detection"
                && let Some(ref cmp_code) = src.compare_dataset_code
            {
                let (_, hrefs_t2) = repo
                    .resolve_dataset_mosaic_window_sources(cmp_code, Some(union_win))
                    .await?;
                for h in &hrefs_t2 {
                    if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
                        paths_t2.push(p);
                    }
                }
            }

            total_planned_windows += windows.len();
            prepared_cells.push((cell, windows, paths_t1, paths_t2));
        }

        if !prepared_cells.is_empty() {
            let safe_ds: String = src
                .dataset_code
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .take(28)
                .collect();
            let prefix = if multi_source {
                format!("s{:02}_{safe_ds}_", src_idx + 1)
            } else {
                String::new()
            };
            source_jobs.push(PreparedSourceExportJob {
                source_prefix: prefix,
                dataset_code: src.dataset_code.clone(),
                compare_dataset_code: src.compare_dataset_code.clone(),
                gsd_m: spec.gsd_m,
                completed_core_boxes,
                samples,
                cells: prepared_cells,
            });
        }
    }

    if source_jobs.is_empty() {
        return Err(CatalogError::Conflict(
            if proj.task_type == "classification" {
                "当前场景分类工程尚无已赋类别标签的网格单元，请先在地图上为切片格赋予分类标签后再导出".into()
            } else {
                "当前样本工程各采区尚无标记为「已完成」的责任格，请先完成至少 1 个责任格后再导出训练包".into()
            },
        )
        .into());
    }

    let decloud_on = q.decloud.unwrap_or(true);
    let style = RasterStyleSpec::parse_with_decloud(
        None,
        None,
        Some(if decloud_on { "1" } else { "0" }),
    )?;
    let proj_clone = proj.clone();

    let zip_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, CatalogError> {
        use std::io::Cursor;
        use zip::write::SimpleFileOptions;

        let cursor = Cursor::new(Vec::new());
        let mut zw = zip::ZipWriter::new(cursor);
        let png_opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let text_opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        let task = proj_clone.task_type.as_str();
        let classes = &proj_clone.label_classes;
        let fg_classes: Vec<&DatasetLabelClass> = if classes.iter().any(|c| c.id > 0) {
            classes.iter().filter(|c| c.id > 0).collect()
        } else {
            classes.iter().collect()
        };
        let mut class_id_to_yolo_idx: HashMap<i32, usize> = HashMap::new();
        let mut class_id_to_train_idx: HashMap<i32, i32> = HashMap::new();
        let mut train_index_to_class_id: Vec<i32> = vec![0];
        let mut class_id_to_key: HashMap<i32, String> = HashMap::new();
        class_id_to_train_idx.insert(0, 0);
        for (idx, c) in fg_classes.iter().enumerate() {
            class_id_to_yolo_idx.insert(c.id, idx);
            let train_idx = (idx + 1).min(254) as i32;
            class_id_to_train_idx.insert(c.id, train_idx);
            train_index_to_class_id.push(c.id);
        }
        for c in classes {
            let safe_k: String = c
                .key
                .chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                        ch
                    } else {
                        '_'
                    }
                })
                .collect();
            class_id_to_key.insert(
                c.id,
                if safe_k.is_empty() {
                    format!("class_{}", c.id)
                } else {
                    safe_k
                },
            );
        }

        let mut exported_manifest = Vec::new();
        let mut coco_images = Vec::new();
        let mut coco_annotations = Vec::new();
        let mut next_coco_img_id = 1_u64;
        let mut next_coco_ann_id = 1_u64;
        let mut cd_split_lists: HashMap<String, Vec<String>> = HashMap::new();
        let mut cls_csv_lines = vec![
            "filepath,split,source_dataset,cell_code,primary_class_id,primary_class_key,all_class_ids,all_class_keys,west,south,east,north".to_string(),
        ];

        for sjob in &source_jobs {
            for (cell, windows, paths_t1, paths_t2) in &sjob.cells {
                if paths_t1.is_empty() {
                    continue;
                }
                if task == "change_detection" && paths_t2.is_empty() {
                    continue;
                }
                let multi_win = windows.len() > 1;

                for &(sub_r, sub_c, win_bbox) in windows {
                    let [pw, ps, pe, pn] = win_bbox;
                    let base_stem = if multi_win {
                        format!("{}{}_r{sub_r:02}_c{sub_c:02}", sjob.source_prefix, cell.cell_code)
                    } else {
                        format!("{}{}", sjob.source_prefix, cell.cell_code)
                    };

                    if task == "classification" {
                        if cell.class_ids.is_empty() {
                            continue;
                        }
                        let primary_cid = cell.class_ids[0];
                        let primary_key = class_id_to_key
                            .get(&primary_cid)
                            .cloned()
                            .unwrap_or_else(|| format!("class_{primary_cid}"));
                        let img_png = render_mosaic_window_in_process(
                            paths_t1,
                            "EPSG:4326",
                            win_bbox,
                            patch_size,
                            patch_size,
                            OutputTileFormat::Png,
                            &style,
                        )?;
                        let img_rel = format!("{}/{primary_key}/{base_stem}.png", cell.sample_split);
                        zw.start_file(&img_rel, png_opts).map_err(|e| {
                            CatalogError::Internal(format!("写入分类图像条目失败: {e}"))
                        })?;
                        zw.write_all(&img_png).map_err(|e| {
                            CatalogError::Internal(format!("写入分类图像字节失败: {e}"))
                        })?;

                        let all_ids_str = cell
                            .class_ids
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(";");
                        let all_keys_str = cell
                            .class_ids
                            .iter()
                            .map(|cid| {
                                class_id_to_key
                                    .get(cid)
                                    .cloned()
                                    .unwrap_or_else(|| format!("class_{cid}"))
                            })
                            .collect::<Vec<_>>()
                            .join(";");
                        cls_csv_lines.push(format!(
                            "{img_rel},{},{},{},{primary_cid},{primary_key},{all_ids_str},{all_keys_str},{pw:.7},{ps:.7},{pe:.7},{pn:.7}",
                            cell.sample_split, sjob.dataset_code, cell.cell_code
                        ));
                        exported_manifest.push(json!({
                            "patch_id": base_stem,
                            "source_dataset": sjob.dataset_code,
                            "gsd_m": sjob.gsd_m,
                            "split": cell.sample_split,
                            "image": img_rel,
                            "class_ids": cell.class_ids,
                            "bbox_epsg4326": win_bbox,
                        }));
                        continue;
                    }

                    let window_samples: Vec<DatasetSampleFeature> = sjob
                        .samples
                        .iter()
                        .filter(|s| {
                            s.feature_kind == "ANNOTATION" && {
                                let [sw, ss, se, sn] = s.bbox;
                                !(se < pw || sw > pe || sn < ps || ss > pn)
                            }
                        })
                        .cloned()
                        .collect();
                    if skip_empty && window_samples.is_empty() {
                        continue;
                    }

                    let neighbor_completed: Vec<[f64; 4]> = sjob
                        .completed_core_boxes
                        .iter()
                        .copied()
                        .filter(|&[cw, cs, ce, cn]| !(ce <= pw || cw >= pe || cn <= ps || cs >= pn))
                        .collect();

                    if task == "detection" {
                        let lon_span = (pe - pw).max(1e-12);
                        let lat_span = (pn - ps).max(1e-12);
                        let psize_f = patch_size as f64;
                        let mut yolo_lines = Vec::new();
                        let mut dota_lines = Vec::new();
                        let mut patch_coco_anns = Vec::new();

                        for s in &window_samples {
                            let [sw, ss, se, sn] = s.bbox;
                            let iw = (se.min(pe) - sw.max(pw)).max(0.0);
                            let ih = (sn.min(pn) - ss.max(ps)).max(0.0);
                            let orig_a = ((se - sw).max(1e-12)) * ((sn - ss).max(1e-12));
                            if (iw * ih) / orig_a < 0.25 {
                                continue;
                            }
                            let corners_ll = extract_obb_four_corners_wgs84(s);
                            let mut norm_pts = [[0.0_f64; 2]; 4];
                            let mut px_pts = [[0.0_f64; 2]; 4];
                            let mut min_x = psize_f;
                            let mut min_y = psize_f;
                            let mut max_x = 0.0_f64;
                            let mut max_y = 0.0_f64;
                            for (k, &[lon, lat]) in corners_ll.iter().enumerate() {
                                let nx = ((lon - pw) / lon_span).clamp(0.0, 1.0);
                                let ny = ((pn - lat) / lat_span).clamp(0.0, 1.0);
                                let px = nx * psize_f;
                                let py = ny * psize_f;
                                norm_pts[k] = [nx, ny];
                                px_pts[k] = [px, py];
                                min_x = min_x.min(px);
                                min_y = min_y.min(py);
                                max_x = max_x.max(px);
                                max_y = max_y.max(py);
                            }
                            if (max_x - min_x) < 1.5 || (max_y - min_y) < 1.5 {
                                continue;
                            }
                            let yolo_idx = class_id_to_yolo_idx
                                .get(&s.class_id)
                                .copied()
                                .unwrap_or(0);
                            let cls_key = class_id_to_key
                                .get(&s.class_id)
                                .cloned()
                                .unwrap_or_else(|| format!("class_{}", s.class_id));
                            let difficult = s
                                .properties
                                .get("cangling:difficult")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            let angle_deg = s
                                .properties
                                .get("cangling:angle_deg")
                                .and_then(Value::as_f64)
                                .unwrap_or(0.0);

                            yolo_lines.push(format!(
                                "{yolo_idx} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}",
                                norm_pts[0][0],
                                norm_pts[0][1],
                                norm_pts[1][0],
                                norm_pts[1][1],
                                norm_pts[2][0],
                                norm_pts[2][1],
                                norm_pts[3][0],
                                norm_pts[3][1],
                            ));
                            dota_lines.push(format!(
                                "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} {} {}",
                                px_pts[0][0],
                                px_pts[0][1],
                                px_pts[1][0],
                                px_pts[1][1],
                                px_pts[2][0],
                                px_pts[2][1],
                                px_pts[3][0],
                                px_pts[3][1],
                                cls_key,
                                if difficult { 1 } else { 0 }
                            ));
                            patch_coco_anns.push(json!({
                                "id": next_coco_ann_id,
                                "image_id": next_coco_img_id,
                                "category_id": s.class_id,
                                "bbox": [min_x, min_y, (max_x - min_x), (max_y - min_y)],
                                "area": (max_x - min_x) * (max_y - min_y),
                                "segmentation": [[
                                    px_pts[0][0], px_pts[0][1],
                                    px_pts[1][0], px_pts[1][1],
                                    px_pts[2][0], px_pts[2][1],
                                    px_pts[3][0], px_pts[3][1]
                                ]],
                                "iscrowd": if difficult { 1 } else { 0 },
                                "attributes": {
                                    "obb_angle_deg": angle_deg,
                                    "difficult": difficult,
                                }
                            }));
                            next_coco_ann_id += 1;
                        }

                        if skip_empty && yolo_lines.is_empty() {
                            continue;
                        }

                        let img_png = render_mosaic_window_in_process(
                            paths_t1,
                            "EPSG:4326",
                            win_bbox,
                            patch_size,
                            patch_size,
                            OutputTileFormat::Png,
                            &style,
                        )?;
                        let img_rel = format!("images/{}/{base_stem}.png", cell.sample_split);
                        let yolo_rel = format!("labels/{}/{base_stem}.txt", cell.sample_split);
                        let dota_rel = format!("labelTxt/{}/{base_stem}.txt", cell.sample_split);

                        zw.start_file(&img_rel, png_opts).map_err(|e| {
                            CatalogError::Internal(format!("写入检测图像失败: {e}"))
                        })?;
                        zw.write_all(&img_png).map_err(|e| {
                            CatalogError::Internal(format!("写入检测图像字节失败: {e}"))
                        })?;

                        zw.start_file(&yolo_rel, text_opts).map_err(|e| {
                            CatalogError::Internal(format!("写入 YOLO-OBB 标签失败: {e}"))
                        })?;
                        zw.write_all(yolo_lines.join("\n").as_bytes())
                            .map_err(|e| {
                                CatalogError::Internal(format!("写入 YOLO-OBB 字节失败: {e}"))
                            })?;

                        zw.start_file(&dota_rel, text_opts).map_err(|e| {
                            CatalogError::Internal(format!("写入 DOTA 标签失败: {e}"))
                        })?;
                        zw.write_all(dota_lines.join("\n").as_bytes())
                            .map_err(|e| {
                                CatalogError::Internal(format!("写入 DOTA 字节失败: {e}"))
                            })?;

                        coco_images.push(json!({
                            "id": next_coco_img_id,
                            "file_name": img_rel,
                            "width": patch_size,
                            "height": patch_size,
                            "split": cell.sample_split,
                            "bbox_epsg4326": win_bbox,
                        }));
                        next_coco_img_id += 1;
                        let box_cnt = patch_coco_anns.len();
                        coco_annotations.extend(patch_coco_anns);

                        exported_manifest.push(json!({
                            "patch_id": base_stem,
                            "source_dataset": sjob.dataset_code,
                            "gsd_m": sjob.gsd_m,
                            "split": cell.sample_split,
                            "image": img_rel,
                            "yolo_obb_label": yolo_rel,
                            "dota_label": dota_rel,
                            "object_count": box_cnt,
                            "bbox_epsg4326": win_bbox,
                        }));
                        continue;
                    }

                    if task == "change_detection" {
                        let img_a = render_mosaic_window_in_process(
                            paths_t1,
                            "EPSG:4326",
                            win_bbox,
                            patch_size,
                            patch_size,
                            OutputTileFormat::Png,
                            &style,
                        )?;
                        let img_b = render_mosaic_window_in_process(
                            paths_t2,
                            "EPSG:4326",
                            win_bbox,
                            patch_size,
                            patch_size,
                            OutputTileFormat::Png,
                            &style,
                        )?;
                        let mask_samples: Vec<DatasetSampleFeature>;
                        let mask_samples_ref: &[DatasetSampleFeature] = if remap_contiguous {
                            mask_samples = window_samples
                                .iter()
                                .map(|s| {
                                    let mut cloned = s.clone();
                                    if let Some(&t_idx) = class_id_to_train_idx.get(&s.class_id) {
                                        cloned.class_id = t_idx;
                                    }
                                    cloned
                                })
                                .collect();
                            &mask_samples
                        } else {
                            &window_samples
                        };
                        let mask_png = rasterize_grid_patch_mask_png(
                            &neighbor_completed,
                            mask_samples_ref,
                            win_bbox,
                            patch_size,
                        )?;

                        let a_rel = format!("A/{}/{base_stem}.png", cell.sample_split);
                        let b_rel = format!("B/{}/{base_stem}.png", cell.sample_split);
                        let lbl_rel = format!("label/{}/{base_stem}.png", cell.sample_split);

                        zw.start_file(&a_rel, png_opts).map_err(|e| {
                            CatalogError::Internal(format!("写入变化检测 T1 (A/) 失败: {e}"))
                        })?;
                        zw.write_all(&img_a).map_err(|e| {
                            CatalogError::Internal(format!("写入变化检测 T1 字节失败: {e}"))
                        })?;

                        zw.start_file(&b_rel, png_opts).map_err(|e| {
                            CatalogError::Internal(format!("写入变化检测 T2 (B/) 失败: {e}"))
                        })?;
                        zw.write_all(&img_b).map_err(|e| {
                            CatalogError::Internal(format!("写入变化检测 T2 字节失败: {e}"))
                        })?;

                        zw.start_file(&lbl_rel, png_opts).map_err(|e| {
                            CatalogError::Internal(format!("写入变化检测掩膜 (label/) 失败: {e}"))
                        })?;
                        zw.write_all(&mask_png).map_err(|e| {
                            CatalogError::Internal(format!("写入变化检测掩膜字节失败: {e}"))
                        })?;

                        cd_split_lists
                            .entry(cell.sample_split.clone())
                            .or_default()
                            .push(format!("{base_stem}.png"));

                        exported_manifest.push(json!({
                            "patch_id": base_stem,
                            "t1_dataset": sjob.dataset_code,
                            "t2_dataset": sjob.compare_dataset_code,
                            "split": cell.sample_split,
                            "image_t1": a_rel,
                            "image_t2": b_rel,
                            "change_mask": lbl_rel,
                            "change_polygons_in_window": window_samples.len(),
                            "bbox_epsg4326": win_bbox,
                        }));
                        continue;
                    }

                    // 默认：segmentation（地物/地块分割，输出语义 masks/ + 防粘连地块边界 boundaries/）
                    let img_png = render_mosaic_window_in_process(
                        paths_t1,
                        "EPSG:4326",
                        win_bbox,
                        patch_size,
                        patch_size,
                        OutputTileFormat::Png,
                        &style,
                    )?;
                    let mask_samples: Vec<DatasetSampleFeature>;
                    let mask_samples_ref: &[DatasetSampleFeature] = if remap_contiguous {
                        mask_samples = window_samples
                            .iter()
                            .map(|s| {
                                let mut cloned = s.clone();
                                if let Some(&t_idx) = class_id_to_train_idx.get(&s.class_id) {
                                    cloned.class_id = t_idx;
                                }
                                cloned
                            })
                            .collect();
                        &mask_samples
                    } else {
                        &window_samples
                    };
                    let mask_png = rasterize_grid_patch_mask_png(
                        &neighbor_completed,
                        mask_samples_ref,
                        win_bbox,
                        patch_size,
                    )?;

                    let img_rel = format!("images/{}/{base_stem}.png", cell.sample_split);
                    let mask_rel = format!("masks/{}/{base_stem}.png", cell.sample_split);

                    zw.start_file(&img_rel, png_opts).map_err(|e| {
                        CatalogError::Internal(format!("写入分割影像失败: {e}"))
                    })?;
                    zw.write_all(&img_png).map_err(|e| {
                        CatalogError::Internal(format!("写入分割影像字节失败: {e}"))
                    })?;

                    zw.start_file(&mask_rel, png_opts).map_err(|e| {
                        CatalogError::Internal(format!("写入分割掩膜失败: {e}"))
                    })?;
                    zw.write_all(&mask_png).map_err(|e| {
                        CatalogError::Internal(format!("写入分割掩膜字节失败: {e}"))
                    })?;

                    let mut boundary_rel_opt = None;
                    if include_boundary {
                        let bnd_png = rasterize_grid_patch_boundary_mask_png(
                            &neighbor_completed,
                            &window_samples,
                            win_bbox,
                            patch_size,
                        )?;
                        let bnd_rel = format!("boundaries/{}/{base_stem}.png", cell.sample_split);
                        zw.start_file(&bnd_rel, png_opts).map_err(|e| {
                            CatalogError::Internal(format!("写入地块边界掩膜失败: {e}"))
                        })?;
                        zw.write_all(&bnd_png).map_err(|e| {
                            CatalogError::Internal(format!("写入地块边界掩膜字节失败: {e}"))
                        })?;
                        boundary_rel_opt = Some(bnd_rel);
                    }

                    exported_manifest.push(json!({
                        "patch_id": base_stem,
                        "source_dataset": sjob.dataset_code,
                        "split": cell.sample_split,
                        "image": img_rel,
                        "mask": mask_rel,
                        "boundary_mask": boundary_rel_opt,
                        "foreground_features_in_window": window_samples.len(),
                        "bbox_epsg4326": win_bbox,
                    }));
                }
            }
        }

        if task == "detection" {
            let mut yaml_lines = vec![
                "# Ultralytics YOLO-OBB / Detection Dataset Config (Generated by Cangling Catalog)".to_string(),
                "path: .".to_string(),
                "train: images/train".to_string(),
                "val: images/val".to_string(),
                "names:".to_string(),
            ];
            for (idx, c) in fg_classes.iter().enumerate() {
                yaml_lines.push(format!("  {idx}: {}", c.key));
            }
            zw.start_file("dataset.yaml", text_opts)
                .map_err(|e| CatalogError::Internal(format!("写入 dataset.yaml 失败: {e}")))?;
            zw.write_all(yaml_lines.join("\n").as_bytes())
                .map_err(|e| CatalogError::Internal(format!("写入 dataset.yaml 字节失败: {e}")))?;

            let coco_cats: Vec<Value> = fg_classes
                .iter()
                .map(|c| json!({ "id": c.id, "name": c.key, "title_zh": c.name }))
                .collect();
            let coco_doc = json!({
                "info": {
                    "description": proj_clone.name,
                    "project_code": proj_clone.code,
                    "task_type": "detection_obb",
                },
                "categories": coco_cats,
                "images": coco_images,
                "annotations": coco_annotations,
            });
            let coco_bytes = serde_json::to_vec_pretty(&coco_doc)
                .map_err(|e| CatalogError::Internal(format!("序列化 COCO JSON 失败: {e}")))?;
            zw.start_file("annotations/instances.json", text_opts)
                .map_err(|e| CatalogError::Internal(format!("写入 COCO JSON 失败: {e}")))?;
            zw.write_all(&coco_bytes)
                .map_err(|e| CatalogError::Internal(format!("写入 COCO JSON 字节失败: {e}")))?;
        } else if task == "change_detection" {
            for (sp, names) in &cd_split_lists {
                let list_rel = format!("list/{sp}.txt");
                zw.start_file(&list_rel, text_opts)
                    .map_err(|e| CatalogError::Internal(format!("写入 {list_rel} 失败: {e}")))?;
                zw.write_all(names.join("\n").as_bytes())
                    .map_err(|e| CatalogError::Internal(format!("写入 {list_rel} 字节失败: {e}")))?;
            }
        } else if task == "classification" {
            zw.start_file("labels.csv", text_opts)
                .map_err(|e| CatalogError::Internal(format!("写入 labels.csv 失败: {e}")))?;
            zw.write_all(cls_csv_lines.join("\n").as_bytes())
                .map_err(|e| CatalogError::Internal(format!("写入 labels.csv 字节失败: {e}")))?;
        }

        let lut_map: serde_json::Map<String, Value> = class_id_to_train_idx
            .iter()
            .map(|(cid, tidx)| (cid.to_string(), json!(tidx)))
            .collect();
        let meta_doc = json!({
            "project_id": proj_clone.project_id,
            "project_code": proj_clone.code,
            "project_name": proj_clone.name,
            "task_type": proj_clone.task_type,
            "target_gsd_m": proj_clone.target_gsd_m,
            "patch_size": patch_size,
            "overlap_px": overlap,
            "stride_px": stride_px,
            "ignore_index": 255,
            "background_index": 0,
            "mask_encoding_mode": if remap_contiguous { "contiguous_1_to_k" } else { "global_class_id" },
            "num_train_classes_with_background": train_index_to_class_id.len(),
            "class_id_to_train_index": lut_map,
            "train_index_to_class_id": train_index_to_class_id,
            "boundary_encoding": if task == "segmentation" && include_boundary {
                json!({ "0": "background", "1": "interior", "2": "instance_boundary_2px", "255": "ignore" })
            } else {
                Value::Null
            },
            "sources": proj_clone.sources,
            "classes": proj_clone.label_classes,
            "patch_count": exported_manifest.len(),
            "patches": exported_manifest,
        });
        let meta_bytes = serde_json::to_vec_pretty(&meta_doc)
            .map_err(|e| CatalogError::Internal(format!("序列化 dataset_meta.json 失败: {e}")))?;
        zw.start_file("dataset_meta.json", text_opts)
            .map_err(|e| CatalogError::Internal(format!("写入 dataset_meta.json 失败: {e}")))?;
        zw.write_all(&meta_bytes)
            .map_err(|e| CatalogError::Internal(format!("写入元数据字节失败: {e}")))?;

        let finished = zw
            .finish()
            .map_err(|e| CatalogError::Internal(format!("封装样本工程 ZIP 失败: {e}")))?;
        Ok(finished.into_inner())
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("导出样本工程线程异常: {e}")))??;

    let cd = format!(
        "attachment; filename=\"{}_{}_{}x{}.zip\"",
        proj.code, proj.task_type, patch_size, patch_size
    );
    emit_system_log(
        &state,
        "sample",
        "INFO",
        "EXPORT_TRAINING_ZIP",
        &grant.actor_username,
        Some(&proj.code),
        format!("导出样本工程「{}」深度学习训练包（{}×{}px，范式: {}）", proj.name, patch_size, patch_size, proj.task_type),
        json!({ "project_code": proj.code, "task_type": proj.task_type, "patch_size": patch_size, "overlap": overlap, "remap_contiguous": remap_contiguous }),
    );
    let cd_val = HeaderValue::from_str(&cd)
        .unwrap_or_else(|_| HeaderValue::from_static("attachment; filename=\"sample_project.zip\""));

    Ok((
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/zip"),
            ),
            (header::CONTENT_DISPOSITION, cd_val),
        ],
        zip_bytes,
    )
        .into_response())
}

#[derive(Debug, Deserialize, Default)]
struct DatasetEarthOverlayQuery {
    bbox: Option<String>,
    max_side: Option<u32>,
    bands: Option<String>,
    stretch: Option<String>,
    decloud: Option<String>,
    format: Option<String>,
    access_token: Option<String>,
    token: Option<String>,
}

async fn api_get_dataset_earth_overlay_png(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    headers: HeaderMap,
    Query(q): Query<DatasetEarthOverlayQuery>,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;
    let bbox_override = match q.bbox.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            let parts: Vec<f64> = raw
                .split(',')
                .map(|p| {
                    p.trim()
                        .parse::<f64>()
                        .map_err(|_| CatalogError::InvalidInput(format!("非法 bbox 坐标分量: {p}")))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if parts.len() != 4 {
                return Err(
                    CatalogError::InvalidInput("bbox 必须包含 4 个逗号分隔经纬度".into()).into(),
                );
            }
            Some([parts[0], parts[1], parts[2], parts[3]])
        }
        _ => None,
    };

    let (bbox, hrefs) = repo
        .resolve_dataset_mosaic_window_sources(&code_or_id, bbox_override)
        .await?;
    let [w, s, e, n] = bbox;
    if (e - w) > 180.0 {
        return Err(CatalogError::Conflict(
            "跨 ±180° 反子午线数据集不支持单张北向上矩形贴图".into(),
        )
        .into());
    }
    let mut paths = Vec::with_capacity(hrefs.len());
    for href in &hrefs {
        if let Ok(p) = state.storage.resolve_gdal_dataset_path(href) {
            paths.push(p);
        }
    }
    if paths.is_empty() {
        return Err(CatalogError::NotFound(
            "目标空间窗口内未找到数据集关联的本地归档栅格资产".into(),
        )
        .into());
    }

    let max_side = q.max_side.unwrap_or(1280).clamp(128, 2048);
    let lon_span = (e - w).abs().max(1e-6);
    let lat_span = (n - s).abs().max(1e-6);
    let (width, height) = if lon_span >= lat_span {
        let h = ((max_side as f64) * (lat_span / lon_span)).round() as u32;
        (max_side, h.clamp(64, max_side))
    } else {
        let w_px = ((max_side as f64) * (lon_span / lat_span)).round() as u32;
        (w_px.clamp(64, max_side), max_side)
    };

    let want_webp = q
        .format
        .as_deref()
        .is_some_and(|f| f.trim().eq_ignore_ascii_case("webp"));
    let style = RasterStyleSpec::parse_with_decloud(
        q.bands.as_deref(),
        q.stretch.as_deref(),
        q.decloud.as_deref(),
    )?;
    let (img_bytes, content_type) =
        tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, HeaderValue), CatalogError> {
            let primary_fmt = if want_webp {
                OutputTileFormat::Webp
            } else {
                OutputTileFormat::Png
            };
            let bytes = render_mosaic_window_in_process(
                &paths,
                "EPSG:4326",
                bbox,
                width,
                height,
                primary_fmt,
                &style,
            )?;
            if !want_webp && bytes.len() > 3_800_000 {
                let webp_bytes = render_mosaic_window_in_process(
                    &paths,
                    "EPSG:4326",
                    bbox,
                    width,
                    height,
                    OutputTileFormat::Webp,
                    &style,
                )?;
                return Ok((webp_bytes, HeaderValue::from_static("image/webp")));
            }
            let ct = if want_webp {
                HeaderValue::from_static("image/webp")
            } else {
                HeaderValue::from_static("image/png")
            };
            Ok((bytes, ct))
        })
        .await
        .map_err(|err| {
            CatalogError::Internal(format!("渲染数据集三维地球镶嵌贴图线程异常: {err}"))
        })??;

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, content_type)],
        img_bytes,
    )
        .into_response())
}

// ---------------- 遥感影像定量统计、像元探针与空间剖面线 API (Phase 1 / 2 / 3) ----------------

#[derive(Debug, Deserialize, Default)]
struct RasterStatsQuery {
    bbox: Option<String>,
    refresh: Option<String>,
    item_id: Option<Uuid>,
    exclude_items: Option<String>,
    access_token: Option<String>,
    token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RasterProbeQuery {
    lon: f64,
    lat: f64,
    access_token: Option<String>,
    token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RasterTransectRequest {
    coordinates: Vec<[f64; 2]>,
    steps: Option<usize>,
    access_token: Option<String>,
    token: Option<String>,
}

fn parse_optional_bbox_param(raw: Option<&str>) -> Result<Option<[f64; 4]>, CatalogError> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let parts: Vec<f64> = s
        .split(',')
        .map(|p| {
            p.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| CatalogError::InvalidInput(format!("非法 bbox 坐标分量: {p}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if parts.len() != 4 || parts[2] <= parts[0] || parts[3] <= parts[1] {
        return Err(CatalogError::InvalidInput(
            "bbox 须为 west,south,east,north 且满足 west < east, south < north".into(),
        ));
    }
    Ok(Some([parts[0], parts[1], parts[2], parts[3]]))
}

fn infer_item_sar_calibration(item: &catalog_core::ImageryItem) -> (bool, SarCalibrationHint) {
    let is_sar = item.sensor_type == SensorType::Sar;
    if !is_sar {
        return (false, SarCalibrationHint::None);
    }
    let constel = item.constellation.trim().to_ascii_uppercase();
    let src_col = item
        .properties
        .get("cangling:source_collection")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    if constel == "SENTINEL-1" || src_col.contains("sentinel-1-rtc") {
        (
            true,
            SarCalibrationHint::PreQuantizedDb {
                min_db: -35.0,
                max_db: 5.0,
            },
        )
    } else {
        let sf = item
            .properties
            .get("sar:scale_factor")
            .or_else(|| item.properties.get("scale_factor"))
            .and_then(serde_json::Value::as_f64)
            .filter(|&v| v > 0.0 && v.is_finite());
        (true, SarCalibrationHint::LinearAmplitude { scale_factor: sf })
    }
}

fn pick_primary_local_cog_asset(assets: &[ImageryAsset]) -> Option<&ImageryAsset> {
    let is_managed = |a: &ImageryAsset| {
        matches!(
            a.storage_backend,
            catalog_core::StorageBackendKind::PosixShared
                | catalog_core::StorageBackendKind::S3Internal
        )
    };
    assets
        .iter()
        .find(|a| is_managed(a) && a.asset_key == "analytic_cog")
        .or_else(|| {
            assets
                .iter()
                .find(|a| is_managed(a) && a.asset_key == "visual_cog")
        })
        .or_else(|| {
            assets.iter().find(|a| {
                is_managed(a)
                    && (a.mime_type.to_ascii_lowercase().contains("tiff")
                        || a.href.to_ascii_lowercase().ends_with(".tif"))
            })
        })
}

async fn api_item_raster_stats(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<RasterStatsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id}")))?;
    let assets = repo.list_assets(item.id).await?;
    let cog_asset = pick_primary_local_cog_asset(&assets).ok_or_else(|| {
        CatalogError::NotFound("该影像尚未归档本地 COG 原图，请先拉取原图入库后再查看直方图统计".into())
    })?;

    let viewport_bbox = parse_optional_bbox_param(q.bbox.as_deref())?;
    let force_refresh = q
        .refresh
        .as_deref()
        .is_some_and(|v| matches!(v.trim(), "1" | "true" | "yes"));

    if viewport_bbox.is_none()
        && !force_refresh
        && let Some(cached_val) = cog_asset.extra_metadata.get("stats")
        && let Ok(report) = serde_json::from_value::<RasterAnalyticsReport>(cached_val.clone())
        && report.schema_version == catalog_tile::analytics::ANALYTICS_SCHEMA_VERSION
    {
        return Ok(Json(report));
    }

    let gdal_path = state.storage.resolve_gdal_dataset_path(&cog_asset.href)?;
    let (is_sar, _) = infer_item_sar_calibration(&item);
    let report = tokio::task::spawn_blocking(move || {
        compute_raster_analytics_stats(std::slice::from_ref(&gdal_path), viewport_bbox, is_sar)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("直方图统计工作线程异常退出: {e}")))??;

    if viewport_bbox.is_none()
        && let Ok(stats_json) = serde_json::to_value(&report)
    {
        let mut next_extra = if cog_asset.extra_metadata.is_object() {
            cog_asset.extra_metadata.clone()
        } else {
            json!({})
        };
        if let Some(obj) = next_extra.as_object_mut() {
            obj.insert("stats".into(), stats_json);
        }
        let repo_bg = repo.clone();
        let aid = cog_asset.asset_id;
        let rm_clone = cog_asset.raster_meta.clone();
        tokio::spawn(async move {
            let _ = repo_bg
                .update_asset_raster_and_extra_meta(aid, rm_clone.as_ref(), &next_extra)
                .await;
        });
    }

    Ok(Json(report))
}

async fn api_dataset_raster_stats(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    headers: HeaderMap,
    Query(q): Query<RasterStatsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let (ds, _, _, scenes) = repo.list_dataset_mosaic_scenes(&code_or_id).await?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;

    let viewport_bbox = parse_optional_bbox_param(q.bbox.as_deref())?;
    let force_refresh = q
        .refresh
        .as_deref()
        .is_some_and(|v| matches!(v.trim(), "1" | "true" | "yes"));
    let exclude_ids: Vec<Uuid> = q
        .exclude_items
        .as_deref()
        .map(|raw| {
            raw.split(',')
                .filter_map(|s| Uuid::parse_str(s.trim()).ok())
                .collect()
        })
        .unwrap_or_default();

    // 统一采用与单景详情面板完全一致的 `pick_primary_local_cog_asset`（优先 `analytic_cog` 16-bit 分析原图），
    // 并支持通过 `?item_id=` 精确查询数据集中单景影像直方图及通过 `?exclude_items=` 过滤已隐藏图层。
    if let Some(target_id) = q.item_id {
        if !scenes.iter().any(|s| s.id == target_id) {
            return Err(CatalogError::NotFound("指定影像不属于当前数据集".into()).into());
        }
        let item = repo
            .get_item(&target_id.to_string())
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {target_id}")))?;
        let assets = repo.list_assets(item.id).await?;
        let cog_asset = pick_primary_local_cog_asset(&assets).ok_or_else(|| {
            CatalogError::NotFound("所选影像尚未归档本地 COG 原图".into())
        })?;
        if viewport_bbox.is_none()
            && !force_refresh
            && let Some(cached_val) = cog_asset.extra_metadata.get("stats")
            && let Ok(report) = serde_json::from_value::<RasterAnalyticsReport>(cached_val.clone())
            && report.schema_version == catalog_tile::analytics::ANALYTICS_SCHEMA_VERSION
        {
            return Ok(Json(report));
        }
        let gdal_path = state.storage.resolve_gdal_dataset_path(&cog_asset.href)?;
        let (is_sar, _) = infer_item_sar_calibration(&item);
        let report = tokio::task::spawn_blocking(move || {
            compute_raster_analytics_stats(std::slice::from_ref(&gdal_path), viewport_bbox, is_sar)
        })
        .await
        .map_err(|e| CatalogError::Internal(format!("数据集单景直方图统计线程异常退出: {e}")))??;
        return Ok(Json(report));
    }

    let mut paths = Vec::new();
    let mut any_sar = false;
    let mut single_cached_report: Option<RasterAnalyticsReport> = None;

    for sc in &scenes {
        if !sc.has_local_cog || exclude_ids.contains(&sc.id) {
            continue;
        }
        if let Some([vw, vs, ve, vn]) = viewport_bbox {
            let [sw, ss, se, sn] = sc.bbox;
            if (se - sw) <= 180.0 && (se < vw || sw > ve || sn < vs || ss > vn) {
                continue;
            }
        }
        if let Ok(Some(item)) = repo.get_item(&sc.id.to_string()).await
            && let Ok(assets) = repo.list_assets(item.id).await
            && let Some(cog_asset) = pick_primary_local_cog_asset(&assets)
            && let Ok(gpath) = state.storage.resolve_gdal_dataset_path(&cog_asset.href)
        {
            let (sc_sar, _) = infer_item_sar_calibration(&item);
            if sc_sar {
                any_sar = true;
            }
            if paths.is_empty()
                && viewport_bbox.is_none()
                && !force_refresh
                && let Some(cached_val) = cog_asset.extra_metadata.get("stats")
                && let Ok(rep) = serde_json::from_value::<RasterAnalyticsReport>(cached_val.clone())
                && rep.schema_version == catalog_tile::analytics::ANALYTICS_SCHEMA_VERSION
            {
                single_cached_report = Some(rep);
            }
            paths.push(gpath);
            if paths.len() >= 10 {
                break;
            }
        }
    }

    if paths.is_empty() {
        return Err(CatalogError::NotFound("当前数据集或视野内尚无已归档本地 COG 影像".into()).into());
    }
    if paths.len() == 1
        && let Some(cached) = single_cached_report
    {
        return Ok(Json(cached));
    }

    let report = tokio::task::spawn_blocking(move || {
        compute_raster_analytics_stats(&paths, viewport_bbox, any_sar)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("数据集直方图统计工作线程异常退出: {e}")))??;
    Ok(Json(report))
}

async fn detect_dataset_sar_calibration(
    repo: &CatalogRepository,
    code_or_id: &str,
) -> (bool, SarCalibrationHint) {
    if let Ok((_, _, _, scenes)) = repo.list_dataset_mosaic_scenes(code_or_id).await
        && let Some(sc) = scenes.iter().find(|s| s.has_local_cog)
        && let Ok(Some(item)) = repo.get_item(&sc.id.to_string()).await
    {
        return infer_item_sar_calibration(&item);
    }
    (false, SarCalibrationHint::None)
}

async fn api_item_raster_probe(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<RasterProbeQuery>,
) -> Result<impl IntoResponse, ApiError> {
    if !q.lon.is_finite() || !q.lat.is_finite() || !(-180.0..=180.0).contains(&q.lon) || !(-90.0..=90.0).contains(&q.lat) {
        return Err(CatalogError::InvalidInput("经纬度坐标超出合法范围".into()).into());
    }
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id}")))?;
    let assets = repo.list_assets(item.id).await?;
    let cog_asset = pick_primary_local_cog_asset(&assets).ok_or_else(|| {
        CatalogError::NotFound("该影像尚未归档本地 COG 原图，无法执行原生 16-bit 像元探针读取".into())
    })?;
    let gdal_path = state.storage.resolve_gdal_dataset_path(&cog_asset.href)?;
    let (is_sar, sar_calib) = infer_item_sar_calibration(&item);
    let lon = q.lon;
    let lat = q.lat;
    let probe_opt = tokio::task::spawn_blocking(move || {
        probe_raster_point(&gdal_path, lon, lat, is_sar, sar_calib)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("像元探针工作线程异常退出: {e}")))??;

    Ok(Json(json!({
        "hit": probe_opt.is_some(),
        "item_id": item.id,
        "stac_id": item.stac_id,
        "acquisition_time": item.acquisition_time,
        "constellation": item.constellation,
        "satellite_id": item.satellite_id,
        "sensor_type": item.sensor_type,
        "probe": probe_opt,
    })))
}

async fn api_dataset_raster_probe(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    headers: HeaderMap,
    Query(q): Query<RasterProbeQuery>,
) -> Result<impl IntoResponse, ApiError> {
    if !q.lon.is_finite() || !q.lat.is_finite() || !(-180.0..=180.0).contains(&q.lon) || !(-90.0..=90.0).contains(&q.lat) {
        return Err(CatalogError::InvalidInput("经纬度坐标超出合法范围".into()).into());
    }
    let repo = require_repo(&state)?;
    let (ds, _, _, scenes) = repo.list_dataset_mosaic_scenes(&code_or_id).await?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;

    let mut candidates = Vec::new();
    for sc in &scenes {
        if !sc.has_local_cog {
            continue;
        }
        let [w, s, e, n] = sc.bbox;
        if (e - w) <= 180.0 && (q.lon < w - 0.01 || q.lon > e + 0.01 || q.lat < s - 0.01 || q.lat > n + 0.01) {
            continue;
        }
        if let Ok(Some(item)) = repo.get_item(&sc.id.to_string()).await
            && let Ok(assets) = repo.list_assets(item.id).await
            && let Some(cog) = pick_primary_local_cog_asset(&assets)
            && let Ok(gpath) = state.storage.resolve_gdal_dataset_path(&cog.href)
        {
            let (is_sar, sar_calib) = infer_item_sar_calibration(&item);
            candidates.push((item, gpath, is_sar, sar_calib));
            if candidates.len() >= 8 {
                break;
            }
        }
    }

    let lon = q.lon;
    let lat = q.lat;
    let hits = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        for (item, gpath, is_sar, sar_calib) in candidates {
            if let Ok(Some(pr)) = probe_raster_point(&gpath, lon, lat, is_sar, sar_calib) {
                out.push(json!({
                    "item_id": item.id,
                    "stac_id": item.stac_id,
                    "acquisition_time": item.acquisition_time,
                    "constellation": item.constellation,
                    "satellite_id": item.satellite_id,
                    "sensor_type": item.sensor_type,
                    "probe": pr,
                }));
            }
        }
        out
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("数据集像元探针工作线程异常退出: {e}")))?;

    let primary = hits.first().cloned();
    Ok(Json(json!({
        "hit": !hits.is_empty(),
        "dataset_code": ds.code,
        "dataset_name": ds.name,
        "lon": (lon * 1e6).round() / 1e6,
        "lat": (lat * 1e6).round() / 1e6,
        "primary_hit": primary,
        "scene_hits": hits,
    })))
}

async fn api_item_raster_transect(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<RasterTransectRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let item = repo
        .get_item(&id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {id}")))?;
    let assets = repo.list_assets(item.id).await?;
    let cog_asset = pick_primary_local_cog_asset(&assets).ok_or_else(|| {
        CatalogError::NotFound("该影像尚未归档本地 COG 原图，无法采样空间剖面线".into())
    })?;
    let gdal_path = state.storage.resolve_gdal_dataset_path(&cog_asset.href)?;
    let (is_sar, sar_calib) = infer_item_sar_calibration(&item);
    let coords = req.coordinates;
    let steps = req.steps.unwrap_or(96);
    let report = tokio::task::spawn_blocking(move || {
        sample_raster_transect(std::slice::from_ref(&gdal_path), &coords, steps, is_sar, sar_calib)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("空间剖面线采样线程异常退出: {e}")))??;
    Ok(Json(report))
}

async fn api_dataset_raster_transect(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<RasterTransectRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = req.access_token.as_deref().or(req.token.as_deref());
    authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;

    if req.coordinates.len() < 2 {
        return Err(CatalogError::InvalidInput("空间剖面线至少需要 2 个经纬度顶点".into()).into());
    }
    let mut min_lon = f64::INFINITY;
    let mut max_lon = f64::NEG_INFINITY;
    let mut min_lat = f64::INFINITY;
    let mut max_lat = f64::NEG_INFINITY;
    for &[lon, lat] in &req.coordinates {
        min_lon = min_lon.min(lon);
        max_lon = max_lon.max(lon);
        min_lat = min_lat.min(lat);
        max_lat = max_lat.max(lat);
    }
    let line_bbox = Some([
        min_lon - 0.005,
        min_lat - 0.005,
        max_lon + 0.005,
        max_lat + 0.005,
    ]);
    let (_, hrefs) = repo
        .resolve_dataset_mosaic_window_sources(&code_or_id, line_bbox)
        .await?;
    let mut paths = Vec::with_capacity(hrefs.len());
    for href in &hrefs {
        if let Ok(p) = state.storage.resolve_gdal_dataset_path(href) {
            paths.push(p);
        }
    }
    if paths.is_empty() {
        return Err(CatalogError::NotFound("剖面线经过区域未命中本地已归档 COG 影像".into()).into());
    }
    let (is_sar, sar_calib) = detect_dataset_sar_calibration(repo, &code_or_id).await;
    let coords = req.coordinates;
    let steps = req.steps.unwrap_or(96);
    let report = tokio::task::spawn_blocking(move || {
        sample_raster_transect(&paths, &coords, steps, is_sar, sar_calib)
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("数据集空间剖面线采样线程异常退出: {e}")))??;
    Ok(Json(report))
}

// ---------------- Streamable HTTP MCP ----------------

async fn mcp_method_not_allowed() -> impl IntoResponse {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        [(header::ALLOW, "POST")],
        "MCP endpoint only accepts POST application/json",
    )
}

async fn mcp_post_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if !check_origin_allowed(origin, &state.mcp_cfg.allowed_origins) {
        return (StatusCode::FORBIDDEN, "Untrusted browser Origin denied").into_response();
    }

    let proto_ver = headers
        .get("mcp-protocol-version")
        .and_then(|v| v.to_str().ok());
    if !check_protocol_version_header(proto_ver) {
        return (
            StatusCode::BAD_REQUEST,
            "Unsupported MCP-Protocol-Version header",
        )
            .into_response();
    }

    let ct_ok = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.to_ascii_lowercase().starts_with("application/json"));
    if !ct_ok {
        return (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Content-Type must be application/json",
        )
            .into_response();
    }

    match handle_mcp_request(
        &body,
        &state.mcp_cfg,
        state.repo.as_ref(),
        Some(&state.storage),
    )
    .await
    {
        Ok(Some(resp)) => (
            StatusCode::OK,
            [("mcp-protocol-version", DEFAULT_PROTOCOL_VERSION)],
            Json(resp),
        )
            .into_response(),
        Ok(None) => StatusCode::ACCEPTED.into_response(),
        Err(err_resp) => (StatusCode::OK, Json(err_resp)).into_response(),
    }
}

// ---------------- 辅助工具与统一错误映射 ----------------

fn require_repo(state: &AppState) -> Result<&CatalogRepository, CatalogError> {
    state.repo.as_ref().ok_or_else(|| {
        CatalogError::Internal("服务当前未配置 DATABASE_URL 连接 PostGIS 数据库".into())
    })
}

fn select_primary_raster_asset(assets: &[ImageryAsset]) -> Result<&ImageryAsset, CatalogError> {
    for preferred_key in ["visual_cog", "analytic_cog", "raw_archive"] {
        if let Some(found) = assets
            .iter()
            .find(|a| a.storage_backend.is_managed() && a.asset_key == preferred_key)
        {
            return Ok(found);
        }
    }
    Err(CatalogError::NotFound(
        "该影像暂无已归档栅格资产（本地目录或内部 S3）".into(),
    ))
}

async fn try_resolve_request_principal(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<Option<Principal>, CatalogError> {
    try_resolve_request_principal_with_query(headers, None, state).await
}

async fn try_resolve_request_principal_with_query(
    headers: &HeaderMap,
    query_token: Option<&str>,
    state: &AppState,
) -> Result<Option<Principal>, CatalogError> {
    // 1. 优先校验 Web 控制台 HttpOnly Cookie 会话（管理员或普通账号）
    if let Some(principal) = state.admin_auth.validate_request_cookie(headers).await? {
        return Ok(Some(principal));
    }

    // 2. 校验用户个人访问令牌（Personal Access Token，`clpat_...`）
    if let Some(raw_pat) = extract_user_personal_token(headers, query_token) {
        let repo = require_repo(state)?;
        let token_hash = hex_encode(&Sha256::digest(raw_pat.as_bytes()));
        let Some((username, role, display_name, perm)) = repo
            .verify_and_touch_user_personal_token(&token_hash)
            .await?
        else {
            return Err(CatalogError::Unauthorized(
                "个人访问令牌 (PAT) 无效、已吊销或已过期".into(),
            ));
        };
        return Ok(Some(Principal {
            username,
            role,
            display_name,
            auth_source: "pat".into(),
            token_permission: Some(perm),
        }));
    }

    // 3. 校验机器间 / 守护进程静态 Bearer Token
    let auth_bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let expected = state.auth_token.trim();
    if !expected.is_empty()
        && let Some(provided) = auth_bearer
        && provided == expected
    {
        return Ok(Some(Principal::machine()));
    }

    // 4. 离线校验统一身份中心 (cangling-auth) 签发的 OIDC / OAuth 2.1 Bearer JWT
    if let Some(jwt_candidate) =
        auth_bearer.or_else(|| query_token.map(str::trim).filter(|s| !s.is_empty()))
        && let Some(oidc_principal) = state
            .oidc_runtime
            .try_verify_bearer_jwt(jwt_candidate)
            .await?
    {
        return Ok(Some(oidc_principal));
    }

    if expected.is_empty()
        && !state.admin_auth.is_configured().await?
        && !state.oidc_runtime.current_config().await.is_effective()
    {
        // 仅当既未配置机器 Bearer Token、也未配置控制台密码或 OIDC 时，才允许本地无鉴权调试
        return Ok(Some(Principal {
            username: ADMIN_USERNAME.into(),
            role: "admin".into(),
            display_name: None,
            auth_source: "local".into(),
            token_permission: None,
        }));
    }

    Ok(None)
}

async fn verify_authenticated_user(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<Principal, CatalogError> {
    try_resolve_request_principal(headers, state)
        .await?
        .ok_or_else(|| {
            CatalogError::Unauthorized(
                "需要有效的登录会话 (Cookie)、个人访问令牌 (PAT) 或机器 Bearer Token".into(),
            )
        })
}

async fn verify_authenticated_write_user(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<Principal, CatalogError> {
    let principal = verify_authenticated_user(headers, state).await?;
    if !principal.allows_write() {
        return Err(CatalogError::Forbidden(
            "当前个人访问令牌仅为可读权限 (read)，无权执行创建、修改或删除操作".into(),
        ));
    }
    Ok(principal)
}

async fn verify_machine_or_admin_read(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<Principal, CatalogError> {
    let principal = verify_authenticated_user(headers, state).await?;
    if !principal.is_admin() {
        return Err(CatalogError::Forbidden(
            "当前账号为普通用户，仅管理员可执行此操作".into(),
        ));
    }
    Ok(principal)
}

async fn verify_machine_or_admin(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<Principal, CatalogError> {
    let principal = verify_machine_or_admin_read(headers, state).await?;
    if !principal.allows_write() {
        return Err(CatalogError::Forbidden(
            "当前个人访问令牌仅为可读权限 (read)，无权执行管理员写入或配置变更操作".into(),
        ));
    }
    Ok(principal)
}

struct ApiError(CatalogError);

impl From<CatalogError> for ApiError {
    fn from(value: CatalogError) -> Self {
        Self(value)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self.0 {
            CatalogError::InvalidInput(_) => StatusCode::BAD_REQUEST,
            CatalogError::NotFound(_) => StatusCode::NOT_FOUND,
            CatalogError::Conflict(_) => StatusCode::CONFLICT,
            CatalogError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            CatalogError::Forbidden(_) => StatusCode::FORBIDDEN,
            CatalogError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, Json(json!({ "error": self.0.to_string() }))).into_response()
    }
}

fn run_healthcheck(addr: SocketAddr) -> Result<()> {
    let target_ip = if addr.ip().is_unspecified() {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else {
        addr.ip()
    };
    let target = SocketAddr::new(target_ip, addr.port());
    let mut stream = TcpStream::connect_timeout(&target, Duration::from_secs(2))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut buf = [0_u8; 64];
    let n = stream.read(&mut buf)?;
    let head = std::str::from_utf8(&buf[..n]).unwrap_or_default();
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        bail!("健康检查返回非 200 响应: {head}");
    }
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("收到终止信号，cangling-catalog 正在优雅退出...");
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt as _;

    use super::*;

    async fn test_app() -> (Router, tempfile::TempDir) {
        let tmp = tempfile::tempdir().unwrap();
        let storage = PosixStorage::init(tmp.path()).await.unwrap();
        let admin_auth = AdminAuthService::init(None, Some("AdminTestPass#2026"), false)
            .await
            .unwrap();
        let state = AppState {
            repo: None,
            storage,
            admin_regions: AdminRegionService::default(),
            online_policy: OnlineSearchPolicy::default(),
            auto_watch: AutoWatchState::default(),
            gf_workers: Arc::new(GfWorkerRegistry::default()),
            client_presence: Arc::new(ClientPresenceRegistry::default()),
            tiles: CatalogTileService::new(None),
            mcp_cfg: McpConfig {
                public_base_url: "http://127.0.0.1:7605".into(),
                allowed_origins: vec![],
            },
            public_base_url: "http://127.0.0.1:7605".into(),
            auth_token: Arc::from("secret-token"),
            admin_auth,
            oidc_runtime: OidcRuntimeHandle::new(OidcParamsStored::default(), false),
            lease_signer: LeaseSigner::new("unit-test-lease-key"),
            scan_allowed_roots: Arc::from(Vec::new()),
            system_params: Arc::new(std::sync::RwLock::new(SystemParamsStored::default())),
            ai_extract_url: None,
            ai_shared_dir: tmp.path().join("ai-shared"),
            ai_http_client: reqwest::Client::new(),
            realtime: RealtimeEventHub::new(),
            web_dir: None,
            upload_sessions: Arc::new(RwLock::new(HashMap::new())),
            rf_model_cache: Arc::new(RwLock::new(HashMap::new())),
            ml_assist_sem: Arc::new(tokio::sync::Semaphore::new(2)),
        };
        (build_router(state), tmp)
    }

    #[tokio::test]
    async fn serves_health_ui_stac_and_mcp_endpoints() {
        let (app, _tmp) = test_app().await;

        let health_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(health_resp.status(), StatusCode::OK);

        let ui_resp = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(ui_resp.status(), StatusCode::OK);

        let earth_html_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/ui/earth/index.html")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(earth_html_resp.status(), StatusCode::OK);

        let wasm_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/ui/earth/pkg/cangling_desktop_bg.wasm")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wasm_resp.status(), StatusCode::OK);
        assert_eq!(
            wasm_resp
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap(),
            "application/wasm"
        );
        let wasm_bytes = axum::body::to_bytes(wasm_resp.into_body(), 32 * 1024 * 1024)
            .await
            .unwrap();
        assert!(
            wasm_bytes.len() > 5_000_000,
            "cangling-desktop WASM bundle size unexpected"
        );

        let get_mcp = app
            .clone()
            .oneshot(Request::builder().uri("/mcp").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(get_mcp.status(), StatusCode::METHOD_NOT_ALLOWED);

        let post_mcp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(post_mcp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn end_to_end_keeper_chunked_upload_with_hmac_lease_and_sha256() {
        let (app, _tmp) = test_app().await;
        let payload = b"cangling-geotiff-binary-stream-simulation";
        let expected_sha = hex_encode(&Sha256::digest(payload));

        // 1. 无 Bearer Token 应拒绝创建会话
        let unauth = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ingest/sessions")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"file_name":"scene.tif"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        // 2. 携带 Bearer Token 创建断点续传会话并领取 HMAC Lease
        let create_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ingest/sessions")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer secret-token")
                    .body(Body::from(
                        json!({
                            "file_name": "scene.tif",
                            "expected_bytes": payload.len(),
                            "expected_sha256": expected_sha
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_resp.status(), StatusCode::CREATED);
        let body_bytes = axum::body::to_bytes(create_resp.into_body(), 4096)
            .await
            .unwrap();
        let created: Value = serde_json::from_slice(&body_bytes).unwrap();
        let job_id = created["job_id"].as_str().unwrap();
        let lease = created["upload_lease"].as_str().unwrap();

        // 3. 分两片断点续传写入（仅需 Lease，无需暴露内部管理 Token）
        let patch1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/v1/ingest/sessions/{job_id}"))
                    .header("x-upload-lease", lease)
                    .header("x-upload-offset", "0")
                    .body(Body::from(&payload[..16]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(patch1.status(), StatusCode::NO_CONTENT);

        let patch2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/v1/ingest/sessions/{job_id}"))
                    .header("x-upload-lease", lease)
                    .header("x-upload-offset", "16")
                    .body(Body::from(&payload[16..]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(patch2.status(), StatusCode::NO_CONTENT);

        // 4. 完成并触发服务端 SHA-256 全量校验与原子归档
        let complete = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/v1/ingest/sessions/{job_id}/complete"))
                    .header("x-upload-lease", lease)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(complete.status(), StatusCode::ACCEPTED);
    }

    #[tokio::test]
    async fn admin_cookie_session_login_status_protected_route_and_logout() {
        let (app, _tmp) = test_app().await;

        // 1. 错误密码返回 401
        let bad_login = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"username":"admin","password":"wrong"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_login.status(), StatusCode::UNAUTHORIZED);

        // 2. 正确密码返回 200 并签发 HttpOnly Cookie
        let ok_login = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"username":"admin","password":"AdminTestPass#2026"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_login.status(), StatusCode::OK);
        let set_cookie = ok_login
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(set_cookie.contains("cangling_catalog_session="));
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("SameSite=Lax"));
        let cookie_pair = set_cookie.split(';').next().unwrap().to_string();

        // 3. 凭会话 Cookie 访问受保护写接口（无需暴露机器 Bearer Token）
        let cookie_write = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ingest/sessions")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &cookie_pair)
                    .body(Body::from(r#"{"file_name":"from_admin_ui.tif"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cookie_write.status(), StatusCode::CREATED);

        // 3.5 在线修改管理员密码并校验品牌 SVG 资源内嵌
        let svg_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/ui/image-bot.svg")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(svg_resp.status(), StatusCode::OK);
        assert_eq!(
            svg_resp
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap(),
            "image/svg+xml"
        );

        let change_pwd = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/change-password")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &cookie_pair)
                    .body(Body::from(
                        r#"{"current_password":"AdminTestPass#2026","new_password":"NewAdminPass#2027"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(change_pwd.status(), StatusCode::OK);
        let rotated_cookie = change_pwd
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();

        // 4. 注销后会话立即失效
        let logout_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/logout")
                    .header(header::COOKIE, &rotated_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(logout_resp.status(), StatusCode::OK);

        let after_logout = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/ingest/sessions")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &cookie_pair)
                    .body(Body::from(r#"{"file_name":"after_logout.tif"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(after_logout.status(), StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn cli_reset_password_accepts_short_p_flag_and_global_db_url() {
        let parsed = Cli::try_parse_from([
            "cangling-catalog",
            "reset-password",
            "-p",
            "NewAdminPass#2026",
            "--database-url",
            "postgres://cangling:pwd@127.0.0.1:5432/catalog",
        ])
        .expect("parse reset-password -p");
        assert_eq!(
            parsed.database_url.as_deref(),
            Some("postgres://cangling:pwd@127.0.0.1:5432/catalog")
        );
        match parsed.command {
            Some(Commands::ResetPassword { password, username }) => {
                assert_eq!(password, "NewAdminPass#2026");
                assert_eq!(username, ADMIN_USERNAME);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[tokio::test]
    async fn oidc_tx_cookie_hmac_and_system_params_hot_reload() {
        let rt = OidcRuntimeHandle::new(OidcParamsStored::default(), true);
        let tx = OidcBrowserTx {
            state: "st_abc123".into(),
            nonce: "nc_xyz789".into(),
            code_verifier: "v_pkce_verifier_43chars_minimum_length_test_ok".into(),
            redirect_uri: "https://catalog.cangling.cn/api/v1/auth/oidc/callback".into(),
            exp: Utc::now().timestamp() + 180,
            popup: false,
        };
        let set_cookie = rt.build_tx_set_cookie(&tx).expect("sign tx cookie");
        assert!(set_cookie.contains("SameSite=Lax"));
        assert!(set_cookie.contains("Secure"));
        let pair = set_cookie.split(';').next().unwrap();
        let mut hdrs = HeaderMap::new();
        hdrs.insert(header::COOKIE, HeaderValue::from_str(pair).unwrap());
        let verified = rt.verify_tx_cookie(&hdrs).expect("verify tx cookie");
        assert_eq!(verified.state, "st_abc123");
        assert_eq!(verified.nonce, "nc_xyz789");

        // Tampered cookie must fail HMAC verification
        let mut bad_hdrs = HeaderMap::new();
        bad_hdrs.insert(
            header::COOKIE,
            HeaderValue::from_str(&format!("{pair}X")).unwrap(),
        );
        assert!(rt.verify_tx_cookie(&bad_hdrs).is_err());

        // Hot-reload OIDC config via POST /api/v1/settings/system-params and verify /api/v1/auth/status
        let (app, _tmp) = test_app().await;
        let save_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/settings/system-params")
                    .header("authorization", "Bearer secret-token")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{
                            "base_data": {"base_data_dir":"","default_dem":"","default_ref_raster":""},
                            "tile_cache": {"remote_enabled":false,"base_url":"","database":"catalog","auth_token":"","earth_disk_cache_enabled":true},
                            "oidc": {
                                "enabled": true,
                                "issuer_url": "https://auth.cangling.cn/",
                                "client_id": "cangling-catalog",
                                "client_secret": "s3cr3t",
                                "scopes": "openid profile email roles catalog:read catalog:write",
                                "admin_role": "admin",
                                "default_role": "user",
                                "sync_role_on_login": true,
                                "auto_redirect": false
                            }
                        }"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(save_resp.status(), StatusCode::OK);

        let status_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/status")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(status_resp.status(), StatusCode::OK);
        let body_bytes = axum::body::to_bytes(status_resp.into_body(), 16 * 1024)
            .await
            .unwrap();
        let status_json: Value = serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(status_json["oidc_enabled"], json!(true));
        assert_eq!(status_json["oidc_issuer"], json!("https://auth.cangling.cn"));
    }
}
