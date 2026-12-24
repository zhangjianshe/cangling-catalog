-- 0021_dataset_items_mosaic_order.sql
-- 数据集影像镶嵌叠加顺序字段（sort_order，0 为最上层优先渲染），支持人工调整顺序与“后拍摄在上、云多在下”一键自动排序。

ALTER TABLE cc_model_dataset_items
    ADD COLUMN IF NOT EXISTS sort_order INTEGER NOT NULL DEFAULT 0;

WITH ranked AS (
    SELECT
        di.dataset_id,
        di.item_id,
        (ROW_NUMBER() OVER (
            PARTITION BY di.dataset_id
            ORDER BY
                COALESCE(ROUND(i.cloud_cover::numeric, 0), 0) ASC,
                i.acquisition_time DESC NULLS LAST,
                di.added_at DESC,
                di.item_id ASC
        ) - 1)::integer AS seq
    FROM cc_model_dataset_items di
    LEFT JOIN cc_imagery_items i
      ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
)
UPDATE cc_model_dataset_items di
SET sort_order = ranked.seq
FROM ranked
WHERE di.dataset_id = ranked.dataset_id
  AND di.item_id = ranked.item_id;

CREATE INDEX IF NOT EXISTS idx_cc_dataset_items_sort_order
    ON cc_model_dataset_items (dataset_id, sort_order ASC, item_id ASC);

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
        'UPDATE_META'
    ));
