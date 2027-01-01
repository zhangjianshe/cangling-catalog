use std::collections::BTreeMap;

pub mod training;
pub use training::*;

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

    pub fn parse_db(value: &str) -> Result<Self, CatalogError> {
        match value.trim().to_ascii_uppercase().as_str() {
            "POSIX_SHARED" => Ok(Self::PosixShared),
            "S3_INTERNAL" => Ok(Self::S3Internal),
            "VENDOR_PROXY" => Ok(Self::VendorProxy),
            "OSS_PUBLIC" => Ok(Self::OssPublic),
            other => Err(CatalogError::InvalidInput(format!(
                "不支持的存储后端类型: {other}"
            ))),
        }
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
    #[serde(default)]
    pub receiving_count: i64,
    #[serde(default)]
    pub queued_count: i64,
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
    /// 可选：同库 PostGIS `cc_admin_regions.id`，命中 `cc_admin_region_subdivided` 执行零拷贝空间切分求交
    #[serde(default)]
    pub admin_region_id: Option<i64>,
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
    /// 数据集分类体系字典（定义人工标绘样本与分类掩膜渲染色板）
    #[serde(default)]
    pub label_classes: Vec<DatasetLabelClass>,
    /// 数据集当前交互样本要素总数（含 ANNOTATION 与 ROI_BOX）
    #[serde(default)]
    pub sample_count: i64,
    /// 数据集当前挂载的模型解译结果资产数
    #[serde(default)]
    pub inference_count: i64,
}

/// 数据集分类体系单条类别定义（支持 `1..=254` 非连续全局编码与自托管 Nerd Font 图标字形）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetLabelClass {
    pub id: i32,
    pub key: String,
    pub name: String,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_group: Option<String>,
}

/// 全局预定义遥感样本分类字典项（`cc_sample_label_catalog`，`class_id` 位于 `1..=254`）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalSampleLabelCatalogItem {
    pub class_id: i32,
    pub class_key: String,
    pub name: String,
    pub category_group: String,
    pub color: String,
    pub icon: String,
    #[serde(default)]
    pub recommended_tasks: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub is_builtin: bool,
    #[serde(default)]
    pub sort_order: i32,
    #[serde(default)]
    pub gb_dlbm: Option<String>,
    #[serde(default)]
    pub gb_cc: Option<String>,
}

/// 新增或更新全局样本分类字典项输入载荷
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertGlobalSampleLabelInput {
    pub class_id: i32,
    #[serde(default)]
    pub class_key: Option<String>,
    pub name: String,
    #[serde(default)]
    pub category_group: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub recommended_tasks: Option<Vec<String>>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub sort_order: Option<i32>,
    #[serde(default)]
    pub gb_dlbm: Option<String>,
    #[serde(default)]
    pub gb_cc: Option<String>,
}

/// 将用户输入或旧版任务标识归一化为四大标准标注范式之一：
/// `"segmentation"` | `"detection"` | `"change_detection"` | `"classification"`
pub fn normalize_sample_task_type(raw: &str) -> &'static str {
    let norm = raw.trim().to_ascii_lowercase();
    if norm.contains("change") || raw.contains("变化") {
        "change_detection"
    } else if norm.contains("detect") || norm.contains("obb") || norm.contains("hbb") || raw.contains("检测") {
        "detection"
    } else if norm.contains("class") || norm.contains("scene") || raw.contains("分类") {
        "classification"
    } else {
        "segmentation"
    }
}

/// 按数据集/样本工程任务类型生成默认分类体系色板（对齐 `cc_sample_label_catalog` 全局 `1..=254` 非连续标准编号与 Nerd Fonts 图标）
pub fn default_label_classes_for_task_type(task_type: &str) -> Vec<DatasetLabelClass> {
    let norm = task_type.trim().to_ascii_lowercase();
    if norm.contains("class") || norm.contains("scene") || task_type.contains("分类") {
        return vec![
            DatasetLabelClass {
                id: 51,
                key: "residential_bldg".into(),
                name: "居民住宅".into(),
                color: "#3b82f6".into(),
                icon: Some("\u{F015}".into()),
                category_group: Some("building_facility".into()),
            },
            DatasetLabelClass {
                id: 71,
                key: "industrial_plant".into(),
                name: "工矿厂房".into(),
                color: "#8b5cf6".into(),
                icon: Some("\u{F020F}".into()),
                category_group: Some("energy_industry".into()),
            },
            DatasetLabelClass {
                id: 12,
                key: "dry_farmland".into(),
                name: "旱地耕地".into(),
                color: "#22c55e".into(),
                icon: Some("\u{F0073}".into()),
                category_group: Some("agri_forest".into()),
            },
            DatasetLabelClass {
                id: 21,
                key: "arbor_forest".into(),
                name: "乔木林地".into(),
                color: "#15803d".into(),
                icon: Some("\u{F0405}".into()),
                category_group: Some("agri_forest".into()),
            },
            DatasetLabelClass {
                id: 38,
                key: "port_harbor".into(),
                name: "港口码头".into(),
                color: "#0369a1".into(),
                icon: Some("\u{F0031}".into()),
                category_group: Some("water_wetland".into()),
            },
        ];
    }
    if norm.contains("farmland")
        || norm.contains("parcel")
        || norm.contains("crop")
        || norm.contains("agri")
    {
        vec![
            DatasetLabelClass {
                id: 11,
                key: "paddy_field".into(),
                name: "水田".into(),
                color: "#10b981".into(),
                icon: Some("\u{F07EA}".into()),
                category_group: Some("agri_forest".into()),
            },
            DatasetLabelClass {
                id: 12,
                key: "dry_farmland".into(),
                name: "旱地耕地".into(),
                color: "#22c55e".into(),
                icon: Some("\u{F0073}".into()),
                category_group: Some("agri_forest".into()),
            },
            DatasetLabelClass {
                id: 13,
                key: "greenhouse".into(),
                name: "设施大棚".into(),
                color: "#f59e0b".into(),
                icon: Some("\u{F002D}".into()),
                category_group: Some("agri_forest".into()),
            },
            DatasetLabelClass {
                id: 14,
                key: "orchard_tea".into(),
                name: "果园茶园".into(),
                color: "#84cc16".into(),
                icon: Some("\u{F0E66}".into()),
                category_group: Some("agri_forest".into()),
            },
        ]
    } else if norm.contains("detect") || norm.contains("obb") {
        vec![
            DatasetLabelClass {
                id: 101,
                key: "ship_vessel".into(),
                name: "船舶舰艇".into(),
                color: "#06b6d4".into(),
                icon: Some("\u{F21A}".into()),
                category_group: Some("transport_target".into()),
            },
            DatasetLabelClass {
                id: 105,
                key: "small_vehicle".into(),
                name: "小型车辆".into(),
                color: "#f59e0b".into(),
                icon: Some("\u{F010B}".into()),
                category_group: Some("transport_target".into()),
            },
            DatasetLabelClass {
                id: 102,
                key: "airplane_target".into(),
                name: "固定翼飞机".into(),
                color: "#ef4444".into(),
                icon: Some("\u{F001D}".into()),
                category_group: Some("transport_target".into()),
            },
            DatasetLabelClass {
                id: 74,
                key: "storage_tank".into(),
                name: "油气储罐".into(),
                color: "#d946ef".into(),
                icon: Some("\u{F03C7}".into()),
                category_group: Some("energy_industry".into()),
            },
        ]
    } else if norm.contains("change") {
        vec![
            DatasetLabelClass {
                id: 151,
                key: "new_construction".into(),
                name: "新增建设图斑".into(),
                color: "#ef4444".into(),
                icon: Some("\u{F1025}".into()),
                category_group: Some("terrain_change".into()),
            },
            DatasetLabelClass {
                id: 152,
                key: "demolition_change".into(),
                name: "拆除与复垦变化".into(),
                color: "#f97316".into(),
                icon: Some("\u{F0026}".into()),
                category_group: Some("terrain_change".into()),
            },
            DatasetLabelClass {
                id: 153,
                key: "earthwork_fill".into(),
                name: "动土推填施工区".into(),
                color: "#eab308".into(),
                icon: Some("\u{F01A6}".into()),
                category_group: Some("terrain_change".into()),
            },
        ]
    } else {
        vec![
            DatasetLabelClass {
                id: 51,
                key: "residential_bldg".into(),
                name: "居民住宅".into(),
                color: "#3b82f6".into(),
                icon: Some("\u{F015}".into()),
                category_group: Some("building_facility".into()),
            },
            DatasetLabelClass {
                id: 12,
                key: "dry_farmland".into(),
                name: "旱地耕地".into(),
                color: "#22c55e".into(),
                icon: Some("\u{F0073}".into()),
                category_group: Some("agri_forest".into()),
            },
            DatasetLabelClass {
                id: 91,
                key: "highway_arterial".into(),
                name: "高速与主干道".into(),
                color: "#f59e0b".into(),
                icon: Some("\u{F05F7}".into()),
                category_group: Some("transport_target".into()),
            },
            DatasetLabelClass {
                id: 31,
                key: "river_canal".into(),
                name: "河流渠系".into(),
                color: "#0ea5e9".into(),
                icon: Some("\u{F078D}".into()),
                category_group: Some("water_wetland".into()),
            },
        ]
    }
}

/// 数据集交互标绘样本空间要素（`cc_dataset_samples`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetSampleFeature {
    pub sample_id: Uuid,
    pub dataset_id: Uuid,
    #[serde(default)]
    pub project_id: Option<Uuid>,
    #[serde(default)]
    pub source_id: Option<Uuid>,
    /// `"ANNOTATION"`（地物标注图斑）或 `"ROI_BOX"`（完备负样本采样样方框）
    pub feature_kind: String,
    pub class_id: i32,
    pub class_name: String,
    pub class_color: String,
    /// `"train"` | `"val"` | `"test"`
    pub sample_split: String,
    /// 标准 WGS84 `EPSG:4326` GeoJSON Geometry
    pub geometry: Value,
    pub bbox: [f64; 4],
    /// 基于椭球 `::geography` 计算的真实平方米面积
    pub area_m2: f64,
    pub source_item_id: Option<Uuid>,
    pub notes: Option<String>,
    pub properties: Value,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

fn default_sample_feature_kind() -> String {
    "ANNOTATION".into()
}

fn default_sample_class_id() -> i32 {
    1
}

fn default_sample_split() -> String {
    "train".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewDatasetSampleInput {
    #[serde(default = "default_sample_feature_kind")]
    pub feature_kind: String,
    #[serde(default = "default_sample_class_id")]
    pub class_id: i32,
    #[serde(default)]
    pub class_name: Option<String>,
    #[serde(default)]
    pub class_color: Option<String>,
    #[serde(default = "default_sample_split")]
    pub sample_split: String,
    pub geometry: Value,
    #[serde(default)]
    pub source_item_id: Option<Uuid>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub properties: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateDatasetSampleInput {
    pub feature_kind: Option<String>,
    pub class_id: Option<i32>,
    pub class_name: Option<String>,
    pub class_color: Option<String>,
    pub sample_split: Option<String>,
    pub geometry: Option<Value>,
    pub notes: Option<String>,
    pub properties: Option<Value>,
    #[serde(default)]
    pub avoid_overlap: Option<bool>,
    #[serde(default)]
    pub split_overlaps: Option<bool>,
}

/// 数据集版本化业务资产（模型解译结果 `INFERENCE` 或样本冻结归档包 `SAMPLE_ARCHIVE`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetAsset {
    pub asset_id: Uuid,
    pub dataset_id: Uuid,
    pub asset_category: String,
    pub asset_key: String,
    pub title: String,
    /// `"VECTOR"` | `"RASTER_MASK"` | `"ARCHIVE"`
    pub data_format: String,
    pub model_name: Option<String>,
    pub source_item_id: Option<Uuid>,
    pub footprint_geojson: Option<Value>,
    pub bbox: Option<[f64; 4]>,
    pub area_km2: Option<f64>,
    pub feature_count: Option<i32>,
    pub storage_backend: StorageBackendKind,
    pub href: String,
    pub mime_type: String,
    pub file_size_bytes: Option<i64>,
    pub checksum_sha256: Option<String>,
    pub raster_meta: Option<RasterMeta>,
    pub extra_metadata: Value,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertDatasetAssetInput {
    pub asset_id: Uuid,
    pub dataset_id: Uuid,
    pub asset_category: String,
    pub asset_key: String,
    pub title: String,
    pub data_format: String,
    pub model_name: Option<String>,
    pub source_item_id: Option<Uuid>,
    pub footprint_geojson: Option<Value>,
    pub bbox: Option<[f64; 4]>,
    pub feature_count: Option<i32>,
    pub storage_backend: StorageBackendKind,
    pub href: String,
    pub mime_type: String,
    pub file_size_bytes: Option<i64>,
    pub checksum_sha256: Option<String>,
    pub raster_meta: Option<RasterMeta>,
    pub extra_metadata: Value,
    pub created_by: Option<String>,
}

fn default_work_grid_mode() -> String {
    "fixed".into()
}

fn default_work_block_px() -> u32 {
    4096
}

fn default_work_min_block_px() -> u32 {
    1024
}

fn default_work_max_block_px() -> u32 {
    8192
}

fn default_target_objects_per_cell() -> u32 {
    20
}

/// 面向作业人员的责任格划分配置（与模型导出切片尺寸解耦）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetWorkGridConfig {
    /// `"fixed"`（固定大尺度责任格）或 `"quadtree"`（按地物密度四叉树自适应切格）
    #[serde(default = "default_work_grid_mode")]
    pub grid_mode: String,
    /// 固定大格模式下的单格像素边长（默认 `4096`，允许 `512..=16384`）
    #[serde(default = "default_work_block_px")]
    pub block_px: u32,
    /// 四叉树自适应模式下允许细分的最细像素边长（默认 `1024`）
    #[serde(default = "default_work_min_block_px")]
    pub min_block_px: u32,
    /// 四叉树自适应模式下的起始大格像素边长（默认 `8192`）
    #[serde(default = "default_work_max_block_px")]
    pub max_block_px: u32,
    /// 四叉树自适应模式下期望每个责任格包含的大致目标地物数（默认 `20`）
    #[serde(default = "default_target_objects_per_cell")]
    pub target_objects_per_cell: u32,
}

impl Default for DatasetWorkGridConfig {
    fn default() -> Self {
        Self {
            grid_mode: default_work_grid_mode(),
            block_px: default_work_block_px(),
            min_block_px: default_work_min_block_px(),
            max_block_px: default_work_max_block_px(),
            target_objects_per_cell: default_target_objects_per_cell(),
        }
    }
}

impl DatasetWorkGridConfig {
    pub fn sanitized(&self) -> Self {
        let mode = if self.grid_mode.trim().eq_ignore_ascii_case("quadtree") {
            "quadtree".to_string()
        } else {
            "fixed".to_string()
        };
        let block_px = self.block_px.clamp(256, 16_384);
        let min_px = self.min_block_px.clamp(256, 8_192);
        let max_px = self.max_block_px.clamp(min_px.max(1024), 16_384);
        let target = self.target_objects_per_cell.clamp(3, 500);
        Self {
            grid_mode: mode,
            block_px,
            min_block_px: min_px,
            max_block_px: max_px,
            target_objects_per_cell: target,
        }
    }
}

/// 数据集作业责任网格确定性几何规格（责任格面向人按大尺度或四叉树划分，导出时再按模型 `tile_size + overlap` 滑窗切分）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetGridSpec {
    pub grid_config: DatasetWorkGridConfig,
    /// 默认模型导出切片边长（来自 `patch_spec.tile_size`，如 `512` 或 `1024`）
    pub tile_size: u32,
    /// 默认模型导出重叠像素（来自 `patch_spec.overlap`，如 `64` 或 `128`）
    pub overlap: u32,
    pub pad_px: u32,
    /// 当前责任网格根节点像素边长（固定模式为 `block_px` 如 `4096`，四叉树模式为 `max_block_px` 如 `8192`）
    pub core_px: u32,
    pub gsd_m: f64,
    pub core_span_m: f64,
    pub patch_span_m: f64,
    /// 网格左上角锚点 `[origin_west, origin_north]` 与覆盖范围 `[west, south, east, north]`
    pub extent_bbox: [f64; 4],
    pub origin_west: f64,
    pub origin_north: f64,
    pub core_lon_step: f64,
    pub core_lat_step: f64,
    pub pad_lon: f64,
    pub pad_lat: f64,
    pub total_rows: i32,
    pub total_cols: i32,
    pub total_virtual_cells: i64,
}

impl DatasetGridSpec {
    /// 计算第 `quad_level` 层 `(row, col)` 责任格的像素尺寸、无重叠核心框 `core_bbox` 与外扩缓冲框 `patch_bbox`。
    pub fn quad_cell_bboxes(&self, quad_level: i32, row: i32, col: i32) -> (u32, [f64; 4], [f64; 4]) {
        let lvl = quad_level.clamp(0, 6) as u32;
        let div = (1_u32 << lvl) as f64;
        let lon_step = self.core_lon_step / div;
        let lat_step = self.core_lat_step / div;
        let cw = self.origin_west + (col as f64) * lon_step;
        let ce = cw + lon_step;
        let cn = self.origin_north - (row as f64) * lat_step;
        let cs = cn - lat_step;
        let core = [cw, cs, ce, cn];
        let patch = [
            cw - self.pad_lon,
            cs - self.pad_lat,
            ce + self.pad_lon,
            cn + self.pad_lat,
        ];
        let sub_px = (self.core_px >> lvl).max(256);
        (sub_px, core, patch)
    }

    pub fn cell_bboxes(&self, row: i32, col: i32) -> ([f64; 4], [f64; 4]) {
        let (_, core, patch) = self.quad_cell_bboxes(0, row, col);
        (core, patch)
    }

    /// 将 WGS84 经纬度反算为指定四叉树层级下的网格行列号 `(row, col)`。
    pub fn lonlat_to_quad_row_col(&self, quad_level: i32, lon: f64, lat: f64) -> Option<(i32, i32)> {
        let lvl = quad_level.clamp(0, 6) as u32;
        let factor = 1_i32 << lvl;
        let div = factor as f64;
        let lon_step = self.core_lon_step / div;
        let lat_step = self.core_lat_step / div;
        if lon_step <= 0.0 || lat_step <= 0.0 {
            return None;
        }
        let col = ((lon - self.origin_west) / lon_step).floor() as i32;
        let row = ((self.origin_north - lat) / lat_step).floor() as i32;
        if row >= 0 && row < self.total_rows * factor && col >= 0 && col < self.total_cols * factor
        {
            Some((row, col))
        } else {
            None
        }
    }

    pub fn lonlat_to_row_col(&self, lon: f64, lat: f64) -> Option<(i32, i32)> {
        self.lonlat_to_quad_row_col(0, lon, lat)
    }
}

/// 待写入数据库的候选责任格描述（支持固定大格与多层级四叉树格）
#[derive(Debug, Clone)]
pub struct CandidateWorkGridCell {
    pub quad_level: i32,
    pub grid_row: i32,
    pub grid_col: i32,
    pub cell_code: String,
    pub block_px: u32,
    pub core_bbox: [f64; 4],
    pub patch_bbox: [f64; 4],
    pub estimated_targets: Option<i32>,
    pub assignee: Option<String>,
    pub sample_split: String,
}

/// 数据集单个已激活的责任格标注任务单元（`cc_dataset_grid_cells`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetGridCell {
    pub cell_id: Uuid,
    pub dataset_id: Uuid,
    #[serde(default)]
    pub project_id: Option<Uuid>,
    #[serde(default)]
    pub source_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_name: Option<String>,
    #[serde(default)]
    pub class_ids: Vec<i32>,
    #[serde(default)]
    pub quad_level: i32,
    pub grid_row: i32,
    pub grid_col: i32,
    pub cell_code: String,
    #[serde(default = "default_work_block_px")]
    pub block_px: u32,
    pub core_bbox: [f64; 4],
    pub patch_bbox: [f64; 4],
    /// `"PENDING"` | `"IN_PROGRESS"` | `"COMPLETED"` | `"APPROVED"`
    pub status: String,
    /// `"train"` | `"val"` | `"test"`
    pub sample_split: String,
    pub assignee: Option<String>,
    pub assigned_by: Option<String>,
    pub completed_by: Option<String>,
    pub completed_at: Option<DateTime<Utc>>,
    pub reviewed_by: Option<String>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub notes: Option<String>,
    #[serde(default)]
    pub estimated_targets: Option<i32>,
    /// 落入该格核心责任框内的已标图斑数量
    #[serde(default)]
    pub annotation_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 样本工程挂载的单个影像采区输入（支持单时相数据集或变化检测 T1+T2 数据集对）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleProjectSourceInput {
    #[serde(default)]
    pub source_name: Option<String>,
    /// 单时相任务的底图数据集（编码或 UUID）；变化检测任务的 T1 前期基准底图
    pub dataset_code_or_id: String,
    /// 变化检测任务的 T2 后期监测底图（编码或 UUID）
    #[serde(default)]
    pub compare_dataset_code_or_id: Option<String>,
}

/// 样本工程挂载的采区详情视图（`cc_sample_project_sources`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleProjectSourceView {
    pub source_id: Uuid,
    pub project_id: Uuid,
    pub source_name: Option<String>,
    pub dataset_id: Uuid,
    pub dataset_code: String,
    pub dataset_name: String,
    pub compare_dataset_id: Option<Uuid>,
    pub compare_dataset_code: Option<String>,
    pub compare_dataset_name: Option<String>,
    pub sort_order: i32,
    #[serde(default)]
    pub active_cell_count: i64,
    #[serde(default)]
    pub completed_cell_count: i64,
    #[serde(default)]
    pub sample_count: i64,
    pub created_at: DateTime<Utc>,
}

/// 独立样本工程（`cc_sample_projects`，与底图数据集 M:N 解耦）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleProject {
    pub project_id: Uuid,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    /// `"segmentation"` | `"detection"` | `"change_detection"` | `"classification"`
    pub task_type: String,
    pub label_classes: Vec<DatasetLabelClass>,
    pub target_gsd_m: Option<f64>,
    pub default_patch_size: u32,
    pub default_overlap: u32,
    pub grid_config: DatasetWorkGridConfig,
    pub is_public: bool,
    pub is_frozen: bool,
    pub created_by: String,
    #[serde(default)]
    pub sources: Vec<SampleProjectSourceView>,
    #[serde(default)]
    pub total_sample_count: i64,
    #[serde(default)]
    pub total_cell_count: i64,
    #[serde(default)]
    pub completed_cell_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSampleProjectInput {
    #[serde(default)]
    pub code: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub task_type: String,
    #[serde(default)]
    pub label_classes: Option<Vec<DatasetLabelClass>>,
    #[serde(default)]
    pub target_gsd_m: Option<f64>,
    #[serde(default)]
    pub default_patch_size: Option<u32>,
    #[serde(default)]
    pub default_overlap: Option<u32>,
    #[serde(default)]
    pub grid_config: Option<DatasetWorkGridConfig>,
    #[serde(default)]
    pub is_public: bool,
    #[serde(default)]
    pub sources: Vec<SampleProjectSourceInput>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateSampleProjectInput {
    pub name: Option<String>,
    pub description: Option<String>,
    pub task_type: Option<String>,
    pub label_classes: Option<Vec<DatasetLabelClass>>,
    /// 传入 `Some(0.0)` 或负数可清空 `target_gsd_m` 恢复源数据集原生分辨率
    pub target_gsd_m: Option<f64>,
    pub default_patch_size: Option<u32>,
    pub default_overlap: Option<u32>,
    pub grid_config: Option<DatasetWorkGridConfig>,
    pub is_public: Option<bool>,
    pub is_frozen: Option<bool>,
    /// 若提供则整体更新工程挂载的采区列表
    pub sources: Option<Vec<SampleProjectSourceInput>>,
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

/// 数据集协作者与数据集级 AccessToken 的权限点集合。
///
/// 持久化与对外传输统一采用长度为 2 的 `'0'` / `'1'` 位掩码字符串表示（`"10"` 只读 / `"01"` 影像编辑）：
/// - `bit[0]`：只读（`"10"`，查看镶嵌底图、参与影像清单、Manifest、活动日志及解译成果图层）
/// - `bit[1]`：影像编辑（`"01"`，编辑数据集参数/区划、增删影像、调整镶嵌顺序、锁定版本及管理解译成果）
///
/// 注：样本标注相关权限（编辑、审核、导出）已完全剥离至样本工程独立成员表 `cc_sample_project_members`
/// （见 [`SampleProjectPermissionSet`] 3 位权限串）；内存中保留 `sample_*` 字段仅用于样本工程运行时鉴权桥接与创建人全权限表达。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetPermissionSet {
    pub read_bit: bool,
    pub imagery_edit: bool,
    pub sample_edit: bool,
    pub sample_review: bool,
    pub sample_export: bool,
}

impl Default for DatasetPermissionSet {
    fn default() -> Self {
        Self::read_only()
    }
}

impl DatasetPermissionSet {
    pub const fn read_only() -> Self {
        Self {
            read_bit: true,
            imagery_edit: false,
            sample_edit: false,
            sample_review: false,
            sample_export: false,
        }
    }

    pub const fn imagery_writer() -> Self {
        Self {
            read_bit: false,
            imagery_edit: true,
            sample_edit: false,
            sample_review: false,
            sample_export: false,
        }
    }

    pub const fn full() -> Self {
        Self {
            read_bit: false,
            imagery_edit: true,
            sample_edit: true,
            sample_review: true,
            sample_export: true,
        }
    }

    /// 解析前端或外部 API 传入的 2 位 `'0'/'1'` 数据集权限位串（`"10"` 只读、`"01"` 影像编辑）并校验合法性。
    ///
    /// 同时向后兼容历史别名 `"read"` (`"10"`)、`"write"` (`"01"`)、`"imagery_edit"` (`"01"`) 及历史 5 位权限串折叠。
    pub fn parse_for_storage(raw: &str) -> Result<Self, CatalogError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("read") {
            return Ok(Self::read_only());
        }
        if trimmed.eq_ignore_ascii_case("write")
            || trimmed.eq_ignore_ascii_case("all")
            || trimmed.eq_ignore_ascii_case("imagery_edit")
        {
            return Ok(Self::imagery_writer());
        }
        if trimmed.len() == 2 && trimmed.bytes().all(|b| b == b'0' || b == b'1') {
            let bytes = trimmed.as_bytes();
            return if bytes[1] == b'1' {
                Ok(Self::imagery_writer())
            } else {
                Ok(Self::read_only())
            };
        }
        // 向后兼容历史 5 位数据集权限串，仅提取第 2 位（影像编辑），剥离旧样本位
        if trimmed.len() == 5 && trimmed.bytes().all(|b| b == b'0' || b == b'1') {
            let bytes = trimmed.as_bytes();
            return if bytes[1] == b'1' {
                Ok(Self::imagery_writer())
            } else {
                Ok(Self::read_only())
            };
        }

        if trimmed.contains(',') {
            let mut imagery_edit = false;
            for part in trimmed.split(',') {
                let token = part.trim().to_ascii_lowercase();
                if token.is_empty() {
                    continue;
                }
                match token.as_str() {
                    "read" => {}
                    "write" | "all" | "imagery_edit" => imagery_edit = true,
                    "sample_edit" | "sample_review" | "sample_export" => {
                        return Err(CatalogError::InvalidInput(
                            "数据集协作者与 AccessToken 已移除样本相关权限点，样本作业权限请在「样本工程 -> 作业人员」中配置".into(),
                        ));
                    }
                    other => {
                        return Err(CatalogError::InvalidInput(format!(
                            "不支持的数据集权限点 '{other}'，请使用 2 位 0/1 字符串（\"10\" 只读 或 \"01\" 影像编辑）"
                        )));
                    }
                }
            }
            return if imagery_edit {
                Ok(Self::imagery_writer())
            } else {
                Ok(Self::read_only())
            };
        }

        if matches!(
            trimmed.to_ascii_lowercase().as_str(),
            "sample_edit" | "sample_review" | "sample_export"
        ) {
            return Err(CatalogError::InvalidInput(
                "数据集协作者与 AccessToken 已移除样本相关权限点，样本作业权限请在「样本工程 -> 作业人员」中配置".into(),
            ));
        }

        Err(CatalogError::InvalidInput(format!(
            "非法的数据集权限串 '{trimmed}'：须为 2 位 0/1 字符串（\"10\" 只读 或 \"01\" 影像编辑）"
        )))
    }

    /// 从运行时有效权限标识（含 `"owner"`、`"write"`、`"public_append"` 或 2 位 `'0'/'1'` 位串）宽松解析能力位。
    pub fn from_effective_str(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("owner") {
            return Self::full();
        }
        if trimmed.eq_ignore_ascii_case("write") || trimmed.eq_ignore_ascii_case("all") {
            return Self::imagery_writer();
        }
        if let Ok(parsed) = Self::parse_for_storage(trimmed) {
            return parsed;
        }
        Self::read_only()
    }

    /// 序列化为数据库约束要求的 2 位 `'0'` / `'1'` 位掩码字符串（`"10"` 只读 或 `"01"` 影像编辑）。
    pub fn to_canonical_string(self) -> String {
        if self.imagery_edit {
            "01".to_string()
        } else {
            "10".to_string()
        }
    }

    pub const fn has_any_write(self) -> bool {
        self.imagery_edit || self.sample_edit || self.sample_review
    }

    pub const fn can_edit_imagery(self) -> bool {
        self.imagery_edit
    }

    pub const fn can_edit_samples(self) -> bool {
        self.sample_edit || self.sample_review
    }

    pub const fn can_review_samples(self) -> bool {
        self.sample_review
    }

    pub const fn can_export_samples(self) -> bool {
        self.sample_export
    }
}

/// 数据集协作者记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetCollaborator {
    pub username: String,
    pub display_name: Option<String>,
    pub auth_source: String,
    pub email: Option<String>,
    /// 2 位 `'0'/'1'` 权限位字符串：`"10"`（只读）或 `"01"`（影像编辑）
    pub permission: String,
    pub added_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 样本工程作业人员三点细粒度权限（`cc_sample_project_members.permission`）。
///
/// 采用长度为 3 的 `'0'` / `'1'` 位掩码字符串表示（如 `"100"`、`"110"`、`"111"`）：
/// - `bit[0]`：编辑（`edit`）—— 绘制/修改/删除样本、点选加格、打卡完成责任格
/// - `bit[1]`：审核（`review`）—— 批量添加责任格、分配责任格、质检审核通过/退回、维护类别
/// - `bit[2]`：导出（`export`）—— 导出样本矢量 GeoJSON 与原生深度学习训练包 ZIP
/// - `bit[3]`：负责人（`manage`）—— 管理作业人员与权限、编辑样本工程配置与采区、创建/分配/删除责任格、维护样本类别、锁定版本
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleProjectPermissionSet {
    pub edit: bool,
    pub review: bool,
    pub export: bool,
    pub manage: bool,
}

impl Default for SampleProjectPermissionSet {
    fn default() -> Self {
        Self {
            edit: true,
            review: false,
            export: false,
            manage: false,
        }
    }
}

impl SampleProjectPermissionSet {
    pub const fn full() -> Self {
        Self {
            edit: true,
            review: true,
            export: true,
            manage: true,
        }
    }

    pub const fn read_only() -> Self {
        Self {
            edit: false,
            review: false,
            export: false,
            manage: false,
        }
    }

    pub fn parse_for_storage(raw: &str) -> Result<Self, CatalogError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("read") {
            return Ok(Self::read_only());
        }
        if trimmed.eq_ignore_ascii_case("owner")
            || trimmed.eq_ignore_ascii_case("write")
            || trimmed.eq_ignore_ascii_case("all")
        {
            return Ok(Self::full());
        }
        if trimmed.len() == 4 && trimmed.bytes().all(|b| b == b'0' || b == b'1') {
            let b = trimmed.as_bytes();
            return Ok(Self {
                edit: b[0] == b'1',
                review: b[1] == b'1',
                export: b[2] == b'1',
                manage: b[3] == b'1',
            });
        }
        if trimmed.len() == 3 && trimmed.bytes().all(|b| b == b'0' || b == b'1') {
            let b = trimmed.as_bytes();
            return Ok(Self {
                edit: b[0] == b'1',
                review: b[1] == b'1',
                export: b[2] == b'1',
                manage: false,
            });
        }
        if trimmed.len() == 5 && trimmed.bytes().all(|b| b == b'0' || b == b'1') {
            let b = trimmed.as_bytes();
            return Ok(Self {
                edit: b[2] == b'1',
                review: b[3] == b'1',
                export: b[4] == b'1',
                manage: false,
            });
        }
        let mut set = Self::read_only();
        for part in trimmed.split(',') {
            let tok = part.trim().to_ascii_lowercase();
            if tok.is_empty() {
                continue;
            }
            match tok.as_str() {
                "edit" | "sample_edit" => set.edit = true,
                "review" | "sample_review" => set.review = true,
                "export" | "sample_export" => set.export = true,
                "manage" | "manager" | "lead" | "admin" => set.manage = true,
                "read" => {}
                "all" | "write" => return Ok(Self::full()),
                other => {
                    return Err(CatalogError::InvalidInput(format!(
                        "不支持的样本工程权限点 '{other}'，请使用 4 位 0/1 字符串（如 1000、1100、1111）"
                    )));
                }
            }
        }
        Ok(set)
    }

    pub fn from_effective_str(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("owner")
            || trimmed.eq_ignore_ascii_case("write")
            || trimmed.eq_ignore_ascii_case("all")
        {
            return Self::full();
        }
        Self::parse_for_storage(trimmed).unwrap_or_else(|_| Self::read_only())
    }

    pub fn to_canonical_string(self) -> String {
        let b0 = if self.edit { '1' } else { '0' };
        let b1 = if self.review { '1' } else { '0' };
        let b2 = if self.export { '1' } else { '0' };
        let b3 = if self.manage { '1' } else { '0' };
        [b0, b1, b2, b3].into_iter().collect()
    }

    pub const fn to_dataset_permission_set(self) -> DatasetPermissionSet {
        let any_on = self.edit || self.review || self.export || self.manage;
        DatasetPermissionSet {
            read_bit: !any_on,
            imagery_edit: false,
            sample_edit: self.edit || self.manage,
            sample_review: self.review || self.manage,
            sample_export: self.export || self.manage,
        }
    }

    pub const fn can_work_on_cells(self) -> bool {
        self.edit || self.review || self.manage
    }
}

/// 样本工程作业人员记录（`cc_sample_project_members`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleProjectMember {
    pub username: String,
    pub display_name: Option<String>,
    pub auth_source: String,
    pub email: Option<String>,
    /// 3 位 `'0'/'1'` 权限位字符串，如 `"100"`（编辑）、`"110"`（编辑+审核）、`"111"`（编辑+审核+导出）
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
    /// 2 位 `'0'/'1'` 权限位字符串：`"10"`（只读）或 `"01"`（影像编辑）
    pub permission: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
}

/// 全局系统重要审计与运行日志记录（`cc_system_logs`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemLogEntry {
    pub log_id: i64,
    pub module: String,
    pub level: String,
    pub action: String,
    pub actor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    pub summary: String,
    pub details: Value,
    pub created_at: DateTime<Utc>,
}

/// 管理员分页检索系统重要日志过滤参数
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemLogQueryFilter {
    pub module: Option<String>,
    pub level: Option<String>,
    pub q: Option<String>,
    pub page: i64,
    pub page_size: i64,
}

/// 系统重要日志分页响应（含五大模块计数摘要）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemLogPageResponse {
    pub items: Vec<SystemLogEntry>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub total_pages: i64,
    pub module_counts: std::collections::BTreeMap<String, i64>,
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
    #[serde(default)]
    pub label_classes: Option<Vec<DatasetLabelClass>>,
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
    pub sensor_type: Option<String>,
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

    #[test]
    fn dataset_permission_set_parses_two_bit_string_and_legacy_aliases() {
        let ro = DatasetPermissionSet::parse_for_storage("10").unwrap();
        assert_eq!(ro.to_canonical_string(), "10");
        assert!(!ro.has_any_write());
        assert!(!ro.can_edit_imagery());
        assert!(!ro.can_export_samples());

        let zero_fallback = DatasetPermissionSet::parse_for_storage("00").unwrap();
        assert_eq!(zero_fallback.to_canonical_string(), "10");

        let img_edit = DatasetPermissionSet::parse_for_storage("01").unwrap();
        assert_eq!(img_edit.to_canonical_string(), "01");
        assert!(img_edit.can_edit_imagery());
        assert!(!img_edit.can_edit_samples());
        assert!(!img_edit.can_review_samples());
        assert!(!img_edit.can_export_samples());

        let legacy_w = DatasetPermissionSet::parse_for_storage("write").unwrap();
        assert_eq!(legacy_w.to_canonical_string(), "01");
        assert!(legacy_w.can_edit_imagery());
        assert!(!legacy_w.can_edit_samples());

        // 历史 5 位权限串自动剥离样本位并折叠为 2 位规范串
        let folded_ro = DatasetPermissionSet::parse_for_storage("10000").unwrap();
        assert_eq!(folded_ro.to_canonical_string(), "10");
        let folded_img = DatasetPermissionSet::parse_for_storage("01111").unwrap();
        assert_eq!(folded_img.to_canonical_string(), "01");
        assert!(!folded_img.can_edit_samples());

        assert!(DatasetPermissionSet::parse_for_storage("0101").is_err());
        assert!(DatasetPermissionSet::parse_for_storage("01201").is_err());
        assert!(DatasetPermissionSet::parse_for_storage("sample_edit").is_err());

        let sp = SampleProjectPermissionSet::parse_for_storage("101").unwrap();
        assert_eq!(sp.to_canonical_string(), "1010");
        assert!(sp.edit);
        assert!(!sp.review);
        assert!(sp.export);
        assert!(!sp.manage);
        let mapped = sp.to_dataset_permission_set();
        assert!(mapped.can_edit_samples());
        assert!(!mapped.can_review_samples());
        assert!(mapped.can_export_samples());

        let mgr = SampleProjectPermissionSet::parse_for_storage("0001").unwrap();
        assert_eq!(mgr.to_canonical_string(), "0001");
        assert!(mgr.manage);
        assert!(mgr.can_work_on_cells());
        let mgr_mapped = mgr.to_dataset_permission_set();
        assert!(mgr_mapped.can_edit_samples());
        assert!(mgr_mapped.can_review_samples());
        assert!(mgr_mapped.can_export_samples());
    }
}
