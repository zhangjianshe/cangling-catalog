-- 0023_dataset_sample_grid_tasks.sql
-- 数据集规则网格分包标绘任务表（cc_dataset_grid_cells）：
-- 按数据集 patch_spec (tile_size 512/1024, overlap 64/128) 与基准分辨率 GSD 生成无重叠核心责任格 (core_px = tile_size - 2*(overlap/2))，
-- 支持抽样/点选激活并按格指派给不同协作者标注，导出时按单侧缓冲 (overlap/2) 恒定输出标准 512×512 或 1024×1024 训练切片。

CREATE TABLE IF NOT EXISTS cc_dataset_grid_cells (
    cell_id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id          UUID NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    grid_row            INTEGER NOT NULL,
    grid_col            INTEGER NOT NULL,
    cell_code           VARCHAR(32) NOT NULL,
    core_bbox           DOUBLE PRECISION[4] NOT NULL,
    patch_bbox          DOUBLE PRECISION[4] NOT NULL,
    core_geom           GEOMETRY(Polygon, 4326) NOT NULL,
    status              VARCHAR(16) NOT NULL DEFAULT 'PENDING'
                        CONSTRAINT cc_dataset_grid_cells_status_check
                        CHECK (status IN ('PENDING', 'IN_PROGRESS', 'COMPLETED', 'APPROVED')),
    sample_split        VARCHAR(16) NOT NULL DEFAULT 'train'
                        CONSTRAINT cc_dataset_grid_cells_split_check
                        CHECK (sample_split IN ('train', 'val', 'test')),
    assignee            VARCHAR(64),
    assigned_by         VARCHAR(64),
    completed_by        VARCHAR(64),
    completed_at        TIMESTAMPTZ,
    reviewed_by         VARCHAR(64),
    reviewed_at         TIMESTAMPTZ,
    notes               TEXT,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_dataset_grid_cells_unique_rc UNIQUE (dataset_id, grid_row, grid_col)
);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_grid_cells_ds_status
    ON cc_dataset_grid_cells (dataset_id, status, assignee, grid_row, grid_col);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_grid_cells_geom_gist
    ON cc_dataset_grid_cells USING GIST (core_geom);

-- 扩展审计日志 action_type 检查约束，纳入网格派单与打卡动作
DO $$
DECLARE
    con_name text;
BEGIN
    FOR con_name IN
        SELECT c.conname
        FROM pg_constraint c
        JOIN pg_class t ON c.conrelid = t.oid
        JOIN pg_namespace n ON t.relnamespace = n.oid
        WHERE n.nspname = current_schema()
          AND t.relname = 'cc_dataset_activity_logs'
          AND c.contype = 'c'
          AND pg_get_constraintdef(c.oid) ILIKE '%action_type%'
    LOOP
        EXECUTE format('ALTER TABLE cc_dataset_activity_logs DROP CONSTRAINT IF EXISTS %I', con_name);
    END LOOP;
END $$;

ALTER TABLE cc_dataset_activity_logs
    ADD CONSTRAINT cc_dataset_activity_logs_action_type_check
    CHECK (action_type IN (
        'CREATE',
        'ADD_ITEMS',
        'REMOVE_ITEMS',
        'REORDER_ITEMS',
        'LOCK',
        'UNLOCK',
        'SET_PUBLIC',
        'SET_PRIVATE',
        'UPDATE_META',
        'UPDATE_CLASSES',
        'ADD_SAMPLES',
        'UPDATE_SAMPLE',
        'DELETE_SAMPLES',
        'ADD_ASSET',
        'DELETE_ASSET',
        'PROMOTE_ASSET',
        'ACTIVATE_GRID',
        'UPDATE_GRID',
        'CLEAR_GRID'
    ));
