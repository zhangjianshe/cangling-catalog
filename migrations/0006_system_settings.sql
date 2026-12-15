-- 0006_system_settings.sql
-- 全局系统运行配置表（如全局联网查询开关 online_search_enabled，支持部署环境变量硬锁定 + 管理员运行时持久化切换）

CREATE TABLE IF NOT EXISTS catalog_system_settings (
    setting_key     VARCHAR(64) PRIMARY KEY,
    setting_value   JSONB NOT NULL,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
