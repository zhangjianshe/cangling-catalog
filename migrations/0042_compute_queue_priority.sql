-- 0042_compute_queue_priority.sql
-- 算力资源调度队列优先级：支持管理员动态调整排队中 AI 解译任务与模型训练任务的优先认领顺序

ALTER TABLE cc_ai_inference_jobs
    ADD COLUMN IF NOT EXISTS priority INTEGER NOT NULL DEFAULT 0;

ALTER TABLE cc_training_runs
    ADD COLUMN IF NOT EXISTS priority INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_cc_ai_inference_jobs_queued_prio
    ON cc_ai_inference_jobs (priority DESC, created_at ASC)
    WHERE status = 'QUEUED';

CREATE INDEX IF NOT EXISTS idx_cc_training_runs_queued_prio
    ON cc_training_runs (priority DESC, created_at ASC)
    WHERE status = 'QUEUED';
