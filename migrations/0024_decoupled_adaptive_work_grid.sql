-- 0024_decoupled_adaptive_work_grid.sql
-- 解耦「大尺度/自适应四叉树作业责任格」与「按模型规格重叠滑窗导出」：
-- 1. cc_model_datasets 新增 grid_config JSONB 保存作业网格策略（fixed 2048/4096/8192px 或 quadtree ~20 地物/格）；
-- 2. cc_dataset_grid_cells 新增 quad_level、block_px、estimated_targets，并将唯一约束调整为 (dataset_id, cell_code) 以兼容多层级四叉树自适应网格。

ALTER TABLE cc_model_datasets
    ADD COLUMN IF NOT EXISTS grid_config JSONB NOT NULL DEFAULT '{}'::jsonb;

ALTER TABLE cc_dataset_grid_cells
    ADD COLUMN IF NOT EXISTS quad_level INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS block_px INTEGER NOT NULL DEFAULT 4096,
    ADD COLUMN IF NOT EXISTS estimated_targets INTEGER;

ALTER TABLE cc_dataset_grid_cells
    DROP CONSTRAINT IF EXISTS cc_dataset_grid_cells_unique_rc;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'cc_dataset_grid_cells_unique_code'
    ) THEN
        ALTER TABLE cc_dataset_grid_cells
            ADD CONSTRAINT cc_dataset_grid_cells_unique_code UNIQUE (dataset_id, cell_code);
    END IF;
END $$;
