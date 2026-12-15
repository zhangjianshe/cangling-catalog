use std::{
    collections::HashMap,
    io::{Read as _, Write as _},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Result, bail};
use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use catalog_core::{
    AvailabilityStatus, CatalogError, CatalogSearchFilter, CreateModelDatasetRequest, ImageryAsset,
    IngestJob, IngestJobStatus, LeaseSigner, SensorType, StacSyncRequest, hex_encode,
};
use catalog_geo::NormalizedFootprint;
use catalog_ingest::{
    IngestSceneMetadata, LocalRasterIngestOptions, RemotePullRequest, configure_gdal_vsis3,
    fetch_and_cache_remote_quicklook_webp, normalize_scene_to_item, prepare_local_raster_archive,
    scan_shared_directory_and_ingest, start_remote_pull_job, sync_external_stac_search,
};
use catalog_mcp::{
    DEFAULT_PROTOCOL_VERSION, McpConfig, check_origin_allowed, check_protocol_version_header,
    handle_mcp_request,
};
use catalog_model::{ModelPatchQuery, export_daemon_raster_source, extract_model_patch};
use catalog_storage::{AdminRegionService, CatalogRepository, PosixStorage, S3Config, S3Storage};
use catalog_tile::{
    CanglingTileCacheConfig, CatalogTileService, OutputTileFormat, RasterStyleSpec, XyzTileCoord,
    render_mosaic_window_in_process,
};
use chrono::{TimeZone as _, Utc};
use clap::{Parser, Subcommand};
use rust_embed::Embed;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;
use tower_http::{limit::RequestBodyLimitLayer, trace::TraceLayer};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

mod auth;
use auth::{ADMIN_USERNAME, AdminAuthService};

#[derive(Embed)]
#[folder = "web/"]
struct EmbeddedWebAssets;

#[derive(Debug, Parser)]
#[command(
    name = "cangling-catalog",
    version,
    about = "苍灵全局空间数据管理与编目中心"
)]
struct Cli {
    /// HTTP 服务监听地址
    #[arg(long, env = "CATALOG_LISTEN_ADDR", default_value = "0.0.0.0:7605")]
    addr: SocketAddr,

    /// PostgreSQL + PostGIS 数据库连接串（未设置时仅以无库降级模式启动协议与静态自检）
    #[arg(long, env = "DATABASE_URL")]
    database_url: Option<String>,

    /// 数据库连接池上限
    #[arg(long, env = "CATALOG_DB_MAX_CONNECTIONS", default_value_t = 16)]
    db_max_connections: u32,

    /// 启动时跳过自动执行 migrations/
    #[arg(long, env = "CATALOG_SKIP_MIGRATE", default_value_t = false)]
    skip_migrate: bool,

    /// 本地 / NFS / Samba 共享物理存储根目录（启用 S3 时亦作为分片上传与转码暂存目录）
    #[arg(long, env = "CATALOG_DATA_DIR", default_value = "./data")]
    data_dir: PathBuf,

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

    /// Web 管理控制台管理员 (admin) 初始密码（Argon2id 哈希入库，不存明文）
    #[arg(long, env = "CATALOG_ADMIN_PASSWORD")]
    admin_password: Option<String>,

    /// 是否为管理员会话 Cookie 附加 `Secure` 属性（HTTPS 部署建议开启）
    #[arg(long, env = "CATALOG_SECURE_COOKIES", default_value_t = false)]
    secure_cookies: bool,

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
    /// 重置 Web 管理控制台管理员 (admin) 密码并使历史会话失效
    ResetPassword {
        /// 新管理员密码（至少 8 位）
        #[arg(long)]
        password: String,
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
}

#[derive(Debug, Clone)]
struct UploadSessionMem {
    file_name: String,
    expected_bytes: Option<u64>,
    expected_sha256: Option<String>,
    received_bytes: u64,
}

#[derive(Clone)]
pub struct OnlineSearchPolicy {
    /// 部署期环境变量决定的硬上限（false 时任何人均不可开启联网查询）
    pub deployment_allowed: bool,
    /// 运行时管理员可切换的全局开关（持久化于 catalog_system_settings）
    pub runtime_enabled: Arc<AtomicBool>,
    pub stac_url: Arc<str>,
    pub vendor_code: Arc<str>,
    pub default_collections: Arc<[String]>,
}

impl OnlineSearchPolicy {
    pub fn effective_enabled(&self) -> bool {
        self.deployment_allowed && self.runtime_enabled.load(Ordering::Relaxed)
    }
}

impl Default for OnlineSearchPolicy {
    fn default() -> Self {
        Self {
            deployment_allowed: true,
            runtime_enabled: Arc::new(AtomicBool::new(true)),
            stac_url: Arc::from("https://earth-search.aws.element84.com/v1/search"),
            vendor_code: Arc::from("EARTH_SEARCH"),
            default_collections: Arc::from(vec!["sentinel-2-l2a".to_string()]),
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub repo: Option<CatalogRepository>,
    pub storage: PosixStorage,
    pub admin_regions: AdminRegionService,
    pub online_policy: OnlineSearchPolicy,
    pub tiles: CatalogTileService,
    pub mcp_cfg: McpConfig,
    pub public_base_url: String,
    pub auth_token: Arc<str>,
    pub admin_auth: AdminAuthService,
    pub lease_signer: LeaseSigner,
    pub scan_allowed_roots: Arc<[PathBuf]>,
    upload_sessions: Arc<RwLock<HashMap<Uuid, UploadSessionMem>>>,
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

    if let Some(Commands::ResetPassword { password }) = cli.command {
        if repo.is_none() {
            bail!("执行 reset-password 子命令必须配置 DATABASE_URL");
        }
        let admin_auth = AdminAuthService::init(repo, None, cli.secure_cookies)
            .await
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        admin_auth
            .reset_admin_password(&password)
            .await
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        println!("已重置管理员账户 ({ADMIN_USERNAME}) 密码，所有旧会话已失效。");
        return Ok(());
    }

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

    let remote_cache = cli
        .cangling_tile_url
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|url| CanglingTileCacheConfig {
            base_url: url.to_string(),
            database: cli.cangling_tile_database.clone(),
            auth_token: cli.cangling_tile_auth_token.clone(),
        });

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
    let online_policy = OnlineSearchPolicy {
        deployment_allowed: cli.allow_online_search,
        runtime_enabled: Arc::new(AtomicBool::new(initial_runtime_online)),
        stac_url: Arc::from(cli.online_stac_url.trim().to_string()),
        vendor_code: Arc::from(cli.online_stac_vendor.trim().to_string()),
        default_collections: Arc::from(default_online_collections),
    };

    let state = AppState {
        repo,
        storage,
        admin_regions,
        online_policy,
        tiles: CatalogTileService::new(remote_cache),
        mcp_cfg: McpConfig {
            public_base_url: public_base_url.clone(),
            allowed_origins,
        },
        public_base_url,
        auth_token: Arc::from(cli.auth_token),
        admin_auth,
        lease_signer: LeaseSigner::new(cli.lease_secret),
        scan_allowed_roots: Arc::from(scan_allowed_roots),
        upload_sessions: Arc::new(RwLock::new(HashMap::new())),
    };

    tracing::info!(
        addr = %cli.addr,
        data_dir = %cli.data_dir.display(),
        db_connected = state.repo.is_some(),
        remote_tile_cache = state.tiles.remote_cache_enabled(),
        "cangling-catalog 启动就绪"
    );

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
            get(get_upload_session).patch(upload_session_chunk),
        )
        .route(
            "/api/v1/ingest/sessions/{job_id}/complete",
            post(complete_upload_session),
        )
        .layer(DefaultBodyLimit::max(64 * 1024 * 1024));

    Router::new()
        .route("/", get(ui_index))
        .route("/ui/{*path}", get(ui_asset))
        .route("/health", get(health_handler))
        // Web 管理控制台管理员会话鉴权 API
        .route("/api/v1/auth/status", get(api_auth_status))
        .route("/api/v1/auth/login", post(api_auth_login))
        .route("/api/v1/auth/logout", post(api_auth_logout))
        .route(
            "/api/v1/auth/change-password",
            post(api_auth_change_password),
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
            "/api/v1/admin/regions/search",
            get(api_search_admin_regions),
        )
        .route(
            "/api/v1/admin/regions/{id}/boundary",
            get(api_get_admin_region_boundary),
        )
        .route("/api/v1/constellations", get(list_constellations))
        .route("/api/v1/satellites", get(list_satellites))
        .route("/api/v1/items/search", post(api_search_items))
        .route(
            "/api/v1/items/online-discover",
            post(api_online_discover_items),
        )
        .route("/api/v1/items/{id}", get(api_get_item))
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
        .route("/api/v1/ingest/items", post(api_ingest_scene_metadata))
        .route("/api/v1/ingest/jobs", get(api_list_ingest_jobs))
        .route("/api/v1/ingest/jobs/{job_id}", get(api_get_ingest_job))
        .route(
            "/api/v1/ingest/scan-directory",
            post(api_scan_shared_directory),
        )
        .route("/api/v1/ingest/sync-stac", post(api_sync_external_stac))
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
            "/api/v1/model/datasets/{code_or_id}/freeze",
            post(api_freeze_model_dataset),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/manifest",
            get(api_get_model_dataset_manifest),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/mosaic-info",
            get(api_get_dataset_mosaic_info),
        )
        .merge(mcp_routes)
        .merge(upload_routes)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn ui_index() -> Response {
    serve_embedded_file("index.html")
}

async fn ui_asset(Path(path): Path<String>) -> Response {
    serve_embedded_file(&path)
}

fn serve_embedded_file(path: &str) -> Response {
    match EmbeddedWebAssets::get(path) {
        Some(file) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, mime.as_ref())],
                file.data.into_owned(),
            )
                .into_response()
        }
        None => (StatusCode::NOT_FOUND, "Not Found").into_response(),
    }
}

async fn health_handler(State(state): State<AppState>) -> impl IntoResponse {
    let db_ok = match &state.repo {
        Some(repo) => repo.ping().await.is_ok(),
        None => false,
    };
    Json(json!({
        "status": "ok",
        "service": "cangling-catalog",
        "version": env!("CARGO_PKG_VERSION"),
        "database_connected": db_ok,
        "remote_tile_cache": state.tiles.remote_cache_enabled(),
        "storage_backend": state.storage.active_backend_kind().as_db_str(),
        "s3_bucket": state.storage.s3().map(|s| s.bucket()),
        "admin_regions_available": state.admin_regions.is_available(),
        "admin_regions_source": state.admin_regions.active_source_label(),
        "online_search_deployment_allowed": state.online_policy.deployment_allowed,
        "online_search_runtime_enabled": state.online_policy.runtime_enabled.load(Ordering::Relaxed),
        "online_search_enabled": state.online_policy.effective_enabled(),
        "online_search_vendor": state.online_policy.vendor_code.as_ref(),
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
    let configured = state.admin_auth.is_configured().await?;
    let user = state.admin_auth.validate_request_cookie(&headers).await?;
    Ok(Json(json!({
        "configured": configured,
        "authenticated": user.is_some(),
        "username": user,
    })))
}

async fn api_auth_login(
    State(state): State<AppState>,
    Json(req): Json<AdminLoginRequest>,
) -> Result<Response, ApiError> {
    if !state.admin_auth.is_configured().await? {
        return Err(CatalogError::Conflict(
            "服务尚未配置管理员密码，请设置 CATALOG_ADMIN_PASSWORD 或执行 reset-password 子命令"
                .into(),
        )
        .into());
    }
    let Some(token) = state.admin_auth.login(&req.username, &req.password).await? else {
        return Err(CatalogError::Unauthorized("管理员用户名或密码错误".into()).into());
    };
    let cookie = state.admin_auth.build_session_set_cookie(&token);
    let cookie_val = HeaderValue::from_str(&cookie)
        .map_err(|_| CatalogError::Internal("生成会话 Cookie 头失败".into()))?;
    Ok((
        StatusCode::OK,
        [(header::SET_COOKIE, cookie_val)],
        Json(json!({
            "authenticated": true,
            "username": ADMIN_USERNAME,
        })),
    )
        .into_response())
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
    if state
        .admin_auth
        .validate_request_cookie(&headers)
        .await?
        .is_none()
    {
        return Err(CatalogError::Unauthorized("请先登录管理员会话后再修改密码".into()).into());
    }
    let Some(new_token) = state
        .admin_auth
        .change_password(&req.current_password, &req.new_password)
        .await?
    else {
        return Err(CatalogError::Unauthorized("当前管理员密码校验不通过".into()).into());
    };
    let cookie = state.admin_auth.build_session_set_cookie(&new_token);
    let cookie_val = HeaderValue::from_str(&cookie)
        .map_err(|_| CatalogError::Internal("生成新会话 Cookie 头失败".into()))?;
    Ok((
        StatusCode::OK,
        [(header::SET_COOKIE, cookie_val)],
        Json(json!({
            "authenticated": true,
            "username": ADMIN_USERNAME,
            "password_updated": true,
        })),
    )
        .into_response())
}

async fn api_auth_logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    state.admin_auth.logout_headers(&headers).await?;
    let clear_cookie = state.admin_auth.build_clear_session_cookie();
    let cookie_val = HeaderValue::from_str(&clear_cookie)
        .map_err(|_| CatalogError::Internal("生成注销 Cookie 头失败".into()))?;
    Ok((
        StatusCode::OK,
        [(header::SET_COOKIE, cookie_val)],
        Json(json!({ "authenticated": false })),
    )
        .into_response())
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

async fn list_constellations(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    Ok(Json(repo.list_constellations().await?))
}

async fn list_satellites(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    Ok(Json(repo.list_satellites().await?))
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

async fn api_get_online_search_setting(State(state): State<AppState>) -> impl IntoResponse {
    Json(json!({
        "deployment_allowed": state.online_policy.deployment_allowed,
        "runtime_enabled": state.online_policy.runtime_enabled.load(Ordering::Relaxed),
        "effective_enabled": state.online_policy.effective_enabled(),
        "provider_vendor": state.online_policy.vendor_code.as_ref(),
        "collections": state.online_policy.default_collections.as_ref(),
    }))
}

async fn api_set_online_search_setting(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateOnlineSearchSettingRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    if !state.online_policy.deployment_allowed && req.enabled {
        return Err(CatalogError::Conflict(
            "当前实例在部署时已通过 CATALOG_ALLOW_ONLINE_SEARCH=false 锁定为纯内网离线模式，无法开启联网查询".into(),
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
        "管理员已更新全局联网查询策略"
    );
    Ok(Json(json!({
        "deployment_allowed": state.online_policy.deployment_allowed,
        "runtime_enabled": req.enabled,
        "effective_enabled": state.online_policy.effective_enabled(),
    })))
}

fn select_online_stac_collections(
    policy: &OnlineSearchPolicy,
    filter: &CatalogSearchFilter,
) -> Vec<String> {
    if let Some(ref c) = filter.constellation {
        let up = c.trim().to_ascii_uppercase();
        if up.contains("SENTINEL-2") {
            return vec!["sentinel-2-l2a".into()];
        }
        if up.contains("LANDSAT") {
            return vec!["landsat-c2-l2".into()];
        }
        if up.contains("SENTINEL-1") {
            return vec!["sentinel-1-grd".into()];
        }
        return Vec::new();
    }
    if filter.sensor_type == Some(SensorType::Sar) {
        return vec!["sentinel-1-grd".into()];
    }
    policy.default_collections.to_vec()
}

async fn api_online_discover_items(
    State(state): State<AppState>,
    Json(filter): Json<CatalogSearchFilter>,
) -> Result<impl IntoResponse, ApiError> {
    if !state.online_policy.effective_enabled() {
        return Err(
            CatalogError::Conflict("当前系统已全局禁止联网查询外部公开卫星目录".into()).into(),
        );
    }
    let repo = require_repo(&state)?;

    if filter.availability_status == Some(AvailabilityStatus::LocalArchive) {
        return Ok(Json(json!({
            "synced_count": 0,
            "fetched_count": 0,
            "hits": Vec::<catalog_core::CatalogSearchHit>::new(),
        })));
    }

    let query_bbox = if let Some(ref geom) = filter.intersects {
        NormalizedFootprint::from_geojson(geom)?.bbox
    } else if let Some(b) = filter.bbox {
        b
    } else {
        return Err(CatalogError::InvalidInput(
            "按需联网查询必须先指定行政区划或经纬度范围".into(),
        )
        .into());
    };

    let lon_span = (query_bbox[2] - query_bbox[0]).abs();
    let lat_span = (query_bbox[3] - query_bbox[1]).abs();
    if lon_span > 25.0 || lat_span > 25.0 {
        return Err(CatalogError::InvalidInput(
            "单次联网自动检索跨度过大（经纬度跨度须 ≤ 25°），请缩小至省/市/区县级范围".into(),
        )
        .into());
    }

    let collections = select_online_stac_collections(&state.online_policy, &filter);
    if collections.is_empty() {
        return Ok(Json(json!({
            "synced_count": 0,
            "fetched_count": 0,
            "hits": Vec::<catalog_core::CatalogSearchHit>::new(),
        })));
    }

    let datetime = match (filter.start_datetime, filter.end_datetime) {
        (Some(s), Some(e)) => Some(format!("{}/{}", s.to_rfc3339(), e.to_rfc3339())),
        (Some(s), None) => Some(format!("{}/..", s.to_rfc3339())),
        (None, Some(e)) => Some(format!("../{}", e.to_rfc3339())),
        (None, None) => None,
    };

    let stac_req = StacSyncRequest {
        search_url: state.online_policy.stac_url.to_string(),
        vendor_code: state.online_policy.vendor_code.to_string(),
        collections,
        bbox: Some(query_bbox),
        datetime,
        limit: filter.clamped_limit().clamp(12, 35),
        default_constellation: None,
        default_satellite_id: None,
        max_cloud_cover: filter.max_cloud_cover,
    };

    let report = sync_external_stac_search(repo, &stac_req).await?;
    let hits = repo.search_items(&filter).await?;

    Ok(Json(json!({
        "synced_count": report.synced_count,
        "fetched_count": report.fetched_features,
        "vendor_code": state.online_policy.vendor_code.as_ref(),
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
    let assets = repo.list_assets(item.id).await?;
    let offerings = repo.list_offerings(item.id).await?;
    Ok(Json(
        json!({"item": item, "assets": assets, "offerings": offerings}),
    ))
}

#[derive(Debug, Deserialize, Default)]
struct EarthOverlayPngQuery {
    max_side: Option<u32>,
    bands: Option<String>,
    stretch: Option<String>,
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
    let [w, s, e, n] = item.bbox;
    if (e - w) > 180.0 {
        return Err(CatalogError::Conflict(
            "跨 ±180° 反子午线影像不支持北向上矩形贴图，请使用 footprint.geojson 矢量层".into(),
        )
        .into());
    }
    let assets = repo.list_assets(item.id).await?;
    let raster_asset = select_primary_raster_asset(&assets)?;
    let raster_path = state
        .storage
        .resolve_gdal_dataset_path(&raster_asset.href)?;

    let max_side = q.max_side.unwrap_or(1024).clamp(128, 2048);
    let lon_span = (e - w).abs().max(1e-6);
    let lat_span = (n - s).abs().max(1e-6);
    let (width, height) = if lon_span >= lat_span {
        let h = ((max_side as f64) * (lat_span / lon_span)).round() as u32;
        (max_side, h.clamp(64, max_side))
    } else {
        let w_px = ((max_side as f64) * (lon_span / lat_span)).round() as u32;
        (w_px.clamp(64, max_side), max_side)
    };

    let bbox = item.bbox;
    let style = RasterStyleSpec::parse(q.bands.as_deref(), q.stretch.as_deref())?;
    let png_bytes = tokio::task::spawn_blocking(move || {
        render_mosaic_window_in_process(
            &[raster_path],
            "EPSG:4326",
            bbox,
            width,
            height,
            OutputTileFormat::Png,
            &style,
        )
    })
    .await
    .map_err(|err| CatalogError::Internal(format!("渲染 Earth 叠加贴图线程异常: {err}")))??;

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, HeaderValue::from_static("image/png"))],
        png_bytes,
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

async fn complete_upload_session(
    State(state): State<AppState>,
    Path(job_id): Path<Uuid>,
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

        let date_prefix = Utc::now().format("%Y/%m");
        let target_rel = format!("raw/{date_prefix}/{job_id}_{}", job.file_name);
        let (raw_href, raw_size, raw_sha256) = match state
            .storage
            .finalize_staging(job_id, job.expected_sha256.as_deref(), &target_rel)
            .await
        {
            Ok(v) => v,
            Err(err) => {
                let msg = err.to_string();
                let _ = repo
                    .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                    .await;
                return Err(err.into());
            }
        };

        repo.update_ingest_job_status(job_id, IngestJobStatus::Normalizing, None, None)
            .await?;

        let bundle = match prepare_local_raster_archive(
            &state.storage,
            &raw_href,
            raw_size,
            &raw_sha256,
            &job.file_name,
            opts,
        )
        .await
        {
            Ok(b) => b,
            Err(err) => {
                let msg = err.to_string();
                let _ = repo
                    .update_ingest_job_status(job_id, IngestJobStatus::Failed, None, Some(&msg))
                    .await;
                return Err(err.into());
            }
        };

        let final_item_id = repo
            .upsert_item_and_assets(&bundle.item, &bundle.assets)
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
    let bytes = state
        .tiles
        .get_or_render_styled_xyz_tile(
            &item.id.to_string(),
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
    Query(style): Query<RasterTileStyleQuery>,
) -> Result<Response, ApiError> {
    let (y_str, ext) = y_ext.rsplit_once('.').ok_or_else(|| {
        CatalogError::InvalidInput("镶嵌瓦片路径须包含扩展名 (.webp/.png/.jpg)".into())
    })?;
    let y: u32 = y_str
        .parse()
        .map_err(|_| CatalogError::InvalidInput(format!("非法瓦片 Y 坐标: {y_str}")))?;
    let fmt = OutputTileFormat::parse_ext(ext)?;
    let spec = RasterStyleSpec::parse(style.bands.as_deref(), style.stretch.as_deref())?;

    let repo = require_repo(&state)?;
    let (cache_prefix, hrefs) = repo
        .resolve_dataset_mosaic_tile_sources(&code_or_id, z, x, y)
        .await?;

    let mut paths = Vec::with_capacity(hrefs.len());
    for href in &hrefs {
        if let Ok(p) = state.storage.resolve_gdal_dataset_path(href) {
            paths.push(p);
        }
    }

    let bytes = state
        .tiles
        .get_or_render_mosaic_xyz_tile(&cache_prefix, paths, XyzTileCoord { z, x, y }, fmt, spec)
        .await?;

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
}

async fn api_list_ingest_jobs(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<JobsListQuery>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let jobs = repo.list_recent_ingest_jobs(q.limit.unwrap_or(50)).await?;
    Ok(Json(jobs))
}

async fn api_get_ingest_job(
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
    Ok(Json(job))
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
    Ok(Json(report))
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

async fn api_list_model_datasets(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    Ok(Json(repo.list_model_datasets().await?))
}

async fn api_create_model_dataset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateModelDatasetRequest>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds = repo.create_model_dataset(&req).await?;
    Ok((StatusCode::CREATED, Json(ds)))
}

async fn api_freeze_model_dataset(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds = repo.freeze_model_dataset(&code_or_id).await?;
    Ok(Json(ds))
}

async fn api_get_model_dataset_manifest(
    State(state): State<AppState>,
    Path(code_or_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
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
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let (ds, bbox) = repo.get_dataset_mosaic_extent(&code_or_id).await?;
    let base = state.public_base_url.trim_end_matches('/');
    Ok(Json(json!({
        "datasetId": ds.dataset_id,
        "code": ds.code,
        "name": ds.name,
        "taskType": ds.task_type,
        "itemCount": ds.item_count,
        "isFrozen": ds.is_frozen,
        "bbox": bbox,
        "mosaicTileUrlTemplate": format!("{base}/tiles/dataset/{}/{{z}}/{{x}}/{{y}}.webp", ds.code)
    })))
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

async fn verify_machine_or_admin(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<(), CatalogError> {
    // 1. 优先校验 Web 控制台管理员 HttpOnly Cookie 会话
    if state
        .admin_auth
        .validate_request_cookie(headers)
        .await?
        .is_some()
    {
        return Ok(());
    }

    // 2. 校验机器间 / 守护进程 Bearer Token
    let expected = state.auth_token.trim();
    if !expected.is_empty() {
        let auth_hdr = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        if let Some(provided) = auth_hdr.strip_prefix("Bearer ")
            && provided.trim() == expected
        {
            return Ok(());
        }
    } else if !state.admin_auth.is_configured().await? {
        // 仅当既未配置机器 Bearer Token、也未配置管理员密码时，才允许本地无鉴权调试
        return Ok(());
    }

    Err(CatalogError::Unauthorized(
        "需要有效的管理员登录会话 (Cookie) 或机器 Bearer Token".into(),
    ))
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
            tiles: CatalogTileService::new(None),
            mcp_cfg: McpConfig {
                public_base_url: "http://127.0.0.1:7605".into(),
                allowed_origins: vec![],
            },
            public_base_url: "http://127.0.0.1:7605".into(),
            auth_token: Arc::from("secret-token"),
            admin_auth,
            lease_signer: LeaseSigner::new("unit-test-lease-key"),
            scan_allowed_roots: Arc::from(Vec::new()),
            upload_sessions: Arc::new(RwLock::new(HashMap::new())),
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

        let ol_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/ui/vendor/openlayers/ol.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ol_resp.status(), StatusCode::OK);
        let ol_bytes = axum::body::to_bytes(ol_resp.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap();
        assert!(
            ol_bytes.len() > 500_000,
            "OpenLayers bundle size unexpected"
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
        assert!(set_cookie.contains("SameSite=Strict"));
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
}
