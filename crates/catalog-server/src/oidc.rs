use std::{collections::HashSet, sync::Arc};

use auth_sdk::CanglingAuthClient;
use axum::http::{HeaderMap, header};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use catalog_core::CatalogError;
use chrono::Utc;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::auth::{MACHINE_PRINCIPAL, Principal};

type HmacSha256 = Hmac<Sha256>;

pub const OIDC_TX_COOKIE_NAME: &str = "cc_oidc_tx";
pub const OIDC_SESSION_COOKIE_NAME: &str = "cc_oidc_sess";
pub const OIDC_TX_TTL_SECS: i64 = 300;
pub const OIDC_SESSION_MARKER_TTL_SECS: i64 = 2 * 60 * 60;
pub const DEFAULT_OIDC_SCOPES: &str = "openid profile email roles org catalog:read catalog:write";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OidcParamsStored {
    #[serde(default)]
    pub enabled: bool,
    /// 如 `https://auth.cangling.cn` 或 `http://127.0.0.1:7608`
    #[serde(default)]
    pub issuer_url: String,
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
    #[serde(default = "default_oidc_scopes")]
    pub scopes: String,
    /// OIDC `roles` 声明中匹配该角色名时授予 Catalog `admin` 权限
    #[serde(default = "default_admin_role_claim")]
    pub admin_role: String,
    /// 未命中 `admin_role` 时授予的默认角色（`user` 或 `admin`）
    #[serde(default = "default_oidc_fallback_role")]
    pub default_role: String,
    /// 每次 SSO 登录是否按最新 OIDC `roles` 声明同步角色
    #[serde(default = "default_true")]
    pub sync_role_on_login: bool,
    /// 点击顶栏「登录」按钮时是否直接跳转统一认证中心（免弹本地登录框）
    #[serde(default)]
    pub auto_redirect: bool,
}

fn default_oidc_scopes() -> String {
    DEFAULT_OIDC_SCOPES.to_string()
}

fn default_admin_role_claim() -> String {
    "admin".to_string()
}

fn default_oidc_fallback_role() -> String {
    "user".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for OidcParamsStored {
    fn default() -> Self {
        Self {
            enabled: false,
            issuer_url: String::new(),
            client_id: String::new(),
            client_secret: None,
            scopes: default_oidc_scopes(),
            admin_role: default_admin_role_claim(),
            default_role: default_oidc_fallback_role(),
            sync_role_on_login: true,
            auto_redirect: false,
        }
    }
}

impl OidcParamsStored {
    pub fn from_env() -> Self {
        let issuer_url = std::env::var("CATALOG_OIDC_ISSUER_URL")
            .unwrap_or_default()
            .trim()
            .trim_end_matches('/')
            .to_string();
        let client_id = std::env::var("CATALOG_OIDC_CLIENT_ID")
            .unwrap_or_default()
            .trim()
            .to_string();
        let client_secret = std::env::var("CATALOG_OIDC_CLIENT_SECRET")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let scopes = std::env::var("CATALOG_OIDC_SCOPES")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(default_oidc_scopes);
        let admin_role = std::env::var("CATALOG_OIDC_ADMIN_ROLE")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(default_admin_role_claim);
        let default_role = std::env::var("CATALOG_OIDC_DEFAULT_ROLE")
            .ok()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|r| r == "user" || r == "admin")
            .unwrap_or_else(default_oidc_fallback_role);
        let auto_redirect = std::env::var("CATALOG_OIDC_AUTO_REDIRECT")
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);
        let enabled = match std::env::var("CATALOG_OIDC_ENABLED") {
            Ok(v) => !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no"),
            Err(_) => !issuer_url.is_empty() && !client_id.is_empty(),
        };

        Self {
            enabled,
            issuer_url,
            client_id,
            client_secret,
            scopes,
            admin_role,
            default_role,
            sync_role_on_login: true,
            auto_redirect,
        }
    }

    pub fn is_effective(&self) -> bool {
        self.enabled && !self.issuer_url.trim().is_empty() && !self.client_id.trim().is_empty()
    }

    pub fn validate(&self) -> Result<(), CatalogError> {
        if self.default_role != "user" && self.default_role != "admin" {
            return Err(CatalogError::InvalidInput(
                "OIDC 默认角色仅支持 user 或 admin".into(),
            ));
        }
        let iss = self.issuer_url.trim();
        if self.enabled {
            if iss.is_empty() {
                return Err(CatalogError::InvalidInput(
                    "启用 OIDC 统一身份认证时必须填写 Issuer 服务地址（如 https://auth.cangling.cn）".into(),
                ));
            }
            if self.client_id.trim().is_empty() {
                return Err(CatalogError::InvalidInput(
                    "启用 OIDC 统一身份认证时必须填写 Client ID".into(),
                ));
            }
        }
        if !iss.is_empty() && !(iss.starts_with("https://") || iss.starts_with("http://")) {
            return Err(CatalogError::InvalidInput(
                "OIDC Issuer 地址必须以 https:// 或 http:// 开头".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct OidcBrowserTx {
    pub state: String,
    pub nonce: String,
    pub code_verifier: String,
    pub redirect_uri: String,
    pub exp: i64,
    /// 由弹窗（window.open）发起的登录：回调返回结果页并通知发起页，而非整页跳转。
    #[serde(default)]
    pub popup: bool,
}

struct OidcRuntimeInner {
    cfg: OidcParamsStored,
    cached_client: Option<(String, CanglingAuthClient)>,
}

#[derive(Clone)]
pub struct OidcRuntimeHandle {
    inner: Arc<RwLock<OidcRuntimeInner>>,
    cookie_hmac_key: Arc<[u8; 32]>,
    secure_cookies: bool,
}

impl OidcRuntimeHandle {
    pub fn new(initial: OidcParamsStored, secure_cookies: bool) -> Self {
        let mut key = [0u8; 32];
        let u1 = Uuid::new_v4();
        let u2 = Uuid::new_v4();
        key[..16].copy_from_slice(u1.as_bytes());
        key[16..].copy_from_slice(u2.as_bytes());
        Self {
            inner: Arc::new(RwLock::new(OidcRuntimeInner {
                cfg: initial,
                cached_client: None,
            })),
            cookie_hmac_key: Arc::new(key),
            secure_cookies,
        }
    }

    pub async fn current_config(&self) -> OidcParamsStored {
        self.inner.read().await.cfg.clone()
    }

    pub async fn update_config(&self, next: OidcParamsStored) {
        let mut guard = self.inner.write().await;
        let issuer_changed = guard.cfg.issuer_url.trim() != next.issuer_url.trim();
        if !next.is_effective() || issuer_changed {
            guard.cached_client = None;
        }
        guard.cfg = next;
    }

    pub async fn get_or_discover(&self) -> Result<(OidcParamsStored, CanglingAuthClient), CatalogError> {
        let cfg = {
            let guard = self.inner.read().await;
            if !guard.cfg.is_effective() {
                return Err(CatalogError::Conflict(
                    "系统当前未启用 OIDC 统一身份认证".into(),
                ));
            }
            let iss = guard.cfg.issuer_url.trim().trim_end_matches('/');
            if let Some((ref cached_iss, ref client)) = guard.cached_client
                && cached_iss == iss
            {
                return Ok((guard.cfg.clone(), client.clone()));
            }
            guard.cfg.clone()
        };

        let iss = cfg.issuer_url.trim().trim_end_matches('/').to_string();
        let client = CanglingAuthClient::discover(&iss)
            .await
            .map_err(|e| CatalogError::Internal(format!("连接 OIDC 认证中心 ({iss}) 失败: {e}")))?;

        let mut guard = self.inner.write().await;
        if guard.cfg.issuer_url.trim().trim_end_matches('/') == iss {
            guard.cached_client = Some((iss, client.clone()));
        }
        Ok((cfg, client))
    }

    pub fn build_tx_set_cookie(&self, tx: &OidcBrowserTx) -> Result<String, CatalogError> {
        let payload = serde_json::to_vec(tx)
            .map_err(|e| CatalogError::Internal(format!("序列化 OIDC 事务失败: {e}")))?;
        let payload_b64 = URL_SAFE_NO_PAD.encode(&payload);
        let mut mac = HmacSha256::new_from_slice(self.cookie_hmac_key.as_slice())
            .map_err(|_| CatalogError::Internal("初始化 OIDC HMAC 失败".into()))?;
        mac.update(payload_b64.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        let secure_flag = if self.secure_cookies { "; Secure" } else { "" };
        Ok(format!(
            "{OIDC_TX_COOKIE_NAME}={payload_b64}.{sig_b64}; HttpOnly; SameSite=Lax; Path=/; Max-Age={OIDC_TX_TTL_SECS}{secure_flag}"
        ))
    }

    pub fn build_tx_clear_cookie(&self) -> String {
        let secure_flag = if self.secure_cookies { "; Secure" } else { "" };
        format!("{OIDC_TX_COOKIE_NAME}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{secure_flag}")
    }

    pub fn build_session_marker_cookie(&self, marker_or_id_token: &str) -> String {
        let secure_flag = if self.secure_cookies { "; Secure" } else { "" };
        let val = if marker_or_id_token.len() <= 3200
            && !marker_or_id_token.contains(';')
            && !marker_or_id_token.contains('\r')
            && !marker_or_id_token.contains('\n')
        {
            marker_or_id_token
        } else {
            "oidc"
        };
        format!(
            "{OIDC_SESSION_COOKIE_NAME}={val}; HttpOnly; SameSite=Lax; Path=/; Max-Age={OIDC_SESSION_MARKER_TTL_SECS}{secure_flag}"
        )
    }

    pub fn build_clear_session_marker_cookie(&self) -> String {
        let secure_flag = if self.secure_cookies { "; Secure" } else { "" };
        format!(
            "{OIDC_SESSION_COOKIE_NAME}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{secure_flag}"
        )
    }

    pub fn extract_session_marker<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        extract_named_cookie(headers, OIDC_SESSION_COOKIE_NAME)
    }

    /// 构造 OIDC RP-Initiated Logout 1.0 (`end_session_endpoint`) 浏览器登出跳转地址，
    /// 同步销毁 `cangling-auth` 上的 `ca_sso_sid` 单点登录会话并跳回编目中心。
    pub async fn build_rp_logout_url(
        &self,
        post_logout_redirect_uri: &str,
        id_token_hint: Option<&str>,
    ) -> Option<String> {
        let cfg = self.current_config().await;
        if !cfg.is_effective() {
            return None;
        }
        let end_session = match self.get_or_discover().await {
            Ok((_, client)) => {
                let ep = client.discovery().end_session_endpoint.trim();
                if ep.is_empty() {
                    format!("{}/oauth2/logout", cfg.issuer_url.trim().trim_end_matches('/'))
                } else {
                    ep.to_string()
                }
            }
            Err(_) => format!("{}/oauth2/logout", cfg.issuer_url.trim().trim_end_matches('/')),
        };

        let sep = if end_session.contains('?') { '&' } else { '?' };
        let mut url = format!(
            "{end_session}{sep}client_id={}&post_logout_redirect_uri={}&state=oidc_logout_ok",
            percent_encode_component(cfg.client_id.trim()),
            percent_encode_component(post_logout_redirect_uri),
        );
        if let Some(hint) = id_token_hint
            .map(str::trim)
            .filter(|t| t.split('.').count() == 3)
        {
            url.push_str("&id_token_hint=");
            url.push_str(&percent_encode_component(hint));
        }
        Some(url)
    }

    pub fn verify_tx_cookie(&self, headers: &HeaderMap) -> Result<OidcBrowserTx, CatalogError> {
        let raw = extract_named_cookie(headers, OIDC_TX_COOKIE_NAME).ok_or_else(|| {
            CatalogError::Unauthorized("OIDC 登录会话已过期或丢失，请重新发起登录".into())
        })?;
        let (payload_b64, sig_b64) = raw
            .split_once('.')
            .ok_or_else(|| CatalogError::Unauthorized("无效的 OIDC 事务 Cookie".into()))?;
        let expected_sig = URL_SAFE_NO_PAD
            .decode(sig_b64)
            .map_err(|_| CatalogError::Unauthorized("无效的 OIDC 事务签名编码".into()))?;
        let mut mac = HmacSha256::new_from_slice(self.cookie_hmac_key.as_slice())
            .map_err(|_| CatalogError::Internal("初始化 OIDC HMAC 失败".into()))?;
        mac.update(payload_b64.as_bytes());
        mac.verify_slice(&expected_sig)
            .map_err(|_| CatalogError::Unauthorized("OIDC 事务签名校验不通过".into()))?;

        let payload_bytes = URL_SAFE_NO_PAD
            .decode(payload_b64)
            .map_err(|_| CatalogError::Unauthorized("无效的 OIDC 事务负载".into()))?;
        let tx: OidcBrowserTx = serde_json::from_slice(&payload_bytes)
            .map_err(|_| CatalogError::Unauthorized("解析 OIDC 事务失败".into()))?;
        if tx.exp <= Utc::now().timestamp() {
            return Err(CatalogError::Unauthorized("OIDC 登录请求已超时，请重试".into()));
        }
        Ok(tx)
    }

    /// 离线校验 `cangling-auth` 签发的 Bearer JWT（支持用户 Access Token 与 M2M `client_credentials` 令牌）。
    pub async fn try_verify_bearer_jwt(&self, raw_token: &str) -> Result<Option<Principal>, CatalogError> {
        let tok = raw_token.trim();
        if tok.is_empty()
            || tok.starts_with("clpat_")
            || tok.starts_with("clds_")
            || tok.split('.').count() != 3
        {
            return Ok(None);
        }
        let is_effective = self.inner.read().await.cfg.is_effective();
        if !is_effective {
            return Ok(None);
        }
        let (cfg, client) = self.get_or_discover().await?;
        let claims = client
            .verify_access_token(tok, None)
            .await
            .map_err(|e| CatalogError::Unauthorized(format!("OIDC Bearer JWT 校验失败: {e}")))?;

        let scopes: HashSet<&str> = claims.scope.split_whitespace().collect();
        let aud_matches = claims.aud.contains(cfg.client_id.trim())
            || claims.client_id == cfg.client_id.trim()
            || scopes.contains("catalog:read")
            || scopes.contains("catalog:write")
            || scopes.contains("data:worker");
        if !aud_matches {
            return Err(CatalogError::Unauthorized(
                "OIDC JWT 受众 (aud) 或权限域 (scope) 不适用于当前编目服务".into(),
            ));
        }

        if claims.grant_type.as_deref() == Some("client_credentials") || scopes.contains("data:worker") {
            return Ok(Some(Principal {
                username: sanitize_oidc_username(
                    claims.preferred_username.as_deref().unwrap_or(&claims.sub),
                ),
                role: "admin".into(),
                display_name: Some("OIDC 服务终端".into()),
                auth_source: "oidc".into(),
                token_permission: Some("write".into()),
            }));
        }

        let is_admin = !cfg.admin_role.trim().is_empty()
            && claims
                .roles
                .as_ref()
                .is_some_and(|rs| rs.iter().any(|r| r == cfg.admin_role.trim()));
        let role = if is_admin {
            "admin".to_string()
        } else {
            cfg.default_role.clone()
        };
        let perm = if is_admin || scopes.contains("catalog:write") || !scopes.contains("catalog:read") {
            "write"
        } else {
            "read"
        };
        let raw_uname = claims
            .preferred_username
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&claims.sub);

        Ok(Some(Principal {
            username: sanitize_oidc_username(raw_uname),
            role,
            display_name: None,
            auth_source: "oidc".into(),
            token_permission: Some(perm.to_string()),
        }))
    }
}

pub fn sanitize_oidc_username(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .take(32)
        .collect();
    if cleaned.is_empty() || cleaned == MACHINE_PRINCIPAL {
        format!("oidc_{}", &Uuid::new_v4().simple().to_string()[..8])
    } else if cleaned.len() == 1 {
        format!("u_{cleaned}")
    } else {
        cleaned
    }
}

pub async fn probe_oidc_issuer(issuer_url: &str) -> Result<Value, CatalogError> {
    let iss = issuer_url.trim().trim_end_matches('/');
    if iss.is_empty() {
        return Err(CatalogError::InvalidInput("请先填写 OIDC Issuer 服务地址".into()));
    }
    let started = std::time::Instant::now();
    let client = CanglingAuthClient::discover(iss)
        .await
        .map_err(|e| CatalogError::InvalidInput(format!("探测 OIDC Discovery 失败: {e}")))?;
    let jwks = client
        .refresh_jwks()
        .await
        .map_err(|e| CatalogError::InvalidInput(format!("拉取 JWKS 公钥集失败: {e}")))?;
    let ms = started.elapsed().as_millis() as u64;
    let d = client.discovery();
    let algs = jwks
        .keys
        .iter()
        .map(|k| format!("{}:{}", k.alg, k.kid))
        .collect::<Vec<_>>();

    Ok(json!({
        "ok": true,
        "latency_ms": ms,
        "issuer": d.issuer,
        "authorization_endpoint": d.authorization_endpoint,
        "token_endpoint": d.token_endpoint,
        "jwks_keys_count": jwks.keys.len(),
        "jwks_kids": algs,
        "message": format!(
            "OIDC Discovery 连通正常 ({ms} ms) · Issuer: {} · 活跃验签公钥 {} 把 ({})",
            d.issuer,
            jwks.keys.len(),
            algs.join(", ")
        ),
    }))
}

fn percent_encode_component(raw: &str) -> String {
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

fn extract_named_cookie<'a>(headers: &'a HeaderMap, cookie_name: &str) -> Option<&'a str> {
    for val in headers.get_all(header::COOKIE) {
        let Ok(raw) = val.to_str() else {
            continue;
        };
        for part in raw.split(';') {
            let trimmed = part.trim();
            if let Some(rest) = trimmed.strip_prefix(cookie_name)
                && let Some(v) = rest.strip_prefix('=')
                && !v.trim().is_empty()
            {
                return Some(v.trim());
            }
        }
    }
    None
}
