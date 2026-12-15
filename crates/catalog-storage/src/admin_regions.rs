//! 行政区划检索与矢量边界读取服务（对接 `cangling-map` MCP/REST 接口 + 本地只读 `admin.sqlite` 兜底）。
//!
//! 严格遵守 `AGENTS.md` 空间数据红线：
//! - 所有对外输出的区划包络框 `bbox` 与边界多边形 `geometry` 统一校验归一化为 `EPSG:4326` `[lon, lat]` 的合法 `MultiPolygon`。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    str::FromStr,
    sync::Arc,
    time::Duration,
};

use catalog_core::CatalogError;
use catalog_geo::NormalizedFootprint;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{
    Row, SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};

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
    /// 经过 `NormalizedFootprint` 清洗的 `EPSG:4326` GeoJSON `MultiPolygon`
    pub geometry: Value,
    pub area_km2: f64,
    pub revision: String,
    pub source: &'static str,
}

#[derive(Clone)]
struct LocalSqliteAdmin {
    pool: SqlitePool,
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
    remote: Option<RemoteCanglingMapClient>,
    local: Option<LocalSqliteAdmin>,
}

impl AdminRegionService {
    /// 初始化行政区划服务：可选远端 `cangling-map` 地址 + 可选本地只读 `admin.sqlite` 路径（支持自动探测）。
    pub async fn init(cangling_map_url: Option<&str>, explicit_sqlite_path: Option<&Path>) -> Self {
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
                        "已挂载本地只读 admin.sqlite 行政区划库"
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

        Self { remote, local }
    }

    pub fn is_available(&self) -> bool {
        self.remote.is_some() || self.local.is_some()
    }

    pub fn active_source_label(&self) -> Option<&'static str> {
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
            && !(2..=10).contains(&lv)
        {
            return Err(CatalogError::InvalidInput(
                "行政层级 level 须在 2..=10 之间".into(),
            ));
        }
        let clamped_limit = limit.clamp(1, 30);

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

    /// 按区划 `id`（以及可选 `revision`）读取完整 `EPSG:4326` 矢量边界多边形并执行反子午线与闭合性清洗。
    pub async fn get_boundary(
        &self,
        id: i64,
        revision: Option<&str>,
    ) -> Result<AdminRegionBoundaryResponse, CatalogError> {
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
            "未配置 cangling-map 服务地址且未发现本地 admin.sqlite 行政区划库".into(),
        ))
    }
}

fn resolve_sqlite_candidate(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit
        && !p.as_os_str().is_empty()
    {
        return Some(p.to_path_buf());
    }
    let candidates = [
        PathBuf::from("/data/admin.sqlite"),
        PathBuf::from("./data/admin.sqlite"),
        PathBuf::from("../cangling-map/data/admin.sqlite"),
        PathBuf::from("/zjs/satway/dev/cangling-map/data/admin.sqlite"),
    ];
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

        // 预加载全部省级(4)与地市级(5) 6 位行政代码映射（约 409 条，耗时 <5ms），用于自动补齐同名区县的省市前缀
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
            revision: Arc::from(revision),
            adcode_names: Arc::new(adcode_names),
        })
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

        // 若用户输入如 "河南 鼓楼" 或 "南京 鼓楼"，以最后一个词检索主表并按前置词过滤省市归属
        let primary_term = tokens.last().copied().unwrap_or(query);
        let parent_filters = if tokens.len() > 1 {
            &tokens[..tokens.len() - 1]
        } else {
            &[][..]
        };

        let escaped = primary_term
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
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
                [min_lon, min_lat, max_lon, max_lat],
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

        let payload: Value = resp
            .json()
            .await
            .map_err(|e| CatalogError::Internal(format!("解析 cangling-map /mcp 响应失败: {e}")))?;

        if let Some(err_msg) = payload.pointer("/error/message").and_then(Value::as_str) {
            return Err(CatalogError::Internal(format!(
                "cangling-map RPC 错误: {err_msg}"
            )));
        }
        if payload
            .pointer("/result/isError")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            let msg = payload
                .pointer("/result/content/0/text")
                .and_then(Value::as_str)
                .unwrap_or("区划查询失败");
            return Err(CatalogError::Internal(format!(
                "cangling-map 行政区划检索失败: {msg}"
            )));
        }

        let structured = if let Some(s) = payload.pointer("/result/structuredContent") {
            s.clone()
        } else if let Some(txt) = payload
            .pointer("/result/content/0/text")
            .and_then(Value::as_str)
        {
            serde_json::from_str(txt).map_err(|e| {
                CatalogError::Internal(format!("解析 cangling-map content 文本失败: {e}"))
            })?
        } else {
            return Err(CatalogError::Internal(
                "cangling-map /mcp 未返回 structuredContent".into(),
            ));
        };

        let revision = structured
            .get("revision")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();

        let raw_items: Vec<RemoteRegionItem> = serde_json::from_value(
            structured
                .get("regions")
                .cloned()
                .unwrap_or_else(|| json!([])),
        )
        .map_err(|e| CatalogError::Internal(format!("解析 cangling-map regions 列表失败: {e}")))?;

        let mut regions: Vec<AdminRegionSummary> = raw_items
            .into_iter()
            .map(|it| {
                build_region_summary(
                    it.id,
                    it.region_id,
                    it.name,
                    it.admin_level,
                    [it.min_lon, it.min_lat, it.max_lon, it.max_lat],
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
        if revision.len() != 64 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(CatalogError::InvalidInput(
                "revision 格式无效（期望 64 位十六进制摘要）".into(),
            ));
        }

        let url = format!(
            "{}/api/admin/regions/{}/{}/boundary.geojson",
            self.base_url, revision, id
        );
        let resp =
            self.http.get(&url).send().await.map_err(|e| {
                CatalogError::Internal(format!("拉取 cangling-map 区划边界失败: {e}"))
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
        9 | 10 => "村社",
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

    // 区县级及以上细分：同时尝试省 + 地市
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
}
