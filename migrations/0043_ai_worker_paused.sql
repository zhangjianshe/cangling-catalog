-- 0043_ai_worker_paused.sql
-- 支持管理员暂停/恢复单个 GPU 计算节点认领新任务（不影响当前正在执行的任务）

ALTER TABLE cc_ai_workers
    ADD COLUMN IF NOT EXISTS paused BOOLEAN NOT NULL DEFAULT FALSE;
