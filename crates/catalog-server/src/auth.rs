use std::{collections::HashMap, sync::Arc, time::Duration};

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use axum::http::{HeaderMap, header};
use catalog_core::CatalogError;
use catalog_storage::CatalogRepository;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use tokio::sync::{RwLock, Semaphore};
use uuid::Uuid;

use crate::ldap::{LdapAuthConfig, authenticate_ldap_user, change_ldap_user_password};

pub const ADMIN_USERNAME: &str = "admin";
pub const MACHINE_PRINCIPAL: &str = "machine";
pub const SESSION_COOKIE_NAME: &str = "cangling_catalog_session";
pub const SESSION_TTL_SECS: i64 = 2 * 60 * 60;
pub const LDAP_CONFIG_SETTING_KEY: &str = "ldap_auth_config";

/// 当前请求的操作主体（控制台登录账号、个人访问令牌 PAT 或机器 Token）
#[derive(Debug, Clone)]
pub struct Principal {
    pub username: String,
    pub role: String,
    pub display_name: Option<String>,
    pub auth_source: String,
    /// 若通过用户个人访问令牌（`clpat_...`）认证，记录该令牌的读写范围（`"read"` | `"write"`）；Cookie / 机器 Token 为 `None`。
    pub token_permission: Option<String>,
}

impl Principal {
    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }

    pub fn allows_write(&self) -> bool {
        self.token_permission.as_deref() != Some("read")
    }

    pub fn machine() -> Self {
        Self {
            username: MACHINE_PRINCIPAL.into(),
            role: "admin".into(),
            display_name: Some("机器接口".into()),
            auth_source: "machine".into(),
            token_permission: None,
        }
    }
}

#[derive(Debug, Default)]
struct InMemoryAuthStore {
    password_hash: Option<String>,
    sessions: HashMap<String, (String, DateTime<Utc>)>,
}

#[derive(Clone)]
pub struct AdminAuthService {
    repo: Option<CatalogRepository>,
    mem: Arc<RwLock<InMemoryAuthStore>>,
    ldap_cfg: Arc<RwLock<LdapAuthConfig>>,
    login_slots: Arc<Semaphore>,
    secure_cookies: bool,
}

impl AdminAuthService {
    pub async fn init(
        repo: Option<CatalogRepository>,
        bootstrap_password: Option<&str>,
        secure_cookies: bool,
    ) -> Result<Self, CatalogError> {
        let initial_ldap = if let Some(ref r) = repo {
            match r.get_system_setting_json(LDAP_CONFIG_SETTING_KEY).await? {
                Some(val) => serde_json::from_value::<LdapAuthConfig>(val).unwrap_or_default(),
                None => LdapAuthConfig::from_env_if_present().unwrap_or_default(),
            }
        } else {
            LdapAuthConfig::from_env_if_present().unwrap_or_default()
        };

        let svc = Self {
            repo,
            mem: Arc::new(RwLock::new(InMemoryAuthStore::default())),
            ldap_cfg: Arc::new(RwLock::new(initial_ldap)),
            login_slots: Arc::new(Semaphore::new(4)),
            secure_cookies,
        };

        if let Some(pwd) = bootstrap_password.map(str::trim).filter(|s| !s.is_empty()) {
            svc.sync_bootstrap_password(pwd).await?;
        } else if !svc.is_configured().await? {
            tracing::warn!(
                "Web 管理控制台尚未设置管理员密码；可通过环境变量 CATALOG_ADMIN_PASSWORD 或 `cangling-catalog reset-password --password <PWD>` 初始化"
            );
        }

        Ok(svc)
    }

    async fn sync_bootstrap_password(&self, password: &str) -> Result<(), CatalogError> {
        validate_password_strength(password)?;
        if self.current_password_hash().await?.is_some() {
            // 数据库中已存在管理员密码时保持现有密码（避免服务重启时覆盖通过 reset-password 或控制台修改的新密码）
            return Ok(());
        }
        self.reset_admin_password(password).await?;
        tracing::info!("已根据 CATALOG_ADMIN_PASSWORD 首次初始化管理员 (admin) Argon2id 凭据");
        Ok(())
    }

    pub async fn reset_admin_password(&self, new_password: &str) -> Result<(), CatalogError> {
        validate_password_strength(new_password)?;
        let pwd_owned = new_password.to_owned();
        let hash = tokio::task::spawn_blocking(move || hash_argon2_password(&pwd_owned))
            .await
            .map_err(|e| CatalogError::Internal(format!("Argon2 哈希线程异常: {e}")))??;

        if let Some(ref repo) = self.repo {
            repo.upsert_admin_password_and_clear_sessions(ADMIN_USERNAME, &hash)
                .await?;
        } else {
            let mut guard = self.mem.write().await;
            guard.password_hash = Some(hash);
            guard.sessions.clear();
        }
        Ok(())
    }

    pub async fn is_configured(&self) -> Result<bool, CatalogError> {
        if self.current_password_hash().await?.is_some() {
            return Ok(true);
        }
        let ldap = self.ldap_cfg.read().await;
        Ok(ldap.enabled && !ldap.url.trim().is_empty())
    }

    pub async fn get_ldap_config(&self) -> LdapAuthConfig {
        self.ldap_cfg.read().await.clone()
    }

    pub async fn update_ldap_config(
        &self,
        mut next: LdapAuthConfig,
        clear_manager_password: bool,
    ) -> Result<LdapAuthConfig, CatalogError> {
        {
            let cur = self.ldap_cfg.read().await;
            if clear_manager_password {
                next.manager_password.clear();
            } else if next.manager_password.is_empty() {
                next.manager_password = cur.manager_password.clone();
            }
        }
        next.url = next.url.trim().to_string();
        next.base_dn = next.base_dn.trim().to_string();
        next.manager_dn = next.manager_dn.trim().to_string();
        next.search_pattern = next.search_pattern.trim().to_string();
        next.default_role = next.default_role.trim().to_ascii_lowercase();
        if next.default_role.is_empty() {
            next.default_role = "user".to_string();
        }
        next.validate()?;

        if let Some(ref repo) = self.repo {
            let val = serde_json::to_value(&next)
                .map_err(|e| CatalogError::Internal(format!("序列化 LDAP 配置失败: {e}")))?;
            repo.set_system_setting_json(LDAP_CONFIG_SETTING_KEY, &val)
                .await?;
        }
        *self.ldap_cfg.write().await = next.clone();
        Ok(next)
    }

    async fn current_password_hash(&self) -> Result<Option<String>, CatalogError> {
        if let Some(ref repo) = self.repo {
            repo.get_admin_password_hash(ADMIN_USERNAME).await
        } else {
            Ok(self.mem.read().await.password_hash.clone())
        }
    }

    pub async fn login(
        &self,
        username: &str,
        password: &str,
    ) -> Result<Option<(String, Principal)>, CatalogError> {
        let _permit = self
            .login_slots
            .acquire()
            .await
            .map_err(|_| CatalogError::Internal("登录限流器已关闭".into()))?;

        let uname = username.trim().to_string();
        if uname.is_empty() || password.is_empty() {
            tokio::time::sleep(Duration::from_millis(300)).await;
            return Ok(None);
        }

        // 1. 先检查本地账号（auth_source == "local"）
        let local_row = if let Some(ref repo) = self.repo {
            repo.get_console_user_credential(&uname).await?
        } else if uname == ADMIN_USERNAME {
            self.mem
                .read()
                .await
                .password_hash
                .clone()
                .map(|h| (h, "admin".to_string(), None, false, "local".to_string()))
        } else {
            None
        };

        if let Some((stored_hash, role, display_name, is_disabled, auth_source)) = local_row {
            if is_disabled {
                tokio::time::sleep(Duration::from_millis(400)).await;
                return Ok(None);
            }
            if auth_source == "local" {
                let pwd_owned = password.to_owned();
                let matched = tokio::task::spawn_blocking(move || {
                    verify_argon2_password(&pwd_owned, &stored_hash)
                })
                .await
                .map_err(|e| CatalogError::Internal(format!("Argon2 验证任务失败: {e}")))?;
                if matched {
                    let token = self.issue_session(&uname).await?;
                    return Ok(Some((
                        token,
                        Principal {
                            username: uname,
                            role,
                            display_name,
                            auth_source: "local".into(),
                            token_permission: None,
                        },
                    )));
                }
                // 内置 admin 或已注册的本地账号口令不匹配时直接拒绝，禁止被外部同名 LDAP 账号碰撞接管
                tokio::time::sleep(Duration::from_millis(400)).await;
                return Ok(None);
            }
        }

        // 2. 若启用了 LDAP 统一认证，走 LDAP 子树检索 + 用户 DN Simple Bind
        let ldap_cfg = self.ldap_cfg.read().await.clone();
        if ldap_cfg.enabled && !ldap_cfg.url.trim().is_empty() {
            match authenticate_ldap_user(&ldap_cfg, &uname, password).await {
                Ok(Some(ldap_user)) => {
                    if ldap_user.username == ADMIN_USERNAME
                        || ldap_user.username == MACHINE_PRINCIPAL
                    {
                        return Err(CatalogError::Conflict(
                            "LDAP 账号标识与系统保留管理员账号冲突".into(),
                        ));
                    }
                    let (role, display_name) = if let Some(ref repo) = self.repo {
                        let (r, disp, is_disabled) = repo
                            .upsert_ldap_console_user(
                                &ldap_user.username,
                                &ldap_cfg.default_role,
                                ldap_user.display_name.as_deref(),
                                ldap_user.email.as_deref(),
                                &ldap_user.dn,
                            )
                            .await?;
                        if is_disabled {
                            tokio::time::sleep(Duration::from_millis(400)).await;
                            return Ok(None);
                        }
                        (r, disp)
                    } else {
                        (ldap_cfg.default_role.clone(), ldap_user.display_name)
                    };
                    let token = self.issue_session(&ldap_user.username).await?;
                    return Ok(Some((
                        token,
                        Principal {
                            username: ldap_user.username,
                            role,
                            display_name,
                            auth_source: "ldap".into(),
                            token_permission: None,
                        },
                    )));
                }
                Ok(None) => {}
                Err(err) => {
                    tracing::warn!("LDAP 登录校验异常 ({uname}): {err}");
                }
            }
        }

        tokio::time::sleep(Duration::from_millis(400)).await;
        Ok(None)
    }

    async fn issue_session(&self, username: &str) -> Result<String, CatalogError> {
        let token = Uuid::new_v4().to_string();
        let expires_at = Utc::now() + ChronoDuration::seconds(SESSION_TTL_SECS);
        if let Some(ref repo) = self.repo {
            repo.create_admin_session(&token, username, expires_at)
                .await?;
        } else {
            let mut guard = self.mem.write().await;
            let now = Utc::now();
            guard.sessions.retain(|_, (_, exp)| *exp > now);
            guard
                .sessions
                .insert(token.clone(), (username.to_string(), expires_at));
        }
        Ok(token)
    }

    /// 修改当前登录账号自己的密码（本地账号更新 Argon2id 哈希；LDAP 账号通过 Simple Bind + RFC 3062 同步更新企业目录口令）。
    pub async fn change_password(
        &self,
        username: &str,
        current_password: &str,
        new_password: &str,
    ) -> Result<Option<String>, CatalogError> {
        validate_password_strength(new_password)?;
        let _permit = self
            .login_slots
            .acquire()
            .await
            .map_err(|_| CatalogError::Internal("登录限流器已关闭".into()))?;

        let stored_hash = if let Some(ref repo) = self.repo {
            match repo.get_console_user_credential(username).await? {
                Some((_, _, _, is_disabled, _)) if is_disabled => {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    return Ok(None);
                }
                Some((_, _, _, _, src)) if src == "ldap" => {
                    let known_dn = repo.get_console_user_ldap_dn(username).await?;
                    let ldap_cfg = self.ldap_cfg.read().await.clone();
                    let ok = change_ldap_user_password(
                        &ldap_cfg,
                        username,
                        known_dn.as_deref(),
                        current_password,
                        new_password,
                    )
                    .await?;
                    if !ok {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        return Ok(None);
                    }
                    repo.clear_user_sessions(username).await?;
                    return self.issue_session(username).await.map(Some);
                }
                Some((h, _, _, _, _)) => Some(h),
                None => None,
            }
        } else if username == ADMIN_USERNAME {
            self.mem.read().await.password_hash.clone()
        } else {
            None
        };
        let Some(stored_hash) = stored_hash else {
            tokio::time::sleep(Duration::from_millis(400)).await;
            return Ok(None);
        };

        let cur_owned = current_password.to_owned();
        let matched =
            tokio::task::spawn_blocking(move || verify_argon2_password(&cur_owned, &stored_hash))
                .await
                .map_err(|e| CatalogError::Internal(format!("Argon2 验证任务失败: {e}")))?;

        if !matched {
            tokio::time::sleep(Duration::from_millis(400)).await;
            return Ok(None);
        }

        if username == ADMIN_USERNAME {
            self.reset_admin_password(new_password).await?;
        } else {
            self.set_user_password(username, new_password).await?;
        }
        self.issue_session(username).await.map(Some)
    }

    /// 管理员创建账号。
    pub async fn create_user(
        &self,
        username: &str,
        password: &str,
        role: &str,
        display_name: Option<&str>,
    ) -> Result<(), CatalogError> {
        let repo = self
            .repo
            .as_ref()
            .ok_or_else(|| CatalogError::Conflict("无数据库模式不支持多账号".into()))?;
        let uname = username.trim();
        if uname.len() < 2
            || uname.len() > 32
            || !uname
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
        {
            return Err(CatalogError::InvalidInput(
                "用户名须为 2~32 位字母、数字、下划线、连字符或点".into(),
            ));
        }
        if uname == MACHINE_PRINCIPAL {
            return Err(CatalogError::InvalidInput(
                "用户名 machine 为系统保留".into(),
            ));
        }
        if role != "admin" && role != "user" {
            return Err(CatalogError::InvalidInput(
                "角色仅支持 admin 或 user".into(),
            ));
        }
        validate_password_strength(password)?;
        let pwd_owned = password.to_owned();
        let hash = tokio::task::spawn_blocking(move || hash_argon2_password(&pwd_owned))
            .await
            .map_err(|e| CatalogError::Internal(format!("Argon2 哈希线程异常: {e}")))??;
        let dn = display_name.map(str::trim).filter(|s| !s.is_empty());
        repo.create_console_user(uname, &hash, role, dn).await
    }

    /// 重置指定账号密码（同时注销其全部会话）。
    pub async fn set_user_password(
        &self,
        username: &str,
        new_password: &str,
    ) -> Result<(), CatalogError> {
        validate_password_strength(new_password)?;
        if username == ADMIN_USERNAME {
            return self.reset_admin_password(new_password).await;
        }
        let repo = self
            .repo
            .as_ref()
            .ok_or_else(|| CatalogError::Conflict("无数据库模式不支持多账号".into()))?;
        if let Some((_, _, _, _, src)) = repo.get_console_user_credential(username).await?
            && src == "ldap"
        {
            return Err(CatalogError::Conflict(
                "LDAP 统一认证账号由企业目录托管口令，不支持在本地重置密码".into(),
            ));
        }
        let pwd_owned = new_password.to_owned();
        let hash = tokio::task::spawn_blocking(move || hash_argon2_password(&pwd_owned))
            .await
            .map_err(|e| CatalogError::Internal(format!("Argon2 哈希线程异常: {e}")))??;
        repo.set_console_user_password(username, &hash).await
    }

    pub async fn validate_request_cookie(
        &self,
        headers: &HeaderMap,
    ) -> Result<Option<Principal>, CatalogError> {
        let Some(token) = extract_session_cookie(headers) else {
            return Ok(None);
        };
        let new_expires = Utc::now() + ChronoDuration::seconds(SESSION_TTL_SECS);
        if let Some(ref repo) = self.repo {
            Ok(repo
                .validate_and_touch_admin_session(token, new_expires)
                .await?
                .map(|(username, role, display_name, auth_source)| Principal {
                    username,
                    role,
                    display_name,
                    auth_source,
                    token_permission: None,
                }))
        } else {
            let mut guard = self.mem.write().await;
            let now = Utc::now();
            if let Some((user, exp)) = guard.sessions.get_mut(token)
                && *exp > now
            {
                *exp = new_expires;
                return Ok(Some(Principal {
                    username: user.clone(),
                    role: "admin".into(),
                    display_name: None,
                    auth_source: "local".into(),
                    token_permission: None,
                }));
            }
            guard.sessions.remove(token);
            Ok(None)
        }
    }

    pub async fn logout_headers(&self, headers: &HeaderMap) -> Result<(), CatalogError> {
        if let Some(token) = extract_session_cookie(headers) {
            if let Some(ref repo) = self.repo {
                repo.delete_admin_session(token).await?;
            } else {
                self.mem.write().await.sessions.remove(token);
            }
        }
        Ok(())
    }

    pub fn build_session_set_cookie(&self, token: &str) -> String {
        let secure_flag = if self.secure_cookies { "; Secure" } else { "" };
        format!(
            "{SESSION_COOKIE_NAME}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_TTL_SECS}{secure_flag}"
        )
    }

    pub fn build_clear_session_cookie(&self) -> String {
        let secure_flag = if self.secure_cookies { "; Secure" } else { "" };
        format!("{SESSION_COOKIE_NAME}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0{secure_flag}")
    }
}

pub fn extract_session_cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .map(str::trim)
        .find_map(|part| part.strip_prefix("cangling_catalog_session="))
        .filter(|v| !v.is_empty())
}

fn validate_password_strength(password: &str) -> Result<(), CatalogError> {
    if password.chars().count() < 8 {
        return Err(CatalogError::InvalidInput(
            "密码长度不得少于 8 个字符".into(),
        ));
    }
    Ok(())
}

fn hash_argon2_password(password: &str) -> Result<String, CatalogError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| CatalogError::Internal(format!("生成 Argon2id 密码哈希失败: {e}")))
}

fn verify_argon2_password(password: &str, stored_hash: &str) -> bool {
    PasswordHash::new(stored_hash).ok().is_some_and(|parsed| {
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    })
}
