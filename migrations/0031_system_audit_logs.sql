-- 0031: 全局系统重要日志表（cc_system_logs），按五大业务模块与日志级别索引，支持管理员服务端分页审计
-- 设计说明见 design/02-metadata-schema-and-storage.md §3.11 与 design/talks.md #176

CREATE TABLE IF NOT EXISTS cc_system_logs (
    log_id              BIGSERIAL
                        CONSTRAINT cc_system_logs_pkey PRIMARY KEY,
    module              VARCHAR(32) NOT NULL
                        CONSTRAINT cc_system_logs_module_chk
                        CHECK (module IN ('auth', 'ingest', 'dataset', 'sample', 'system')),
    level               VARCHAR(16) NOT NULL DEFAULT 'INFO'
                        CONSTRAINT cc_system_logs_level_chk
                        CHECK (level IN ('INFO', 'WARN', 'ERROR')),
    action              VARCHAR(64) NOT NULL,
    actor               VARCHAR(96) NOT NULL DEFAULT 'system',
    target_id           VARCHAR(128),
    summary             TEXT NOT NULL,
    details             JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_system_logs_created_at
    ON cc_system_logs (created_at DESC, log_id DESC);
CREATE INDEX IF NOT EXISTS idx_cc_system_logs_module_created
    ON cc_system_logs (module, created_at DESC, log_id DESC);
CREATE INDEX IF NOT EXISTS idx_cc_system_logs_level_created
    ON cc_system_logs (level, created_at DESC, log_id DESC);

-- 幂等回填存量重要历史日志（仅在首次建表为空时执行）
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM cc_system_logs LIMIT 1) THEN
        -- 1. 回填账号目录初始化记录
        INSERT INTO cc_system_logs (module, level, action, actor, target_id, summary, details, created_at)
        SELECT
            'auth',
            CASE WHEN u.is_disabled THEN 'WARN' ELSE 'INFO' END,
            'USER_PROVISIONED',
            'system',
            u.username,
            format('账号「%s」(%s, 来源: %s) 已注册就绪', COALESCE(NULLIF(u.display_name, ''), u.username), u.role, u.auth_source),
            jsonb_build_object('username', u.username, 'role', u.role, 'auth_source', u.auth_source, 'is_disabled', u.is_disabled),
            u.created_at
        FROM cc_admin_users u;

        -- 2. 回填已完成/失败/待审核的重要数据入库任务（最近 300 条）
        INSERT INTO cc_system_logs (module, level, action, actor, target_id, summary, details, created_at)
        SELECT
            'ingest',
            CASE
                WHEN j.status = 'FAILED' THEN 'ERROR'
                WHEN j.status IN ('NEEDS_REVIEW', 'REJECTED') THEN 'WARN'
                ELSE 'INFO'
            END,
            'INGEST_' || j.status,
            'system',
            j.job_id::text,
            CASE
                WHEN j.status = 'COMPLETED' THEN format('影像入库完成：%s（来源: %s）', j.file_name, j.source_kind)
                WHEN j.status = 'FAILED' THEN format('影像入库失败：%s — %s', j.file_name, COALESCE(LEFT(j.error_message, 160), '未知错误'))
                WHEN j.status = 'NEEDS_REVIEW' THEN format('影像待人工审核：%s — %s', j.file_name, COALESCE(LEFT(j.error_message, 160), '缺少空间参考或采集时间'))
                ELSE format('入库任务状态变更 (%s)：%s', j.status, j.file_name)
            END,
            jsonb_build_object(
                'job_id', j.job_id,
                'source_kind', j.source_kind,
                'file_name', j.file_name,
                'status', j.status,
                'target_item_id', j.target_item_id,
                'error_message', j.error_message
            ),
            j.updated_at
        FROM (
            SELECT * FROM cc_ingest_jobs
            WHERE status IN ('COMPLETED', 'FAILED', 'NEEDS_REVIEW', 'REJECTED')
            ORDER BY updated_at DESC
            LIMIT 300
        ) j;

        -- 3. 回填数据集与样本网格关键里程碑事件（过滤单图斑高频标绘噪音，最近 300 条）
        INSERT INTO cc_system_logs (module, level, action, actor, target_id, summary, details, created_at)
        SELECT
            CASE
                WHEN l.action_type IN ('UPDATE_CLASSES', 'ACTIVATE_GRID', 'ASSIGN_GRID', 'REVIEW_GRID', 'PROMOTE_INFERENCE')
                    THEN 'sample'
                ELSE 'dataset'
            END,
            'INFO',
            'DATASET_' || l.action_type,
            COALESCE(NULLIF(l.actor, ''), 'system'),
            COALESCE(d.code, l.dataset_id::text),
            CASE
                WHEN d.name IS NOT NULL THEN format('【%s】%s', d.name, l.summary)
                ELSE l.summary
            END,
            l.details || jsonb_build_object('dataset_id', l.dataset_id, 'dataset_code', d.code, 'item_delta', l.item_delta),
            l.created_at
        FROM (
            SELECT * FROM cc_dataset_activity_logs
            WHERE action_type NOT IN ('ADD_SAMPLES', 'UPDATE_SAMPLE', 'REMOVE_SAMPLE', 'SPLIT_SAMPLES', 'MERGE_SAMPLES', 'BREAK_SAMPLES')
            ORDER BY created_at DESC
            LIMIT 300
        ) l
        LEFT JOIN cc_model_datasets d ON d.dataset_id = l.dataset_id;

        -- 4. 回填独立样本工程创建记录
        INSERT INTO cc_system_logs (module, level, action, actor, target_id, summary, details, created_at)
        SELECT
            'sample',
            'INFO',
            'CREATE_SAMPLE_PROJECT',
            p.created_by,
            p.code,
            format('创建样本工程「%s」(%s, 任务范式: %s)', p.name, p.code, p.task_type),
            jsonb_build_object('project_id', p.project_id, 'code', p.code, 'task_type', p.task_type),
            p.created_at
        FROM cc_sample_projects p;
    END IF;
END $$;
