-- 0013: LDAP 统一身份认证账号来源标识与目录属性同步
-- 设计说明见 design/02-metadata-schema-and-storage.md §3.12 及 design/talks.md #079

ALTER TABLE cc_admin_users
    ADD COLUMN IF NOT EXISTS auth_source VARCHAR(16) NOT NULL DEFAULT 'local',
    ADD COLUMN IF NOT EXISTS email       VARCHAR(128),
    ADD COLUMN IF NOT EXISTS ldap_dn     TEXT;

ALTER TABLE cc_admin_users DROP CONSTRAINT IF EXISTS cc_admin_users_auth_source_check;
ALTER TABLE cc_admin_users
    ADD CONSTRAINT cc_admin_users_auth_source_check CHECK (auth_source IN ('local', 'ldap'));
