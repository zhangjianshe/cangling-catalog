-- 0019: OIDC / OAuth 2.1 (cangling-auth) 统一身份认证账号来源与主体标识 (sub) 绑定
-- 设计说明见 design/02-metadata-schema-and-storage.md §3.16 及 design/talks.md #137

ALTER TABLE cc_admin_users
    ADD COLUMN IF NOT EXISTS oidc_sub VARCHAR(128);

ALTER TABLE cc_admin_users DROP CONSTRAINT IF EXISTS cc_admin_users_auth_source_check;
ALTER TABLE cc_admin_users
    ADD CONSTRAINT cc_admin_users_auth_source_check CHECK (auth_source IN ('local', 'ldap', 'oidc'));

CREATE UNIQUE INDEX IF NOT EXISTS idx_cc_admin_users_oidc_sub
    ON cc_admin_users (oidc_sub)
    WHERE oidc_sub IS NOT NULL;
