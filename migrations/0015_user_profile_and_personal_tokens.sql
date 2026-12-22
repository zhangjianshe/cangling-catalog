-- 0015: 用户个人资料自定义保护标识与个人访问令牌（Personal Access Token，可读/可写）
-- 设计说明见 design/02-metadata-schema-and-storage.md §3.14 及 design/talks.md #081

ALTER TABLE cc_admin_users
    ADD COLUMN IF NOT EXISTS profile_customized BOOLEAN NOT NULL DEFAULT FALSE;

CREATE TABLE IF NOT EXISTS cc_user_access_tokens (
    token_id     UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    username     VARCHAR(64) NOT NULL REFERENCES cc_admin_users(username) ON DELETE CASCADE,
    name         VARCHAR(64) NOT NULL,
    token_prefix VARCHAR(24) NOT NULL,
    token_hash   VARCHAR(64) NOT NULL UNIQUE,
    permission   VARCHAR(16) NOT NULL CHECK (permission IN ('read', 'write')),
    expires_at   TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_user_access_tokens_user
    ON cc_user_access_tokens (username, created_at DESC);
