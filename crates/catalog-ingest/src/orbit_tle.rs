//! 公开卫星轨道根数（TLE）在线获取：优先 CelesTrak，失败回退 tle.ivanstanojevic.me；
//! 两种来源均严格校验校验位与 NORAD 编号一致性，杜绝误用其它卫星根数。

use std::time::Duration;

use catalog_core::CatalogError;
use catalog_geo::orbit::parse_tle;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct FetchedTle {
    pub name: Option<String>,
    pub line1: String,
    pub line2: String,
    pub source: &'static str,
}

pub async fn fetch_tle_online(norad_id: i32) -> Result<FetchedTle, CatalogError> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .user_agent(concat!("cangling-catalog/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| CatalogError::Internal(format!("初始化轨道根数 HTTP 客户端失败: {e}")))?;

    let last_err;
    let celestrak =
        format!("https://celestrak.org/NORAD/elements/gp.php?CATNR={norad_id}&FORMAT=TLE");
    match client.get(&celestrak).send().await {
        Ok(resp) if resp.status().is_success() => {
            let body = resp.text().await.unwrap_or_default();
            let lines: Vec<&str> = body
                .lines()
                .map(str::trim_end)
                .filter(|l| !l.trim().is_empty())
                .collect();
            match lines.iter().position(|l| l.starts_with("1 ")) {
                Some(i) if i + 1 < lines.len() => {
                    let name = (i > 0).then(|| lines[i - 1].trim().chars().take(64).collect());
                    match parse_tle(lines[i], lines[i + 1]) {
                        Ok(t) if i64::from(t.norad_id) == i64::from(norad_id) => {
                            return Ok(FetchedTle {
                                name,
                                line1: lines[i].to_string(),
                                line2: lines[i + 1].to_string(),
                                source: "CELESTRAK",
                            });
                        }
                        Ok(_) => last_err = "CelesTrak 返回的卫星编号不匹配".to_string(),
                        Err(e) => last_err = format!("CelesTrak 根数解析失败: {e}"),
                    }
                }
                _ => last_err = format!("CelesTrak 未找到 NORAD {norad_id} 的轨道根数"),
            }
        }
        Ok(resp) => last_err = format!("CelesTrak HTTP {}", resp.status()),
        Err(e) => last_err = format!("CelesTrak 请求失败: {e}"),
    }

    let fallback = format!("https://tle.ivanstanojevic.me/api/tle/{norad_id}");
    if let Ok(resp) = client.get(&fallback).send().await
        && resp.status().is_success()
        && let Ok(v) = resp.json::<Value>().await
        && let (Some(l1), Some(l2)) = (
            v.get("line1").and_then(Value::as_str),
            v.get("line2").and_then(Value::as_str),
        )
        && let Ok(t) = parse_tle(l1, l2)
        && i64::from(t.norad_id) == i64::from(norad_id)
    {
        return Ok(FetchedTle {
            name: v
                .get("name")
                .and_then(Value::as_str)
                .map(|s| s.chars().take(64).collect()),
            line1: l1.trim_end().to_string(),
            line2: l2.trim_end().to_string(),
            source: "TLE_API",
        });
    }

    Err(CatalogError::Internal(format!(
        "获取公开轨道根数失败（{last_err}）"
    )))
}
