-- 0035_dynamic_training_architectures.sql
-- 动态训练网络架构注册表（持久化 ib-modules Worker 上报与 model-plugins 插件目录发现的扩展模型架构）
-- 严格遵守 AGENTS.md §3.1 统一 cc_ / idx_cc_ 命名空间规范

CREATE TABLE IF NOT EXISTS cc_training_architectures (
    arch_id                     VARCHAR(96)
                                CONSTRAINT cc_training_architectures_pkey PRIMARY KEY,
    name                        VARCHAR(200) NOT NULL,
    family                      VARCHAR(120) NOT NULL DEFAULT 'Custom Architecture',
    task_type                   VARCHAR(32) NOT NULL
                                CONSTRAINT cc_training_architectures_task_chk
                                CHECK (task_type IN ('segmentation', 'detection', 'change_detection', 'classification')),
    primary_metric              VARCHAR(32) NOT NULL DEFAULT 'mIoU',
    engine_kind                 VARCHAR(32) NOT NULL DEFAULT 'pytorch',
    source_kind                 VARCHAR(24) NOT NULL DEFAULT 'WORKER'
                                CONSTRAINT cc_training_architectures_source_chk
                                CHECK (source_kind IN ('BUILTIN', 'WORKER', 'PLUGIN')),
    supports_multiband_16bit    BOOLEAN NOT NULL DEFAULT FALSE,
    supports_obb                BOOLEAN NOT NULL DEFAULT FALSE,
    recommended_patch_size      INTEGER NOT NULL DEFAULT 512,
    recommended_batch_size      INTEGER NOT NULL DEFAULT 8,
    recommended_epochs          INTEGER NOT NULL DEFAULT 30,
    recommended_lr              DOUBLE PRECISION NOT NULL DEFAULT 0.0005,
    min_vram_gb                 DOUBLE PRECISION NOT NULL DEFAULT 4.0
                                CONSTRAINT cc_training_architectures_vram_chk CHECK (min_vram_gb >= 0.0),
    summary                     TEXT NOT NULL DEFAULT '',
    tags                        JSONB NOT NULL DEFAULT '[]'::jsonb,
    extra_meta                  JSONB NOT NULL DEFAULT '{}'::jsonb,
    registered_by_worker        VARCHAR(128),
    enabled                     BOOLEAN NOT NULL DEFAULT TRUE,
    sort_order                  INTEGER NOT NULL DEFAULT 100,
    last_seen_at                TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at                  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_training_archs_task_order
    ON cc_training_architectures (task_type ASC, sort_order ASC, arch_id ASC);

CREATE INDEX IF NOT EXISTS idx_cc_training_archs_enabled
    ON cc_training_architectures (enabled, updated_at DESC);
