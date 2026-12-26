//! 外部标准 STAC API v1 编目同步适配器（`VENDOR_HARVEST`）
//!
//! 严格遵循 `AGENTS.md` 数据铁律：
//! 1. 外部 STAC Feature 几何统一经 `NormalizedFootprint` 校验为 `EPSG:4326 [lon, lat]`、切分 `±180°` 反子午线并按椭球面积计算 `area_km2`；
//! 2. 所有时间字段归一化为 `UTC TIMESTAMPTZ`；
//! 3. 计算 `canonical_hash` 实现跨渠道同景归并（不降级已有 `LOCAL_ARCHIVE`），并幂等维护 `imagery_offerings (vendor_code, vendor_scene_id)`。

use std::{collections::HashSet, net::IpAddr, time::Duration};

use catalog_core::{
    AvailabilityStatus, CatalogError, GeometryGranularity, ImageryAsset, ImageryItem,
    ImageryOffering, IngestJob, IngestJobStatus, SensorType, StacSyncFailure, StacSyncReport,
    StacSyncRequest, StacSyncedEntry, StorageBackendKind, compute_canonical_hash,
};
use catalog_geo::NormalizedFootprint;
use catalog_storage::CatalogRepository;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

const MAX_STAC_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

pub fn validate_stac_search_url(raw_url: &str) -> Result<reqwest::Url, CatalogError> {
    let trimmed = raw_url.trim();
    let url = reqwest::Url::parse(trimmed)
        .map_err(|e| CatalogError::InvalidInput(format!("非法 STAC Search URL: {e}")))?;

    if !matches!(url.scheme(), "http" | "https") {
        return Err(CatalogError::InvalidInput(
            "STAC Search URL 仅支持 http:// 或 https:// 协议".into(),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CatalogError::InvalidInput(
            "STAC Search URL 严禁内嵌用户名或密码凭据".into(),
        ));
    }
    let Some(host) = url.host_str() else {
        return Err(CatalogError::InvalidInput(
            "STAC Search URL 缺少有效主机名".into(),
        ));
    };

    // 拦截云厂商实例元数据链路本地地址防 SSRF
    if host.eq_ignore_ascii_case("metadata.google.internal") {
        return Err(CatalogError::InvalidInput(
            "禁止访问云实例元数据地址".into(),
        ));
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        let is_link_local = match ip {
            IpAddr::V4(v4) => v4.octets()[0] == 169 && v4.octets()[1] == 254,
            IpAddr::V6(v6) => (v6.segments()[0] & 0xffc0) == 0xfe80,
        };
        if is_link_local {
            return Err(CatalogError::InvalidInput(
                "禁止访问链路本地 (169.254.0.0/16) 元数据地址".into(),
            ));
        }
    }

    Ok(url)
}

/// 将单条外部 STAC 1.0+ Feature 清洗归一化为平台三层实体（`ImageryItem` + 远端 `ImageryAsset` + `ImageryOffering`）。
pub fn normalize_external_stac_feature(
    feature: &Value,
    vendor_code: &str,
    default_constellation: Option<&str>,
    default_satellite: Option<&str>,
) -> Result<(ImageryItem, Vec<ImageryAsset>, ImageryOffering), CatalogError> {
    let vendor_scene_id = feature
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| CatalogError::InvalidInput("STAC Feature 缺少非空字符串 id".into()))?
        .to_string();

    let props_obj = feature
        .get("properties")
        .and_then(Value::as_object)
        .ok_or_else(|| CatalogError::InvalidInput("STAC Feature 缺少 properties 对象".into()))?;

    // 1. 提取并校验空间几何（若 geometry 为空则尝试由 4 元素 bbox 构建多边形），强制切分 ±180° 反子午线
    let geom_val = match feature.get("geometry") {
        Some(g) if !g.is_null() => g.clone(),
        _ => bbox_to_polygon_geojson(feature.get("bbox"))?,
    };
    let footprint = NormalizedFootprint::from_geojson(&geom_val)?;

    // 2. 统一归一化采集时间为 UTC TIMESTAMPTZ
    let start_datetime = parse_opt_rfc3339(props_obj.get("start_datetime"))?;
    let end_datetime = parse_opt_rfc3339(props_obj.get("end_datetime"))?;
    let acquisition_time = parse_opt_rfc3339(props_obj.get("datetime"))?
        .or(start_datetime)
        .or(end_datetime)
        .ok_or_else(|| {
            CatalogError::InvalidInput(format!(
                "STAC Feature '{vendor_scene_id}' 缺少有效 datetime / start_datetime"
            ))
        })?;

    // 3. 识别星座、卫星与传感器模态
    let collection_raw = feature
        .get("collection")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let platform_raw = props_obj
        .get("platform")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let const_raw = props_obj
        .get("constellation")
        .and_then(Value::as_str)
        .unwrap_or_default();

    let (constellation, satellite_id, inferred_sensor, fallback_gsd, is_open_data) =
        classify_platform(
            collection_raw,
            const_raw,
            platform_raw,
            props_obj,
            default_constellation,
            default_satellite,
        );

    let gsd = extract_positive_gsd(props_obj, feature.get("assets"))
        .unwrap_or(fallback_gsd)
        .max(0.05);

    let cloud_cover = if inferred_sensor == SensorType::Sar {
        None
    } else {
        props_obj
            .get("eo:cloud_cover")
            .and_then(Value::as_f64)
            .map(|v| v.clamp(0.0, 100.0))
    };

    let off_nadir = props_obj
        .get("view:off_nadir")
        .and_then(Value::as_f64)
        .filter(|v| (0.0..=90.0).contains(v));
    let sun_elevation = props_obj.get("view:sun_elevation").and_then(Value::as_f64);
    let incidence_angle = props_obj
        .get("view:incidence_angle")
        .or_else(|| props_obj.get("sar:incidence_angle"))
        .and_then(Value::as_f64);

    let product_level = props_obj
        .get("processing:level")
        .or_else(|| props_obj.get("s2:product_type"))
        .or_else(|| props_obj.get("sar:product_type"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| Some("L2A".into()));

    // 4. 清洗并保留标准 STAC 1.0+ 属性，附加 `cangling:` 溯源扩展命名空间
    let mut clean_props = serde_json::Map::new();
    for (k, v) in props_obj {
        if k.starts_with("eo:")
            || k.starts_with("sar:")
            || k.starts_with("view:")
            || k.starts_with("sat:")
            || k.starts_with("proj:")
            || k.starts_with("s2:")
            || k.starts_with("mgrs:")
            || k.starts_with("landsat:")
            || k.starts_with("cangling:")
            || matches!(k.as_str(), "instruments" | "platform" | "constellation")
        {
            clean_props.insert(k.clone(), v.clone());
        }
    }
    let norm_vendor = normalize_vendor_code(vendor_code);
    clean_props.insert(
        "cangling:harvest_vendor".into(),
        Value::String(norm_vendor.clone()),
    );
    if !collection_raw.is_empty() {
        clean_props.insert(
            "cangling:source_collection".into(),
            Value::String(collection_raw.to_string()),
        );
    }

    let item_id = Uuid::new_v4();
    let [center_lon, center_lat] = footprint.center_lon_lat();
    let canonical_hash =
        compute_canonical_hash(&satellite_id, acquisition_time, center_lon, center_lat);
    let now = Utc::now();

    // 5. 提取有界的关键远端资产引用（快视图、真彩色 COG、主波段或元数据）
    let assets = extract_remote_stac_assets(item_id, acquisition_time, feature.get("assets"));
    let has_remote_preview = assets.iter().any(|a| {
        matches!(
            a.asset_key.as_str(),
            "remote_thumbnail" | "remote_rendered_preview" | "thumbnail" | "rendered_preview"
        )
    });

    let item = ImageryItem {
        id: item_id,
        stac_id: vendor_scene_id.clone(),
        canonical_hash: Some(canonical_hash),
        satellite_id,
        constellation,
        sensor_type: inferred_sensor,
        parent_strip_id: None,
        geometry_granularity: GeometryGranularity::Scene,
        product_level,
        acquisition_time,
        start_datetime,
        end_datetime,
        footprint_geojson: footprint.to_geojson(),
        bbox: footprint.bbox,
        area_km2: footprint.area_km2,
        gsd,
        cloud_cover,
        off_nadir,
        sun_elevation,
        incidence_angle,
        properties: Value::Object(clean_props),
        availability_status: AvailabilityStatus::RemoteCatalog,
        has_quicklook: has_remote_preview,
        is_visible: true,
        created_at: now,
        updated_at: now,
    };

    // 6. 构建渠道编目映射
    let offering = ImageryOffering {
        offering_id: Uuid::new_v4(),
        item_id,
        vendor_code: norm_vendor,
        vendor_scene_id,
        min_order_area_km2: if is_open_data { Some(0.0) } else { Some(25.0) },
        min_order_width_km: if is_open_data { Some(0.0) } else { Some(2.0) },
        unit_price_per_km2: if is_open_data { Some(0.0) } else { None },
        currency: "CNY".into(),
        delivery_sla_hours: if is_open_data { Some(0) } else { Some(24) },
        is_orderable: true,
    };

    Ok((item, assets, offering))
}

/// 调用外部 STAC API `/search` 端点并将命中的影像元数据幂等同步至本地编目库（`REMOTE_CATALOG` + `imagery_offerings`），同时登记 `VENDOR_HARVEST` 入库任务。
pub async fn sync_external_stac_search(
    repo: &CatalogRepository,
    req: &StacSyncRequest,
) -> Result<StacSyncReport, CatalogError> {
    sync_external_stac_search_inner(repo, req, true).await
}

/// 面向前端交互式按需在线检索的静默元数据缓存同步：不写入 `cc_ingest_jobs` 任务表，避免高频地图检索冲刷入库任务队列与统计。
pub async fn sync_external_stac_search_quiet(
    repo: &CatalogRepository,
    req: &StacSyncRequest,
) -> Result<StacSyncReport, CatalogError> {
    sync_external_stac_search_inner(repo, req, false).await
}

async fn sync_external_stac_search_inner(
    repo: &CatalogRepository,
    req: &StacSyncRequest,
    record_ingest_job: bool,
) -> Result<StacSyncReport, CatalogError> {
    let url = validate_stac_search_url(&req.search_url)?;
    let vendor_code = normalize_vendor_code(&req.vendor_code);
    let is_static_stac = {
        let p = url.path().to_ascii_lowercase();
        p.ends_with("/catalog.json") || p.ends_with("/collection.json")
    };
    let clamped_limit = if is_static_stac {
        req.limit.clamp(1, 500)
    } else {
        req.limit.clamp(1, 200)
    };

    let collections: Vec<String> = req
        .collections
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::limited(4))
        .user_agent(concat!("cangling-catalog/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| CatalogError::Internal(format!("初始化 STAC HTTP 客户端失败: {e}")))?;

    let (features_vec, total_wire_bytes) = if is_static_stac {
        fetch_static_stac_features(&client, &url, &collections, req.bbox, clamped_limit as usize)
            .await?
    } else {
        let mut body = serde_json::Map::new();
        body.insert("limit".into(), json!(clamped_limit));
        if !collections.is_empty() {
            body.insert("collections".into(), json!(collections));
        }
        if let Some(bbox) = req.bbox {
            body.insert("bbox".into(), json!(bbox));
        }
        if let Some(ref dt) = req.datetime
            && !dt.trim().is_empty()
        {
            body.insert("datetime".into(), json!(dt.trim()));
        }
        let only_sar = !collections.is_empty()
            && collections
                .iter()
                .all(|c| c.to_ascii_lowercase().contains("sentinel-1"));
        let pushed_cloud_query = if let Some(max_cc) = req.max_cloud_cover
            && (0.0..=100.0).contains(&max_cc)
            && !only_sar
        {
            body.insert(
                "query".into(),
                json!({
                    "eo:cloud_cover": { "lte": max_cc }
                }),
            );
            true
        } else {
            false
        };

        let mut resp = client
            .post(url.clone())
            .json(&Value::Object(body.clone()))
            .send()
            .await
            .map_err(|e| CatalogError::Internal(format!("请求外部 STAC Search 端点失败: {e}")))?;

        // 兼容未实现 STAC Query Extension 的极简外部端点：若带 query 返回 400 则自动去除 query 重试一次
        if resp.status() == reqwest::StatusCode::BAD_REQUEST && pushed_cloud_query {
            body.remove("query");
            resp = client
                .post(url.clone())
                .json(&Value::Object(body))
                .send()
                .await
                .map_err(|e| {
                    CatalogError::Internal(format!("重试外部 STAC Search 端点失败: {e}"))
                })?;
        }

        if !resp.status().is_success() {
            return Err(CatalogError::InvalidInput(format!(
                "外部 STAC 服务返回 HTTP {}",
                resp.status()
            )));
        }

        let mut raw_bytes = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| CatalogError::Internal(format!("读取外部 STAC 响应流失败: {e}")))?
        {
            if raw_bytes.len() + chunk.len() > MAX_STAC_RESPONSE_BYTES {
                return Err(CatalogError::InvalidInput(
                    "外部 STAC 单页响应超过 8 MiB 安全上限，请调小 limit".into(),
                ));
            }
            raw_bytes.extend_from_slice(&chunk);
        }

        let payload: Value = serde_json::from_slice(&raw_bytes)
            .map_err(|e| CatalogError::InvalidInput(format!("解析外部 STAC JSON 失败: {e}")))?;

        let arr = payload
            .get("features")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                CatalogError::InvalidInput(
                    "外部 STAC 响应缺少 FeatureCollection.features 数组".into(),
                )
            })?
            .clone();
        (arr, raw_bytes.len())
    };
    let features = &features_vec;

    let job_id = if record_ingest_job {
        let jid = Uuid::new_v4();
        let now = Utc::now();
        let harvest_job = IngestJob {
            job_id: jid,
            source_kind: "VENDOR_HARVEST".into(),
            source_ref: Some(url.to_string()),
            file_name: format!("{vendor_code}:{}", collections.join(",")),
            expected_bytes: Some(total_wire_bytes as i64),
            received_bytes: total_wire_bytes as i64,
            expected_sha256: None,
            staging_path: None,
            status: IngestJobStatus::Normalizing,
            target_item_id: None,
            error_message: None,
            review_context: json!({}),
            lease_expires_at: None,
            created_at: now,
            updated_at: now,
        };
        repo.create_ingest_job(&harvest_job).await?;
        Some(jid)
    } else {
        None
    };

    let mut items = Vec::with_capacity(features.len());
    let mut errors = Vec::new();

    for feat in features {
        let raw_id = feat
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("<unknown>")
            .to_string();

        match normalize_external_stac_feature(
            feat,
            &vendor_code,
            req.default_constellation.as_deref(),
            req.default_satellite_id.as_deref(),
        ) {
            Ok((item, assets, mut offering)) => {
                match repo.upsert_item_and_assets(&item, &assets).await {
                    Ok(final_item_id) => {
                        offering.item_id = final_item_id;
                        match repo.upsert_offering(&offering, Some(feat)).await {
                            Ok(offering_id) => {
                                items.push(StacSyncedEntry {
                                    vendor_scene_id: offering.vendor_scene_id,
                                    item_id: final_item_id,
                                    offering_id,
                                    satellite_id: item.satellite_id,
                                    area_km2: item.area_km2,
                                });
                            }
                            Err(err) => errors.push(StacSyncFailure {
                                vendor_scene_id: raw_id,
                                error: err.to_string(),
                            }),
                        }
                    }
                    Err(err) => errors.push(StacSyncFailure {
                        vendor_scene_id: raw_id,
                        error: err.to_string(),
                    }),
                }
            }
            Err(err) => errors.push(StacSyncFailure {
                vendor_scene_id: raw_id,
                error: err.to_string(),
            }),
        }
    }

    if let Some(jid) = job_id {
        let first_item = items.first().map(|e| e.item_id);
        let job_status = if items.is_empty() && !errors.is_empty() {
            IngestJobStatus::Failed
        } else {
            IngestJobStatus::Completed
        };
        let err_summary = if errors.is_empty() {
            None
        } else {
            Some(format!("部分条目失败 ({} 条)", errors.len()))
        };
        repo.update_ingest_job_status(jid, job_status, first_item, err_summary.as_deref())
            .await?;
    }

    Ok(StacSyncReport {
        search_url: url.to_string(),
        vendor_code,
        fetched_features: features.len(),
        synced_count: items.len(),
        failed_count: errors.len(),
        items,
        errors,
    })
}

async fn fetch_bounded_json(
    client: &reqwest::Client,
    url: &reqwest::Url,
) -> Result<(Value, usize), CatalogError> {
    let mut resp = client
        .get(url.clone())
        .send()
        .await
        .map_err(|e| CatalogError::Internal(format!("请求静态 STAC JSON ({url}) 失败: {e}")))?;
    if !resp.status().is_success() {
        return Err(CatalogError::InvalidInput(format!(
            "静态 STAC JSON ({url}) 返回 HTTP {}",
            resp.status()
        )));
    }
    let mut raw = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| CatalogError::Internal(format!("读取静态 STAC 响应流失败: {e}")))?
    {
        if raw.len() + chunk.len() > MAX_STAC_RESPONSE_BYTES {
            return Err(CatalogError::InvalidInput(
                "单个静态 STAC JSON 超过 8 MiB 安全上限".into(),
            ));
        }
        raw.extend_from_slice(&chunk);
    }
    let val: Value = serde_json::from_slice(&raw)
        .map_err(|e| CatalogError::InvalidInput(format!("解析静态 STAC JSON 失败: {e}")))?;
    Ok((val, raw.len()))
}

fn feature_intersects_bbox(feat: &Value, filter_bbox: [f64; 4]) -> bool {
    let Some(arr) = feat.get("bbox").and_then(Value::as_array) else {
        return true;
    };
    if arr.len() < 4 {
        return true;
    }
    let (Some(w), Some(s), Some(e), Some(n)) = (
        arr[0].as_f64(),
        arr[1].as_f64(),
        arr[if arr.len() >= 6 { 3 } else { 2 }].as_f64(),
        arr[if arr.len() >= 6 { 4 } else { 3 }].as_f64(),
    ) else {
        return true;
    };
    !(e < filter_bbox[0] || w > filter_bbox[2] || n < filter_bbox[1] || s > filter_bbox[3])
}

/// 并发抓取托管于对象存储的静态 STAC `catalog.json` / `collection.json`（如 Capella Open Data / Umbra Open Data）。
async fn fetch_static_stac_features(
    client: &reqwest::Client,
    root_url: &reqwest::Url,
    collections: &[String],
    bbox_filter: Option<[f64; 4]>,
    limit: usize,
) -> Result<(Vec<Value>, usize), CatalogError> {
    let (root_json, mut total_bytes) = fetch_bounded_json(client, root_url).await?;
    let links = root_json
        .get("links")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let kw_filters: Vec<String> = collections
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    let is_capella = root_url
        .as_str()
        .to_ascii_lowercase()
        .contains("capella-open-data");
    let explicit_non_geo = kw_filters
        .iter()
        .any(|k| k == "gec" || k == "slc" || k == "sicd" || k == "cphd");

    let mut item_urls: Vec<reqwest::Url> = Vec::new();
    let mut seen_items = HashSet::new();

    fn push_item_href(
        item_urls: &mut Vec<reqwest::Url>,
        seen_items: &mut HashSet<String>,
        is_capella: bool,
        explicit_non_geo: bool,
        base: &reqwest::Url,
        href: &str,
    ) {
        if is_capella && !explicit_non_geo && !href.contains("_GEO_") {
            return;
        }
        if let Ok(joined) = base.join(href)
            && let Ok(valid) = validate_stac_search_url(joined.as_str())
            && seen_items.insert(valid.as_str().to_string())
        {
            item_urls.push(valid);
        }
    }

    for lk in &links {
        if lk.get("rel").and_then(Value::as_str) == Some("item")
            && let Some(href) = lk.get("href").and_then(Value::as_str)
        {
            push_item_href(
                &mut item_urls,
                &mut seen_items,
                is_capella,
                explicit_non_geo,
                root_url,
                href,
            );
        }
    }

    if item_urls.is_empty() {
        let mut child_urls = Vec::new();
        for lk in &links {
            if lk.get("rel").and_then(Value::as_str) != Some("child") {
                continue;
            }
            let Some(href) = lk.get("href").and_then(Value::as_str) else {
                continue;
            };
            let title = lk.get("title").and_then(Value::as_str).unwrap_or("");
            if !kw_filters.is_empty() {
                let hay = format!("{} {}", href.to_ascii_lowercase(), title.to_ascii_lowercase());
                if !kw_filters.iter().any(|kw| hay.contains(kw)) {
                    continue;
                }
            }
            if let Ok(joined) = root_url.join(href)
                && let Ok(valid) = validate_stac_search_url(joined.as_str())
            {
                child_urls.push(valid);
                if child_urls.len() >= 30 {
                    break;
                }
            }
        }

        let mut child_set = tokio::task::JoinSet::new();
        for cu in child_urls {
            let cli = client.clone();
            child_set.spawn(async move {
                let res = fetch_bounded_json(&cli, &cu).await;
                (cu, res)
            });
        }
        while let Some(Ok((cu, Ok((cjson, cbytes))))) = child_set.join_next().await {
            total_bytes += cbytes;
            if let Some(clinks) = cjson.get("links").and_then(Value::as_array) {
                for lk in clinks {
                    if lk.get("rel").and_then(Value::as_str) == Some("item")
                        && let Some(href) = lk.get("href").and_then(Value::as_str)
                    {
                        push_item_href(
                            &mut item_urls,
                            &mut seen_items,
                            is_capella,
                            explicit_non_geo,
                            &cu,
                            href,
                        );
                    }
                }
            }
        }
    }

    let max_candidates = if bbox_filter.is_some() {
        limit.saturating_mul(8).clamp(limit, 800)
    } else {
        limit
    };
    if item_urls.len() > max_candidates {
        item_urls.truncate(max_candidates);
    }

    let mut features = Vec::with_capacity(limit.min(item_urls.len()));
    for wave in item_urls.chunks(16) {
        if features.len() >= limit {
            break;
        }
        let mut set = tokio::task::JoinSet::new();
        for iu in wave.iter().cloned() {
            let cli = client.clone();
            set.spawn(async move { fetch_bounded_json(&cli, &iu).await });
        }
        while let Some(joined) = set.join_next().await {
            if let Ok(Ok((feat, fbytes))) = joined {
                total_bytes += fbytes;
                if feat.get("type").and_then(Value::as_str) == Some("Feature") {
                    if let Some(bb) = bbox_filter
                        && !feature_intersects_bbox(&feat, bb)
                    {
                        continue;
                    }
                    features.push(feat);
                    if features.len() >= limit {
                        break;
                    }
                }
            }
        }
    }

    Ok((features, total_bytes))
}

fn normalize_vendor_code(raw: &str) -> String {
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
    if cleaned.trim_matches('_').is_empty() {
        "EXTERNAL_STAC".into()
    } else {
        cleaned.trim_matches('_').to_string()
    }
}

fn bbox_to_polygon_geojson(bbox_val: Option<&Value>) -> Result<Value, CatalogError> {
    let arr = bbox_val
        .and_then(Value::as_array)
        .filter(|a| a.len() >= 4)
        .ok_or_else(|| {
            CatalogError::InvalidInput("STAC Feature 既无 geometry 也无合法 bbox".into())
        })?;
    let w = arr[0]
        .as_f64()
        .ok_or_else(|| CatalogError::InvalidInput("bbox[0] 非数字".into()))?;
    let s = arr[1]
        .as_f64()
        .ok_or_else(|| CatalogError::InvalidInput("bbox[1] 非数字".into()))?;
    let (e, n) = if arr.len() >= 6 {
        (
            arr[3]
                .as_f64()
                .ok_or_else(|| CatalogError::InvalidInput("bbox[3] 非数字".into()))?,
            arr[4]
                .as_f64()
                .ok_or_else(|| CatalogError::InvalidInput("bbox[4] 非数字".into()))?,
        )
    } else {
        (
            arr[2]
                .as_f64()
                .ok_or_else(|| CatalogError::InvalidInput("bbox[2] 非数字".into()))?,
            arr[3]
                .as_f64()
                .ok_or_else(|| CatalogError::InvalidInput("bbox[3] 非数字".into()))?,
        )
    };
    Ok(json!({
        "type": "Polygon",
        "coordinates": [[[w, s], [e, s], [e, n], [w, n], [w, s]]]
    }))
}

fn parse_opt_rfc3339(val: Option<&Value>) -> Result<Option<DateTime<Utc>>, CatalogError> {
    let Some(s) = val
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    let dt = DateTime::parse_from_rfc3339(s)
        .map_err(|e| CatalogError::InvalidInput(format!("非法 RFC3339 时间戳 '{s}': {e}")))?;
    Ok(Some(dt.with_timezone(&Utc)))
}

pub(crate) fn classify_platform(
    collection: &str,
    constellation_prop: &str,
    platform_prop: &str,
    props: &serde_json::Map<String, Value>,
    default_constellation: Option<&str>,
    default_satellite: Option<&str>,
) -> (String, String, SensorType, f64, bool) {
    let has_sar_ext = props.keys().any(|k| k.starts_with("sar:"));
    let joined = format!(
        "{} {} {}",
        collection.to_ascii_lowercase(),
        constellation_prop.to_ascii_lowercase(),
        platform_prop.to_ascii_lowercase()
    );

    if joined.contains("sentinel-2")
        || platform_prop.eq_ignore_ascii_case("S2A")
        || platform_prop.eq_ignore_ascii_case("S2B")
        || platform_prop.eq_ignore_ascii_case("S2C")
    {
        let sat = if joined.contains("2b") {
            "S2B"
        } else if joined.contains("2c") {
            "S2C"
        } else {
            "S2A"
        };
        return (
            "SENTINEL-2".into(),
            sat.into(),
            SensorType::Optical,
            10.0,
            true,
        );
    }

    if joined.contains("sentinel-1")
        || platform_prop.eq_ignore_ascii_case("S1A")
        || platform_prop.eq_ignore_ascii_case("S1C")
    {
        let sat = if joined.contains("1c") {
            "S1C"
        } else if joined.contains("1b") {
            "S1B"
        } else {
            "S1A"
        };
        return ("SENTINEL-1".into(), sat.into(), SensorType::Sar, 10.0, true);
    }

    if joined.contains("landsat") {
        let sat = if joined.contains("landsat-9") || joined.contains("lc09") {
            "LANDSAT-9"
        } else {
            "LANDSAT-8"
        };
        return (
            "LANDSAT".into(),
            sat.into(),
            SensorType::Optical,
            30.0,
            true,
        );
    }

    if joined.contains("capella") {
        let sat = if !platform_prop.trim().is_empty() {
            platform_prop.trim().to_ascii_uppercase()
        } else {
            default_satellite
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("CAPELLA-14")
                .trim()
                .to_ascii_uppercase()
        };
        return (
            "CAPELLA".into(),
            sat.chars().take(32).collect(),
            SensorType::Sar,
            0.5,
            true,
        );
    }

    if joined.contains("iceye") {
        let sat = if !platform_prop.trim().is_empty() {
            platform_prop.trim().to_ascii_uppercase()
        } else {
            "ICEYE-X2".into()
        };
        return (
            "ICEYE".into(),
            sat.chars().take(32).collect(),
            SensorType::Sar,
            0.5,
            true,
        );
    }

    let sensor = if has_sar_ext
        || joined.contains("capella")
        || joined.contains("iceye")
        || joined.contains("gf3")
    {
        SensorType::Sar
    } else {
        SensorType::Optical
    };

    let constellation = default_constellation
        .filter(|s| !s.trim().is_empty())
        .or_else(|| (!constellation_prop.trim().is_empty()).then_some(constellation_prop))
        .or_else(|| (!collection.trim().is_empty()).then_some(collection))
        .unwrap_or("EXTERNAL")
        .trim()
        .to_ascii_uppercase();

    let satellite = default_satellite
        .filter(|s| !s.trim().is_empty())
        .or_else(|| (!platform_prop.trim().is_empty()).then_some(platform_prop))
        .unwrap_or(&constellation)
        .trim()
        .to_ascii_uppercase();

    (
        constellation.chars().take(32).collect(),
        satellite.chars().take(32).collect(),
        sensor,
        10.0,
        false,
    )
}

fn extract_positive_gsd(
    props: &serde_json::Map<String, Value>,
    assets_val: Option<&Value>,
) -> Option<f64> {
    if let Some(g) = props
        .get("gsd")
        .and_then(Value::as_f64)
        .filter(|v| *v > 0.0)
    {
        return Some(g);
    }
    let sar_range = props
        .get("sar:pixel_spacing_range")
        .and_then(Value::as_f64)
        .filter(|v| *v > 0.0);
    let sar_az = props
        .get("sar:pixel_spacing_azimuth")
        .and_then(Value::as_f64)
        .filter(|v| *v > 0.0);
    match (sar_range, sar_az) {
        (Some(r), Some(a)) => return Some(r.min(a)),
        (Some(r), None) => return Some(r),
        (None, Some(a)) => return Some(a),
        (None, None) => {}
    }
    if let Some(bands) = props.get("eo:bands").and_then(Value::as_array) {
        let min_band_gsd = bands
            .iter()
            .filter_map(|b| b.get("gsd").and_then(Value::as_f64))
            .filter(|v| *v > 0.0)
            .reduce(f64::min);
        if min_band_gsd.is_some() {
            return min_band_gsd;
        }
    }
    if let Some(assets) = assets_val.and_then(Value::as_object) {
        let min_asset_gsd = assets
            .values()
            .filter_map(|a| a.get("gsd").and_then(Value::as_f64))
            .filter(|v| *v > 0.0)
            .reduce(f64::min);
        if min_asset_gsd.is_some() {
            return min_asset_gsd;
        }
    }
    None
}

fn extract_remote_stac_assets(
    item_id: Uuid,
    item_acq_time: DateTime<Utc>,
    assets_val: Option<&Value>,
) -> Vec<ImageryAsset> {
    let Some(map) = assets_val.and_then(Value::as_object) else {
        return Vec::new();
    };

    let preferred_keys = [
        "thumbnail",
        "rendered_preview",
        "visual",
        "true_color",
        "red",
        "green",
        "blue",
        "nir",
        "B04",
        "B03",
        "B02",
        "B08",
        "vv",
        "vh",
        "hh",
        "hv",
        "VV",
        "VH",
        "HH",
        "HV",
        "GEO",
        "GEC",
        "analytic",
        "data",
        "scl",
        "granule_metadata",
    ];

    let mut out = Vec::new();
    for key in preferred_keys {
        if out.len() >= 10 {
            break;
        }
        let Some(obj) = map.get(key).and_then(Value::as_object) else {
            continue;
        };
        let Some(raw_href) = obj.get("href").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if !raw_href.starts_with("https://")
            && !raw_href.starts_with("http://")
            && !raw_href.starts_with("s3://")
        {
            continue;
        }
        let normalized_href = if let Some(rest) =
            raw_href.strip_prefix("https://capella-open-data.s3.amazonaws.com/")
        {
            format!("https://capella-open-data.s3.us-west-2.amazonaws.com/{rest}")
        } else if let Some(rest) = raw_href.strip_prefix("s3://capella-open-data/") {
            format!("https://capella-open-data.s3.us-west-2.amazonaws.com/{rest}")
        } else {
            raw_href.to_string()
        };
        let href = normalized_href.as_str();
        let mime_type = obj
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("application/octet-stream")
            .chars()
            .take(96)
            .collect::<String>();
        let role = obj
            .get("roles")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .and_then(Value::as_str)
            .unwrap_or(if key == "thumbnail" || key == "rendered_preview" {
                "thumbnail"
            } else {
                "data"
            })
            .chars()
            .take(32)
            .collect::<String>();
        let asset_key = if key == "thumbnail" || key == "rendered_preview" {
            format!("remote_{key}")
        } else {
            key.to_string()
        }
        .chars()
        .take(32)
        .collect::<String>();

        let backend = if href.starts_with("https://") || href.starts_with("s3://") {
            StorageBackendKind::OssPublic
        } else {
            StorageBackendKind::VendorProxy
        };

        let mut extra = serde_json::Map::new();
        if let Some(eo_b) = obj.get("eo:bands") {
            extra.insert("eo:bands".into(), eo_b.clone());
        }
        if let Some(ras_b) = obj.get("raster:bands") {
            extra.insert("raster:bands".into(), ras_b.clone());
        }

        out.push(ImageryAsset {
            asset_id: Uuid::new_v4(),
            item_id,
            item_acq_time,
            asset_key,
            asset_role: role,
            storage_backend: backend,
            href: href.to_string(),
            mime_type,
            file_size_bytes: obj.get("file:size").and_then(Value::as_i64),
            checksum_sha256: None,
            raster_meta: None,
            extra_metadata: Value::Object(extra),
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_sentinel2_stac_item_and_extracts_public_assets() {
        let feat = json!({
            "type": "Feature",
            "stac_version": "1.0.0",
            "id": "S2A_50SKA_20260815_0_L2A",
            "collection": "sentinel-2-l2a",
            "geometry": {
                "type": "Polygon",
                "coordinates": [[[114.0, 32.0], [115.0, 32.0], [115.0, 33.0], [114.0, 33.0], [114.0, 32.0]]]
            },
            "properties": {
                "datetime": "2026-08-15T03:05:11Z",
                "platform": "sentinel-2a",
                "constellation": "sentinel-2",
                "eo:cloud_cover": 3.4,
                "gsd": 10.0,
                "view:sun_elevation": 61.2,
                "mgrs:utm_zone": 50
            },
            "assets": {
                "thumbnail": {
                    "href": "https://earth-search.aws.element84.com/thumb.jpg",
                    "type": "image/jpeg",
                    "roles": ["thumbnail"]
                },
                "visual": {
                    "href": "https://sentinel-cogs.s3.us-west-2.amazonaws.com/TCI.tif",
                    "type": "image/tiff; application=geotiff; profile=cloud-optimized",
                    "roles": ["visual"]
                }
            }
        });

        let (item, assets, offering) =
            normalize_external_stac_feature(&feat, "earth-search", None, None).unwrap();
        assert_eq!(item.constellation, "SENTINEL-2");
        assert_eq!(item.satellite_id, "S2A");
        assert_eq!(item.sensor_type, SensorType::Optical);
        assert_eq!(item.availability_status, AvailabilityStatus::RemoteCatalog);
        assert_eq!(item.gsd, 10.0);
        assert_eq!(item.cloud_cover, Some(3.4));
        assert!(item.area_km2 > 9000.0 && item.area_km2 < 12000.0);
        assert_eq!(assets.len(), 2);
        assert_eq!(offering.vendor_code, "EARTH_SEARCH");
        assert_eq!(offering.unit_price_per_km2, Some(0.0));
    }

    #[test]
    fn splits_antimeridian_sar_stac_item_and_blocks_metadata_ssrf() {
        assert!(validate_stac_search_url("http://169.254.169.254/latest/meta-data").is_err());
        assert!(validate_stac_search_url("https://user:pwd@example.com/stac/search").is_err());
        assert!(
            validate_stac_search_url("https://earth-search.aws.element84.com/v1/search").is_ok()
        );

        let sar_feat = json!({
            "type": "Feature",
            "id": "S1A_IW_GRDH_ANTIMERIDIAN",
            "collection": "sentinel-1-grd",
            "geometry": {
                "type": "Polygon",
                "coordinates": [[[179.6, 12.0], [-179.6, 12.0], [-179.6, 12.8], [179.6, 12.8], [179.6, 12.0]]]
            },
            "properties": {
                "datetime": "2026-08-20T18:00:00+02:00",
                "platform": "sentinel-1a",
                "eo:cloud_cover": 50.0,
                "sar:frequency_band": "C",
                "sar:polarizations": ["VV", "VH"]
            },
            "assets": {}
        });

        let (item, _, _) =
            normalize_external_stac_feature(&sar_feat, "COPERNICUS", None, None).unwrap();
        assert_eq!(item.sensor_type, SensorType::Sar);
        assert_eq!(item.cloud_cover, None);
        assert_eq!(
            item.acquisition_time.to_rfc3339(),
            "2026-08-20T16:00:00+00:00"
        );
        let polys = item.footprint_geojson["coordinates"].as_array().unwrap();
        assert_eq!(polys.len(), 2, "跨 ±180° 反子午线几何必须切分为双多边形");
    }
}
