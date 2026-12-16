-- 扩展 ingest_jobs 支持后台自动目录盯盘 (AUTO_WATCH_DIR)、缺失空间元数据转人工审核 (NEEDS_REVIEW / REJECTED) 与按天统计索引
ALTER TABLE ingest_jobs DROP CONSTRAINT IF EXISTS ingest_jobs_source_kind_check;
ALTER TABLE ingest_jobs
    ADD CONSTRAINT ingest_jobs_source_kind_check
    CHECK (source_kind IN (
        'AUTO_WATCH_DIR',
        'KEEPER_UPLOAD',
        'SHARED_DIR_SCAN',
        'VENDOR_HARVEST',
        'REMOTE_PULL'
    ));

ALTER TABLE ingest_jobs DROP CONSTRAINT IF EXISTS ingest_jobs_status_check;
ALTER TABLE ingest_jobs
    ADD CONSTRAINT ingest_jobs_status_check
    CHECK (status IN (
        'PENDING',
        'UPLOADING',
        'VERIFYING',
        'NORMALIZING',
        'NEEDS_REVIEW',
        'COMPLETED',
        'REJECTED',
        'FAILED'
    ));

ALTER TABLE ingest_jobs
    ADD COLUMN IF NOT EXISTS review_context JSONB NOT NULL DEFAULT '{}'::jsonb;

CREATE INDEX IF NOT EXISTS idx_ingest_jobs_created_at
    ON ingest_jobs (created_at DESC);

CREATE INDEX IF NOT EXISTS idx_ingest_jobs_sha256
    ON ingest_jobs (expected_sha256)
    WHERE expected_sha256 IS NOT NULL;
