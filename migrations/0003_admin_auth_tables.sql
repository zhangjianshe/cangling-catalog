-- 0003_admin_auth_tables.sql
-- Web 管理控制台管理员账户与 Cookie 会话表（遵循苍灵三层鉴权规范：Argon2id 密码哈希 + HttpOnly 会话）

CREATE TABLE IF NOT EXISTS cc_admin_users (
    username        VARCHAR(64) PRIMARY KEY,
    password_hash   TEXT NOT NULL,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS cc_admin_sessions (
    token           VARCHAR(64) PRIMARY KEY,
    username        VARCHAR(64) NOT NULL REFERENCES cc_admin_users(username) ON DELETE CASCADE,
    expires_at      TIMESTAMPTZ NOT NULL,
    last_seen_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_admin_sessions_expires
    ON cc_admin_sessions (expires_at);
