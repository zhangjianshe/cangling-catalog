-- 0026_sample_projects_multi_task.sql
-- 将「影像底图数据集 (cc_model_datasets)」与「样本工程 (cc_sample_projects)」升级为 M:N 解耦架构，
-- 原生支撑四大遥感标注任务范式：segmentation（地物分割）、detection（旋转/水平目标检测）、
-- change_detection（T1↔T2 双时相变化检测）、classification（格级场景分类）。

-- 1. 独立样本工程主表
CREATE TABLE IF NOT EXISTS cc_sample_projects (
    project_id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code                VARCHAR(96) NOT NULL
                        CONSTRAINT cc_sample_projects_code_unique UNIQUE,
    name                VARCHAR(200) NOT NULL,
    description         TEXT,
    task_type           VARCHAR(32) NOT NULL DEFAULT 'segmentation'
                        CONSTRAINT cc_sample_projects_task_chk
                        CHECK (task_type IN ('segmentation', 'detection', 'change_detection', 'classification')),
    label_classes       JSONB NOT NULL DEFAULT '[]'::jsonb,
    target_gsd_m        DOUBLE PRECISION,
    default_patch_size  INTEGER NOT NULL DEFAULT 512,
    default_overlap     INTEGER NOT NULL DEFAULT 64,
    grid_config         JSONB NOT NULL DEFAULT '{}'::jsonb,
    is_public           BOOLEAN NOT NULL DEFAULT FALSE,
    is_frozen           BOOLEAN NOT NULL DEFAULT FALSE,
    created_by          VARCHAR(100) NOT NULL DEFAULT 'admin',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_sample_projects_task_updated
    ON cc_sample_projects (task_type, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_cc_sample_projects_creator
    ON cc_sample_projects (created_by, updated_at DESC);

-- 2. 样本工程采区关联表（支持单时相多数据集汇聚 N:1，以及变化检测 T1+T2 双数据集配对）
CREATE TABLE IF NOT EXISTS cc_sample_project_sources (
    source_id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id          UUID NOT NULL
                        CONSTRAINT cc_sample_proj_src_proj_fk
                        REFERENCES cc_sample_projects(project_id) ON DELETE CASCADE,
    source_name         VARCHAR(160),
    dataset_id          UUID NOT NULL
                        CONSTRAINT cc_sample_proj_src_ds_fk
                        REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    compare_dataset_id  UUID
                        CONSTRAINT cc_sample_proj_src_cmp_fk
                        REFERENCES cc_model_datasets(dataset_id) ON DELETE SET NULL,
    sort_order          INTEGER NOT NULL DEFAULT 0,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_cc_sample_proj_sources_pair
    ON cc_sample_project_sources (
        project_id,
        dataset_id,
        COALESCE(compare_dataset_id, '00000000-0000-0000-0000-000000000000'::uuid)
    );

CREATE INDEX IF NOT EXISTS idx_cc_sample_proj_sources_proj
    ON cc_sample_project_sources (project_id, sort_order ASC, created_at ASC);

CREATE INDEX IF NOT EXISTS idx_cc_sample_proj_sources_ds
    ON cc_sample_project_sources (dataset_id);

CREATE INDEX IF NOT EXISTS idx_cc_sample_proj_sources_cmp_ds
    ON cc_sample_project_sources (compare_dataset_id);

-- 3. 扩展作业责任格表（隔离同底图上的多个样本工程，并新增 class_ids 承载场景分类格级标签）
ALTER TABLE cc_dataset_grid_cells
    ADD COLUMN IF NOT EXISTS project_id UUID
        CONSTRAINT cc_grid_cells_project_fk REFERENCES cc_sample_projects(project_id) ON DELETE CASCADE,
    ADD COLUMN IF NOT EXISTS source_id UUID
        CONSTRAINT cc_grid_cells_source_fk REFERENCES cc_sample_project_sources(source_id) ON DELETE CASCADE,
    ADD COLUMN IF NOT EXISTS class_ids INTEGER[] NOT NULL DEFAULT '{}'::integer[];

ALTER TABLE cc_dataset_grid_cells
    DROP CONSTRAINT IF EXISTS cc_dataset_grid_cells_unique_code;

CREATE UNIQUE INDEX IF NOT EXISTS idx_cc_grid_cells_proj_ds_code
    ON cc_dataset_grid_cells (
        COALESCE(project_id, '00000000-0000-0000-0000-000000000000'::uuid),
        dataset_id,
        cell_code
    );

CREATE INDEX IF NOT EXISTS idx_cc_grid_cells_proj_status
    ON cc_dataset_grid_cells (project_id, dataset_id, status);

-- 4. 扩展空间样本要素表（绑定样本工程与具体采区）
ALTER TABLE cc_dataset_samples
    ADD COLUMN IF NOT EXISTS project_id UUID
        CONSTRAINT cc_samples_project_fk REFERENCES cc_sample_projects(project_id) ON DELETE CASCADE,
    ADD COLUMN IF NOT EXISTS source_id UUID
        CONSTRAINT cc_samples_source_fk REFERENCES cc_sample_project_sources(source_id) ON DELETE CASCADE;

CREATE INDEX IF NOT EXISTS idx_cc_dataset_samples_proj_ds
    ON cc_dataset_samples (project_id, dataset_id, created_at DESC);

-- 5. 无损平滑迁移：将历史单数据集下已有的样本或责任格自动收敛为关联该数据集的默认样本工程
DO $$
DECLARE
    rec RECORD;
    v_task VARCHAR(32);
    v_code VARCHAR(96);
    v_proj_id UUID;
    v_src_id UUID;
    v_tile_size INTEGER;
    v_overlap INTEGER;
BEGIN
    FOR rec IN
        SELECT d.dataset_id, d.code, d.name, d.task_type, d.label_classes,
               d.patch_spec, d.grid_config, d.is_public, d.is_frozen,
               COALESCE(NULLIF(trim(d.created_by), ''), 'admin') AS owner_name
        FROM cc_model_datasets d
        WHERE EXISTS (
            SELECT 1 FROM cc_dataset_samples s WHERE s.dataset_id = d.dataset_id AND s.project_id IS NULL
        ) OR EXISTS (
            SELECT 1 FROM cc_dataset_grid_cells g WHERE g.dataset_id = d.dataset_id AND g.project_id IS NULL
        )
    LOOP
        v_task := CASE
            WHEN lower(rec.task_type) LIKE '%change%' OR rec.task_type LIKE '%变化%' THEN 'change_detection'
            WHEN lower(rec.task_type) LIKE '%detect%' OR lower(rec.task_type) LIKE '%obb%' OR rec.task_type LIKE '%检测%' THEN 'detection'
            WHEN lower(rec.task_type) LIKE '%class%' OR rec.task_type LIKE '%分类%' THEN 'classification'
            ELSE 'segmentation'
        END;
        v_code := left(rec.code, 84) || '-samples';
        v_tile_size := COALESCE((rec.patch_spec->>'tile_size')::integer, 512);
        v_overlap := COALESCE((rec.patch_spec->>'overlap')::integer, 64);

        INSERT INTO cc_sample_projects (
            code, name, description, task_type, label_classes,
            default_patch_size, default_overlap, grid_config,
            is_public, is_frozen, created_by
        ) VALUES (
            v_code,
            rec.name || ' · 样本工程',
            '由原单数据集样本自动升级迁移的标注工程',
            v_task,
            rec.label_classes,
            GREATEST(128, LEAST(2048, v_tile_size)),
            GREATEST(0, LEAST(1024, v_overlap)),
            rec.grid_config,
            rec.is_public,
            rec.is_frozen,
            rec.owner_name
        )
        ON CONFLICT (code) DO UPDATE SET
            updated_at = NOW()
        RETURNING project_id INTO v_proj_id;

        SELECT source_id INTO v_src_id
        FROM cc_sample_project_sources
        WHERE project_id = v_proj_id AND dataset_id = rec.dataset_id AND compare_dataset_id IS NULL
        LIMIT 1;

        IF v_src_id IS NULL THEN
            INSERT INTO cc_sample_project_sources (
                project_id, source_name, dataset_id, compare_dataset_id, sort_order
            ) VALUES (
                v_proj_id, rec.name, rec.dataset_id, NULL, 0
            )
            RETURNING source_id INTO v_src_id;
        END IF;

        UPDATE cc_dataset_grid_cells
        SET project_id = v_proj_id, source_id = v_src_id
        WHERE dataset_id = rec.dataset_id AND project_id IS NULL;

        UPDATE cc_dataset_samples
        SET project_id = v_proj_id, source_id = v_src_id
        WHERE dataset_id = rec.dataset_id AND project_id IS NULL;
    END LOOP;
END $$;
