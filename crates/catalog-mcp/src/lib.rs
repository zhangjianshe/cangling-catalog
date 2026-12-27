//! `catalog-mcp` — 无状态 Streamable HTTP MCP 协议处理器
//!
//! 严格对齐 ImageBot 生态 (`cangling-keeper` & `cangling-map/docs/mcp.md`) 契约：
//! - 支持协议版本：`2025-03-26`、`2025-06-18`（Keeper 默认协商版本）、`2025-11-25`；
//! - 默认拒绝未知浏览器 `Origin`，不应用通配符 CORS；
//! - 严格防爆上下文：返回结构化摘要、`quicklookUrl` 及带 `SHA-256` 校验的 `footprintGeojsonUrl`，不向模型直接倾倒长篇坐标串。

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use catalog_core::{
    AvailabilityStatus, CatalogError, CatalogSearchFilter, CreateModelDatasetRequest, SensorType,
    hex_encode,
};
use catalog_storage::{CatalogRepository, PosixStorage};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-03-26", "2025-06-18", "2025-11-25"];
pub const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";

#[derive(Debug, Clone)]
pub struct McpConfig {
    pub public_base_url: String,
    pub allowed_origins: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Option<Value>,
}

#[derive(Debug, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Serialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
}

impl JsonRpcResponse {
    pub fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Value, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
            }),
        }
    }
}

/// 校验浏览器 Origin 白名单：无 Origin 的原生客户端（如 Keeper 后端）放行；有 Origin 必须精确命中白名单。
pub fn check_origin_allowed(origin: Option<&str>, allowed_origins: &[String]) -> bool {
    match origin {
        None => true,
        Some(orig) => {
            let trimmed = orig.trim();
            allowed_origins.iter().any(|allowed| allowed == trimmed)
        }
    }
}

pub fn check_protocol_version_header(version_header: Option<&str>) -> bool {
    match version_header {
        None => true,
        Some(v) => SUPPORTED_PROTOCOL_VERSIONS.contains(&v.trim()),
    }
}

/// 处理单条 MCP JSON-RPC 消息；若为通知（如 `notifications/initialized`）则返回 `Ok(None)`（HTTP 层返回 `202 Accepted`）。
pub async fn handle_mcp_request(
    raw_body: &[u8],
    cfg: &McpConfig,
    repo: Option<&CatalogRepository>,
    storage: Option<&PosixStorage>,
) -> Result<Option<JsonRpcResponse>, JsonRpcResponse> {
    let req: JsonRpcRequest = serde_json::from_slice(raw_body)
        .map_err(|e| JsonRpcResponse::err(Value::Null, -32700, format!("Parse error: {e}")))?;

    if req.jsonrpc != "2.0" {
        return Err(JsonRpcResponse::err(
            req.id.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: jsonrpc must be '2.0'",
        ));
    }

    match req.method.as_str() {
        "notifications/initialized" | "notifications/cancelled" => Ok(None),
        "ping" => {
            let id = req.id.unwrap_or(Value::Null);
            Ok(Some(JsonRpcResponse::ok(id, json!({}))))
        }
        "initialize" => {
            let id = req.id.unwrap_or(Value::Null);
            let requested = req
                .params
                .as_ref()
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_PROTOCOL_VERSION);
            let negotiated = if SUPPORTED_PROTOCOL_VERSIONS.contains(&requested) {
                requested
            } else {
                DEFAULT_PROTOCOL_VERSION
            };

            Ok(Some(JsonRpcResponse::ok(
                id,
                json!({
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "cangling-catalog",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
            )))
        }
        "tools/list" => {
            let id = req.id.unwrap_or(Value::Null);
            Ok(Some(JsonRpcResponse::ok(
                id,
                json!({
                    "tools": tool_definitions()
                }),
            )))
        }
        "tools/call" => {
            let id = req.id.unwrap_or(Value::Null);
            let params = req.params.ok_or_else(|| {
                JsonRpcResponse::err(id.clone(), -32602, "Missing params for tools/call")
            })?;
            let tool_name = params
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| JsonRpcResponse::err(id.clone(), -32602, "Missing tool name"))?;
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            let Some(repo) = repo else {
                return Ok(Some(tool_result_error(
                    id,
                    "Catalog database is not connected",
                )));
            };

            match dispatch_tool_call(tool_name, args, cfg, repo, storage).await {
                Ok(out) => {
                    let text =
                        serde_json::to_string(&out.structured).unwrap_or_else(|_| "{}".into());
                    let mut content = Vec::with_capacity(2);
                    if let Some((mime_type, b64_data)) = out.image_block {
                        content.push(json!({
                            "type": "image",
                            "data": b64_data,
                            "mimeType": mime_type
                        }));
                    }
                    content.push(json!({"type": "text", "text": text}));

                    Ok(Some(JsonRpcResponse::ok(
                        id,
                        json!({
                            "content": content,
                            "structuredContent": out.structured,
                            "isError": false
                        }),
                    )))
                }
                Err(CatalogError::InvalidInput(msg)) if msg.starts_with("未知的 MCP 工具:") => {
                    Err(JsonRpcResponse::err(id, -32602, msg))
                }
                Err(err) => Ok(Some(tool_result_error(id, &err.to_string()))),
            }
        }
        other => Err(JsonRpcResponse::err(
            req.id.unwrap_or(Value::Null),
            -32601,
            format!("Method not found: {other}"),
        )),
    }
}

fn tool_result_error(id: Value, message: &str) -> JsonRpcResponse {
    JsonRpcResponse::ok(
        id,
        json!({
            "content": [{"type": "text", "text": message}],
            "isError": true
        }),
    )
}

struct ToolCallPayload {
    structured: Value,
    image_block: Option<(&'static str, String)>,
}

impl ToolCallPayload {
    fn json_only(structured: Value) -> Self {
        Self {
            structured,
            image_block: None,
        }
    }
}

async fn dispatch_tool_call(
    tool_name: &str,
    args: Value,
    cfg: &McpConfig,
    repo: &CatalogRepository,
    storage: Option<&PosixStorage>,
) -> Result<ToolCallPayload, CatalogError> {
    let base = cfg.public_base_url.trim_end_matches('/');
    match tool_name {
        "list_constellations_and_satellites" => {
            let constellations = repo.list_constellations().await?;
            let satellites = repo.list_satellites().await?;
            Ok(ToolCallPayload::json_only(json!({
                "constellationCount": constellations.len(),
                "satelliteCount": satellites.len(),
                "constellations": constellations,
                "satellites": satellites,
            })))
        }
        "search_catalog_items" => {
            let filter = parse_mcp_search_args(&args)?;
            let hits = repo.search_items(&filter).await?;
            let items: Vec<Value> = hits
                .into_iter()
                .map(|hit| {
                    let item = hit.item;
                    json!({
                        "itemId": item.id,
                        "stacId": item.stac_id,
                        "satelliteId": item.satellite_id,
                        "constellation": item.constellation,
                        "sensorType": item.sensor_type.as_db_str(),
                        "acquisitionTime": item.acquisition_time.to_rfc3339(),
                        "gsdMeters": item.gsd,
                        "cloudCoverPct": item.cloud_cover,
                        "areaKm2": item.area_km2,
                        "bbox": item.bbox,
                        "overlapAreaKm2": hit.overlap_area_km2,
                        "aoiCoveragePct": hit.aoi_coverage_pct,
                        "availabilityStatus": item.availability_status.as_db_str(),
                        "quicklookUrl": if item.has_quicklook {
                            Some(format!("{base}/api/v1/items/{}/quicklook.webp", item.id))
                        } else {
                            None
                        },
                        "rasterTileUrlTemplate": if item.availability_status == AvailabilityStatus::LocalArchive {
                            Some(format!("{base}/tiles/raster/{}/{{z}}/{{x}}/{{y}}.webp", item.id))
                        } else {
                            None
                        }
                    })
                })
                .collect();

            Ok(ToolCallPayload::json_only(json!({
                "returnedCount": items.len(),
                "items": items
            })))
        }
        "get_catalog_item" => {
            let item_id = args
                .get("itemId")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    CatalogError::InvalidInput("get_catalog_item 需要提供 itemId".into())
                })?;

            let item = repo
                .get_item(item_id)
                .await?
                .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {item_id}")))?;
            let assets = repo.list_assets(item.id).await?;
            let offerings = repo.list_offerings(item.id).await?;

            // 计算完整边界 GeoJSON 字节数与 SHA-256，供 Keeper 下载校验并挂载到三维地球，不把原始顶点数组直接塞进提示词
            let feature = json!({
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
            let geojson_bytes = serde_json::to_vec(&feature).unwrap_or_default();
            let sha256 = hex_encode(&Sha256::digest(&geojson_bytes));

            Ok(ToolCallPayload::json_only(json!({
                "itemId": item.id,
                "stacId": item.stac_id,
                "satelliteId": item.satellite_id,
                "constellation": item.constellation,
                "sensorType": item.sensor_type.as_db_str(),
                "acquisitionTime": item.acquisition_time.to_rfc3339(),
                "bbox": item.bbox,
                "areaKm2": item.area_km2,
                "gsdMeters": item.gsd,
                "cloudCoverPct": item.cloud_cover,
                "offNadirDeg": item.off_nadir,
                "availabilityStatus": item.availability_status.as_db_str(),
                "properties": item.properties,
                "footprintGeojsonUrl": format!("{base}/api/v1/items/{}/footprint.geojson", item.id),
                "footprintBytes": geojson_bytes.len(),
                "footprintSha256": sha256,
                "assets": assets.into_iter().map(|a| json!({
                    "key": a.asset_key,
                    "role": a.asset_role,
                    "storageBackend": a.storage_backend.as_db_str(),
                    "href": if a.storage_backend.is_managed() {
                        format!("{base}/api/v1/items/{}/assets/{}", item.id, a.asset_key)
                    } else {
                        a.href
                    },
                    "mimeType": a.mime_type,
                    "fileSizeBytes": a.file_size_bytes,
                    "checksumSha256": a.checksum_sha256,
                })).collect::<Vec<_>>(),
                "offerings": offerings
            })))
        }
        "get_keeper_earth_overlay" => {
            let item_id = args
                .get("itemId")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    CatalogError::InvalidInput("get_keeper_earth_overlay 需要提供 itemId".into())
                })?;

            let item = repo
                .get_item(item_id)
                .await?
                .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {item_id}")))?;
            let assets = repo.list_assets(item.id).await?;
            let has_local_raster = assets.iter().any(|a| {
                a.storage_backend.is_managed()
                    && matches!(
                        a.asset_key.as_str(),
                        "visual_cog" | "analytic_cog" | "raw_archive"
                    )
            });
            let [w, s, e, n] = item.bbox;
            let crosses_antimeridian = (e - w) > 180.0;
            let supports_image_overlay = has_local_raster && !crosses_antimeridian;

            let center_lon = if crosses_antimeridian {
                180.0
            } else {
                0.5 * (w + e)
            };
            let center_lat = 0.5 * (s + n);
            let span_deg = (e - w).abs().min(360.0 - (e - w).abs()).max((n - s).abs());
            let camera_height_m = (span_deg * 111_320.0 * 2.2).clamp(3_500.0, 12_000_000.0);

            Ok(ToolCallPayload::json_only(json!({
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
        "inspect_item_quicklook" => {
            let item_id = args
                .get("itemId")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    CatalogError::InvalidInput("inspect_item_quicklook 需要提供 itemId".into())
                })?;
            let storage = storage.ok_or_else(|| {
                CatalogError::Internal("未挂载物理存储引擎，无法读取快视图".into())
            })?;

            let item = repo
                .get_item(item_id)
                .await?
                .ok_or_else(|| CatalogError::NotFound(format!("未找到影像条目: {item_id}")))?;
            let assets = repo.list_assets(item.id).await?;
            let ql_asset = assets
                .iter()
                .find(|a| a.asset_key == "quicklook" && a.storage_backend.is_managed())
                .ok_or_else(|| {
                    CatalogError::NotFound(format!("影像 {} 尚无本地 WebP 快视图", item.stac_id))
                })?;

            let bytes = storage.read_all(&ql_asset.href).await?;
            if bytes.len() > 4 * 1024 * 1024 {
                return Err(CatalogError::Conflict(format!(
                    "快视图体积 ({} bytes) 超出多模态单图预算上限 (4 MiB)",
                    bytes.len()
                )));
            }
            let b64 = BASE64.encode(&bytes);
            let structured = json!({
                "itemId": item.id,
                "stacId": item.stac_id,
                "satelliteId": item.satellite_id,
                "sensorType": item.sensor_type.as_db_str(),
                "acquisitionTime": item.acquisition_time.to_rfc3339(),
                "gsdMeters": item.gsd,
                "reportedCloudCoverPct": item.cloud_cover,
                "bbox": item.bbox,
                "quicklookBytes": bytes.len(),
                "quicklookUrl": format!("{base}/api/v1/items/{}/quicklook.webp", item.id),
            });

            Ok(ToolCallPayload {
                structured,
                image_block: Some(("image/webp", b64)),
            })
        }
        "create_model_dataset" => {
            let code = args
                .get("code")
                .and_then(Value::as_str)
                .ok_or_else(|| CatalogError::InvalidInput("需要提供数据集标识 code".into()))?;
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| CatalogError::InvalidInput("需要提供数据集名称 name".into()))?;
            let task_type = args
                .get("taskType")
                .and_then(Value::as_str)
                .unwrap_or("custom");
            let item_ids: Vec<String> = args
                .get("itemIds")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            if item_ids.is_empty() {
                return Err(CatalogError::InvalidInput(
                    "create_model_dataset 至少需要在 itemIds 中指定一景影像".into(),
                ));
            }
            let tile_size = args
                .get("tileSize")
                .and_then(Value::as_u64)
                .unwrap_or(512)
                .clamp(64, 4096);
            let overlap = args
                .get("overlap")
                .and_then(Value::as_u64)
                .unwrap_or(64)
                .clamp(0, 1024);
            let freeze = args.get("freeze").and_then(Value::as_bool).unwrap_or(true);

            let req = CreateModelDatasetRequest {
                code: code.to_string(),
                name: name.to_string(),
                task_type: task_type.to_string(),
                aoi_geojson: None,
                item_ids,
                filter_criteria: None,
                patch_spec: Some(json!({
                    "tile_size": tile_size,
                    "overlap": overlap,
                    "format": "png"
                })),
                default_role: args
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or("train")
                    .to_string(),
                freeze,
                description: None,
                is_public: false,
                region_code: None,
                region_name: None,
                region_id: None,
                region_revision: None,
                label_classes: None,
            };

            let ds = repo.create_model_dataset(&req, "mcp").await?;
            Ok(ToolCallPayload::json_only(json!({
                "datasetId": ds.dataset_id,
                "code": ds.code,
                "name": ds.name,
                "taskType": ds.task_type,
                "itemCount": ds.item_count,
                "isFrozen": ds.is_frozen,
                "manifestSha256": ds.manifest_sha256,
                "manifestUrl": format!("{base}/api/v1/model/datasets/{}/manifest", ds.code),
            })))
        }
        other => Err(CatalogError::InvalidInput(format!(
            "未知的 MCP 工具: {other}"
        ))),
    }
}

fn parse_mcp_search_args(args: &Value) -> Result<CatalogSearchFilter, CatalogError> {
    let bbox = if let Some(arr) = args.get("bounds").or_else(|| args.get("bbox")) {
        let vals = arr.as_array().ok_or_else(|| {
            CatalogError::InvalidInput("bounds 必须为 [west,south,east,north] 数组".into())
        })?;
        if vals.len() != 4 {
            return Err(CatalogError::InvalidInput("bounds 数组长度必须为 4".into()));
        }
        Some([
            vals[0]
                .as_f64()
                .ok_or_else(|| CatalogError::InvalidInput("west 非数字".into()))?,
            vals[1]
                .as_f64()
                .ok_or_else(|| CatalogError::InvalidInput("south 非数字".into()))?,
            vals[2]
                .as_f64()
                .ok_or_else(|| CatalogError::InvalidInput("east 非数字".into()))?,
            vals[3]
                .as_f64()
                .ok_or_else(|| CatalogError::InvalidInput("north 非数字".into()))?,
        ])
    } else {
        None
    };

    let start_datetime = parse_opt_rfc3339(args.get("startDatetime"))?;
    let end_datetime = parse_opt_rfc3339(args.get("endDatetime"))?;
    let sensor_type = match args.get("sensorType").and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => Some(SensorType::parse_db(s)?),
        _ => None,
    };
    let availability_status = match args.get("availabilityStatus").and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => Some(AvailabilityStatus::parse_db(s)?),
        _ => None,
    };
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|v| (v as u32).clamp(1, 50));

    Ok(CatalogSearchFilter {
        admin_region_id: args
            .get("adminRegionId")
            .or_else(|| args.get("admin_region_id"))
            .and_then(Value::as_i64),
        bbox,
        intersects: args.get("aoiGeojson").cloned(),
        start_datetime,
        end_datetime,
        sensor_type,
        constellation: args
            .get("constellation")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        satellite_id: args
            .get("satelliteId")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        max_gsd: args.get("maxGsd").and_then(Value::as_f64),
        max_cloud_cover: args.get("maxCloudCover").and_then(Value::as_f64),
        availability_status,
        limit,
    })
}

fn parse_opt_rfc3339(v: Option<&Value>) -> Result<Option<DateTime<Utc>>, CatalogError> {
    let Some(s) = v
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    DateTime::parse_from_rfc3339(s)
        .map(|dt| Some(dt.with_timezone(&Utc)))
        .map_err(|e| CatalogError::InvalidInput(format!("时间格式必须为 RFC3339 UTC: {e}")))
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "list_constellations_and_satellites",
            "description": "获取 ImageBot 全局编目中心已登记的商业与开源遥感星座、卫星及载荷分辨率字典。",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "search_catalog_items",
            "description": "按空间范围(bounds)、采集时间窗口、传感器模态(OPTICAL/SAR)、最高分辨率(maxGsd)与最大云量检索卫星影像编目，返回椭球有效覆盖率与预览链接。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "bounds": {
                        "type": "array",
                        "description": "WGS84 经纬度范围 [west, south, east, north]",
                        "items": { "type": "number" },
                        "minItems": 4,
                        "maxItems": 4
                    },
                    "startDatetime": { "type": "string", "description": "起始采集时间 (RFC3339, 如 2026-01-01T00:00:00Z)" },
                    "endDatetime": { "type": "string", "description": "截止采集时间 (RFC3339)" },
                    "sensorType": { "type": "string", "enum": ["OPTICAL", "SAR", "HYPERSPECTRAL", "VIDEO", "THERMAL"] },
                    "constellation": { "type": "string" },
                    "satelliteId": { "type": "string" },
                    "maxGsd": { "type": "number", "description": "允许的最大地面分辨率(米)，如 1.0 表示优于1米" },
                    "maxCloudCover": { "type": "number", "description": "允许的最大云量百分比 (0-100)" },
                    "availabilityStatus": { "type": "string", "enum": ["LOCAL_ARCHIVE", "REMOTE_CATALOG", "OFFLINE_TAPE"] },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "get_catalog_item",
            "description": "查询单景卫星影像的完整 STAC 元数据、资产清单及带 SHA-256 校验的原始边界 GeoJSON 下载地址（供 Keeper 加载至三维地球）。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "itemId": { "type": "string", "description": "影像 UUID 或 STAC ID" }
                },
                "required": ["itemId"],
                "additionalProperties": false
            }
        },
        {
            "name": "inspect_item_quicklook",
            "description": "返回单景影像的有界尺寸 WebP 快视图图像内容块 (image/webp)，供多模态视觉大模型直接看图验云与判读目标清晰度。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "itemId": { "type": "string", "description": "影像 UUID 或 STAC ID" }
                },
                "required": ["itemId"],
                "additionalProperties": false
            }
        },
        {
            "name": "get_keeper_earth_overlay",
            "description": "获取面向 Cangling Keeper 三维地球工作台 (earth-workbench) 的 EPSG:4326 北向上重投影透明 PNG/WebP 贴图地址、有序四角坐标 earthImagePolygon、精确矢量边界 GeoJSON 地址及推荐相机视角参数。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "itemId": { "type": "string", "description": "影像 UUID 或 STAC ID" }
                },
                "required": ["itemId"],
                "additionalProperties": false
            }
        },
        {
            "name": "create_model_dataset",
            "description": "将选定的一组影像创建并固化为不可变的 AI 模型训练/推理数据集版本快照（默认无损 PNG 切片配置）。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "code": { "type": "string", "description": "唯一数据集代码，如 henan-farmland-v1" },
                    "name": { "type": "string", "description": "数据集可读名称" },
                    "taskType": { "type": "string", "enum": ["buildings", "roads", "farmland", "crop_classification", "custom"] },
                    "itemIds": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                    "role": { "type": "string", "enum": ["train", "val", "test", "inference"] },
                    "tileSize": { "type": "integer", "minimum": 64, "maximum": 4096 },
                    "overlap": { "type": "integer", "minimum": 0, "maximum": 1024 },
                    "freeze": { "type": "boolean" }
                },
                "required": ["code", "name", "itemIds"],
                "additionalProperties": false
            }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn negotiates_keeper_2025_06_18_protocol_and_lists_tools() {
        let cfg = McpConfig {
            public_base_url: "http://127.0.0.1:7605".into(),
            allowed_origins: vec![],
        };

        let init_req = br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;
        let resp = handle_mcp_request(init_req, &cfg, None, None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(resp.result.unwrap()["protocolVersion"], "2025-06-18");

        let notif = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert!(
            handle_mcp_request(notif, &cfg, None, None)
                .await
                .unwrap()
                .is_none()
        );

        let list_req = br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;
        let list_resp = handle_mcp_request(list_req, &cfg, None, None)
            .await
            .unwrap()
            .unwrap();
        let tools = list_resp.result.unwrap()["tools"].as_array().unwrap().len();
        assert_eq!(tools, 6);
    }

    #[test]
    fn denies_untrusted_browser_origins_by_default() {
        assert!(check_origin_allowed(None, &[]));
        assert!(!check_origin_allowed(Some("https://evil.example"), &[]));
        assert!(check_origin_allowed(
            Some("http://127.0.0.1:4301"),
            &["http://127.0.0.1:4301".to_string()]
        ));
    }
}
