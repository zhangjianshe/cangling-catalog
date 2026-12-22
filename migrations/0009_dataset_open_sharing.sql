-- 0009_dataset_open_sharing.sql
-- 为数据集增加“私有 / 开放共享 (is_public)”访问权限字段：
-- FALSE = 私有（默认，仅创建人自己可见与管理，管理员全局运维可见）；
-- TRUE  = 开放共享（所有已登录用户可在数据集列表与“加入已有数据集”搜索中检索到，并在未锁定状态下协作追加新影像）。

ALTER TABLE cc_model_datasets
    ADD COLUMN IF NOT EXISTS is_public BOOLEAN NOT NULL DEFAULT FALSE;

CREATE INDEX IF NOT EXISTS idx_cc_model_datasets_public_created
    ON cc_model_datasets (is_public, created_at DESC);
