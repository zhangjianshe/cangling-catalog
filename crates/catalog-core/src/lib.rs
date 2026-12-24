use std::collections::BTreeMap;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("参数校验失败: {0}")]
    InvalidInput(String),
    #[error("资源不存在: {0}")]
    NotFound(String),
    #[error("资源状态冲突: {0}")]
    Conflict(String),
    #[error("鉴权失败或租约已失效: {0}")]
    Unauthorized(String),
    #[error("权限不足: {0}")]
    Forbidden(String),
    #[error("存储或内部服务异常: {0}")]
    Internal(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SensorType {
    Optical,
    Sar,
    Hyperspectral,
    Video,
    Thermal,
}

impl SensorType {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Optical => "OPTICAL",
            Self::Sar => "SAR",
            Self::Hyperspectral => "HYPERSPECTRAL",
            Self::Video => "VIDEO",
            Self::Thermal => "THERMAL",
        }
    }

    pub fn parse_db(value: &str) -> Result<Self, CatalogError> {
        match value.trim().to_ascii_uppercase().as_str() {
            "OPTICAL" => Ok(Self::Optical),
            "SAR" => Ok(Self::Sar),
            "HYPERSPECTRAL" => Ok(Self::Hyperspectral),
            "VIDEO" => Ok(Self::Video),
            "THERMAL" => Ok(Self::Thermal),
            other => Err(CatalogError::InvalidInput(format!(
                "不支持的传感器类型: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GeometryGranularity {
    Scene,
    Strip,
    Tile,
}

impl GeometryGranularity {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Scene => "SCENE",
            Self::Strip => "STRIP",
            Self::Tile => "TILE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AvailabilityStatus {
    LocalArchive,
    RemoteCatalog,
    OfflineTape,
}

impl AvailabilityStatus {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::LocalArchive => "LOCAL_ARCHIVE",
            Self::RemoteCatalog => "REMOTE_CATALOG",
            Self::OfflineTape => "OFFLINE_TAPE",
        }
    }

    pub fn parse_db(value: &str) -> Result<Self, CatalogError> {
        match value.trim().to_ascii_uppercase().as_str() {
            "LOCAL_ARCHIVE" => Ok(Self::LocalArchive),
            "REMOTE_CATALOG" => Ok(Self::RemoteCatalog),
            "OFFLINE_TAPE" => Ok(Self::OfflineTape),
            other => Err(CatalogError::InvalidInput(format!(
                "不支持的可用状态: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StorageBackendKind {
    PosixShared,
    S3Internal,
    VendorProxy,
    OssPublic,
}

impl StorageBackendKind {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::PosixShared => "POSIX_SHARED",
            Self::S3Internal => "S3_INTERNAL",
            Self::VendorProxy => "VENDOR_PROXY",
            Self::OssPublic => "OSS_PUBLIC",
        }
    }

    /// 判断资产是否已归档至本系统受管物理存储（本地共享目录 `POSIX_SHARED` 或内部对象存储 `S3_INTERNAL`）。
    pub fn is_managed(self) -> bool {
        matches!(self, Self::PosixShared | Self::S3Internal)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IngestJobStatus {
    Pending,
    Uploading,
    Verifying,
    Normalizing,
    NeedsReview,
    Completed,
    Rejected,
    Failed,
}

impl IngestJobStatus {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Uploading => "UPLOADING",
            Self::Verifying => "VERIFYING",
            Self::Normalizing => "NORMALIZING",
            Self::NeedsReview => "NEEDS_REVIEW",
            Self::Completed => "COMPLETED",
            Self::Rejected => "REJECTED",
            Self::Failed => "FAILED",
        }
    }

    pub fn parse_db(value: &str) -> Result<Self, CatalogError> {
        match value.trim().to_ascii_uppercase().as_str() {
            "PENDING" => Ok(Self::Pending),
            "UPLOADING" => Ok(Self::Uploading),
            "VERIFYING" => Ok(Self::Verifying),
            "NORMALIZING" => Ok(Self::Normalizing),
            "NEEDS_REVIEW" => Ok(Self::NeedsReview),
            "COMPLETED" => Ok(Self::Completed),
            "REJECTED" => Ok(Self::Rejected),
            "FAILED" => Ok(Self::Failed),
            other => Err(CatalogError::InvalidInput(format!(
                "未知的入库任务状态: {other}"
            ))),
        }
    }
}

fn default_empty_json_object() -> Value {
    json!({})
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestJob {
    pub job_id: Uuid,
    pub source_kind: String,
    pub source_ref: Option<String>,
    pub file_name: String,
    pub expected_bytes: Option<i64>,
    pub received_bytes: i64,
    pub expected_sha256: Option<String>,
    pub staging_path: Option<String>,
    pub status: IngestJobStatus,
    pub target_item_id: Option<Uuid>,
    pub error_message: Option<String>,
    #[serde(default = "default_empty_json_object")]
    pub review_context: Value,
    pub lease_expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 入库队列实时汇总指标（区分待处理、正在处理、待人工审核、已完成、失败）
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IngestJobQueueSummary {
    pub pending_count: i64,
    pub processing_count: i64,
    pub needs_review_count: i64,
    pub completed_count: i64,
    pub failed_count: i64,
    pub rejected_count: i64,
    pub today_total: i64,
    pub today_completed: i64,
    pub today_needs_review: i64,
}

/// 按天（自然日）聚合的入库任务统计行
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DailyIngestStatRow {
    pub date: String,
    pub total: i64,
    pub completed: i64,
    pub needs_review: i64,
    pub processing: i64,
    pub pending: i64,
    pub failed: i64,
    pub total_bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestStatsResponse {
    pub days: u32,
    pub timezone: String,
    pub summary: IngestJobQueueSummary,
    pub daily: Vec<DailyIngestStatRow>,
}

/// 缓存由 cangling-gdal-core 实测的栅格几何参数，严禁猜测像素尺寸或 CRS。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RasterMeta {
    pub width: u32,
    pub height: u32,
    pub bands: u32,
    pub crs: String,
    pub geotransform: [f64; 6],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Constellation {
    pub code: String,
    pub name: String,
    pub operator: String,
    pub is_commercial: bool,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Satellite {
    pub satellite_id: String,
    pub constellation: String,
    pub norad_id: Option<i32>,
    pub sensor_type: SensorType,
    pub native_gsd_m: Option<f64>,
    pub swath_width_km: Option<f64>,
    pub bands_spec: Value,
    pub status: String,
    /// 已缓存两行根数（TLE）的历元（UTC），未缓存为 None
    #[serde(default)]
    pub tle_epoch: Option<DateTime<Utc>>,
}

/// 卫星两行根数缓存记录（轨道预报用）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SatelliteTleRecord {
    pub satellite_id: String,
    pub constellation: String,
    pub norad_id: Option<i32>,
    pub sensor_type: SensorType,
    pub swath_width_km: Option<f64>,
    pub tle_name: Option<String>,
    pub tle_line1: Option<String>,
    pub tle_line2: Option<String>,
    pub tle_epoch: Option<DateTime<Utc>>,
    pub tle_source: Option<String>,
    pub tle_fetched_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageryItem {
    pub id: Uuid,
    pub stac_id: String,
    pub canonical_hash: Option<String>,
    pub satellite_id: String,
    pub constellation: String,
    pub sensor_type: SensorType,
    pub parent_strip_id: Option<String>,
    pub geometry_granularity: GeometryGranularity,
    pub product_level: Option<String>,
    pub acquisition_time: DateTime<Utc>,
    pub start_datetime: Option<DateTime<Utc>>,
    pub end_datetime: Option<DateTime<Utc>>,
    /// GeoJSON MultiPolygon 对象（EPSG:4326，坐标顺序 [lon, lat]）
    pub footprint_geojson: Value,
    /// [min_lon, min_lat, max_lon, max_lat]
    pub bbox: [f64; 4],
    pub area_km2: f64,
    pub gsd: f64,
    pub cloud_cover: Option<f64>,
    pub off_nadir: Option<f64>,
    pub sun_elevation: Option<f64>,
    pub incidence_angle: Option<f64>,
    pub properties: Value,
    pub availability_status: AvailabilityStatus,
    pub has_quicklook: bool,
    pub is_visible: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageryAsset {
    pub asset_id: Uuid,
    pub item_id: Uuid,
    pub item_acq_time: DateTime<Utc>,
    pub asset_key: String,
    pub asset_role: String,
    pub storage_backend: StorageBackendKind,
    pub href: String,
    pub mime_type: String,
    pub file_size_bytes: Option<i64>,
    pub checksum_sha256: Option<String>,
    pub raster_meta: Option<RasterMeta>,
    pub extra_metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageryOffering {
    pub offering_id: Uuid,
    pub item_id: Uuid,
    pub vendor_code: String,
    pub vendor_scene_id: String,
    pub min_order_area_km2: Option<f64>,
    pub min_order_width_km: Option<f64>,
    pub unit_price_per_km2: Option<f64>,
    pub currency: String,
    pub delivery_sla_hours: Option<i32>,
    pub is_orderable: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CatalogSearchFilter {
    /// [west, south, east, north] in EPSG:4326
    pub bbox: Option<[f64; 4]>,
    /// GeoJSON Polygon or MultiPolygon in EPSG:4326
    pub intersects: Option<Value>,
    pub start_datetime: Option<DateTime<Utc>>,
    pub end_datetime: Option<DateTime<Utc>>,
    pub sensor_type: Option<SensorType>,
    pub constellation: Option<String>,
    pub satellite_id: Option<String>,
    pub max_gsd: Option<f64>,
    pub max_cloud_cover: Option<f64>,
    pub availability_status: Option<AvailabilityStatus>,
    pub limit: Option<u32>,
}

impl CatalogSearchFilter {
    pub fn clamped_limit(&self) -> u32 {
        self.limit.unwrap_or(25).clamp(1, 100)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSearchHit {
    pub item: ImageryItem,
    pub overlap_area_km2: Option<f64>,
    pub aoi_coverage_pct: Option<f64>,
}

/// 面向 AI 模型训练与 `cangling-daemon` 批量推理的数据集快照实体
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDataset {
    pub dataset_id: Uuid,
    pub code: String,
    pub name: String,
    pub task_type: String,
    pub aoi_geojson: Option<Value>,
    pub filter_criteria: Value,
    pub patch_spec: Value,
    pub item_count: i32,
    pub is_frozen: bool,
    pub manifest_sha256: Option<String>,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub created_by: Option<String>,
    #[serde(default)]
    pub locked_by: Option<String>,
    #[serde(default)]
    pub locked_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub is_public: bool,
    #[serde(default)]
    pub region_code: Option<String>,
    #[serde(default)]
    pub region_name: Option<String>,
    #[serde(default)]
    pub region_area_km2: Option<f64>,
    #[serde(default)]
    pub coverage_pct: Option<f64>,
    #[serde(default)]
    pub overlap_pct: Option<f64>,
    /// 数据集中所有影像主资产文件总字节数（优先取标准化 COG 资产大小，避免与原始备份重复累加）
    #[serde(default)]
    pub total_size_bytes: i64,
    /// 当前请求用户对该数据集的直接归属/协作权限：`"owner"` | `"write"` | `"read"` | `None`
    #[serde(default)]
    pub my_permission: Option<String>,
    /// 本次创建或更新数据集时自动派发的后台整景原图下载任务数
    #[serde(default)]
    pub auto_pull_queued: usize,
    /// 本次加入的外部影像中已在后台下载队列进行中的任务数
    #[serde(default)]
    pub auto_pull_active: usize,
}

/// 数据集生命周期历史变更记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetActivityLog {
    pub log_id: Uuid,
    pub dataset_id: Uuid,
    /// `'CREATE' | 'ADD_ITEMS' | 'REMOVE_ITEMS' | 'LOCK' | 'UNLOCK' | 'SET_PUBLIC' | 'SET_PRIVATE' | 'UPDATE_META'`
    pub action_type: String,
    pub actor: String,
    pub item_delta: i32,
    pub summary: String,
    pub details: Value,
    pub created_at: DateTime<Utc>,
}

/// 面向共享用户选择器的活跃用户目录项（脱敏，不含禁用账号）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserDirectoryEntry {
    pub username: String,
    pub display_name: Option<String>,
    pub auth_source: String,
    pub email: Option<String>,
}

/// 数据集协作者记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetCollaborator {
    pub username: String,
    pub display_name: Option<String>,
    pub auth_source: String,
    pub email: Option<String>,
    /// `"read"`（可读）或 `"write"`（可写）
    pub permission: String,
    pub added_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 数据集访问令牌摘要（脱敏，绝不含完整明文或哈希）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetAccessTokenView {
    pub token_id: Uuid,
    pub dataset_id: Uuid,
    pub name: String,
    pub token_prefix: String,
    /// `"read"`（可读）或 `"write"`（可写）
    pub permission: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
}

/// 当前登录用户个人资料视图（不含密码哈希）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfileView {
    pub username: String,
    pub role: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub auth_source: String,
    #[serde(default)]
    pub profile_customized: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 用户个人访问令牌（Personal Access Token，`clpat_...`，脱敏视图）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPersonalTokenView {
    pub token_id: Uuid,
    pub username: String,
    pub name: String,
    pub token_prefix: String,
    /// `"read"`（可读）或 `"write"`（可写）
    pub permission: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// 当前用户自己签发的数据集专属 AccessToken 汇总项（供“我的 Token”统一盘点与吊销）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserIssuedDatasetTokenView {
    pub token_id: Uuid,
    pub dataset_id: Uuid,
    pub dataset_code: String,
    pub dataset_name: String,
    pub name: String,
    pub token_prefix: String,
    pub permission: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// 控制台账号摘要（不含密码哈希）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsoleUser {
    pub username: String,
    pub role: String,
    pub display_name: Option<String>,
    pub is_disabled: bool,
    #[serde(default = "default_local_auth_source")]
    pub auth_source: String,
    #[serde(default)]
    pub email: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

fn default_local_auth_source() -> String {
    "local".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateModelDatasetRequest {
    pub code: String,
    pub name: String,
    pub task_type: String,
    #[serde(default)]
    pub aoi_geojson: Option<Value>,
    /// 显式指定的影像 UUID 或 STAC ID 列表；若为空则按 `filter_criteria` 动态检索填充
    #[serde(default)]
    pub item_ids: Vec<String>,
    #[serde(default)]
    pub filter_criteria: Option<CatalogSearchFilter>,
    #[serde(default)]
    pub patch_spec: Option<Value>,
    #[serde(default = "default_dataset_item_role")]
    pub default_role: String,
    #[serde(default)]
    pub freeze: bool,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub is_public: bool,
    #[serde(default)]
    pub region_code: Option<String>,
    #[serde(default)]
    pub region_name: Option<String>,
    #[serde(default)]
    pub region_id: Option<i64>,
    #[serde(default)]
    pub region_revision: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateModelDatasetRequest {
    pub name: Option<String>,
    pub task_type: Option<String>,
    /// `Some("")` 清空备注；`None` 保持原备注不变
    pub description: Option<String>,
    pub patch_spec: Option<Value>,
    /// `Some(false)` 切换为草稿未锁定（可增删影像与修改参数），`Some(true)` 锁定版本并重新计算校验码
    pub is_frozen: Option<bool>,
    /// `Some(true)` 设为开放共享，`Some(false)` 设为私有
    pub is_public: Option<bool>,
    /// 可选：更新关联行政区划代码
    #[serde(default)]
    pub region_code: Option<String>,
    /// 可选：更新关联行政区划名称
    #[serde(default)]
    pub region_name: Option<String>,
    /// 可选：按行政区划服务 ID 自动拉取边界
    #[serde(default)]
    pub region_id: Option<i64>,
    #[serde(default)]
    pub region_revision: Option<String>,
    /// 可选：更新关联行政区划或自定义 AOI 边界 GeoJSON
    #[serde(default)]
    pub aoi_geojson: Option<Value>,
    /// 设为 `true` 时清空已绑定的行政区划与空间边界
    #[serde(default)]
    pub clear_region: bool,
    /// 要追加关联的影像 UUID 或 STAC ID 列表（已存在项自动幂等跳过）
    #[serde(default)]
    pub add_item_ids: Vec<String>,
    /// 要移除关联的影像 UUID 或 STAC ID 列表
    #[serde(default)]
    pub remove_item_ids: Vec<String>,
    #[serde(default = "default_dataset_item_role")]
    pub default_role: String,
}

fn default_dataset_item_role() -> String {
    "train".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDatasetManifestItem {
    pub item_id: Uuid,
    pub stac_id: String,
    pub satellite_id: String,
    pub acquisition_time: DateTime<Utc>,
    pub role: String,
    pub gsd: f64,
    pub bbox: [f64; 4],
    pub data_asset_href: Option<String>,
    pub data_asset_sha256: Option<String>,
    pub raster_meta: Option<RasterMeta>,
    pub label_asset_href: Option<String>,
    pub label_asset_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDatasetManifest {
    pub dataset_id: Uuid,
    pub code: String,
    pub name: String,
    pub task_type: String,
    pub is_frozen: bool,
    pub patch_spec: Value,
    pub item_count: usize,
    pub manifest_sha256: String,
    pub items: Vec<ModelDatasetManifestItem>,
}

/// 数据集三维地球镶嵌预览时的单景空间摘要（区分本地已归档高清 COG 与仅同步外部目录的远端条目）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetMosaicSceneEntry {
    pub id: Uuid,
    pub stac_id: String,
    pub bbox: [f64; 4],
    pub footprint_geojson: Value,
    pub has_local_cog: bool,
    pub has_quicklook: bool,
    pub gsd: f64,
    #[serde(default)]
    pub acquisition_time: Option<DateTime<Utc>>,
    #[serde(default)]
    pub satellite_id: Option<String>,
    #[serde(default)]
    pub file_size_bytes: Option<i64>,
    #[serde(default)]
    pub cloud_cover: Option<f64>,
    #[serde(default)]
    pub sort_order: i32,
    /// 若该景当前正在后台自动拉取原图，返回任务状态（如 `"UPLOADING"` / `"NORMALIZING"`）
    #[serde(default)]
    pub pull_job_status: Option<String>,
    /// 若正在后台拉取原图，返回进度百分比（0..=100）
    #[serde(default)]
    pub pull_progress_pct: Option<i32>,
}

/// 共享目录批量递归扫描入库汇总报告
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectoryScanReport {
    pub directory: String,
    pub scanned_files: usize,
    pub ingested_count: usize,
    pub deduplicated_count: usize,
    #[serde(default)]
    pub moved_processed_count: usize,
    #[serde(default)]
    pub skipped_transferring_count: usize,
    #[serde(default)]
    pub needs_review_count: usize,
    pub failed_count: usize,
    pub items: Vec<ScannedSceneEntry>,
    #[serde(default)]
    pub review_job_ids: Vec<Uuid>,
    pub errors: Vec<ScanFileFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannedSceneEntry {
    pub source_file: String,
    pub item_id: Uuid,
    pub stac_id: Option<String>,
    pub deduplicated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanFileFailure {
    pub source_file: String,
    pub error: String,
}

/// 外部标准 STAC API 目录幂等同步请求（如 Element84 Earth Search / Planetary Computer / 异地 Catalog 节点）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StacSyncRequest {
    /// STAC API Search 端点（如 `https://earth-search.aws.element84.com/v1/search`）
    pub search_url: String,
    /// 渠道/数据源编码（写入 `imagery_offerings.vendor_code`，如 `EARTH_SEARCH`）
    #[serde(default = "default_stac_vendor_code")]
    pub vendor_code: String,
    /// 目标 STAC Collections（如 `["sentinel-2-l2a"]`）
    #[serde(default)]
    pub collections: Vec<String>,
    /// WGS84 `[west, south, east, north]`
    #[serde(default)]
    pub bbox: Option<[f64; 4]>,
    /// RFC3339 时间区间（如 `"2026-08-01T00:00:00Z/2026-08-31T23:59:59Z"`）
    #[serde(default)]
    pub datetime: Option<String>,
    /// 单批拉取上限（1..=200，默认 25）
    #[serde(default = "default_stac_sync_limit")]
    pub limit: u32,
    #[serde(default)]
    pub default_constellation: Option<String>,
    #[serde(default)]
    pub default_satellite_id: Option<String>,
    /// 可选云量上限过滤（百分比 0..=100，下推至外部 STAC `query.eo:cloud_cover.lte`）
    #[serde(default)]
    pub max_cloud_cover: Option<f64>,
}

fn default_stac_vendor_code() -> String {
    "EARTH_SEARCH".into()
}

fn default_stac_sync_limit() -> u32 {
    25
}

/// 外部 STAC 目录同步汇总报告
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StacSyncReport {
    pub search_url: String,
    pub vendor_code: String,
    pub fetched_features: usize,
    pub synced_count: usize,
    pub failed_count: usize,
    pub items: Vec<StacSyncedEntry>,
    pub errors: Vec<StacSyncFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StacSyncedEntry {
    pub vendor_scene_id: String,
    pub item_id: Uuid,
    pub offering_id: Uuid,
    pub satellite_id: String,
    pub area_km2: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StacSyncFailure {
    pub vendor_scene_id: String,
    pub error: String,
}

/// STAC 1.0.0 标准条目表达
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StacItem {
    pub stac_version: &'static str,
    pub stac_extensions: Vec<String>,
    #[serde(rename = "type")]
    pub feature_type: &'static str,
    pub id: String,
    pub collection: String,
    pub geometry: Value,
    pub bbox: [f64; 4],
    pub properties: Value,
    pub links: Vec<StacLink>,
    pub assets: BTreeMap<String, StacAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StacLink {
    pub rel: String,
    pub href: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StacAsset {
    pub href: String,
    #[serde(rename = "type")]
    pub media_type: String,
    pub roles: Vec<String>,
    #[serde(rename = "file:size", skip_serializing_if = "Option::is_none")]
    pub file_size: Option<i64>,
    #[serde(rename = "file:checksum", skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,
}

impl ImageryItem {
    pub fn to_stac_item(&self, public_base_url: &str, assets: &[ImageryAsset]) -> StacItem {
        let base = public_base_url.trim_end_matches('/');
        let mut props = match &self.properties {
            Value::Object(map) => map.clone(),
            _ => serde_json::Map::new(),
        };
        props.insert(
            "datetime".into(),
            Value::String(self.acquisition_time.to_rfc3339()),
        );
        if let Some(start) = self.start_datetime {
            props.insert("start_datetime".into(), Value::String(start.to_rfc3339()));
        }
        if let Some(end) = self.end_datetime {
            props.insert("end_datetime".into(), Value::String(end.to_rfc3339()));
        }
        props.insert("platform".into(), Value::String(self.satellite_id.clone()));
        props.insert(
            "constellation".into(),
            Value::String(self.constellation.to_ascii_lowercase()),
        );
        props.insert("gsd".into(), json!(self.gsd));
        if let Some(cc) = self.cloud_cover {
            props.insert("eo:cloud_cover".into(), json!(cc));
        }
        if let Some(off_nadir) = self.off_nadir {
            props.insert("view:off_nadir".into(), json!(off_nadir));
        }
        if let Some(sun_el) = self.sun_elevation {
            props.insert("view:sun_elevation".into(), json!(sun_el));
        }
        if let Some(inc) = self.incidence_angle {
            props.insert("view:incidence_angle".into(), json!(inc));
        }
        props.insert(
            "cangling:item_uuid".into(),
            Value::String(self.id.to_string()),
        );
        props.insert("cangling:area_km2".into(), json!(self.area_km2));
        props.insert(
            "cangling:availability_status".into(),
            Value::String(self.availability_status.as_db_str().into()),
        );

        let mut extensions =
            vec!["https://stac-extensions.github.io/view/v1.0.0/schema.json".to_string()];
        if self.sensor_type == SensorType::Optical {
            extensions.push("https://stac-extensions.github.io/eo/v1.1.0/schema.json".to_string());
        } else if self.sensor_type == SensorType::Sar {
            extensions.push("https://stac-extensions.github.io/sar/v1.0.0/schema.json".to_string());
        }

        let mut stac_assets = BTreeMap::new();
        for asset in assets {
            stac_assets.insert(
                asset.asset_key.clone(),
                StacAsset {
                    href: asset.href.clone(),
                    media_type: asset.mime_type.clone(),
                    roles: vec![asset.asset_role.clone()],
                    file_size: asset.file_size_bytes,
                    checksum: asset.checksum_sha256.clone(),
                },
            );
        }

        let links = vec![
            StacLink {
                rel: "self".into(),
                href: format!(
                    "{base}/stac/v1/collections/{}/items/{}",
                    self.constellation, self.stac_id
                ),
                media_type: Some("application/geo+json".into()),
            },
            StacLink {
                rel: "collection".into(),
                href: format!("{base}/stac/v1/collections/{}", self.constellation),
                media_type: Some("application/json".into()),
            },
        ];

        StacItem {
            stac_version: "1.0.0",
            stac_extensions: extensions,
            feature_type: "Feature",
            id: self.stac_id.clone(),
            collection: self.constellation.clone(),
            geometry: self.footprint_geojson.clone(),
            bbox: self.bbox,
            properties: Value::Object(props),
            links,
            assets: stac_assets,
        }
    }
}

/// 计算物理成像事件跨渠道去重指纹（卫星标识 + 秒级 UTC 时间 + 0.01 度中心点量化格网）。
pub fn compute_canonical_hash(
    satellite_id: &str,
    acquisition_time: DateTime<Utc>,
    center_lon: f64,
    center_lat: f64,
) -> String {
    let lon_bucket = (center_lon * 100.0).round() as i64;
    let lat_bucket = (center_lat * 100.0).round() as i64;
    let payload = format!(
        "cangling:scene:v1:{}:{}:{}:{}",
        satellite_id.trim().to_ascii_uppercase(),
        acquisition_time.timestamp(),
        lon_bucket,
        lat_bucket
    );
    let digest = Sha256::digest(payload.as_bytes());
    hex_encode(&digest)
}

/// 面向 cangling-keeper 大文件断点续传与导出的短期 HMAC-SHA256 租约签名器。
#[derive(Clone)]
pub struct LeaseSigner {
    secret: Vec<u8>,
}

impl LeaseSigner {
    pub fn new(secret: impl AsRef<[u8]>) -> Self {
        Self {
            secret: secret.as_ref().to_vec(),
        }
    }

    pub fn issue(
        &self,
        job_id: Uuid,
        scope: &str,
        expires_at_unix: i64,
    ) -> Result<String, CatalogError> {
        let payload = format!("{job_id}:{scope}:{expires_at_unix}");
        let mut mac = HmacSha256::new_from_slice(&self.secret)
            .map_err(|err| CatalogError::Internal(format!("HMAC 密钥初始化失败: {err}")))?;
        mac.update(payload.as_bytes());
        let sig = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        Ok(format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(payload.as_bytes()),
            sig
        ))
    }

    pub fn verify(
        &self,
        token: &str,
        expected_job_id: Uuid,
        expected_scope: &str,
        now_unix: i64,
    ) -> Result<(), CatalogError> {
        let (encoded_payload, encoded_sig) = token
            .split_once('.')
            .ok_or_else(|| CatalogError::Unauthorized("租约令牌格式非法".into()))?;
        let payload_bytes = URL_SAFE_NO_PAD
            .decode(encoded_payload)
            .map_err(|_| CatalogError::Unauthorized("租约负载解码失败".into()))?;
        let sig_bytes = URL_SAFE_NO_PAD
            .decode(encoded_sig)
            .map_err(|_| CatalogError::Unauthorized("租约签名解码失败".into()))?;

        let mut mac = HmacSha256::new_from_slice(&self.secret)
            .map_err(|err| CatalogError::Internal(format!("HMAC 密钥初始化失败: {err}")))?;
        mac.update(&payload_bytes);
        mac.verify_slice(&sig_bytes)
            .map_err(|_| CatalogError::Unauthorized("租约签名校验不匹配".into()))?;

        let payload_str = std::str::from_utf8(&payload_bytes)
            .map_err(|_| CatalogError::Unauthorized("租约编码非法".into()))?;
        let mut parts = payload_str.splitn(3, ':');
        let job_str = parts.next().unwrap_or_default();
        let scope = parts.next().unwrap_or_default();
        let exp_str = parts.next().unwrap_or_default();

        let job_id = Uuid::parse_str(job_str)
            .map_err(|_| CatalogError::Unauthorized("租约任务 ID 非法".into()))?;
        let expires_at: i64 = exp_str
            .parse()
            .map_err(|_| CatalogError::Unauthorized("租约过期时间戳非法".into()))?;

        if job_id != expected_job_id || scope != expected_scope {
            return Err(CatalogError::Unauthorized("租约任务或权限域不匹配".into()));
        }
        if now_unix > expires_at {
            return Err(CatalogError::Unauthorized("传输租约已过期".into()));
        }
        Ok(())
    }
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn canonical_hash_is_deterministic_across_channels() {
        let ts = Utc.with_ymd_and_hms(2026, 5, 18, 3, 25, 10).unwrap();
        let h1 = compute_canonical_hash("wv03", ts, 116.3912, 39.9071);
        let h2 = compute_canonical_hash("WV03", ts, 116.3928, 39.9064);
        assert_eq!(h1, h2);
    }

    #[test]
    fn lease_signer_validates_scope_and_expiry() {
        let signer = LeaseSigner::new("test-secret-key");
        let job_id = Uuid::new_v4();
        let token = signer.issue(job_id, "upload", 2_000).unwrap();

        assert!(signer.verify(&token, job_id, "upload", 1_500).is_ok());
        assert!(signer.verify(&token, job_id, "export", 1_500).is_err());
        assert!(signer.verify(&token, job_id, "upload", 2_001).is_err());
    }
}
