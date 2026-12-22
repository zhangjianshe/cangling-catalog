-- 0018_ingest_jobs_gf_preproc.sql
-- 扩展 cc_ingest_jobs.source_kind 检查约束以支持高分原始包 GPU 预处理与分布式 Worker 队列 (GF_PREPROC)

ALTER TABLE cc_ingest_jobs DROP CONSTRAINT IF EXISTS cc_ingest_jobs_source_kind_check;
ALTER TABLE cc_ingest_jobs
    ADD CONSTRAINT cc_ingest_jobs_source_kind_check
    CHECK (source_kind IN (
        'AUTO_WATCH_DIR',
        'KEEPER_UPLOAD',
        'SHARED_DIR_SCAN',
        'VENDOR_HARVEST',
        'REMOTE_PULL',
        'GF_PREPROC'
    ));

ALTER TABLE cc_ingest_jobs
    ALTER COLUMN source_ref TYPE TEXT;
