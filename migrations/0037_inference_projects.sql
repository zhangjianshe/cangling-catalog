-- 0037_inference_projects.sql
-- 独立一级模块「AI 解译」项目表，按用户隔离管理解译项目、多次解译任务与 PostGIS 成果关联

CREATE TABLE IF NOT EXISTS cc_inference_projects (
    project_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT,
    dataset_id UUID NOT NULL,
    compare_dataset_id UUID,
    default_model_id UUID,
    aoi_mode TEXT NOT NULL DEFAULT 'viewport',
    aoi_bbox DOUBLE PRECISION[],
    created_by TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_inf_proj_dataset_fk FOREIGN KEY (dataset_id)
        REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    CONSTRAINT cc_inf_proj_cmp_dataset_fk FOREIGN KEY (compare_dataset_id)
        REFERENCES cc_model_datasets(dataset_id) ON DELETE SET NULL,
    CONSTRAINT cc_inf_proj_model_fk FOREIGN KEY (default_model_id)
        REFERENCES cc_ai_models(model_id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_cc_inf_proj_owner
    ON cc_inference_projects (created_by, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_cc_inf_proj_dataset
    ON cc_inference_projects (dataset_id);

CREATE INDEX IF NOT EXISTS idx_cc_inf_proj_cmp_dataset
    ON cc_inference_projects (compare_dataset_id);

ALTER TABLE cc_ai_inference_jobs
    ADD COLUMN IF NOT EXISTS project_id UUID REFERENCES cc_inference_projects(project_id) ON DELETE CASCADE,
    ADD COLUMN IF NOT EXISTS run_number INTEGER NOT NULL DEFAULT 1;

CREATE INDEX IF NOT EXISTS idx_cc_inf_job_project
    ON cc_ai_inference_jobs (project_id, created_at DESC);

ALTER TABLE cc_dataset_assets
    ADD COLUMN IF NOT EXISTS inference_project_id UUID REFERENCES cc_inference_projects(project_id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_cc_ds_assets_inf_proj
    ON cc_dataset_assets (inference_project_id, created_at DESC);
