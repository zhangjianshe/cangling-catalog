-- 0008: 多用户账号体系（角色 / 显示名 / 停用）与数据集归属、锁定人、备注
-- 设计说明见 design/02-metadata-schema-and-storage.md「多用户与数据集归属」及 design/talks.md #071

ALTER TABLE cc_admin_users
    ADD COLUMN IF NOT EXISTS role          VARCHAR(16) NOT NULL DEFAULT 'user',
    ADD COLUMN IF NOT EXISTS display_name  VARCHAR(64),
    ADD COLUMN IF NOT EXISTS is_disabled   BOOLEAN     NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW();

ALTER TABLE cc_admin_users DROP CONSTRAINT IF EXISTS cc_admin_users_role_check;
ALTER TABLE cc_admin_users
    ADD CONSTRAINT cc_admin_users_role_check CHECK (role IN ('admin', 'user'));

-- 内置超级管理员账号保持管理员角色
UPDATE cc_admin_users SET role = 'admin' WHERE username = 'admin';

ALTER TABLE cc_model_datasets
    ADD COLUMN IF NOT EXISTS created_by   VARCHAR(64),
    ADD COLUMN IF NOT EXISTS locked_by    VARCHAR(64),
    ADD COLUMN IF NOT EXISTS locked_at    TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS description  TEXT;

-- 历史数据集统一归属内置管理员
UPDATE cc_model_datasets SET created_by = 'admin' WHERE created_by IS NULL;
UPDATE cc_model_datasets
   SET locked_by = created_by, locked_at = created_at
 WHERE is_frozen = TRUE AND locked_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_cc_model_datasets_owner_created
    ON cc_model_datasets (created_by, created_at DESC);
