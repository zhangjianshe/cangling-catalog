-- 扩展 cc_ingest_jobs.source_kind 检查约束，支持将 REMOTE_CATALOG（外部目录）影像后台拉取归档为 LOCAL_ARCHIVE（本地有原图）
ALTER TABLE cc_ingest_jobs DROP CONSTRAINT IF EXISTS cc_ingest_jobs_source_kind_check;

ALTER TABLE cc_ingest_jobs
    ADD CONSTRAINT cc_ingest_jobs_source_kind_check
    CHECK (source_kind IN ('KEEPER_UPLOAD', 'SHARED_DIR_SCAN', 'VENDOR_HARVEST', 'REMOTE_PULL'));
