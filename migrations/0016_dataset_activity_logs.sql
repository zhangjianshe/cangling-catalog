-- 0016_dataset_activity_logs.sql
-- 数据集生命周期历史记录表：记录创建、添加/移除影像数量、锁定/解锁版本、切换开放共享/私有及元数据修改。

CREATE TABLE IF NOT EXISTS cc_dataset_activity_logs (
    log_id      UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id  UUID        NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    action_type VARCHAR(32) NOT NULL CHECK (action_type IN (
        'CREATE',
        'ADD_ITEMS',
        'REMOVE_ITEMS',
        'LOCK',
        'UNLOCK',
        'SET_PUBLIC',
        'SET_PRIVATE',
        'UPDATE_META'
    )),
    actor       VARCHAR(64) NOT NULL,
    item_delta  INTEGER     NOT NULL DEFAULT 0,
    summary     TEXT        NOT NULL,
    details     JSONB       NOT NULL DEFAULT '{}'::jsonb,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_activity_logs_dataset_created
    ON cc_dataset_activity_logs (dataset_id, created_at DESC, log_id DESC);

-- 为已有存量数据集幂等回填初始“创建”与“锁定”历史记录
INSERT INTO cc_dataset_activity_logs (
    dataset_id, action_type, actor, item_delta, summary, details, created_at
)
SELECT
    md.dataset_id,
    'CREATE',
    COALESCE(NULLIF(md.created_by, ''), 'admin'),
    md.item_count,
    format(
        '创建数据集（初始 %s 景 · %s）',
        md.item_count,
        CASE WHEN md.is_public THEN '开放共享' ELSE '私有' END
    ),
    jsonb_build_object(
        'item_count', md.item_count,
        'is_public', md.is_public,
        'task_type', md.task_type,
        'backfilled', true
    ),
    md.created_at
FROM cc_model_datasets md
WHERE NOT EXISTS (
    SELECT 1
    FROM cc_dataset_activity_logs l
    WHERE l.dataset_id = md.dataset_id
      AND l.action_type = 'CREATE'
);

INSERT INTO cc_dataset_activity_logs (
    dataset_id, action_type, actor, item_delta, summary, details, created_at
)
SELECT
    md.dataset_id,
    'LOCK',
    COALESCE(NULLIF(md.locked_by, ''), NULLIF(md.created_by, ''), 'admin'),
    0,
    CASE
        WHEN md.manifest_sha256 IS NOT NULL AND length(md.manifest_sha256) >= 10
            THEN format('锁定数据集版本（%s…）', left(md.manifest_sha256, 10))
        ELSE '锁定数据集版本'
    END,
    jsonb_build_object(
        'manifest_sha256', md.manifest_sha256,
        'item_count', md.item_count,
        'backfilled', true
    ),
    GREATEST(
        COALESCE(md.locked_at, md.created_at + interval '1 millisecond'),
        md.created_at + interval '1 millisecond'
    )
FROM cc_model_datasets md
WHERE md.is_frozen = TRUE
  AND NOT EXISTS (
      SELECT 1
      FROM cc_dataset_activity_logs l
      WHERE l.dataset_id = md.dataset_id
        AND l.action_type = 'LOCK'
  );
