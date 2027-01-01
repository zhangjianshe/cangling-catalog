//! 行政区划检索、多源导入与矢量边界读取服务。
//!
//! 数据源三级解析优先级：
//! 1. 同库 PostGIS 原生引擎（`cc_admin_regions` + `cc_admin_region_subdivided`，首选高性能路径）；
//! 2. 远端 `cangling-map` MCP/REST 服务（配置 `CANGLING_MAP_URL` 且 PostGIS 表为空时）；
//! 3. 本地只读 `admin.sqlite` 单文件离线兜底。
//!
//! 严格遵守 `AGENTS.md` 空间数据红线：
//! - 所有对外输出及入库持久化的区划包络框 `bbox` 与边界多边形 `geometry` 统一校验归一化为 `EPSG:4326` `[lon, lat]` 的合法 `MultiPolygon`；
//! - 面积统一基于 PostGIS `::geography` 椭球坐标系计算真实平方公里数（`area_km2`）。

use std::{
    collections::{BTreeSet, HashMap},
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    str::FromStr,
    sync::{
        Arc, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use catalog_core::CatalogError;
use catalog_geo::NormalizedFootprint;
use pinyin::ToPinyin;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sqlx::{
    PgPool, Postgres, QueryBuilder, Row, SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};

/// 退化点状村社记录的默认包络半宽（约 ±550 米），避免零面积 BBox 导致视图缩放与空间求交异常。
const POINT_REGION_HALF_SPAN_DEG: f64 = 0.005;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminRegionSummary {
    pub id: i64,
    pub region_id: String,
    pub name: String,
    pub admin_level: i64,
    pub level_label: String,
    pub adcode: Option<String>,
    pub parent_label: Option<String>,
    pub display_name: String,
    /// WGS84 `[west, south, east, north]`
    pub bbox: [f64; 4],
    /// WGS84 `[longitude, latitude]`
    pub center: [f64; 2],
    pub has_boundary: bool,
    pub revision: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminRegionSearchResponse {
    pub available: bool,
    pub source: &'static str,
    pub revision: String,
    pub regions: Vec<AdminRegionSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminRegionBoundaryResponse {
    pub id: i64,
    pub region_id: String,
    pub name: String,
    pub admin_level: i64,
    pub level_label: String,
    pub adcode: Option<String>,
    pub parent_label: Option<String>,
    pub display_name: String,
    /// WGS84 `[west, south, east, north]`
    pub bbox: [f64; 4],
    /// 经过 `NormalizedFootprint` / PostGIS 清洗的 `EPSG:4326` GeoJSON `MultiPolygon`
    pub geometry: Value,
    pub area_km2: f64,
    pub revision: String,
    pub source: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminRegionLevelCount {
    pub admin_level: i64,
    pub level_label: String,
    pub total_count: i64,
    pub boundary_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminRegionStatsResponse {
    pub available: bool,
    pub active_source: Option<&'static str>,
    pub postgis_total_count: i64,
    pub postgis_boundary_count: i64,
    pub postgis_subdivided_tiles: i64,
    pub revision: String,
    pub levels: Vec<AdminRegionLevelCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminRegionImportItem {
    pub id: Option<i64>,
    pub source_id: String,
    pub admin_level: i64,
    pub adcode: Option<String>,
    pub name: String,
    pub name_zh: Option<String>,
    pub name_en: Option<String>,
    pub parent_label: Option<String>,
    pub center: Option<[f64; 2]>,
    pub bbox: Option<[f64; 4]>,
    pub geometry: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminRegionImportReport {
    pub upserted_rows: usize,
    pub boundary_rows: usize,
    pub subdivided_tiles: i64,
    pub revision: String,
}

#[derive(Debug, Clone)]
pub struct GeojsonImportOptions {
    pub name_field: Option<String>,
    pub adcode_field: Option<String>,
    pub level_field: Option<String>,
    pub default_level: Option<i64>,
    pub source_prefix: String,
    pub truncate_first: bool,
}

impl Default for GeojsonImportOptions {
    fn default() -> Self {
        Self {
            name_field: None,
            adcode_field: None,
            level_field: None,
            default_level: None,
            source_prefix: "custom".into(),
            truncate_first: false,
        }
    }
}

#[derive(Clone)]
struct PostgisAdmin {
    pool: PgPool,
    row_count: Arc<AtomicU64>,
    revision: Arc<RwLock<String>>,
}

#[derive(Clone)]
struct LocalSqliteAdmin {
    pool: SqlitePool,
    path: PathBuf,
    revision: Arc<str>,
    adcode_names: Arc<HashMap<String, String>>,
}

#[derive(Clone)]
struct RemoteCanglingMapClient {
    http: Client,
    base_url: Arc<str>,
}

#[derive(Clone, Default)]
pub struct AdminRegionService {
    postgis: Option<PostgisAdmin>,
    remote: Option<RemoteCanglingMapClient>,
    local: Option<LocalSqliteAdmin>,
}

#[derive(Clone)]
struct PreparedRegionRow {
    id: Option<i64>,
    source_id: String,
    admin_level: i16,
    adcode: Option<String>,
    name: String,
    name_zh: Option<String>,
    name_en: Option<String>,
    parent_label: Option<String>,
    display_name: String,
    center_lon: f64,
    center_lat: f64,
    min_lon: f64,
    min_lat: f64,
    max_lon: f64,
    max_lat: f64,
    area_km2: f64,
    norm_geojson_str: Option<String>,
    search_grams: Vec<String>,
    search_text: String,
    pinyin_initials: String,
    pinyin_short_initials: String,
    pinyin_full: String,
    display_pinyin: String,
    revision: String,
}

impl AdminRegionService {
    /// 初始化行政区划服务：优先挂载同库 PostGIS `cc_admin_regions`，其次可选远端 `cangling-map` 与本地只读 `admin.sqlite` 兜底。
    pub async fn init(
        pg_pool: Option<PgPool>,
        cangling_map_url: Option<&str>,
        explicit_sqlite_path: Option<&Path>,
    ) -> Self {
        let postgis = match pg_pool {
            Some(pool) => {
                let pg = PostgisAdmin {
                    pool,
                    row_count: Arc::new(AtomicU64::new(0)),
                    revision: Arc::new(RwLock::new("postgis-v1".to_string())),
                };
                match pg.refresh_stats().await {
                    Ok(cnt) if cnt > 0 => {
                        tracing::info!(
                            postgis_regions = cnt,
                            "已启用同库 PostGIS 原生行政区划引擎 (cc_admin_regions + ST_Subdivide)"
                        );
                        let pg_backfill = pg.clone();
                        tokio::spawn(async move {
                            if let Err(err) = pg_backfill.backfill_missing_pinyin().await {
                                tracing::warn!(
                                    error = %err,
                                    "后台回填 cc_admin_regions 拼音索引列失败"
                                );
                            }
                        });
                    }
                    Ok(_) => {
                        tracing::info!(
                            "PostGIS cc_admin_regions 当前为空（可通过 import-admin-regions 导入），将检查备用行政区划源"
                        );
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, "探测 PostGIS cc_admin_regions 状态失败");
                    }
                }
                Some(pg)
            }
            None => None,
        };

        let remote = cangling_map_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|raw| match Client::builder()
                .timeout(Duration::from_secs(8))
                .connect_timeout(Duration::from_secs(3))
                .build()
            {
                Ok(http) => {
                    let normalized = raw.trim_end_matches('/').to_string();
                    tracing::info!(cangling_map_url = %normalized, "已配置远端 cangling-map 行政区划数据源");
                    Some(RemoteCanglingMapClient {
                        http,
                        base_url: Arc::from(normalized),
                    })
                }
                Err(err) => {
                    tracing::warn!(error = %err, "构建 cangling-map HTTP 客户端失败，将尝试本地 admin.sqlite 兜底");
                    None
                }
            });

        let candidate_sqlite = resolve_sqlite_candidate(explicit_sqlite_path);
        let local = match candidate_sqlite {
            Some(path) => match LocalSqliteAdmin::connect(&path).await {
                Ok(db) => {
                    tracing::info!(
                        sqlite_path = %path.display(),
                        cached_prefectures = db.adcode_names.len(),
                        "已挂载本地只读 admin.sqlite 行政区划备用库"
                    );
                    Some(db)
                }
                Err(err) => {
                    tracing::warn!(
                        sqlite_path = %path.display(),
                        error = %err,
                        "打开本地 admin.sqlite 失败"
                    );
                    None
                }
            },
            None => None,
        };

        Self {
            postgis,
            remote,
            local,
        }
    }

    pub fn has_postgis_data(&self) -> bool {
        self.postgis
            .as_ref()
            .is_some_and(|pg| pg.row_count.load(Ordering::Relaxed) > 0)
    }

    pub fn postgis_region_count(&self) -> u64 {
        self.postgis
            .as_ref()
            .map(|pg| pg.row_count.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    pub fn local_sqlite_path(&self) -> Option<&Path> {
        self.local.as_ref().map(|l| l.path.as_path())
    }

    pub fn is_available(&self) -> bool {
        self.has_postgis_data() || self.remote.is_some() || self.local.is_some()
    }

    pub fn active_source_label(&self) -> Option<&'static str> {
        if self.has_postgis_data() {
            return Some("postgis");
        }
        match (&self.remote, &self.local) {
            (Some(_), Some(_)) => Some("cangling-map+local-sqlite"),
            (Some(_), None) => Some("cangling-map"),
            (None, Some(_)) => Some("local-sqlite"),
            (None, None) => None,
        }
    }

    fn adcode_lookup_map(&self) -> Option<&HashMap<String, String>> {
        self.local.as_ref().map(|l| l.adcode_names.as_ref())
    }

    /// 刷新同库 PostGIS 行政区划统计缓存并返回当前总记录数。
    pub async fn refresh_postgis_state(&self) -> Result<u64, CatalogError> {
        let Some(ref pg) = self.postgis else {
            return Ok(0);
        };
        pg.refresh_stats().await
    }

    /// 查询行政区划引擎统计信息（含各级别记录数与 `ST_Subdivide` 切片总数）。
    pub async fn stats(&self) -> Result<AdminRegionStatsResponse, CatalogError> {
        let Some(ref pg) = self.postgis else {
            return Ok(AdminRegionStatsResponse {
                available: self.is_available(),
                active_source: self.active_source_label(),
                postgis_total_count: 0,
                postgis_boundary_count: 0,
                postgis_subdivided_tiles: 0,
                revision: String::new(),
                levels: Vec::new(),
            });
        };
        let _ = pg.refresh_stats().await;
        let mut resp = pg.fetch_stats().await?;
        resp.available = self.is_available();
        resp.active_source = self.active_source_label();
        Ok(resp)
    }

    /// 快速按区划 `id` 读取包络框 `[west, south, east, north]`（供 `online-discover` 等免传大几何使用）。
    pub async fn get_region_bbox(&self, id: i64) -> Result<Option<[f64; 4]>, CatalogError> {
        if let Some(ref pg) = self.postgis
            && let Some(b) = pg.fetch_bbox(id).await?
        {
            return Ok(Some(b));
        }
        if let Some(ref local) = self.local {
            return local.fetch_bbox(id).await;
        }
        Ok(None)
    }

    /// 按关键字（中文名、行政代码或多词组合，如 `郑州`、`410100`、`河南 鼓楼`）搜索行政区划列表。
    pub async fn search(
        &self,
        query: &str,
        level: Option<i64>,
        limit: u32,
    ) -> Result<AdminRegionSearchResponse, CatalogError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(AdminRegionSearchResponse {
                available: self.is_available(),
                source: self.active_source_label().unwrap_or("unavailable"),
                revision: String::new(),
                regions: Vec::new(),
            });
        }
        if trimmed.chars().count() > 128 {
            return Err(CatalogError::InvalidInput(
                "行政区划检索词长度不能超过 128 个字符".into(),
            ));
        }
        if let Some(lv) = level
            && !(2..=12).contains(&lv)
        {
            return Err(CatalogError::InvalidInput(
                "行政层级 level 须在 2..=12 之间".into(),
            ));
        }
        let clamped_limit = limit.clamp(1, 30);

        if let Some(ref pg) = self.postgis {
            if pg.row_count.load(Ordering::Relaxed) == 0 {
                let _ = pg.refresh_stats().await;
            }
            if pg.row_count.load(Ordering::Relaxed) > 0 {
                return pg.search_regions(trimmed, level, clamped_limit).await;
            }
        }

        if let Some(ref remote) = self.remote {
            match remote
                .search_regions(trimmed, level, clamped_limit, self.adcode_lookup_map())
                .await
            {
                Ok(resp) => return Ok(resp),
                Err(err) => {
                    if self.local.is_some() {
                        tracing::warn!(
                            error = %err,
                            "远端 cangling-map 行政区划检索失败，自动降级至本地 admin.sqlite"
                        );
                    } else {
                        return Err(err);
                    }
                }
            }
        }

        if let Some(ref local) = self.local {
            return local.search_regions(trimmed, level, clamped_limit).await;
        }

        Ok(AdminRegionSearchResponse {
            available: false,
            source: "unavailable",
            revision: String::new(),
            regions: Vec::new(),
        })
    }

    /// 按 WGS84 经纬度点 `(lon, lat)` 反查覆盖该点的行政区划（默认优先匹配县级 `admin_level = 6`，并附带完整边界几何）。
    pub async fn locate_by_point(
        &self,
        lon: f64,
        lat: f64,
        prefer_level: i64,
    ) -> Result<Option<AdminRegionBoundaryResponse>, CatalogError> {
        if !lon.is_finite() || !lat.is_finite() || !(-180.0..=180.0).contains(&lon) || !(-90.0..=90.0).contains(&lat) {
            return Err(CatalogError::InvalidInput("经纬度坐标超出 WGS84 合法范围".into()));
        }
        let target_lv = prefer_level.clamp(2, 12);
        if let Some(ref pg) = self.postgis {
            if pg.row_count.load(Ordering::Relaxed) == 0 {
                let _ = pg.refresh_stats().await;
            }
            if pg.row_count.load(Ordering::Relaxed) > 0 {
                return pg.locate_by_point(lon, lat, target_lv).await;
            }
        }
        Err(CatalogError::InvalidInput(
            "当前未启用同库 PostGIS 行政区划库 (cc_admin_regions)，无法按坐标反查行政区划".into(),
        ))
    }

    /// 按区划 `id`（以及可选 `revision`）读取完整 `EPSG:4326` 矢量边界多边形。
    pub async fn get_boundary(
        &self,
        id: i64,
        revision: Option<&str>,
    ) -> Result<AdminRegionBoundaryResponse, CatalogError> {
        if let Some(ref pg) = self.postgis {
            if pg.row_count.load(Ordering::Relaxed) == 0 {
                let _ = pg.refresh_stats().await;
            }
            if pg.row_count.load(Ordering::Relaxed) > 0 {
                return pg.fetch_boundary(id).await;
            }
        }

        if let Some(ref remote) = self.remote
            && let Some(rev) = revision.map(str::trim).filter(|s| !s.is_empty())
        {
            match remote
                .fetch_boundary(id, rev, self.adcode_lookup_map())
                .await
            {
                Ok(b) => return Ok(b),
                Err(err) => {
                    if self.local.is_some() {
                        tracing::warn!(
                            id,
                            error = %err,
                            "远端 cangling-map 获取行政边界失败，自动降级至本地 admin.sqlite"
                        );
                    } else {
                        return Err(err);
                    }
                }
            }
        }

        if let Some(ref local) = self.local {
            return local.fetch_boundary(id).await;
        }

        if self.remote.is_some() {
            return Err(CatalogError::InvalidInput(
                "向远端 cangling-map 获取行政边界需提供搜索返回的 revision 参数".into(),
            ));
        }

        Err(CatalogError::NotFound(
            "PostGIS cc_admin_regions 为空，且未配置 cangling-map 或本地 admin.sqlite".into(),
        ))
    }

    /// 批量幂等导入行政区划记录至同库 PostGIS `cc_admin_regions`，并可选重建 `cc_admin_region_subdivided`。
    pub async fn import_batch_to_postgis(
        &self,
        items: &[AdminRegionImportItem],
        revision: Option<&str>,
        truncate_first: bool,
        rebuild_subdivided: bool,
    ) -> Result<AdminRegionImportReport, CatalogError> {
        let pg = self.postgis.as_ref().ok_or_else(|| {
            CatalogError::InvalidInput("当前未连接 PostGIS 数据库，无法写入 cc_admin_regions".into())
        })?;
        pg.import_batch(items, revision, truncate_first, rebuild_subdivided)
            .await
    }

    /// 在线重建 `cc_admin_region_subdivided` 空间切分加速表并返回切片总数。
    pub async fn rebuild_postgis_subdivided(&self) -> Result<i64, CatalogError> {
        let pg = self.postgis.as_ref().ok_or_else(|| {
            CatalogError::InvalidInput("当前未连接 PostGIS 数据库，无法重建切分索引表".into())
        })?;
        let tiles = pg.rebuild_subdivided().await?;
        let _ = pg.refresh_stats().await;
        Ok(tiles)
    }

    /// 从本地 `admin.sqlite` 全量流式导入行政区划至 PostGIS `cc_admin_regions` 并构建 `ST_Subdivide` 空间切分网格。
    pub async fn import_sqlite_to_postgis(
        &self,
        sqlite_path: &Path,
        truncate_first: bool,
    ) -> Result<AdminRegionImportReport, CatalogError> {
        let pg = self.postgis.as_ref().ok_or_else(|| {
            CatalogError::InvalidInput("当前未连接 PostGIS 数据库，无法导入 admin.sqlite".into())
        })?;
        pg.import_from_sqlite(sqlite_path, truncate_first).await
    }

    /// 从标准 GeoJSON (`FeatureCollection`) 或 GeoJSONSeq (`.jsonl` / `.geojsonl`) 导入权威行政区划矢量至 PostGIS。
    pub async fn import_geojson_to_postgis(
        &self,
        geojson_path: &Path,
        opts: &GeojsonImportOptions,
    ) -> Result<AdminRegionImportReport, CatalogError> {
        let pg = self.postgis.as_ref().ok_or_else(|| {
            CatalogError::InvalidInput("当前未连接 PostGIS 数据库，无法导入 GeoJSON".into())
        })?;
        pg.import_from_geojson(geojson_path, opts).await
    }
}

impl PostgisAdmin {
    async fn refresh_stats(&self) -> Result<u64, CatalogError> {
        let row = sqlx::query(
            "SELECT COUNT(*)::bigint, COALESCE(MAX(revision), 'postgis-v1') FROM cc_admin_regions",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("统计 cc_admin_regions 失败: {e}")))?;

        let cnt: i64 = row.get(0);
        let rev: String = row.get(1);
        let ucnt = cnt.max(0) as u64;
        self.row_count.store(ucnt, Ordering::Relaxed);
        if let Ok(mut guard) = self.revision.write() {
            *guard = rev;
        }
        Ok(ucnt)
    }

    fn current_revision(&self) -> String {
        self.revision
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "postgis-v1".to_string())
    }

    async fn fetch_stats(&self) -> Result<AdminRegionStatsResponse, CatalogError> {
        let summary_row = sqlx::query(
            "SELECT
                COUNT(*)::bigint AS total_cnt,
                COUNT(*) FILTER (WHERE has_boundary)::bigint AS boundary_cnt,
                COALESCE(MAX(revision), 'postgis-v1') AS rev,
                (SELECT COUNT(*)::bigint FROM cc_admin_region_subdivided) AS tile_cnt
             FROM cc_admin_regions",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询 cc_admin_regions 统计失败: {e}")))?;

        let total_cnt: i64 = summary_row.get(0);
        let boundary_cnt: i64 = summary_row.get(1);
        let rev: String = summary_row.get(2);
        let tile_cnt: i64 = summary_row.get(3);

        let level_rows = sqlx::query(
            "SELECT
                admin_level::bigint,
                COUNT(*)::bigint AS total_cnt,
                COUNT(*) FILTER (WHERE has_boundary)::bigint AS boundary_cnt
             FROM cc_admin_regions
             GROUP BY admin_level
             ORDER BY admin_level ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("按层级统计 cc_admin_regions 失败: {e}")))?;

        let levels = level_rows
            .into_iter()
            .map(|r| {
                let lv: i64 = r.get(0);
                AdminRegionLevelCount {
                    admin_level: lv,
                    level_label: admin_level_label(lv).into(),
                    total_count: r.get(1),
                    boundary_count: r.get(2),
                }
            })
            .collect();

        Ok(AdminRegionStatsResponse {
            available: total_cnt > 0,
            active_source: if total_cnt > 0 { Some("postgis") } else { None },
            postgis_total_count: total_cnt,
            postgis_boundary_count: boundary_cnt,
            postgis_subdivided_tiles: tile_cnt,
            revision: rev,
            levels,
        })
    }

    async fn fetch_bbox(&self, id: i64) -> Result<Option<[f64; 4]>, CatalogError> {
        let row = sqlx::query(
            "SELECT min_lon, min_lat, max_lon, max_lat FROM cc_admin_regions WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取 cc_admin_regions 包络框失败: {e}")))?;

        Ok(row.map(|r| {
            normalize_bbox(
                [r.get(0), r.get(1), r.get(2), r.get(3)],
                [(r.get::<f64, _>(0) + r.get::<f64, _>(2)) * 0.5, (r.get::<f64, _>(1) + r.get::<f64, _>(3)) * 0.5],
            )
        }))
    }

    async fn search_regions(
        &self,
        query: &str,
        level: Option<i64>,
        limit: u32,
    ) -> Result<AdminRegionSearchResponse, CatalogError> {
        let tokens: Vec<&str> = query
            .split(|c: char| c.is_whitespace() || c == '·' || c == '/' || c == '-')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        let primary_term = tokens.last().copied().unwrap_or(query);
        let parent_filters = if tokens.len() > 1 {
            &tokens[..tokens.len() - 1]
        } else {
            &[][..]
        };

        let query_grams = build_query_grams_for_tokens(if tokens.is_empty() {
            std::slice::from_ref(&query)
        } else {
            &tokens
        });

        let mut regions = Vec::with_capacity(limit as usize);
        let has_ascii_alpha_token = tokens
            .iter()
            .any(|t| t.is_ascii() && t.chars().any(|c| c.is_ascii_alphabetic()) && t.len() >= 2);
        if has_ascii_alpha_token {
            if let Some(lv) = level {
                let tier = self
                    .query_pinyin_tier(
                        primary_term,
                        parent_filters,
                        TierLevelFilter::Exact(lv as i16),
                        limit as i64,
                    )
                    .await?;
                regions.extend(tier);
            } else {
                let tier1 = self
                    .query_pinyin_tier(
                        primary_term,
                        parent_filters,
                        TierLevelFilter::UpToTownship,
                        limit as i64,
                    )
                    .await?;
                regions.extend(tier1);
                if regions.len() < limit as usize {
                    let rem = (limit as usize - regions.len()) as i64;
                    let tier2 = self
                        .query_pinyin_tier(
                            primary_term,
                            parent_filters,
                            TierLevelFilter::VillageAndBelow,
                            rem,
                        )
                        .await?;
                    regions.extend(tier2);
                }
            }
        }

        if regions.len() < limit as usize {
            let remaining = (limit as usize - regions.len()) as i64;
            let mut sql_hits = Vec::new();
            if let Some(lv) = level {
                let tier = self
                    .query_tier(
                        primary_term,
                        parent_filters,
                        &query_grams,
                        TierLevelFilter::Exact(lv as i16),
                        remaining,
                    )
                    .await?;
                sql_hits.extend(tier);
            } else {
                // 第一阶：优先检索 国(2)/省(4)/市(5)/县(6)/乡镇(8)，利用 GIN + 层级裁剪避免单字高频词扫描 49 万村社记录
                let tier1 = self
                    .query_tier(
                        primary_term,
                        parent_filters,
                        &query_grams,
                        TierLevelFilter::UpToTownship,
                        remaining,
                    )
                    .await?;
                sql_hits.extend(tier1);

                if regions.len() + sql_hits.len() < limit as usize {
                    let rem2 = (limit as usize - regions.len() - sql_hits.len()) as i64;
                    let tier2 = self
                        .query_tier(
                            primary_term,
                            parent_filters,
                            &query_grams,
                            TierLevelFilter::VillageAndBelow,
                            rem2,
                        )
                        .await?;
                    sql_hits.extend(tier2);
                }
            }
            for item in sql_hits {
                if !regions.iter().any(|r| r.id == item.id) {
                    regions.push(item);
                    if regions.len() >= limit as usize {
                        break;
                    }
                }
            }
        }

        Ok(AdminRegionSearchResponse {
            available: true,
            source: "postgis",
            revision: self.current_revision(),
            regions,
        })
    }

    /// 一次性分批回填存量 `cc_admin_regions` 缺失的拼音首字母与全拼列（优先省/市/县/乡镇，再村社）。
    async fn backfill_missing_pinyin(&self) -> Result<(), CatalogError> {
        let missing: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM cc_admin_regions WHERE pinyin_initials = '' AND name <> ''",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("检查 cc_admin_regions 拼音缺口失败: {e}")))?;

        if missing <= 0 {
            return Ok(());
        }
        tracing::info!(
            missing_rows = missing,
            "开始后台回填 cc_admin_regions 中文拼音首字母与全拼固化列..."
        );

        let mut updated_total: usize = 0;
        loop {
            let rows = sqlx::query(
                "SELECT id, COALESCE(NULLIF(name_zh, ''), name) AS disp_name, display_name
                 FROM cc_admin_regions
                 WHERE pinyin_initials = '' AND name <> ''
                 ORDER BY admin_level ASC, id ASC
                 LIMIT 3000",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("拉取待回填拼音区划记录失败: {e}")))?;

            if rows.is_empty() {
                break;
            }

            let mut batch: Vec<(i64, String, String, String, String)> = Vec::with_capacity(rows.len());
            for r in rows {
                let id: i64 = r.get(0);
                let disp_name: String = r.get(1);
                let display_name: String = r.get(2);
                let (pi, psi, pf, dp) = compute_region_pinyin_fields(&disp_name, &display_name);
                // 避免纯标点/非字母名称死循环重复命中 WHERE pinyin_initials = ''
                let safe_pi = if pi.is_empty() { "-".to_string() } else { pi };
                batch.push((id, safe_pi, psi, pf, dp));
            }

            let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                "UPDATE cc_admin_regions AS r SET
                    pinyin_initials = v.pi,
                    pinyin_short_initials = v.psi,
                    pinyin_full = v.pf,
                    display_pinyin = v.dp
                 FROM (",
            );
            qb.push_values(&batch, |mut b, (id, pi, psi, pf, dp)| {
                b.push_bind(*id)
                    .push_bind(pi)
                    .push_bind(psi)
                    .push_bind(pf)
                    .push_bind(dp);
            });
            qb.push(") AS v(id, pi, psi, pf, dp) WHERE r.id = v.id");

            qb.build()
                .execute(&self.pool)
                .await
                .map_err(|e| CatalogError::Internal(format!("批量回填拼音固化列失败: {e}")))?;

            updated_total += batch.len();
            if updated_total % 30_000 == 0 {
                tracing::info!(
                    updated_total,
                    missing,
                    "cc_admin_regions 拼音列回填进度..."
                );
            }
        }

        tracing::info!(
            updated_total,
            "cc_admin_regions 拼音首字母与全拼固化列回填完成"
        );
        Ok(())
    }

    async fn query_pinyin_tier(
        &self,
        primary_term: &str,
        parent_filters: &[&str],
        tier_filter: TierLevelFilter,
        limit: i64,
    ) -> Result<Vec<AdminRegionSummary>, CatalogError> {
        let term = primary_term.trim().to_ascii_lowercase();
        if term.is_empty() {
            return Ok(Vec::new());
        }
        let escaped = escape_like(&term);
        let prefix_pat = format!("{escaped}%");
        let like_pat = format!("%{escaped}%");
        let term_is_ascii = term.is_ascii();

        let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
            "SELECT
                id,
                source_id,
                COALESCE(NULLIF(name_zh, ''), name) AS disp_name,
                admin_level::bigint,
                adcode,
                parent_label,
                display_name,
                center_lon,
                center_lat,
                min_lon,
                min_lat,
                max_lon,
                max_lat,
                has_boundary,
                revision
             FROM cc_admin_regions
             WHERE ",
        );

        match tier_filter {
            TierLevelFilter::Exact(lv) => {
                qb.push("admin_level = ");
                qb.push_bind(lv);
            }
            TierLevelFilter::UpToTownship => {
                qb.push("admin_level <= 8");
            }
            TierLevelFilter::VillageAndBelow => {
                qb.push("admin_level > 8");
            }
        }

        if term_is_ascii {
            qb.push(" AND (pinyin_initials LIKE ");
            qb.push_bind(prefix_pat.clone());
            qb.push(" ESCAPE '\\' OR pinyin_short_initials LIKE ");
            qb.push_bind(prefix_pat.clone());
            qb.push(" ESCAPE '\\' OR pinyin_full LIKE ");
            qb.push_bind(prefix_pat.clone());
            qb.push(" ESCAPE '\\')");
        } else {
            qb.push(" AND (name ILIKE ");
            qb.push_bind(like_pat.clone());
            qb.push(" ESCAPE '\\' OR COALESCE(name_zh, '') ILIKE ");
            qb.push_bind(like_pat);
            qb.push(" ESCAPE '\\')");
        }

        for pf in parent_filters {
            let pf_lo = pf.trim().to_lowercase();
            if pf_lo.is_empty() {
                continue;
            }
            let pf_like = format!("%{}%", escape_like(&pf_lo));
            if pf_lo.is_ascii() {
                qb.push(" AND (display_pinyin LIKE ");
                qb.push_bind(pf_like.clone());
                qb.push(" ESCAPE '\\' OR COALESCE(adcode, '') ILIKE ");
                qb.push_bind(pf_like);
                qb.push(" ESCAPE '\\')");
            } else {
                qb.push(" AND (display_name ILIKE ");
                qb.push_bind(pf_like.clone());
                qb.push(" ESCAPE '\\' OR COALESCE(adcode, '') ILIKE ");
                qb.push_bind(pf_like);
                qb.push(" ESCAPE '\\')");
            }
        }

        qb.push(" ORDER BY CASE WHEN ");
        if term_is_ascii {
            qb.push("pinyin_initials = ");
            qb.push_bind(term.clone());
            qb.push(" OR pinyin_short_initials = ");
            qb.push_bind(term.clone());
            qb.push(" OR pinyin_full = ");
            qb.push_bind(term);
            qb.push(" THEN 0 WHEN pinyin_initials LIKE ");
            qb.push_bind(prefix_pat.clone());
            qb.push(" ESCAPE '\\' OR pinyin_short_initials LIKE ");
            qb.push_bind(prefix_pat);
            qb.push(" ESCAPE '\\' THEN 1 ELSE 2 END ASC, ");
        } else {
            qb.push("COALESCE(NULLIF(name_zh, ''), name) = ");
            qb.push_bind(primary_term.to_string());
            qb.push(" THEN 0 ELSE 1 END ASC, ");
        }
        qb.push(
            "admin_level ASC,
             has_boundary DESC,
             CHAR_LENGTH(COALESCE(NULLIF(name_zh, ''), name)) ASC,
             adcode ASC NULLS LAST,
             id ASC
             LIMIT ",
        );
        qb.push_bind(limit);

        let rows = qb
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("拼音检索 cc_admin_regions 失败: {e}")))?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let id: i64 = r.get(0);
            let region_id: String = r.get(1);
            let name: String = r.get(2);
            let admin_level: i64 = r.get(3);
            let adcode: Option<String> = r.get(4);
            let parent_label: Option<String> = r.get(5);
            let display_name: String = r.get(6);
            let center_lon: f64 = r.get(7);
            let center_lat: f64 = r.get(8);
            let min_lon: f64 = r.get(9);
            let min_lat: f64 = r.get(10);
            let max_lon: f64 = r.get(11);
            let max_lat: f64 = r.get(12);
            let has_boundary: bool = r.get(13);
            let revision: String = r.get(14);

            out.push(AdminRegionSummary {
                id,
                region_id,
                name,
                admin_level,
                level_label: admin_level_label(admin_level).into(),
                adcode,
                parent_label,
                display_name,
                bbox: normalize_bbox([min_lon, min_lat, max_lon, max_lat], [center_lon, center_lat]),
                center: [center_lon, center_lat],
                has_boundary,
                revision,
            });
        }
        Ok(out)
    }

    async fn query_tier(
        &self,
        primary_term: &str,
        parent_filters: &[&str],
        query_grams: &[String],
        tier_filter: TierLevelFilter,
        limit: i64,
    ) -> Result<Vec<AdminRegionSummary>, CatalogError> {
        let escaped = escape_like(primary_term);
        let like_pattern = format!("%{escaped}%");
        let prefix_pattern = format!("{escaped}%");
        let slash_exact = format!("%/{escaped}");

        let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
            "SELECT
                id,
                source_id,
                COALESCE(NULLIF(name_zh, ''), name) AS disp_name,
                admin_level::bigint,
                adcode,
                parent_label,
                display_name,
                center_lon,
                center_lat,
                min_lon,
                min_lat,
                max_lon,
                max_lat,
                has_boundary,
                revision
             FROM cc_admin_regions
             WHERE ",
        );

        match tier_filter {
            TierLevelFilter::Exact(lv) => {
                qb.push("admin_level = ");
                qb.push_bind(lv);
            }
            TierLevelFilter::UpToTownship => {
                qb.push("admin_level <= 8");
            }
            TierLevelFilter::VillageAndBelow => {
                qb.push("admin_level > 8");
            }
        }

        if !query_grams.is_empty() {
            qb.push(" AND search_grams @> ");
            qb.push_bind(query_grams.to_vec());
        } else if primary_term.chars().count() >= 3 {
            // 英文 / 拼音 / source_id 走 idx_cc_admin_regions_search_trgm 倒排加速
            qb.push(" AND search_text ILIKE ");
            qb.push_bind(like_pattern.clone());
            qb.push(" ESCAPE '\\'");
        }

        qb.push(" AND (name ILIKE ");
        qb.push_bind(like_pattern.clone());
        qb.push(" ESCAPE '\\' OR COALESCE(name_zh, '') ILIKE ");
        qb.push_bind(like_pattern.clone());
        qb.push(" ESCAPE '\\' OR COALESCE(name_en, '') ILIKE ");
        qb.push_bind(like_pattern.clone());
        qb.push(" ESCAPE '\\' OR COALESCE(adcode, '') ILIKE ");
        qb.push_bind(like_pattern.clone());
        qb.push(" ESCAPE '\\' OR source_id ILIKE ");
        qb.push_bind(like_pattern);
        qb.push(" ESCAPE '\\')");

        for pf in parent_filters {
            let pf_like = format!("%{}%", escape_like(pf));
            qb.push(" AND (display_name ILIKE ");
            qb.push_bind(pf_like.clone());
            qb.push(" ESCAPE '\\' OR COALESCE(adcode, '') ILIKE ");
            qb.push_bind(pf_like);
            qb.push(" ESCAPE '\\')");
        }

        qb.push(
            " ORDER BY
                admin_level ASC,
                CASE
                  WHEN COALESCE(NULLIF(name_zh, ''), name) = ",
        );
        qb.push_bind(primary_term.to_string());
        qb.push(" OR COALESCE(adcode, '') = ");
        qb.push_bind(primary_term.to_string());
        qb.push(" THEN 0 WHEN source_id ILIKE ");
        qb.push_bind(slash_exact);
        qb.push(" ESCAPE '\\' THEN 0 WHEN COALESCE(NULLIF(name_zh, ''), name) ILIKE ");
        qb.push_bind(prefix_pattern);
        qb.push(
            " ESCAPE '\\' THEN 1
                  ELSE 2
                END ASC,
                has_boundary DESC,
                CHAR_LENGTH(COALESCE(NULLIF(name_zh, ''), name)) ASC,
                adcode ASC NULLS LAST,
                source_id ASC,
                id ASC
              LIMIT ",
        );
        qb.push_bind(limit);

        let rows = qb
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("查询 PostGIS cc_admin_regions 失败: {e}")))?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let id: i64 = r.get(0);
            let region_id: String = r.get(1);
            let name: String = r.get(2);
            let admin_level: i64 = r.get(3);
            let adcode: Option<String> = r.get(4);
            let parent_label: Option<String> = r.get(5);
            let display_name: String = r.get(6);
            let center_lon: f64 = r.get(7);
            let center_lat: f64 = r.get(8);
            let min_lon: f64 = r.get(9);
            let min_lat: f64 = r.get(10);
            let max_lon: f64 = r.get(11);
            let max_lat: f64 = r.get(12);
            let has_boundary: bool = r.get(13);
            let revision: String = r.get(14);

            out.push(AdminRegionSummary {
                id,
                region_id,
                name,
                admin_level,
                level_label: admin_level_label(admin_level).into(),
                adcode,
                parent_label,
                display_name,
                bbox: normalize_bbox([min_lon, min_lat, max_lon, max_lat], [center_lon, center_lat]),
                center: [center_lon, center_lat],
                has_boundary,
                revision,
            });
        }
        Ok(out)
    }

    async fn locate_by_point(
        &self,
        lon: f64,
        lat: f64,
        prefer_level: i64,
    ) -> Result<Option<AdminRegionBoundaryResponse>, CatalogError> {
        // 优先走 ST_Subdivide GiST 索引表精准匹配指定层级（默认 6 = 县级）
        let mut try_levels = vec![prefer_level];
        for fallback in [6_i64, 5, 4] {
            if !try_levels.contains(&fallback) {
                try_levels.push(fallback);
            }
        }

        for lv in try_levels {
            let hit_sub: Option<(i64,)> = sqlx::query_as(
                "SELECT s.region_id
                 FROM cc_admin_region_subdivided s
                 WHERE s.admin_level = $3
                   AND ST_Covers(s.geom, ST_SetSRID(ST_MakePoint($1, $2), 4326))
                 LIMIT 1",
            )
            .bind(lon)
            .bind(lat)
            .bind(lv as i16)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("空间反查 cc_admin_region_subdivided 失败: {e}")))?;

            if let Some((rid,)) = hit_sub {
                return self.fetch_boundary(rid).await.map(Some);
            }

            let hit_direct: Option<(i64,)> = sqlx::query_as(
                "SELECT id
                 FROM cc_admin_regions
                 WHERE admin_level = $3
                   AND geom IS NOT NULL
                   AND ST_Covers(geom, ST_SetSRID(ST_MakePoint($1, $2), 4326))
                 LIMIT 1",
            )
            .bind(lon)
            .bind(lat)
            .bind(lv as i16)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("空间反查 cc_admin_regions 失败: {e}")))?;

            if let Some((rid,)) = hit_direct {
                return self.fetch_boundary(rid).await.map(Some);
            }
        }

        Ok(None)
    }

    async fn fetch_boundary(&self, id: i64) -> Result<AdminRegionBoundaryResponse, CatalogError> {
        let row = sqlx::query(
            "SELECT
                source_id,
                COALESCE(NULLIF(name_zh, ''), name) AS disp_name,
                admin_level::bigint,
                adcode,
                parent_label,
                display_name,
                min_lon,
                min_lat,
                max_lon,
                max_lat,
                area_km2,
                revision,
                CASE WHEN geom IS NOT NULL THEN ST_AsGeoJSON(geom) ELSE NULL END AS geom_json
             FROM cc_admin_regions
             WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取 PostGIS 行政区划边界失败: {e}")))?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到行政区划记录 id={id}")))?;

        let region_id: String = row.get(0);
        let name: String = row.get(1);
        let admin_level: i64 = row.get(2);
        let adcode: Option<String> = row.get(3);
        let parent_label: Option<String> = row.get(4);
        let display_name: String = row.get(5);
        let min_lon: f64 = row.get(6);
        let min_lat: f64 = row.get(7);
        let max_lon: f64 = row.get(8);
        let max_lat: f64 = row.get(9);
        let area_km2: f64 = row.get(10);
        let revision: String = row.get(11);
        let geom_raw: Option<String> = row.get(12);

        let raw_json_str = geom_raw.ok_or_else(|| {
            CatalogError::NotFound(format!("该行政区划（{name}）暂无矢量多边形边界"))
        })?;
        let geometry: Value = serde_json::from_str(&raw_json_str)
            .map_err(|e| CatalogError::Internal(format!("解析 PostGIS 行政区划 GeoJSON 失败: {e}")))?;

        Ok(AdminRegionBoundaryResponse {
            id,
            region_id,
            name,
            admin_level,
            level_label: admin_level_label(admin_level).into(),
            adcode,
            parent_label,
            display_name,
            bbox: [min_lon, min_lat, max_lon, max_lat],
            geometry,
            area_km2,
            revision,
            source: "postgis",
        })
    }

    async fn load_existing_adcode_names(&self) -> HashMap<String, String> {
        let rows = sqlx::query(
            "SELECT adcode, COALESCE(NULLIF(name_zh, ''), name)
             FROM cc_admin_regions
             WHERE admin_level IN (4, 5) AND adcode IS NOT NULL",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap_or_default();

        let mut map = HashMap::with_capacity(rows.len());
        for r in rows {
            if let Some(code) = r.get::<Option<String>, _>(0) {
                map.insert(code, r.get(1));
            }
        }
        map
    }

    async fn truncate_all(&self) -> Result<(), CatalogError> {
        sqlx::query("TRUNCATE TABLE cc_admin_region_subdivided, cc_admin_regions RESTART IDENTITY CASCADE")
            .execute(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("清空 cc_admin_regions 失败: {e}")))?;
        self.row_count.store(0, Ordering::Relaxed);
        Ok(())
    }

    async fn flush_meta_batch(&self, rows: &[PreparedRegionRow]) -> Result<(), CatalogError> {
        if rows.is_empty() {
            return Ok(());
        }
        let has_explicit_id = rows.iter().all(|r| r.id.is_some());
        let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(if has_explicit_id {
            "INSERT INTO cc_admin_regions (
                id, source_id, admin_level, adcode, name, name_zh, name_en,
                parent_label, display_name, center_lon, center_lat,
                min_lon, min_lat, max_lon, max_lat,
                has_boundary, area_km2, geom, search_grams, search_text,
                pinyin_initials, pinyin_short_initials, pinyin_full, display_pinyin,
                revision, updated_at
             ) "
        } else {
            "INSERT INTO cc_admin_regions (
                source_id, admin_level, adcode, name, name_zh, name_en,
                parent_label, display_name, center_lon, center_lat,
                min_lon, min_lat, max_lon, max_lat,
                has_boundary, area_km2, geom, search_grams, search_text,
                pinyin_initials, pinyin_short_initials, pinyin_full, display_pinyin,
                revision, updated_at
             ) "
        });

        qb.push_values(rows, |mut b, r| {
            if has_explicit_id {
                b.push_bind(r.id.unwrap_or(0));
            }
            b.push_bind(&r.source_id)
                .push_bind(r.admin_level)
                .push_bind(&r.adcode)
                .push_bind(&r.name)
                .push_bind(&r.name_zh)
                .push_bind(&r.name_en)
                .push_bind(&r.parent_label)
                .push_bind(&r.display_name)
                .push_bind(r.center_lon)
                .push_bind(r.center_lat)
                .push_bind(r.min_lon)
                .push_bind(r.min_lat)
                .push_bind(r.max_lon)
                .push_bind(r.max_lat)
                .push_bind(false)
                .push_bind(0.0_f64)
                .push("NULL::geometry(MultiPolygon, 4326)")
                .push_bind(&r.search_grams)
                .push_bind(&r.search_text)
                .push_bind(&r.pinyin_initials)
                .push_bind(&r.pinyin_short_initials)
                .push_bind(&r.pinyin_full)
                .push_bind(&r.display_pinyin)
                .push_bind(&r.revision)
                .push("NOW()");
        });

        qb.push(
            " ON CONFLICT (source_id) DO UPDATE SET
                admin_level = EXCLUDED.admin_level,
                adcode = EXCLUDED.adcode,
                name = EXCLUDED.name,
                name_zh = EXCLUDED.name_zh,
                name_en = EXCLUDED.name_en,
                parent_label = EXCLUDED.parent_label,
                display_name = EXCLUDED.display_name,
                center_lon = EXCLUDED.center_lon,
                center_lat = EXCLUDED.center_lat,
                min_lon = EXCLUDED.min_lon,
                min_lat = EXCLUDED.min_lat,
                max_lon = EXCLUDED.max_lon,
                max_lat = EXCLUDED.max_lat,
                search_grams = EXCLUDED.search_grams,
                search_text = EXCLUDED.search_text,
                pinyin_initials = EXCLUDED.pinyin_initials,
                pinyin_short_initials = EXCLUDED.pinyin_short_initials,
                pinyin_full = EXCLUDED.pinyin_full,
                display_pinyin = EXCLUDED.display_pinyin,
                revision = EXCLUDED.revision,
                updated_at = NOW()",
        );

        qb.build()
            .execute(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("批量写入无边界行政区划失败: {e}")))?;
        Ok(())
    }

    async fn flush_geom_batch(&self, rows: &[PreparedRegionRow]) -> Result<(), CatalogError> {
        if rows.is_empty() {
            return Ok(());
        }
        let has_explicit_id = rows.iter().all(|r| r.id.is_some());
        let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(if has_explicit_id {
            "INSERT INTO cc_admin_regions (
                id, source_id, admin_level, adcode, name, name_zh, name_en,
                parent_label, display_name, center_lon, center_lat,
                min_lon, min_lat, max_lon, max_lat,
                has_boundary, area_km2, geom, search_grams, search_text,
                pinyin_initials, pinyin_short_initials, pinyin_full, display_pinyin,
                revision, updated_at
             ) "
        } else {
            "INSERT INTO cc_admin_regions (
                source_id, admin_level, adcode, name, name_zh, name_en,
                parent_label, display_name, center_lon, center_lat,
                min_lon, min_lat, max_lon, max_lat,
                has_boundary, area_km2, geom, search_grams, search_text,
                pinyin_initials, pinyin_short_initials, pinyin_full, display_pinyin,
                revision, updated_at
             ) "
        });

        qb.push_values(rows, |mut b, r| {
            if has_explicit_id {
                b.push_bind(r.id.unwrap_or(0));
            }
            b.push_bind(&r.source_id)
                .push_bind(r.admin_level)
                .push_bind(&r.adcode)
                .push_bind(&r.name)
                .push_bind(&r.name_zh)
                .push_bind(&r.name_en)
                .push_bind(&r.parent_label)
                .push_bind(&r.display_name)
                .push_bind(r.center_lon)
                .push_bind(r.center_lat)
                .push_bind(r.min_lon)
                .push_bind(r.min_lat)
                .push_bind(r.max_lon)
                .push_bind(r.max_lat)
                .push_bind(true)
                .push_bind(r.area_km2);
            b.push("ST_Multi(ST_CollectionExtract(ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON(");
            b.push_bind_unseparated(r.norm_geojson_str.as_deref().unwrap_or(""));
            b.push_unseparated("), 4326)), 3))");
            b.push_bind(&r.search_grams)
                .push_bind(&r.search_text)
                .push_bind(&r.pinyin_initials)
                .push_bind(&r.pinyin_short_initials)
                .push_bind(&r.pinyin_full)
                .push_bind(&r.display_pinyin)
                .push_bind(&r.revision)
                .push("NOW()");
        });

        qb.push(
            " ON CONFLICT (source_id) DO UPDATE SET
                admin_level = EXCLUDED.admin_level,
                adcode = EXCLUDED.adcode,
                name = EXCLUDED.name,
                name_zh = EXCLUDED.name_zh,
                name_en = EXCLUDED.name_en,
                parent_label = EXCLUDED.parent_label,
                display_name = EXCLUDED.display_name,
                center_lon = EXCLUDED.center_lon,
                center_lat = EXCLUDED.center_lat,
                min_lon = EXCLUDED.min_lon,
                min_lat = EXCLUDED.min_lat,
                max_lon = EXCLUDED.max_lon,
                max_lat = EXCLUDED.max_lat,
                has_boundary = TRUE,
                area_km2 = EXCLUDED.area_km2,
                geom = EXCLUDED.geom,
                search_grams = EXCLUDED.search_grams,
                search_text = EXCLUDED.search_text,
                pinyin_initials = EXCLUDED.pinyin_initials,
                pinyin_short_initials = EXCLUDED.pinyin_short_initials,
                pinyin_full = EXCLUDED.pinyin_full,
                display_pinyin = EXCLUDED.display_pinyin,
                revision = EXCLUDED.revision,
                updated_at = NOW()",
        );

        qb.build()
            .execute(&self.pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("批量写入带矢量边界行政区划失败: {e}")))?;
        Ok(())
    }

    async fn sync_identity_and_geography_areas(&self) -> Result<(), CatalogError> {
        sqlx::query(
            "SELECT setval(
                pg_get_serial_sequence('cc_admin_regions', 'id'),
                GREATEST((SELECT COALESCE(MAX(id), 1) FROM cc_admin_regions), 1),
                true
             )",
        )
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("校准 cc_admin_regions 自增序列失败: {e}")))?;

        // 统一使用 PostGIS ::geography 椭球面积校准 area_km2（AGENTS.md §2.3）
        sqlx::query(
            "UPDATE cc_admin_regions
             SET area_km2 = ROUND((ST_Area(geom::geography) / 1e6)::numeric, 4)::float8
             WHERE geom IS NOT NULL AND (area_km2 <= 0.0 OR has_boundary = TRUE)",
        )
        .execute(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("重算 cc_admin_regions 椭球面积失败: {e}")))?;

        Ok(())
    }

    async fn rebuild_subdivided(&self) -> Result<i64, CatalogError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CatalogError::Internal(format!("开启切分索引重建事务失败: {e}")))?;

        sqlx::query("TRUNCATE TABLE cc_admin_region_subdivided")
            .execute(&mut *tx)
            .await
            .map_err(|e| CatalogError::Internal(format!("清空 cc_admin_region_subdivided 失败: {e}")))?;

        let res = sqlx::query(
            "INSERT INTO cc_admin_region_subdivided (region_id, admin_level, geom)
             SELECT
                 r.id,
                 r.admin_level,
                 d.geom::geometry(Polygon, 4326)
             FROM cc_admin_regions r
             CROSS JOIN LATERAL ST_Subdivide(r.geom, 256) AS sub(g)
             CROSS JOIN LATERAL ST_Dump(
                 ST_CollectionExtract(ST_MakeValid(sub.g), 3)
             ) AS d
             WHERE r.geom IS NOT NULL
               AND NOT ST_IsEmpty(r.geom)
               AND GeometryType(d.geom) = 'POLYGON'",
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            CatalogError::Internal(format!("生成 ST_Subdivide 空间切分网格失败: {e}"))
        })?;

        tx.commit()
            .await
            .map_err(|e| CatalogError::Internal(format!("提交切分索引重建事务失败: {e}")))?;

        let _ = sqlx::query("ANALYZE cc_admin_regions").execute(&self.pool).await;
        let _ = sqlx::query("ANALYZE cc_admin_region_subdivided")
            .execute(&self.pool)
            .await;

        Ok(res.rows_affected() as i64)
    }

    async fn import_batch(
        &self,
        items: &[AdminRegionImportItem],
        revision: Option<&str>,
        truncate_first: bool,
        rebuild_subdivided: bool,
    ) -> Result<AdminRegionImportReport, CatalogError> {
        if truncate_first {
            self.truncate_all().await?;
        }
        let rev = revision
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("postgis-v1")
            .to_string();

        let mut adcode_names = self.load_existing_adcode_names().await;
        for item in items {
            if (item.admin_level == 4 || item.admin_level == 5)
                && let Some(code) = item
                    .adcode
                    .clone()
                    .or_else(|| extract_adcode(&item.source_id))
            {
                let disp = item
                    .name_zh
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&item.name)
                    .trim()
                    .to_string();
                if !disp.is_empty() {
                    adcode_names.insert(code, disp);
                }
            }
        }

        let mut meta_buf = Vec::with_capacity(1000);
        let mut geom_buf = Vec::with_capacity(150);
        let mut upserted_rows = 0usize;
        let mut boundary_rows = 0usize;

        for item in items {
            let Some(prepared) = prepare_import_row(item, &rev, &adcode_names)? else {
                continue;
            };
            upserted_rows += 1;
            if prepared.norm_geojson_str.is_some() {
                boundary_rows += 1;
                geom_buf.push(prepared);
                if geom_buf.len() >= 150 {
                    self.flush_geom_batch(&geom_buf).await?;
                    geom_buf.clear();
                }
            } else {
                meta_buf.push(prepared);
                if meta_buf.len() >= 1000 {
                    self.flush_meta_batch(&meta_buf).await?;
                    meta_buf.clear();
                }
            }
        }
        self.flush_meta_batch(&meta_buf).await?;
        self.flush_geom_batch(&geom_buf).await?;
        self.sync_identity_and_geography_areas().await?;

        let subdivided_tiles = if rebuild_subdivided {
            self.rebuild_subdivided().await?
        } else {
            let r = sqlx::query("SELECT COUNT(*)::bigint FROM cc_admin_region_subdivided")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| CatalogError::Internal(format!("统计切分网格失败: {e}")))?;
            r.get(0)
        };
        let _ = self.refresh_stats().await;

        Ok(AdminRegionImportReport {
            upserted_rows,
            boundary_rows,
            subdivided_tiles,
            revision: rev,
        })
    }

    async fn import_from_sqlite(
        &self,
        sqlite_path: &Path,
        truncate_first: bool,
    ) -> Result<AdminRegionImportReport, CatalogError> {
        if !sqlite_path.is_file() {
            return Err(CatalogError::NotFound(format!(
                "未找到指定的 admin.sqlite 文件: {}",
                sqlite_path.display()
            )));
        }

        let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", sqlite_path.display()))
            .map_err(|e| CatalogError::Internal(format!("解析 admin.sqlite 路径失败: {e}")))?
            .read_only(true);
        let sqlite_pool = SqlitePoolOptions::new()
            .max_connections(2)
            .connect_with(opts)
            .await
            .map_err(|e| CatalogError::Internal(format!("连接 admin.sqlite 失败: {e}")))?;

        let meta_rows = sqlx::query("SELECT key, value FROM metadata ORDER BY key")
            .fetch_all(&sqlite_pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("读取 admin.sqlite metadata 失败: {e}")))?;

        let mut hasher = Sha256::new();
        let mut schema_ok = false;
        for row in meta_rows {
            let k: String = row.get(0);
            let v: String = row.get(1);
            if k == "schema_version" && v == "1" {
                schema_ok = true;
            }
            hasher.update(k.as_bytes());
            hasher.update(b"=");
            hasher.update(v.as_bytes());
            hasher.update(b"\n");
        }
        if !schema_ok {
            return Err(CatalogError::InvalidInput(
                "admin.sqlite schema_version 不兼容（期望 1）".into(),
            ));
        }
        let revision = format!("pg-{}", &format!("{:x}", hasher.finalize())[..16]);

        let parent_rows = sqlx::query(
            "SELECT source_id, COALESCE(NULLIF(name_zh,''), name) AS disp
             FROM admin_units
             WHERE level IN (4, 5) AND source_id LIKE 'geocode-mirror/%'",
        )
        .fetch_all(&sqlite_pool)
        .await
        .unwrap_or_default();

        let mut adcode_names = self.load_existing_adcode_names().await;
        for r in parent_rows {
            let sid: String = r.get(0);
            let disp: String = r.get(1);
            if let Some(code) = extract_adcode(&sid) {
                adcode_names.insert(code, disp);
            }
        }

        if truncate_first {
            self.truncate_all().await?;
        }

        let mut last_id = 0_i64;
        let mut meta_buf = Vec::with_capacity(1000);
        let mut geom_buf = Vec::with_capacity(150);
        let mut upserted_rows = 0usize;
        let mut boundary_rows = 0usize;

        loop {
            let chunk = sqlx::query(
                "SELECT
                    id, source_id, level, name, name_zh, name_en,
                    longitude, latitude, min_lon, min_lat, max_lon, max_lat, geometry_json
                 FROM admin_units
                 WHERE id > ?1 AND name <> '' AND source_id NOT LIKE 'overlay/%'
                 ORDER BY id ASC
                 LIMIT 1500",
            )
            .bind(last_id)
            .fetch_all(&sqlite_pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("流式读取 admin.sqlite 失败: {e}")))?;

            if chunk.is_empty() {
                break;
            }

            for r in chunk {
                let id: i64 = r.get(0);
                last_id = id;
                let source_id: String = r.get(1);
                let admin_level: i64 = r.get(2);
                let name: String = r.get(3);
                let name_zh: Option<String> = r.get(4);
                let name_en: Option<String> = r.get(5);
                let lon: f64 = r.get(6);
                let lat: f64 = r.get(7);
                let min_lon: f64 = r.get(8);
                let min_lat: f64 = r.get(9);
                let max_lon: f64 = r.get(10);
                let max_lat: f64 = r.get(11);
                let geom_str: Option<String> = r.get(12);

                let geom_val = match geom_str {
                    Some(ref s) if !s.trim().is_empty() => match serde_json::from_str::<Value>(s) {
                        Ok(v) => Some(v),
                        Err(err) => {
                            tracing::warn!(id, source_id = %source_id, error = %err, "跳过无效的行政区划 GeoJSON");
                            None
                        }
                    },
                    _ => None,
                };

                let item = AdminRegionImportItem {
                    id: Some(id),
                    source_id,
                    admin_level,
                    adcode: None,
                    name,
                    name_zh,
                    name_en,
                    parent_label: None,
                    center: Some([lon, lat]),
                    bbox: Some([min_lon, min_lat, max_lon, max_lat]),
                    geometry: geom_val,
                };

                let Some(prepared) = prepare_import_row(&item, &revision, &adcode_names)? else {
                    continue;
                };
                upserted_rows += 1;
                if prepared.norm_geojson_str.is_some() {
                    boundary_rows += 1;
                    geom_buf.push(prepared);
                    if geom_buf.len() >= 150 {
                        self.flush_geom_batch(&geom_buf).await?;
                        geom_buf.clear();
                    }
                } else {
                    meta_buf.push(prepared);
                    if meta_buf.len() >= 1000 {
                        self.flush_meta_batch(&meta_buf).await?;
                        meta_buf.clear();
                    }
                }

                if upserted_rows % 50_000 == 0 {
                    tracing::info!(
                        upserted_rows,
                        boundary_rows,
                        "正在导入 admin.sqlite 至 PostGIS cc_admin_regions..."
                    );
                }
            }
        }

        self.flush_meta_batch(&meta_buf).await?;
        self.flush_geom_batch(&geom_buf).await?;
        tracing::info!(
            upserted_rows,
            boundary_rows,
            "正在校准椭球面积并构建 ST_Subdivide(geom, 256) 空间切分网格..."
        );
        self.sync_identity_and_geography_areas().await?;
        let subdivided_tiles = self.rebuild_subdivided().await?;
        let _ = self.refresh_stats().await;

        Ok(AdminRegionImportReport {
            upserted_rows,
            boundary_rows,
            subdivided_tiles,
            revision,
        })
    }

    async fn import_from_geojson(
        &self,
        geojson_path: &Path,
        opts: &GeojsonImportOptions,
    ) -> Result<AdminRegionImportReport, CatalogError> {
        if !geojson_path.is_file() {
            return Err(CatalogError::NotFound(format!(
                "未找到指定的 GeoJSON 文件: {}",
                geojson_path.display()
            )));
        }
        if opts.truncate_first {
            self.truncate_all().await?;
        }

        let ext = geojson_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_seq = matches!(ext.as_str(), "jsonl" | "geojsonl" | "ndjson" | "seq");

        let mut adcode_names = self.load_existing_adcode_names().await;
        let revision = format!(
            "geojson-{}",
            chrono::Utc::now().format("%Y%m%d%H%M%S")
        );

        let mut items = Vec::new();
        if is_seq {
            let file = File::open(geojson_path)
                .map_err(|e| CatalogError::Internal(format!("打开 GeoJSONSeq 失败: {e}")))?;
            let reader = BufReader::new(file);
            for (idx, line_res) in reader.lines().enumerate() {
                let line = line_res
                    .map_err(|e| CatalogError::Internal(format!("读取第 {} 行失败: {e}", idx + 1)))?;
                let trimmed = line.trim_matches(|c: char| c.is_whitespace() || c == '\u{001e}');
                if trimmed.is_empty() {
                    continue;
                }
                let feat: Value = serde_json::from_str(trimmed).map_err(|e| {
                    CatalogError::InvalidInput(format!("解析第 {} 行 GeoJSON Feature 失败: {e}", idx + 1))
                })?;
                if let Some(item) = parse_geojson_feature(&feat, idx, opts) {
                    if (item.admin_level == 4 || item.admin_level == 5)
                        && let Some(ref code) = item.adcode
                    {
                        adcode_names.insert(code.clone(), item.name.clone());
                    }
                    items.push(item);
                }
            }
        } else {
            let content = std::fs::read_to_string(geojson_path)
                .map_err(|e| CatalogError::Internal(format!("读取 GeoJSON 文件失败: {e}")))?;
            let root: Value = serde_json::from_str(&content)
                .map_err(|e| CatalogError::InvalidInput(format!("解析 GeoJSON JSON 失败: {e}")))?;
            if let Some(arr) = root.get("features").and_then(Value::as_array) {
                for (idx, feat) in arr.iter().enumerate() {
                    if let Some(item) = parse_geojson_feature(feat, idx, opts) {
                        if (item.admin_level == 4 || item.admin_level == 5)
                            && let Some(ref code) = item.adcode
                        {
                            adcode_names.insert(code.clone(), item.name.clone());
                        }
                        items.push(item);
                    }
                }
            } else if root.get("type").and_then(Value::as_str) == Some("Feature")
                && let Some(item) = parse_geojson_feature(&root, 0, opts)
            {
                items.push(item);
            } else {
                return Err(CatalogError::InvalidInput(
                    "GeoJSON 顶层须为 FeatureCollection 或 Feature（超大文件可转为 .jsonl / GeoJSONSeq）".into(),
                ));
            }
        }

        // 先确保按层级升序写入，使省/市名称能为同批导入的区县补齐 parent_label
        items.sort_by_key(|i| i.admin_level);
        self.import_batch(&items, Some(&revision), false, true).await
    }
}

#[derive(Clone, Copy)]
enum TierLevelFilter {
    Exact(i16),
    UpToTownship,
    VillageAndBelow,
}

fn prepare_import_row(
    item: &AdminRegionImportItem,
    revision: &str,
    adcode_names: &HashMap<String, String>,
) -> Result<Option<PreparedRegionRow>, CatalogError> {
    let name = item.name.trim();
    if name.is_empty() || item.source_id.trim().is_empty() {
        return Ok(None);
    }
    let disp_primary = item
        .name_zh
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(name);

    let admin_level = item.admin_level.clamp(2, 12);
    let adcode = item
        .adcode
        .as_deref()
        .and_then(normalize_adcode_str)
        .or_else(|| extract_adcode(&item.source_id));

    let code6_for_parent = adcode.as_deref().map(|c| {
        if c.len() >= 6 {
            &c[..6]
        } else {
            c
        }
    });
    let parent_label = item
        .parent_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| resolve_parent_label(code6_for_parent, admin_level, Some(adcode_names)));

    let display_name = match &parent_label {
        Some(p) if !p.is_empty() => format!("{p} · {disp_primary}"),
        _ => disp_primary.to_string(),
    };

    let mut norm_geojson_str: Option<String> = None;
    let mut area_km2 = 0.0_f64;
    let mut bbox_opt = item.bbox;
    let mut center_opt = item.center;

    if let Some(ref geom_val) = item.geometry
        && !geom_val.is_null()
    {
        match NormalizedFootprint::from_geojson(geom_val) {
            Ok(norm) => {
                bbox_opt = Some(norm.bbox);
                if center_opt.is_none() {
                    center_opt = Some([
                        (norm.bbox[0] + norm.bbox[2]) * 0.5,
                        (norm.bbox[1] + norm.bbox[3]) * 0.5,
                    ]);
                }
                area_km2 = norm.area_km2.max(0.0);
                norm_geojson_str = Some(norm.to_geojson().to_string());
            }
            Err(err) => {
                tracing::warn!(
                    source_id = %item.source_id,
                    name = %disp_primary,
                    error = %err,
                    "行政区划边界几何清洗失败，降级为无边界包络框记录"
                );
            }
        }
    }

    let center = center_opt
        .or_else(|| bbox_opt.map(|b| [(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5]))
        .unwrap_or([0.0, 0.0]);
    let raw_bbox = bbox_opt.unwrap_or([center[0], center[1], center[0], center[1]]);
    let bbox = normalize_bbox(raw_bbox, center);

    let search_grams = build_search_grams(
        &[
            disp_primary,
            name,
            parent_label.as_deref().unwrap_or(""),
        ],
        adcode.as_deref(),
    );
    let search_text = format!(
        "{} {} {} {} {} {}",
        display_name,
        name,
        item.name_zh.as_deref().unwrap_or(""),
        item.name_en.as_deref().unwrap_or(""),
        adcode.as_deref().unwrap_or(""),
        item.source_id
    )
    .to_lowercase();

    let (pinyin_initials, pinyin_short_initials, pinyin_full, display_pinyin) =
        compute_region_pinyin_fields(disp_primary, &display_name);

    Ok(Some(PreparedRegionRow {
        id: item.id,
        source_id: item.source_id.trim().to_string(),
        admin_level: admin_level as i16,
        adcode,
        name: name.to_string(),
        name_zh: item
            .name_zh
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
        name_en: item
            .name_en
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
        parent_label,
        display_name,
        center_lon: center[0],
        center_lat: center[1],
        min_lon: bbox[0],
        min_lat: bbox[1],
        max_lon: bbox[2],
        max_lat: bbox[3],
        area_km2,
        norm_geojson_str,
        search_grams,
        search_text,
        pinyin_initials,
        pinyin_short_initials,
        pinyin_full,
        display_pinyin,
        revision: revision.to_string(),
    }))
}

fn parse_geojson_feature(
    feat: &Value,
    idx: usize,
    opts: &GeojsonImportOptions,
) -> Option<AdminRegionImportItem> {
    let props = feat
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_else(Map::new);

    let name = pick_prop_str(
        &props,
        opts.name_field.as_deref(),
        &[
            "name_zh", "name", "NAME", "XZQMC", "xzqmc", "mc", "MC", "PAC_NAME", "fullname",
            "label",
        ],
    )?;

    let raw_adcode = pick_prop_str(
        &props,
        opts.adcode_field.as_deref(),
        &[
            "adcode", "ADCODE", "PAC", "pac", "GB", "gb", "XZQDM", "xzqdm", "code", "CODE",
        ],
    );
    let adcode = raw_adcode.as_deref().and_then(normalize_adcode_str);

    let explicit_level = pick_prop_i64(
        &props,
        opts.level_field.as_deref(),
        &["admin_level", "adminLevel", "level", "LEVEL", "jb", "JB"],
    );
    let admin_level = explicit_level
        .or(opts.default_level)
        .or_else(|| adcode.as_deref().and_then(infer_level_from_adcode))
        .unwrap_or(6)
        .clamp(2, 12);

    let name_en = pick_prop_str(&props, None, &["name_en", "NAME_EN", "en_name"]);
    let prefix = if opts.source_prefix.trim().is_empty() {
        "custom"
    } else {
        opts.source_prefix.trim()
    };
    let source_id = if let Some(ref code) = adcode {
        format!("{prefix}/{admin_level}/{code}")
    } else if let Some(fid) = feat.get("id").and_then(|v| {
        v.as_str()
            .map(ToOwned::to_owned)
            .or_else(|| v.as_i64().map(|n| n.to_string()))
    }) {
        format!("{prefix}/{admin_level}/{fid}")
    } else {
        format!("{prefix}/{admin_level}/{idx}_{name}")
    };

    Some(AdminRegionImportItem {
        id: None,
        source_id,
        admin_level,
        adcode,
        name: name.clone(),
        name_zh: Some(name),
        name_en,
        parent_label: None,
        center: None,
        bbox: None,
        geometry: feat.get("geometry").cloned(),
    })
}

fn pick_prop_str(
    props: &Map<String, Value>,
    explicit_key: Option<&str>,
    fallbacks: &[&str],
) -> Option<String> {
    if let Some(k) = explicit_key.map(str::trim).filter(|s| !s.is_empty())
        && let Some(val) = props.get(k).and_then(value_to_clean_string)
    {
        return Some(val);
    }
    for &k in fallbacks {
        if let Some(val) = props.get(k).and_then(value_to_clean_string) {
            return Some(val);
        }
    }
    None
}

fn pick_prop_i64(
    props: &Map<String, Value>,
    explicit_key: Option<&str>,
    fallbacks: &[&str],
) -> Option<i64> {
    let parse_val = |v: &Value| -> Option<i64> {
        v.as_i64().or_else(|| {
            v.as_str().and_then(|s| match s.trim() {
                "country" | "国" | "国家" => Some(2),
                "province" | "省" | "省级" => Some(4),
                "city" | "prefecture" | "市" | "地市" => Some(5),
                "district" | "county" | "县" | "区" | "区县" => Some(6),
                "town" | "township" | "street" | "乡" | "镇" | "街道" | "乡镇" => Some(8),
                "village" | "community" | "村" | "社区" | "村社" => Some(10),
                other => other.parse::<i64>().ok(),
            })
        })
    };
    if let Some(k) = explicit_key.map(str::trim).filter(|s| !s.is_empty())
        && let Some(v) = props.get(k).and_then(parse_val)
    {
        return Some(v);
    }
    for &k in fallbacks {
        if let Some(v) = props.get(k).and_then(parse_val) {
            return Some(v);
        }
    }
    None
}

fn value_to_clean_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn normalize_adcode_str(raw: &str) -> Option<String> {
    let t = raw.trim();
    if (6..=12).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit()) {
        Some(t.to_string())
    } else {
        None
    }
}

fn infer_level_from_adcode(code: &str) -> Option<i64> {
    if code == "100000" {
        Some(2)
    } else if code.len() == 6 && code.ends_with("0000") {
        Some(4)
    } else if code.len() == 6 && code.ends_with("00") {
        Some(5)
    } else if code.len() == 6 {
        Some(6)
    } else if code.len() == 9 {
        Some(8)
    } else if code.len() == 12 {
        Some(10)
    } else {
        None
    }
}

fn normalize_bbox(raw: [f64; 4], center: [f64; 2]) -> [f64; 4] {
    let mut west = raw[0].min(raw[2]);
    let mut south = raw[1].min(raw[3]);
    let mut east = raw[0].max(raw[2]);
    let mut north = raw[1].max(raw[3]);
    if (east - west).abs() < 1e-5 {
        west = (center[0] - POINT_REGION_HALF_SPAN_DEG).clamp(-180.0, 180.0);
        east = (center[0] + POINT_REGION_HALF_SPAN_DEG).clamp(-180.0, 180.0);
    }
    if (north - south).abs() < 1e-5 {
        south = (center[1] - POINT_REGION_HALF_SPAN_DEG).clamp(-90.0, 90.0);
        north = (center[1] + POINT_REGION_HALF_SPAN_DEG).clamp(-90.0, 90.0);
    }
    [west, south, east, north]
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn is_gram_separator(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '·' | '/' | '-' | '_' | '(' | ')' | '（' | '）' | ',' | '，' | '.' | '、'
        )
}

/// 为入库记录提取 1-gram / 2-gram 中文词元及行政代码前缀，支撑 `GIN (search_grams)` 毫秒级检索。
pub fn build_search_grams(texts: &[&str], adcode: Option<&str>) -> Vec<String> {
    let mut set = BTreeSet::new();
    for text in texts {
        for seg in text.split(is_gram_separator) {
            let clean = seg.trim().to_lowercase();
            if clean.is_empty() {
                continue;
            }
            let chars: Vec<char> = clean.chars().collect();
            if clean.bytes().any(|b| !b.is_ascii()) {
                for &ch in &chars {
                    set.insert(ch.to_string());
                }
                for win in chars.windows(2) {
                    set.insert(win.iter().collect());
                }
            } else if clean.bytes().all(|b| b.is_ascii_digit()) {
                for end in 2..=chars.len() {
                    set.insert(chars[..end].iter().collect());
                }
                for win in chars.windows(2) {
                    set.insert(win.iter().collect());
                }
            }
        }
    }
    if let Some(code) = adcode {
        let chars: Vec<char> = code.trim().chars().collect();
        for end in 2..=chars.len() {
            set.insert(chars[..end].iter().collect());
        }
        for win in chars.windows(2) {
            set.insert(win.iter().collect());
        }
    }
    set.into_iter().collect()
}

/// 将用户查询词拆解为与 `build_search_grams` 严格对齐的必含词元集合（100% 召回率）。
pub fn build_query_grams_for_tokens(tokens: &[&str]) -> Vec<String> {
    let mut set = BTreeSet::new();
    for tok in tokens {
        for seg in tok.split(is_gram_separator) {
            let clean = seg.trim().to_lowercase();
            if clean.is_empty() {
                continue;
            }
            let chars: Vec<char> = clean.chars().collect();
            if clean.bytes().any(|b| !b.is_ascii()) {
                if chars.len() == 1 {
                    set.insert(chars[0].to_string());
                } else {
                    for win in chars.windows(2) {
                        set.insert(win.iter().collect());
                    }
                }
            } else if clean.bytes().all(|b| b.is_ascii_digit()) && chars.len() >= 2 {
                for win in chars.windows(2) {
                    set.insert(win.iter().collect());
                }
            }
        }
    }
    set.into_iter().collect()
}

fn resolve_sqlite_candidate(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit
        && !p.as_os_str().is_empty()
    {
        return Some(p.to_path_buf());
    }
    let mut candidates = Vec::new();
    if let Ok(base_dir) = std::env::var("CANGLING_BASE_DATA_DIR") {
        let bd = base_dir.trim();
        if !bd.is_empty() {
            let bp = PathBuf::from(bd);
            candidates.push(bp.join("admin.sqlite"));
            candidates.push(bp.join("admin").join("admin.sqlite"));
        }
    }
    candidates.extend([
        PathBuf::from("/data/admin.sqlite"),
        PathBuf::from("./data/admin.sqlite"),
        PathBuf::from("../cangling-map/data/admin.sqlite"),
        PathBuf::from("/zjs/satway/dev/cangling-map/data/admin.sqlite"),
    ]);
    candidates.into_iter().find(|p| p.is_file())
}

impl LocalSqliteAdmin {
    async fn connect(path: &Path) -> Result<Self, CatalogError> {
        let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.display()))
            .map_err(|e| CatalogError::Internal(format!("解析 admin.sqlite 路径失败: {e}")))?
            .read_only(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(opts)
            .await
            .map_err(|e| CatalogError::Internal(format!("连接 admin.sqlite 失败: {e}")))?;

        let meta_rows = sqlx::query("SELECT key, value FROM metadata ORDER BY key")
            .fetch_all(&pool)
            .await
            .map_err(|e| CatalogError::Internal(format!("读取 admin.sqlite metadata 失败: {e}")))?;

        let mut hasher = Sha256::new();
        let mut schema_ok = false;
        for row in meta_rows {
            let k: String = row.get(0);
            let v: String = row.get(1);
            if k == "schema_version" && v == "1" {
                schema_ok = true;
            }
            hasher.update(k.as_bytes());
            hasher.update(b"=");
            hasher.update(v.as_bytes());
            hasher.update(b"\n");
        }
        if !schema_ok {
            return Err(CatalogError::InvalidInput(
                "admin.sqlite schema_version 不兼容（期望 1）".into(),
            ));
        }
        if let Ok(fs_meta) = std::fs::metadata(path) {
            hasher.update(fs_meta.len().to_le_bytes());
        }
        let revision = format!("{:x}", hasher.finalize());

        let parent_rows = sqlx::query(
            "SELECT source_id, COALESCE(NULLIF(name_zh,''), name) AS disp
             FROM admin_units
             WHERE level IN (4, 5) AND source_id LIKE 'geocode-mirror/%'",
        )
        .fetch_all(&pool)
        .await
        .unwrap_or_default();

        let mut adcode_names = HashMap::with_capacity(parent_rows.len());
        for r in parent_rows {
            let sid: String = r.get(0);
            let disp: String = r.get(1);
            if let Some(code) = extract_adcode(&sid) {
                adcode_names.insert(code, disp);
            }
        }

        Ok(Self {
            pool,
            path: path.to_path_buf(),
            revision: Arc::from(revision),
            adcode_names: Arc::new(adcode_names),
        })
    }

    async fn fetch_bbox(&self, id: i64) -> Result<Option<[f64; 4]>, CatalogError> {
        let row = sqlx::query(
            "SELECT longitude, latitude, min_lon, min_lat, max_lon, max_lat
             FROM admin_units
             WHERE id = ?1 AND name <> '' AND source_id NOT LIKE 'overlay/%'",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取 admin.sqlite 包络框失败: {e}")))?;

        Ok(row.map(|r| {
            normalize_bbox(
                [r.get(2), r.get(3), r.get(4), r.get(5)],
                [r.get(0), r.get(1)],
            )
        }))
    }

    async fn search_regions(
        &self,
        query: &str,
        level: Option<i64>,
        limit: u32,
    ) -> Result<AdminRegionSearchResponse, CatalogError> {
        let tokens: Vec<&str> = query
            .split(|c: char| c.is_whitespace() || c == '·' || c == '/' || c == '-')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        let primary_term = tokens.last().copied().unwrap_or(query);
        let parent_filters = if tokens.len() > 1 {
            &tokens[..tokens.len() - 1]
        } else {
            &[][..]
        };

        let escaped = escape_like(primary_term);
        let like_pattern = format!("%{escaped}%");
        let prefix_pattern = format!("{escaped}%");
        let fetch_cap = if parent_filters.is_empty() {
            i64::from(limit)
        } else {
            i64::from(limit.saturating_mul(8).min(200))
        };

        let rows = sqlx::query(
            "SELECT
                id,
                source_id,
                COALESCE(NULLIF(name_zh,''), name) AS disp_name,
                level,
                longitude,
                latitude,
                min_lon,
                min_lat,
                max_lon,
                max_lat,
                (geometry_json IS NOT NULL) AS has_boundary
             FROM admin_units
             WHERE name <> ''
               AND source_id NOT LIKE 'overlay/%'
               AND (
                   name LIKE ?1 ESCAPE '\\'
                   OR name_zh LIKE ?1 ESCAPE '\\'
                   OR name_en LIKE ?1 ESCAPE '\\'
                   OR source_id LIKE ?1 ESCAPE '\\'
               )
               AND (?2 IS NULL OR level = ?2)
             ORDER BY
               level ASC,
               CASE
                 WHEN COALESCE(NULLIF(name_zh,''), name) = ?3 THEN 0
                 WHEN source_id LIKE ?5 ESCAPE '\\' THEN 0
                 WHEN COALESCE(NULLIF(name_zh,''), name) LIKE ?4 ESCAPE '\\' THEN 1
                 ELSE 2
               END ASC,
               (geometry_json IS NOT NULL) DESC,
               LENGTH(COALESCE(NULLIF(name_zh,''), name)) ASC,
               source_id ASC,
               id ASC
             LIMIT ?6",
        )
        .bind(&like_pattern)
        .bind(level)
        .bind(primary_term)
        .bind(&prefix_pattern)
        .bind(format!("%/{escaped}"))
        .bind(fetch_cap)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("查询本地 admin.sqlite 失败: {e}")))?;

        let mut regions = Vec::with_capacity(limit as usize);
        for r in rows {
            let id: i64 = r.get(0);
            let region_id: String = r.get(1);
            let name: String = r.get(2);
            let admin_level: i64 = r.get(3);
            let lon: f64 = r.get(4);
            let lat: f64 = r.get(5);
            let min_lon: f64 = r.get(6);
            let min_lat: f64 = r.get(7);
            let max_lon: f64 = r.get(8);
            let max_lat: f64 = r.get(9);
            let has_boundary: bool = r.get(10);

            let summary = build_region_summary(
                id,
                region_id,
                name,
                admin_level,
                normalize_bbox([min_lon, min_lat, max_lon, max_lat], [lon, lat]),
                [lon, lat],
                has_boundary,
                &self.revision,
                Some(&self.adcode_names),
            );

            if !parent_filters.is_empty()
                && !parent_filters.iter().all(|tok| {
                    summary.display_name.contains(tok)
                        || summary
                            .adcode
                            .as_deref()
                            .is_some_and(|code| code.contains(tok))
                })
            {
                continue;
            }

            regions.push(summary);
            if regions.len() >= limit as usize {
                break;
            }
        }

        Ok(AdminRegionSearchResponse {
            available: true,
            source: "local-sqlite",
            revision: self.revision.to_string(),
            regions,
        })
    }

    async fn fetch_boundary(&self, id: i64) -> Result<AdminRegionBoundaryResponse, CatalogError> {
        let row = sqlx::query(
            "SELECT
                source_id,
                COALESCE(NULLIF(name_zh,''), name) AS disp_name,
                level,
                min_lon,
                min_lat,
                max_lon,
                max_lat,
                geometry_json
             FROM admin_units
             WHERE id = ?1 AND name <> '' AND source_id NOT LIKE 'overlay/%'",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CatalogError::Internal(format!("读取 admin.sqlite 边界记录失败: {e}")))?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到行政区划记录 id={id}")))?;

        let region_id: String = row.get(0);
        let name: String = row.get(1);
        let admin_level: i64 = row.get(2);
        let min_lon: f64 = row.get(3);
        let min_lat: f64 = row.get(4);
        let max_lon: f64 = row.get(5);
        let max_lat: f64 = row.get(6);
        let geom_raw: Option<String> = row.get(7);

        let raw_json_str = geom_raw.ok_or_else(|| {
            CatalogError::NotFound(format!("该行政区划（{name}）暂无矢量多边形边界"))
        })?;
        let raw_geom: Value = serde_json::from_str(&raw_json_str)
            .map_err(|e| CatalogError::Internal(format!("解析行政区划 GeoJSON 失败: {e}")))?;

        let norm = NormalizedFootprint::from_geojson(&raw_geom)?;
        let adcode = extract_adcode(&region_id);
        let parent_label =
            resolve_parent_label(adcode.as_deref(), admin_level, Some(&self.adcode_names));
        let display_name = match &parent_label {
            Some(p) => format!("{p} · {name}"),
            None => name.clone(),
        };

        Ok(AdminRegionBoundaryResponse {
            id,
            region_id,
            name,
            admin_level,
            level_label: admin_level_label(admin_level).into(),
            adcode,
            parent_label,
            display_name,
            bbox: [
                min_lon.min(norm.bbox[0]),
                min_lat.min(norm.bbox[1]),
                max_lon.max(norm.bbox[2]),
                max_lat.max(norm.bbox[3]),
            ],
            geometry: norm.to_geojson(),
            area_km2: norm.area_km2,
            revision: self.revision.to_string(),
            source: "local-sqlite",
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteRegionItem {
    id: i64,
    region_id: String,
    name: String,
    admin_level: i64,
    longitude: f64,
    latitude: f64,
    min_lon: f64,
    min_lat: f64,
    max_lon: f64,
    max_lat: f64,
    has_boundary: bool,
}

impl RemoteCanglingMapClient {
    async fn search_regions(
        &self,
        query: &str,
        level: Option<i64>,
        limit: u32,
        adcode_lookup: Option<&HashMap<String, String>>,
    ) -> Result<AdminRegionSearchResponse, CatalogError> {
        let mut args = json!({
            "query": query,
            "limit": limit,
        });
        if let Some(lv) = level {
            args["level"] = json!(lv);
        }

        let rpc_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "search_administrative_regions",
                "arguments": args
            }
        });

        let url = format!("{}/mcp", self.base_url);
        let resp = self
            .http
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2025-06-18")
            .json(&rpc_body)
            .send()
            .await
            .map_err(|e| CatalogError::Internal(format!("请求 cangling-map /mcp 失败: {e}")))?;

        if !resp.status().is_success() {
            return Err(CatalogError::Internal(format!(
                "cangling-map /mcp 返回状态码 {}",
                resp.status()
            )));
        }

        let ct = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let body_text = resp
            .text()
            .await
            .map_err(|e| CatalogError::Internal(format!("读取 cangling-map 响应体失败: {e}")))?;

        let rpc_json: Value = if ct.contains("text/event-stream") {
            let mut last_data = None;
            for line in body_text.lines() {
                if let Some(rest) = line.strip_prefix("data:") {
                    let trimmed = rest.trim();
                    if !trimmed.is_empty() {
                        last_data = Some(trimmed);
                    }
                }
            }
            let payload = last_data.ok_or_else(|| {
                CatalogError::Internal("cangling-map SSE 响应中未找到 data 帧".into())
            })?;
            serde_json::from_str(payload)
                .map_err(|e| CatalogError::Internal(format!("解析 cangling-map SSE JSON 失败: {e}")))?
        } else {
            serde_json::from_str(&body_text)
                .map_err(|e| CatalogError::Internal(format!("解析 cangling-map JSON 失败: {e}")))?
        };

        if let Some(err_obj) = rpc_json.get("error") {
            return Err(CatalogError::Internal(format!(
                "cangling-map MCP 调用错误: {err_obj}"
            )));
        }

        let structured = rpc_json
            .pointer("/result/structuredContent")
            .cloned()
            .or_else(|| {
                rpc_json
                    .pointer("/result/content/0/text")
                    .and_then(Value::as_str)
                    .and_then(|t| serde_json::from_str::<Value>(t).ok())
            })
            .ok_or_else(|| {
                CatalogError::Internal("cangling-map 返回结果缺少 structuredContent".into())
            })?;

        let revision = structured
            .get("revision")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let raw_items: Vec<RemoteRegionItem> = structured
            .get("regions")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| CatalogError::Internal(format!("解析远端 regions 列表失败: {e}")))?
            .unwrap_or_default();

        let mut regions: Vec<AdminRegionSummary> = raw_items
            .into_iter()
            .map(|it| {
                build_region_summary(
                    it.id,
                    it.region_id,
                    it.name,
                    it.admin_level,
                    normalize_bbox(
                        [it.min_lon, it.min_lat, it.max_lon, it.max_lat],
                        [it.longitude, it.latitude],
                    ),
                    [it.longitude, it.latitude],
                    it.has_boundary,
                    &revision,
                    adcode_lookup,
                )
            })
            .collect();

        sort_regions_by_hierarchy(&mut regions, query);

        Ok(AdminRegionSearchResponse {
            available: true,
            source: "cangling-map",
            revision,
            regions,
        })
    }

    async fn fetch_boundary(
        &self,
        id: i64,
        revision: &str,
        adcode_lookup: Option<&HashMap<String, String>>,
    ) -> Result<AdminRegionBoundaryResponse, CatalogError> {
        let url = format!(
            "{}/api/admin/regions/{}/{}/boundary.geojson",
            self.base_url, revision, id
        );
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| {
                CatalogError::Internal(format!("请求 cangling-map 行政边界失败: {e}"))
            })?;

        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(CatalogError::NotFound(format!(
                "cangling-map 未找到行政区划边界 id={id}"
            )));
        }
        if !resp.status().is_success() {
            return Err(CatalogError::Internal(format!(
                "cangling-map 边界接口返回状态码 {}",
                resp.status()
            )));
        }

        let fc: Value = resp.json().await.map_err(|e| {
            CatalogError::Internal(format!("解析 cangling-map 边界 GeoJSON 失败: {e}"))
        })?;

        let feature = fc.pointer("/features/0").unwrap_or(&fc);
        let geom = feature.get("geometry").unwrap_or(&fc);
        let norm = NormalizedFootprint::from_geojson(geom)?;

        let region_id = feature
            .pointer("/properties/regionId")
            .or_else(|| feature.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let name = feature
            .pointer("/properties/name")
            .and_then(Value::as_str)
            .unwrap_or("行政区划")
            .to_string();
        let admin_level = feature
            .pointer("/properties/adminLevel")
            .and_then(Value::as_i64)
            .unwrap_or(6);

        let adcode = extract_adcode(&region_id);
        let parent_label = resolve_parent_label(adcode.as_deref(), admin_level, adcode_lookup);
        let display_name = match &parent_label {
            Some(p) => format!("{p} · {name}"),
            None => name.clone(),
        };

        Ok(AdminRegionBoundaryResponse {
            id,
            region_id,
            name,
            admin_level,
            level_label: admin_level_label(admin_level).into(),
            adcode,
            parent_label,
            display_name,
            bbox: norm.bbox,
            geometry: norm.to_geojson(),
            area_km2: norm.area_km2,
            revision: revision.to_string(),
            source: "cangling-map",
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn build_region_summary(
    id: i64,
    region_id: String,
    name: String,
    admin_level: i64,
    bbox: [f64; 4],
    center: [f64; 2],
    has_boundary: bool,
    revision: &str,
    adcode_lookup: Option<&HashMap<String, String>>,
) -> AdminRegionSummary {
    let adcode = extract_adcode(&region_id);
    let parent_label = resolve_parent_label(adcode.as_deref(), admin_level, adcode_lookup);
    let display_name = match &parent_label {
        Some(p) => format!("{p} · {name}"),
        None => name.clone(),
    };

    AdminRegionSummary {
        id,
        region_id,
        name,
        admin_level,
        level_label: admin_level_label(admin_level).into(),
        adcode,
        parent_label,
        display_name,
        bbox,
        center,
        has_boundary,
        revision: revision.to_string(),
    }
}

pub fn admin_level_label(level: i64) -> &'static str {
    match level {
        2 => "国家",
        3 => "特区",
        4 => "省级",
        5 => "地市",
        6 => "区县",
        7 | 8 => "乡镇",
        9..=12 => "村社",
        _ => "区划",
    }
}

/// 从 `source_id`（如 `geocode-mirror/6/410105` 或纯 6 位行政代码）提取标准 6 位数字代码。
pub fn extract_adcode(region_id: &str) -> Option<String> {
    let tail = region_id.rsplit('/').next().unwrap_or(region_id).trim();
    if tail.len() == 6 && tail.bytes().all(|b| b.is_ascii_digit()) {
        Some(tail.to_string())
    } else {
        None
    }
}

/// 根据 6 位行政代码推导上级省/市名称（消除多地同名“鼓楼区”、“长安区”、“城关镇”歧义）。
fn resolve_parent_label(
    adcode: Option<&str>,
    admin_level: i64,
    adcode_lookup: Option<&HashMap<String, String>>,
) -> Option<String> {
    let code = adcode?;
    if code.len() != 6 || admin_level <= 4 {
        return None;
    }

    let prov_code = format!("{}0000", &code[..2]);
    let prov_name = adcode_lookup
        .and_then(|m| m.get(&prov_code).map(String::as_str))
        .or_else(|| builtin_province_name(&code[..2]));

    if admin_level == 5 {
        return prov_name.map(ToOwned::to_owned);
    }

    let city_code = format!("{}00", &code[..4]);
    let city_name = if city_code != prov_code {
        adcode_lookup.and_then(|m| m.get(&city_code).map(String::as_str))
    } else {
        None
    };

    match (prov_name, city_name) {
        (Some(p), Some(c)) if p != c => Some(format!("{p} · {c}")),
        (Some(p), _) => Some(p.to_owned()),
        (None, Some(c)) => Some(c.to_owned()),
        (None, None) => None,
    }
}

fn builtin_province_name(prefix2: &str) -> Option<&'static str> {
    match prefix2 {
        "11" => Some("北京市"),
        "12" => Some("天津市"),
        "13" => Some("河北省"),
        "14" => Some("山西省"),
        "15" => Some("内蒙古自治区"),
        "21" => Some("辽宁省"),
        "22" => Some("吉林省"),
        "23" => Some("黑龙江省"),
        "31" => Some("上海市"),
        "32" => Some("江苏省"),
        "33" => Some("浙江省"),
        "34" => Some("安徽省"),
        "35" => Some("福建省"),
        "36" => Some("江西省"),
        "37" => Some("山东省"),
        "41" => Some("河南省"),
        "42" => Some("湖北省"),
        "43" => Some("湖南省"),
        "44" => Some("广东省"),
        "45" => Some("广西壮族自治区"),
        "46" => Some("海南省"),
        "50" => Some("重庆市"),
        "51" => Some("四川省"),
        "52" => Some("贵州省"),
        "53" => Some("云南省"),
        "54" => Some("西藏自治区"),
        "61" => Some("陕西省"),
        "62" => Some("甘肃省"),
        "63" => Some("青海省"),
        "64" => Some("宁夏回族自治区"),
        "65" => Some("新疆维吾尔自治区"),
        "71" => Some("台湾省"),
        "81" => Some("香港特别行政区"),
        "82" => Some("澳门特别行政区"),
        _ => None,
    }
}

/// 严格按行政级别（国 → 省 → 市 → 县/区 → 乡/镇 → 村社）优先排序；同级别内按精确/前缀匹配度、是否有矢量边界及行政代码排序。
fn sort_regions_by_hierarchy(regions: &mut [AdminRegionSummary], query: &str) {
    let term = query
        .split(|c: char| c.is_whitespace() || c == '·' || c == '/' || c == '-')
        .map(str::trim)
        .rfind(|s| !s.is_empty())
        .unwrap_or(query);

    regions.sort_by(|a, b| {
        let match_rank = |r: &AdminRegionSummary| -> u8 {
            if r.name == term || r.adcode.as_deref() == Some(term) {
                0
            } else if r.name.starts_with(term) {
                1
            } else {
                2
            }
        };
        a.admin_level
            .cmp(&b.admin_level)
            .then_with(|| match_rank(a).cmp(&match_rank(b)))
            .then_with(|| b.has_boundary.cmp(&a.has_boundary))
            .then_with(|| a.name.chars().count().cmp(&b.name.chars().count()))
            .then_with(|| a.region_id.cmp(&b.region_id))
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_strictly_by_province_city_county_township_village_hierarchy() {
        let mut items = vec![
            build_region_summary(
                10,
                "node/1".into(),
                "罗山".into(),
                10,
                [119.0, 29.0, 119.1, 29.1],
                [119.05, 29.05],
                false,
                "rev",
                None,
            ),
            build_region_summary(
                20,
                "relation/20247003".into(),
                "罗山街道".into(),
                8,
                [118.5, 24.7, 118.6, 24.8],
                [118.55, 24.77],
                true,
                "rev",
                None,
            ),
            build_region_summary(
                30,
                "geocode-mirror/6/411521".into(),
                "罗山县".into(),
                6,
                [114.1, 31.8, 114.6, 32.3],
                [114.3, 32.1],
                true,
                "rev",
                None,
            ),
        ];
        sort_regions_by_hierarchy(&mut items, "罗山");
        assert_eq!(items[0].name, "罗山县");
        assert_eq!(items[1].name, "罗山街道");
        assert_eq!(items[2].name, "罗山");
    }

    #[test]
    fn extracts_adcode_and_resolves_parent_labels() {
        assert_eq!(
            extract_adcode("geocode-mirror/6/410105").as_deref(),
            Some("410105")
        );
        assert_eq!(extract_adcode("relation/9977855"), None);

        let mut map = HashMap::new();
        map.insert("410000".into(), "河南省".into());
        map.insert("410100".into(), "郑州市".into());

        assert_eq!(
            resolve_parent_label(Some("410100"), 5, Some(&map)).as_deref(),
            Some("河南省")
        );
        assert_eq!(
            resolve_parent_label(Some("410105"), 6, Some(&map)).as_deref(),
            Some("河南省 · 郑州市")
        );
        assert_eq!(
            resolve_parent_label(Some("110108"), 6, None).as_deref(),
            Some("北京市")
        );
    }

    #[test]
    fn search_grams_guarantee_chinese_and_adcode_recall() {
        let doc_grams = build_search_grams(
            &["鼓楼区", "江苏省 · 南京市"],
            Some("320106"),
        );
        for q in &[
            vec!["鼓"],
            vec!["鼓楼"],
            vec!["鼓楼区"],
            vec!["江苏", "鼓楼"],
            vec!["南京", "楼区"],
            vec!["3201"],
            vec!["320106"],
        ] {
            let q_grams = build_query_grams_for_tokens(q);
            assert!(!q_grams.is_empty(), "query grams empty for {q:?}");
            for g in &q_grams {
                assert!(
                    doc_grams.contains(g),
                    "doc_grams {doc_grams:?} missing query gram {g:?} for {q:?}"
                );
            }
        }
    }

    #[test]
    fn pinyin_keys_support_initials_and_full_pinyin() {
        let (init, full) = build_pinyin_keys("孟州市");
        assert_eq!(init, "mzs");
        assert_eq!(full, "mengzhoushi");
        let (short_init, _) = build_pinyin_keys(strip_admin_suffix("孟州市"));
        assert_eq!(short_init, "mz");

        let (bj_init, bj_full) = build_pinyin_keys(strip_admin_suffix("北京市"));
        assert_eq!(bj_init, "bj");
        assert_eq!(bj_full, "beijing");
    }
}

fn compute_region_pinyin_fields(
    disp_name: &str,
    display_name: &str,
) -> (String, String, String, String) {
    let (initials, full) = build_pinyin_keys(disp_name);
    let (short_initials, _) = build_pinyin_keys(strip_admin_suffix(disp_name));
    let (disp_init, disp_full) = build_pinyin_keys(display_name);
    let display_pinyin = format!("{disp_init} {disp_full}");
    (
        truncate_chars(&initials, 160),
        truncate_chars(&short_initials, 160),
        truncate_chars(&full, 320),
        display_pinyin,
    )
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        s.chars().take(max_chars).collect()
    }
}

fn build_pinyin_keys(text: &str) -> (String, String) {
    let mut initials = String::with_capacity(text.len());
    let mut full = String::with_capacity(text.len() * 2);
    for ch in text.chars() {
        if let Some(py) = ch.to_pinyin() {
            initials.push_str(py.first_letter());
            full.push_str(py.plain());
        } else if ch.is_ascii_alphanumeric() {
            let lo = ch.to_ascii_lowercase();
            initials.push(lo);
            full.push(lo);
        }
    }
    (initials, full)
}

fn strip_admin_suffix(name: &str) -> &str {
    const SUFFIXES: &[&str] = &[
        "特别行政区",
        "自治区",
        "自治州",
        "自治县",
        "街道办事处",
        "街道",
        "省",
        "市",
        "县",
        "区",
        "镇",
        "乡",
    ];
    let char_cnt = name.chars().count();
    for suf in SUFFIXES {
        if let Some(stripped) = name.strip_suffix(suf)
            && char_cnt > suf.chars().count() + 1
        {
            return stripped;
        }
    }
    name
}
