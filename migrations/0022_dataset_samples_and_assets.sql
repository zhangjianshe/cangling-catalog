-- 0022_dataset_samples_and_assets.sql
-- 数据集交互样本空间要素表（cc_dataset_samples）与版本化解译成果资产表（cc_dataset_assets），
-- 以及数据集分类体系字典列（cc_model_datasets.label_classes）与审计日志动作枚举扩展。

-- 1. 数据集主表扩展类别字典
ALTER TABLE cc_model_datasets
    ADD COLUMN IF NOT EXISTS label_classes JSONB NOT NULL DEFAULT '[]'::jsonb;

-- 2. 数据集交互样本空间要素表（活数据：支持多边形/矩形标注图斑 ANNOTATION 与完备负样本采样区 ROI_BOX）
CREATE TABLE IF NOT EXISTS cc_dataset_samples (
    sample_id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id          UUID NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    feature_kind        VARCHAR(16) NOT NULL DEFAULT 'ANNOTATION'
                        CONSTRAINT cc_dataset_samples_kind_check
                        CHECK (feature_kind IN ('ANNOTATION', 'ROI_BOX')),
    class_id            INTEGER NOT NULL DEFAULT 1,
    class_name          VARCHAR(64) NOT NULL DEFAULT '默认类别',
    class_color         VARCHAR(16) NOT NULL DEFAULT '#2ecc71',
    sample_split        VARCHAR(16) NOT NULL DEFAULT 'train'
                        CONSTRAINT cc_dataset_samples_split_check
                        CHECK (sample_split IN ('train', 'val', 'test')),
    geom                GEOMETRY(Geometry, 4326) NOT NULL,
    bbox                DOUBLE PRECISION[4] NOT NULL,
    area_m2             DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    source_item_id      UUID,
    notes               TEXT,
    properties          JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_by          VARCHAR(64),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_samples_ds_created
    ON cc_dataset_samples (dataset_id, feature_kind, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_samples_geom_gist
    ON cc_dataset_samples USING GIST (geom);

-- 3. 数据集解译成果资产表（版本化文件资产：支持矢量 GeoJSON/FlatGeobuf、无损分类掩膜 PNG/COG 与样本归档包）
CREATE TABLE IF NOT EXISTS cc_dataset_assets (
    asset_id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id          UUID NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    asset_category      VARCHAR(24) NOT NULL DEFAULT 'INFERENCE'
                        CONSTRAINT cc_dataset_assets_category_check
                        CHECK (asset_category IN ('INFERENCE', 'SAMPLE_ARCHIVE')),
    asset_key           VARCHAR(64) NOT NULL,
    title               VARCHAR(128) NOT NULL,
    data_format         VARCHAR(24) NOT NULL
                        CONSTRAINT cc_dataset_assets_format_check
                        CHECK (data_format IN ('VECTOR', 'RASTER_MASK', 'ARCHIVE')),
    model_name          VARCHAR(96),
    source_item_id      UUID,
    footprint           GEOMETRY(MultiPolygon, 4326),
    bbox                DOUBLE PRECISION[4],
    area_km2            DOUBLE PRECISION,
    feature_count       INTEGER,
    storage_backend     VARCHAR(32) NOT NULL
                        CONSTRAINT cc_dataset_assets_backend_check
                        CHECK (storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')),
    href                TEXT NOT NULL,
    mime_type           VARCHAR(96) NOT NULL,
    file_size_bytes     BIGINT,
    checksum_sha256     VARCHAR(64),
    raster_meta         JSONB NOT NULL DEFAULT '{}'::jsonb,
    extra_metadata      JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_by          VARCHAR(64),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_dataset_assets_unique_key UNIQUE (dataset_id, asset_key)
);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_assets_ds_cat
    ON cc_dataset_assets (dataset_id, asset_category, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_assets_footprint_gist
    ON cc_dataset_assets USING GIST (footprint)
    WHERE footprint IS NOT NULL;

-- 4. 扩展数据集活动审计日志 action_type 检查约束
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
        'PROMOTE_ASSET'
    ));
