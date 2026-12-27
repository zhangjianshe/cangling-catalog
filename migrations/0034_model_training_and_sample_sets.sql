-- 0034_model_training_and_sample_sets.sql
-- 遥感 AI 模型训练中心、服务器共享目录样本集（Sample Set）授权体系、独立容器 Worker 调度与已发布 AI 模型注册表
-- 所有表、约束与索引严格遵守 AGENTS.md `cc_` / `idx_cc_` 命名规范。

-- 1. 固化训练样本集主表（样本数据展开存放于服务器共享目录 CATALOG_SHARED_AI_DIR 下，经授权后供模型训练项目引用）
CREATE TABLE IF NOT EXISTS cc_sample_sets (
    sample_set_id       UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code                VARCHAR(96) NOT NULL,
    version             INTEGER NOT NULL DEFAULT 1
                        CONSTRAINT cc_sample_sets_ver_chk CHECK (version >= 1),
    name                VARCHAR(200) NOT NULL,
    description         TEXT,
    source_project_id   UUID
                        CONSTRAINT cc_sample_sets_src_proj_fk
                        REFERENCES cc_sample_projects(project_id) ON DELETE SET NULL,
    source_project_code VARCHAR(96),
    source_project_name VARCHAR(200),
    task_type           VARCHAR(32) NOT NULL DEFAULT 'segmentation'
                        CONSTRAINT cc_sample_sets_task_chk
                        CHECK (task_type IN ('segmentation', 'detection', 'change_detection', 'classification')),
    channel_mode        VARCHAR(32) NOT NULL DEFAULT 'rgb_8bit'
                        CONSTRAINT cc_sample_sets_chan_chk
                        CHECK (channel_mode IN ('rgb_8bit', 'multiband_16bit')),
    band_count          INTEGER NOT NULL DEFAULT 3
                        CONSTRAINT cc_sample_sets_band_chk CHECK (band_count >= 1 AND band_count <= 256),
    band_names          JSONB NOT NULL DEFAULT '["R","G","B"]'::jsonb,
    patch_size          INTEGER NOT NULL DEFAULT 512
                        CONSTRAINT cc_sample_sets_patch_chk CHECK (patch_size >= 64 AND patch_size <= 4096),
    overlap             INTEGER NOT NULL DEFAULT 64
                        CONSTRAINT cc_sample_sets_overlap_chk CHECK (overlap >= 0 AND overlap <= 2048),
    target_gsd_m        DOUBLE PRECISION,
    label_classes       JSONB NOT NULL DEFAULT '[]'::jsonb,
    split_counts        JSONB NOT NULL DEFAULT '{}'::jsonb,
    class_stats         JSONB NOT NULL DEFAULT '{}'::jsonb,
    storage_path        TEXT NOT NULL,
    archive_zip_path    TEXT,
    total_size_bytes    BIGINT NOT NULL DEFAULT 0,
    patch_count         INTEGER NOT NULL DEFAULT 0,
    manifest_sha256     VARCHAR(64),
    status              VARCHAR(24) NOT NULL DEFAULT 'GENERATING'
                        CONSTRAINT cc_sample_sets_status_chk
                        CHECK (status IN ('GENERATING', 'READY', 'FAILED')),
    progress_pct        DOUBLE PRECISION NOT NULL DEFAULT 0,
    error_message       TEXT,
    is_public           BOOLEAN NOT NULL DEFAULT FALSE,
    created_by          VARCHAR(100) NOT NULL DEFAULT 'admin',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_sample_sets_code_ver_uniq UNIQUE (code, version)
);

CREATE INDEX IF NOT EXISTS idx_cc_sample_sets_task_updated
    ON cc_sample_sets (task_type, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_cc_sample_sets_creator
    ON cc_sample_sets (created_by, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_cc_sample_sets_src_proj
    ON cc_sample_sets (source_project_id, version DESC);

-- 2. 模型训练项目主表
CREATE TABLE IF NOT EXISTS cc_training_projects (
    training_project_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code                VARCHAR(96) NOT NULL
                        CONSTRAINT cc_training_projects_code_uniq UNIQUE,
    name                VARCHAR(200) NOT NULL,
    description         TEXT,
    task_type           VARCHAR(32) NOT NULL DEFAULT 'segmentation'
                        CONSTRAINT cc_training_projects_task_chk
                        CHECK (task_type IN ('segmentation', 'detection', 'change_detection', 'classification')),
    sample_set_id       UUID
                        CONSTRAINT cc_training_projects_ss_fk
                        REFERENCES cc_sample_sets(sample_set_id) ON DELETE SET NULL,
    default_arch_id     VARCHAR(64) NOT NULL DEFAULT 'segformer_b2',
    default_hyperparams JSONB NOT NULL DEFAULT '{}'::jsonb,
    best_run_id         UUID,
    best_metric_name    VARCHAR(32),
    best_metric_value   DOUBLE PRECISION,
    is_public           BOOLEAN NOT NULL DEFAULT FALSE,
    created_by          VARCHAR(100) NOT NULL DEFAULT 'admin',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_training_projects_task_updated
    ON cc_training_projects (task_type, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_cc_training_projects_creator
    ON cc_training_projects (created_by, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_cc_training_projects_sample_set
    ON cc_training_projects (sample_set_id);

-- 3. 模型训练项目协作者表（"10" 只读浏览实验曲线 | "01" 可发起/停止训练与发布模型）
CREATE TABLE IF NOT EXISTS cc_training_project_members (
    training_project_id UUID NOT NULL
                        CONSTRAINT cc_train_proj_members_proj_fk
                        REFERENCES cc_training_projects(training_project_id) ON DELETE CASCADE,
    username            VARCHAR(64) NOT NULL
                        CONSTRAINT cc_train_proj_members_user_fk
                        REFERENCES cc_admin_users(username) ON DELETE CASCADE,
    permission          VARCHAR(16) NOT NULL DEFAULT '10'
                        CONSTRAINT cc_train_proj_members_perm_chk
                        CHECK (permission IN ('10', '01')),
    added_by            VARCHAR(64) NOT NULL DEFAULT 'admin',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_training_project_members_pkey PRIMARY KEY (training_project_id, username)
);

CREATE INDEX IF NOT EXISTS idx_cc_train_proj_members_user
    ON cc_training_project_members (username);

-- 4. 样本集引用授权表（私有样本集必须经创建者或管理员授权给指定用户或指定训练项目后，方可被训练引用）
CREATE TABLE IF NOT EXISTS cc_sample_set_grants (
    grant_id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sample_set_id       UUID NOT NULL
                        CONSTRAINT cc_ss_grants_ss_fk
                        REFERENCES cc_sample_sets(sample_set_id) ON DELETE CASCADE,
    grant_type          VARCHAR(24) NOT NULL
                        CONSTRAINT cc_ss_grants_type_chk
                        CHECK (grant_type IN ('USER', 'TRAINING_PROJECT')),
    grantee_username    VARCHAR(64)
                        CONSTRAINT cc_ss_grants_user_fk
                        REFERENCES cc_admin_users(username) ON DELETE CASCADE,
    grantee_project_id  UUID
                        CONSTRAINT cc_ss_grants_proj_fk
                        REFERENCES cc_training_projects(training_project_id) ON DELETE CASCADE,
    can_download        BOOLEAN NOT NULL DEFAULT FALSE,
    note                VARCHAR(240),
    granted_by          VARCHAR(64) NOT NULL DEFAULT 'admin',
    expires_at          TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_ss_grants_target_chk CHECK (
        (grant_type = 'USER' AND grantee_username IS NOT NULL AND grantee_project_id IS NULL) OR
        (grant_type = 'TRAINING_PROJECT' AND grantee_project_id IS NOT NULL AND grantee_username IS NULL)
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_cc_ss_grants_user_uniq
    ON cc_sample_set_grants (sample_set_id, grantee_username)
    WHERE grant_type = 'USER';

CREATE UNIQUE INDEX IF NOT EXISTS idx_cc_ss_grants_proj_uniq
    ON cc_sample_set_grants (sample_set_id, grantee_project_id)
    WHERE grant_type = 'TRAINING_PROJECT';

CREATE INDEX IF NOT EXISTS idx_cc_ss_grants_grantee_user
    ON cc_sample_set_grants (grantee_username);

CREATE INDEX IF NOT EXISTS idx_cc_ss_grants_grantee_proj
    ON cc_sample_set_grants (grantee_project_id);

-- 5. 模型训练实验与独立容器作业表
CREATE TABLE IF NOT EXISTS cc_training_runs (
    run_id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    training_project_id     UUID NOT NULL
                            CONSTRAINT cc_training_runs_proj_fk
                            REFERENCES cc_training_projects(training_project_id) ON DELETE CASCADE,
    run_number              INTEGER NOT NULL DEFAULT 1,
    run_name                VARCHAR(160),
    sample_set_id           UUID
                            CONSTRAINT cc_training_runs_ss_fk
                            REFERENCES cc_sample_sets(sample_set_id) ON DELETE SET NULL,
    sample_set_code_ver     VARCHAR(128),
    sample_set_sha256       VARCHAR(64),
    task_type               VARCHAR(32) NOT NULL,
    arch_id                 VARCHAR(64) NOT NULL,
    pretrained_backbone     VARCHAR(128),
    hyperparams             JSONB NOT NULL DEFAULT '{}'::jsonb,
    status                  VARCHAR(24) NOT NULL DEFAULT 'QUEUED'
                            CONSTRAINT cc_training_runs_status_chk
                            CHECK (status IN ('QUEUED', 'RUNNING', 'STOPPING', 'STOPPED', 'COMPLETED', 'FAILED')),
    worker_id               VARCHAR(120),
    gpu_info                TEXT,
    vram_used_mb            INTEGER,
    lease_expires_at        TIMESTAMPTZ,
    current_epoch           INTEGER NOT NULL DEFAULT 0,
    total_epochs            INTEGER NOT NULL DEFAULT 30,
    progress_pct            DOUBLE PRECISION NOT NULL DEFAULT 0,
    eta_seconds             INTEGER,
    primary_metric_name     VARCHAR(32) NOT NULL DEFAULT 'mIoU',
    best_metric_value       DOUBLE PRECISION,
    best_epoch              INTEGER,
    latest_train_loss       DOUBLE PRECISION,
    latest_val_loss         DOUBLE PRECISION,
    latest_lr               DOUBLE PRECISION,
    metrics_history         JSONB NOT NULL DEFAULT '[]'::jsonb,
    eval_report             JSONB,
    preview_images          JSONB NOT NULL DEFAULT '[]'::jsonb,
    log_tail                TEXT NOT NULL DEFAULT '',
    work_dir                TEXT,
    best_checkpoint_path    TEXT,
    last_checkpoint_path    TEXT,
    onnx_path               TEXT,
    weights_sha256          VARCHAR(64),
    error_message           TEXT,
    created_by              VARCHAR(100) NOT NULL DEFAULT 'admin',
    started_at              TIMESTAMPTZ,
    finished_at             TIMESTAMPTZ,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at              TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_training_runs_proj_num_uniq UNIQUE (training_project_id, run_number)
);

CREATE INDEX IF NOT EXISTS idx_cc_training_runs_proj_num
    ON cc_training_runs (training_project_id, run_number DESC);

CREATE INDEX IF NOT EXISTS idx_cc_training_runs_status_queue
    ON cc_training_runs (status, created_at ASC);

-- 6. 已发布与内置 AI 模型注册表
CREATE TABLE IF NOT EXISTS cc_ai_models (
    model_id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code                    VARCHAR(96) NOT NULL,
    version                 VARCHAR(32) NOT NULL DEFAULT 'v1.0',
    name                    VARCHAR(200) NOT NULL,
    description             TEXT,
    source_kind             VARCHAR(24) NOT NULL DEFAULT 'TRAINED'
                            CONSTRAINT cc_ai_models_source_chk
                            CHECK (source_kind IN ('BUILTIN', 'TRAINED', 'IMPORTED')),
    task_type               VARCHAR(32) NOT NULL
                            CONSTRAINT cc_ai_models_task_chk
                            CHECK (task_type IN ('segmentation', 'detection', 'change_detection', 'classification', 'foundation')),
    arch_id                 VARCHAR(64) NOT NULL,
    training_project_id     UUID
                            CONSTRAINT cc_ai_models_proj_fk
                            REFERENCES cc_training_projects(training_project_id) ON DELETE SET NULL,
    training_run_id         UUID
                            CONSTRAINT cc_ai_models_run_fk
                            REFERENCES cc_training_runs(run_id) ON DELETE SET NULL,
    sample_set_id           UUID
                            CONSTRAINT cc_ai_models_ss_fk
                            REFERENCES cc_sample_sets(sample_set_id) ON DELETE SET NULL,
    input_spec              JSONB NOT NULL DEFAULT '{}'::jsonb,
    label_classes           JSONB NOT NULL DEFAULT '[]'::jsonb,
    metrics_summary         JSONB NOT NULL DEFAULT '{}'::jsonb,
    weights_path            TEXT NOT NULL,
    onnx_path               TEXT,
    weights_sha256          VARCHAR(64),
    status                  VARCHAR(24) NOT NULL DEFAULT 'ACTIVE'
                            CONSTRAINT cc_ai_models_status_chk
                            CHECK (status IN ('ACTIVE', 'ARCHIVED')),
    is_public               BOOLEAN NOT NULL DEFAULT TRUE,
    published_by            VARCHAR(100) NOT NULL DEFAULT 'system',
    published_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at              TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_ai_models_code_ver_uniq UNIQUE (code, version)
);

CREATE INDEX IF NOT EXISTS idx_cc_ai_models_task_status
    ON cc_ai_models (task_type, status, published_at DESC);

CREATE INDEX IF NOT EXISTS idx_cc_ai_models_proj
    ON cc_ai_models (training_project_id, published_at DESC);

-- 7. 数据集全图批量 AI 解译作业表
CREATE TABLE IF NOT EXISTS cc_ai_inference_jobs (
    job_id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id              UUID NOT NULL
                            CONSTRAINT cc_ai_infer_jobs_ds_fk
                            REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    compare_dataset_id      UUID
                            CONSTRAINT cc_ai_infer_jobs_cmp_ds_fk
                            REFERENCES cc_model_datasets(dataset_id) ON DELETE SET NULL,
    model_id                UUID NOT NULL
                            CONSTRAINT cc_ai_infer_jobs_model_fk
                            REFERENCES cc_ai_models(model_id) ON DELETE CASCADE,
    params                  JSONB NOT NULL DEFAULT '{}'::jsonb,
    status                  VARCHAR(24) NOT NULL DEFAULT 'QUEUED'
                            CONSTRAINT cc_ai_infer_jobs_status_chk
                            CHECK (status IN ('QUEUED', 'RUNNING', 'STOPPING', 'STOPPED', 'COMPLETED', 'FAILED')),
    worker_id               VARCHAR(120),
    lease_expires_at        TIMESTAMPTZ,
    progress_pct            DOUBLE PRECISION NOT NULL DEFAULT 0,
    processed_tiles         INTEGER NOT NULL DEFAULT 0,
    total_tiles             INTEGER NOT NULL DEFAULT 0,
    detected_count          INTEGER NOT NULL DEFAULT 0,
    result_asset_id         UUID
                            CONSTRAINT cc_ai_infer_jobs_asset_fk
                            REFERENCES cc_dataset_assets(asset_id) ON DELETE SET NULL,
    error_message           TEXT,
    created_by              VARCHAR(100) NOT NULL DEFAULT 'admin',
    started_at              TIMESTAMPTZ,
    finished_at             TIMESTAMPTZ,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at              TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_ai_infer_jobs_ds_created
    ON cc_ai_inference_jobs (dataset_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_cc_ai_infer_jobs_status
    ON cc_ai_inference_jobs (status, created_at ASC);

-- 8. 独立 AI 训练/推理容器算力节点注册表
CREATE TABLE IF NOT EXISTS cc_ai_workers (
    worker_id               VARCHAR(120) PRIMARY KEY,
    hostname                VARCHAR(160),
    capabilities            JSONB NOT NULL DEFAULT '["train","infer"]'::jsonb,
    device_kind             VARCHAR(32) NOT NULL DEFAULT 'cuda',
    gpu_name                VARCHAR(200),
    vram_total_mb           INTEGER,
    vram_free_mb            INTEGER,
    supported_archs         JSONB NOT NULL DEFAULT '[]'::jsonb,
    active_run_id           UUID,
    status                  VARCHAR(24) NOT NULL DEFAULT 'ONLINE',
    version                 VARCHAR(32),
    last_heartbeat_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at              TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_ai_workers_heartbeat
    ON cc_ai_workers (last_heartbeat_at DESC);

-- 9. 预置 ib-modules 内置遥感基座模型目录
INSERT INTO cc_ai_models (
    code, version, name, description, source_kind, task_type, arch_id,
    input_spec, label_classes, metrics_summary, weights_path, status, is_public, published_by
) VALUES
    (
        'sam2-base-rs', 'v2.1', 'SAM 2.1 通用零样本地物分割',
        'Meta Segment Anything 2.1 Base 零样本遥感地块、建筑物与水体轮廓提取基座',
        'BUILTIN', 'foundation', 'sam2.1_b',
        '{"channel_mode":"rgb_8bit","band_count":3,"patch_size":1024,"default_threshold":0.5}'::jsonb,
        '[]'::jsonb, '{"zero_shot":true}'::jsonb, 'builtin://sam2.1_b.pt', 'ACTIVE', TRUE, 'system'
    ),
    (
        'ftw-farmland-efnetb3', 'v3.1', 'FTW 全球耕地地块边界分割',
        'Fields of The World (EfficientNet-B3 U-Net) 农田地块与防粘连边界提取预训练模型',
        'BUILTIN', 'segmentation', 'ftw_efnetb3',
        '{"channel_mode":"rgb_8bit","band_count":4,"patch_size":512,"default_threshold":0.5}'::jsonb,
        '[{"id":1,"key":"cropland","name":"耕地","color":"#22c55e"}]'::jsonb,
        '{"mIoU":0.83}'::jsonb, 'builtin://prue_efnetb3_ccby_checkpoint.ckpt', 'ACTIVE', TRUE, 'system'
    ),
    (
        'yolo11m-dota-obb', 'v1.0', 'YOLO11m-OBB 遥感 15 类旋转目标检测',
        '基于 DOTA-v1.0 预训练的有向旋转框检测基座（舰船、飞机、车辆、储罐、桥梁、港口、球场等）',
        'BUILTIN', 'detection', 'yolo11m_obb',
        '{"channel_mode":"rgb_8bit","band_count":3,"patch_size":1024,"default_threshold":0.35}'::jsonb,
        '[]'::jsonb, '{"mAP50":0.795}'::jsonb, 'builtin://yolo11m-obb.pt', 'ACTIVE', TRUE, 'system'
    )
ON CONFLICT (code, version) DO NOTHING;
