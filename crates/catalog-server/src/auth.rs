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

pub const ADMIN_USERNAME: &str = "admin";
pub const SESSION_COOKIE_NAME: &str = "cangling_catalog_session";
pub const SESSION_TTL_SECS: i64 = 2 * 60 * 60;

#[derive(Debug, Default)]
struct InMemoryAuthStore {
    password_hash: Option<String>,
    sessions: HashMap<String, (String, DateTime<Utc>)>,
}

#[derive(Clone)]
pub struct AdminAuthService {
    repo: Option<CatalogRepository>,
    mem: Arc<RwLock<InMemoryAuthStore>>,
    login_slots: Arc<Semaphore>,
    secure_cookies: bool,
}

impl AdminAuthService {
    pub async fn init(
        repo: Option<CatalogRepository>,
        bootstrap_password: Option<&str>,
        secure_cookies: bool,
    ) -> Result<Self, CatalogError> {
        let svc = Self {
            repo,
            mem: Arc::new(RwLock::new(InMemoryAuthStore::default())),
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
        if let Some(existing_hash) = self.current_password_hash().await? {
            let pwd_owned = password.to_owned();
            let already_matches = tokio::task::spawn_blocking(move || {
                verify_argon2_password(&pwd_owned, &existing_hash)
            })
            .await
            .map_err(|e| CatalogError::Internal(format!("Argon2 校验线程异常: {e}")))?;
            if already_matches {
                return Ok(());
            }
        }
        self.reset_admin_password(password).await?;
        tracing::info!("已根据 CATALOG_ADMIN_PASSWORD 同步初始化管理员 (admin) Argon2id 凭据");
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
        Ok(self.current_password_hash().await?.is_some())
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
    ) -> Result<Option<String>, CatalogError> {
        let _permit = self
            .login_slots
            .acquire()
            .await
            .map_err(|_| CatalogError::Internal("登录限流器已关闭".into()))?;

        if username.trim() != ADMIN_USERNAME {
            tokio::time::sleep(Duration::from_millis(400)).await;
            return Ok(None);
        }

        let Some(stored_hash) = self.current_password_hash().await? else {
            tokio::time::sleep(Duration::from_millis(400)).await;
            return Ok(None);
        };

        let pwd_owned = password.to_owned();
        let matched =
            tokio::task::spawn_blocking(move || verify_argon2_password(&pwd_owned, &stored_hash))
                .await
                .map_err(|e| CatalogError::Internal(format!("Argon2 验证任务失败: {e}")))?;

        if !matched {
            tokio::time::sleep(Duration::from_millis(400)).await;
            return Ok(None);
        }

        let token = Uuid::new_v4().to_string();
        let expires_at = Utc::now() + ChronoDuration::seconds(SESSION_TTL_SECS);
        if let Some(ref repo) = self.repo {
            repo.create_admin_session(&token, ADMIN_USERNAME, expires_at)
                .await?;
        } else {
            let mut guard = self.mem.write().await;
            let now = Utc::now();
            guard.sessions.retain(|_, (_, exp)| *exp > now);
            guard
                .sessions
                .insert(token.clone(), (ADMIN_USERNAME.to_string(), expires_at));
        }

        Ok(Some(token))
    }

    pub async fn change_password(
        &self,
        current_password: &str,
        new_password: &str,
    ) -> Result<Option<String>, CatalogError> {
        validate_password_strength(new_password)?;
        let _permit = self
            .login_slots
            .acquire()
            .await
            .map_err(|_| CatalogError::Internal("登录限流器已关闭".into()))?;

        let Some(stored_hash) = self.current_password_hash().await? else {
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

        self.reset_admin_password(new_password).await?;

        let token = Uuid::new_v4().to_string();
        let expires_at = Utc::now() + ChronoDuration::seconds(SESSION_TTL_SECS);
        if let Some(ref repo) = self.repo {
            repo.create_admin_session(&token, ADMIN_USERNAME, expires_at)
                .await?;
        } else {
            self.mem
                .write()
                .await
                .sessions
                .insert(token.clone(), (ADMIN_USERNAME.to_string(), expires_at));
        }
        Ok(Some(token))
    }

    pub async fn validate_request_cookie(
        &self,
        headers: &HeaderMap,
    ) -> Result<Option<String>, CatalogError> {
        let Some(token) = extract_session_cookie(headers) else {
            return Ok(None);
        };
        let new_expires = Utc::now() + ChronoDuration::seconds(SESSION_TTL_SECS);
        if let Some(ref repo) = self.repo {
            repo.validate_and_touch_admin_session(token, new_expires)
                .await
        } else {
            let mut guard = self.mem.write().await;
            let now = Utc::now();
            if let Some((user, exp)) = guard.sessions.get_mut(token)
                && *exp > now
            {
                *exp = new_expires;
                return Ok(Some(user.clone()));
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
            "管理员密码长度不得少于 8 个字符".into(),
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
