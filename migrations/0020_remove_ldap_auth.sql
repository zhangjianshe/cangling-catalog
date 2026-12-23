-- 0020_remove_ldap_auth.sql
-- 移除编目中心内置的直连 LDAP 配置与列字段（企业目录统一收归 cangling-auth OIDC 中心联邦认证）
-- 严格遵守 AGENTS.md §3.1 统一 `cc_` 命名空间前缀规范

-- 1. 将存量 `ldap` 来源账号平滑归并为 `oidc`，保留其个人数据集归属与 `clpat_...` 访问令牌
UPDATE cc_admin_users
SET auth_source = 'oidc',
    password_hash = '!oidc-external!',
    updated_at = NOW()
WHERE auth_source = 'ldap';

-- 2. 清理已废弃的内置 LDAP 系统配置项
DELETE FROM cc_system_settings
WHERE setting_key = 'ldap_auth_config';

-- 3. 收紧认证来源约束为 `('local', 'oidc')` 并移除废弃列 `ldap_dn`
ALTER TABLE cc_admin_users
    DROP CONSTRAINT IF EXISTS cc_admin_users_auth_source_check;

ALTER TABLE cc_admin_users
    ADD CONSTRAINT cc_admin_users_auth_source_check
    CHECK (auth_source IN ('local', 'oidc'));

ALTER TABLE cc_admin_users
    DROP COLUMN IF EXISTS ldap_dn;
