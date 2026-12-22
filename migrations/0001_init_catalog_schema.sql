-- 0001_init_catalog_schema.sql
-- Cangling Catalog 核心元数据、时空分区、资产、渠道、导入任务与模型数据集 Schema
-- 严格遵循 AGENTS.md 五条空间与时间数据红线（EPSG:4326 MultiPolygon、椭球面积、UTC TIMESTAMPTZ、STAC 1.0+）

CREATE EXTENSION IF NOT EXISTS postgis;
CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- 1. 星座与运营商字典表
CREATE TABLE IF NOT EXISTS cc_constellations (
    code            VARCHAR(32) PRIMARY KEY,
    name            VARCHAR(128) NOT NULL,
    operator        VARCHAR(128) NOT NULL,
    is_commercial   BOOLEAN NOT NULL DEFAULT TRUE,
    description     TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 2. 卫星与主载荷参数表
CREATE TABLE IF NOT EXISTS cc_satellites (
    satellite_id    VARCHAR(32) PRIMARY KEY,
    constellation   VARCHAR(32) NOT NULL REFERENCES cc_constellations(code),
    norad_id        INTEGER,
    sensor_type     VARCHAR(16) NOT NULL CHECK (sensor_type IN ('OPTICAL', 'SAR', 'HYPERSPECTRAL', 'VIDEO', 'THERMAL')),
    native_gsd_m    NUMERIC(6,3),
    swath_width_km  NUMERIC(8,2),
    bands_spec      JSONB NOT NULL DEFAULT '[]'::jsonb,
    launch_date     DATE,
    status          VARCHAR(16) NOT NULL DEFAULT 'ACTIVE',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 3. 影像核心元数据声明式范围分区主表
CREATE TABLE IF NOT EXISTS cc_imagery_items (
    id                   UUID NOT NULL DEFAULT gen_random_uuid(),
    stac_id              VARCHAR(160) NOT NULL,
    canonical_hash       VARCHAR(64),

    -- 平台与产品层级
    satellite_id         VARCHAR(32) NOT NULL,
    constellation        VARCHAR(32) NOT NULL,
    sensor_type          VARCHAR(16) NOT NULL CHECK (sensor_type IN ('OPTICAL', 'SAR', 'HYPERSPECTRAL', 'VIDEO', 'THERMAL')),
    parent_strip_id      VARCHAR(128),
    geometry_granularity VARCHAR(16) NOT NULL DEFAULT 'SCENE' CHECK (geometry_granularity IN ('SCENE', 'STRIP', 'TILE')),
    product_level        VARCHAR(32),

    -- 时空核心检索列（UTC 标准时间 + WGS84 MultiPolygon 几何）
    acquisition_time     TIMESTAMPTZ NOT NULL,
    start_datetime       TIMESTAMPTZ,
    end_datetime         TIMESTAMPTZ,
    footprint            GEOMETRY(MultiPolygon, 4326) NOT NULL,
    bbox                 DOUBLE PRECISION[4] NOT NULL,
    area_km2             NUMERIC(12,2) NOT NULL CHECK (area_km2 >= 0),
    h3_res5_cells        BIGINT[],

    -- 通用高频质量与观测几何指标
    gsd                  NUMERIC(6,3) NOT NULL CHECK (gsd > 0),
    cloud_cover          NUMERIC(5,2) CHECK (cloud_cover IS NULL OR (cloud_cover >= 0 AND cloud_cover <= 100)),
    off_nadir            NUMERIC(5,2) CHECK (off_nadir IS NULL OR (off_nadir >= 0 AND off_nadir <= 90)),
    sun_elevation        NUMERIC(5,2),
    incidence_angle      NUMERIC(5,2),

    -- STAC 多模态扩展属性
    properties           JSONB NOT NULL DEFAULT '{}'::jsonb,

    -- 全局资产可用状态
    availability_status  VARCHAR(20) NOT NULL DEFAULT 'REMOTE_CATALOG'
                         CHECK (availability_status IN ('LOCAL_ARCHIVE', 'REMOTE_CATALOG', 'OFFLINE_TAPE')),
    has_quicklook        BOOLEAN NOT NULL DEFAULT FALSE,
    is_visible           BOOLEAN NOT NULL DEFAULT TRUE,

    created_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    PRIMARY KEY (id, acquisition_time)
) PARTITION BY RANGE (acquisition_time);

-- 初始化历史归档分区、年度范围分区及默认兜底分区
CREATE TABLE IF NOT EXISTS cc_imagery_items_pre2020 PARTITION OF cc_imagery_items
    FOR VALUES FROM ('1970-01-01 00:00:00+00') TO ('2020-01-01 00:00:00+00');
CREATE TABLE IF NOT EXISTS cc_imagery_items_2020 PARTITION OF cc_imagery_items
    FOR VALUES FROM ('2020-01-01 00:00:00+00') TO ('2021-01-01 00:00:00+00');
CREATE TABLE IF NOT EXISTS cc_imagery_items_2021 PARTITION OF cc_imagery_items
    FOR VALUES FROM ('2021-01-01 00:00:00+00') TO ('2022-01-01 00:00:00+00');
CREATE TABLE IF NOT EXISTS cc_imagery_items_2022 PARTITION OF cc_imagery_items
    FOR VALUES FROM ('2022-01-01 00:00:00+00') TO ('2023-01-01 00:00:00+00');
CREATE TABLE IF NOT EXISTS cc_imagery_items_2023 PARTITION OF cc_imagery_items
    FOR VALUES FROM ('2023-01-01 00:00:00+00') TO ('2024-01-01 00:00:00+00');
CREATE TABLE IF NOT EXISTS cc_imagery_items_2024 PARTITION OF cc_imagery_items
    FOR VALUES FROM ('2024-01-01 00:00:00+00') TO ('2025-01-01 00:00:00+00');
CREATE TABLE IF NOT EXISTS cc_imagery_items_2025 PARTITION OF cc_imagery_items
    FOR VALUES FROM ('2025-01-01 00:00:00+00') TO ('2026-01-01 00:00:00+00');
CREATE TABLE IF NOT EXISTS cc_imagery_items_2026 PARTITION OF cc_imagery_items
    FOR VALUES FROM ('2026-01-01 00:00:00+00') TO ('2027-01-01 00:00:00+00');
CREATE TABLE IF NOT EXISTS cc_imagery_items_2027 PARTITION OF cc_imagery_items
    FOR VALUES FROM ('2027-01-01 00:00:00+00') TO ('2028-01-01 00:00:00+00');
CREATE TABLE IF NOT EXISTS cc_imagery_items_default PARTITION OF cc_imagery_items DEFAULT;

-- 核心空间、属性与 JSONB 索引（自动级联至各子分区）
CREATE INDEX IF NOT EXISTS idx_cc_imagery_items_footprint
    ON cc_imagery_items USING GIST (footprint);
CREATE INDEX IF NOT EXISTS idx_cc_imagery_items_core_filter
    ON cc_imagery_items (acquisition_time DESC, sensor_type, gsd, cloud_cover)
    WHERE is_visible = TRUE;
CREATE INDEX IF NOT EXISTS idx_cc_imagery_items_sat_acq
    ON cc_imagery_items (satellite_id, acquisition_time DESC);
CREATE INDEX IF NOT EXISTS idx_cc_imagery_items_strip
    ON cc_imagery_items (parent_strip_id)
    WHERE parent_strip_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_cc_imagery_items_stac_id
    ON cc_imagery_items (stac_id);
CREATE INDEX IF NOT EXISTS idx_cc_imagery_items_canonical_hash
    ON cc_imagery_items (canonical_hash)
    WHERE canonical_hash IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_cc_imagery_items_props_gin
    ON cc_imagery_items USING GIN (properties jsonb_path_ops);

-- 4. 影像资产文件明细表
CREATE TABLE IF NOT EXISTS cc_imagery_assets (
    asset_id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    item_id             UUID NOT NULL,
    item_acq_time       TIMESTAMPTZ NOT NULL,
    asset_key           VARCHAR(32) NOT NULL,
    asset_role          VARCHAR(32) NOT NULL,
    storage_backend     VARCHAR(32) NOT NULL
                        CHECK (storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL', 'VENDOR_PROXY', 'OSS_PUBLIC')),
    href                TEXT NOT NULL,
    mime_type           VARCHAR(96) NOT NULL,
    file_size_bytes     BIGINT,
    checksum_sha256     VARCHAR(64),
    raster_meta         JSONB NOT NULL DEFAULT '{}'::jsonb,
    extra_metadata      JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (item_id, asset_key)
);

CREATE INDEX IF NOT EXISTS idx_cc_imagery_assets_item ON cc_imagery_assets (item_id);
CREATE INDEX IF NOT EXISTS idx_cc_imagery_assets_sha256 ON cc_imagery_assets (checksum_sha256) WHERE checksum_sha256 IS NOT NULL;

-- 5. 商业渠道编目映射与计价规则表
CREATE TABLE IF NOT EXISTS cc_imagery_offerings (
    offering_id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    item_id             UUID NOT NULL,
    vendor_code         VARCHAR(32) NOT NULL,
    vendor_scene_id     VARCHAR(128) NOT NULL,
    vendor_catalog_raw  JSONB,
    min_order_area_km2  NUMERIC(8,2) DEFAULT 25.0,
    min_order_width_km  NUMERIC(6,2) DEFAULT 2.0,
    unit_price_per_km2  NUMERIC(10,2),
    currency            VARCHAR(8) DEFAULT 'CNY',
    delivery_sla_hours  INTEGER,
    is_orderable        BOOLEAN NOT NULL DEFAULT TRUE,
    last_synced_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (vendor_code, vendor_scene_id)
);

CREATE INDEX IF NOT EXISTS idx_cc_imagery_offerings_item ON cc_imagery_offerings (item_id);

-- 6. 数据导入与分片传输任务表（对接 cangling-keeper 断点续传与共享目录扫描）
CREATE TABLE IF NOT EXISTS cc_ingest_jobs (
    job_id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    source_kind         VARCHAR(32) NOT NULL CHECK (source_kind IN ('KEEPER_UPLOAD', 'SHARED_DIR_SCAN', 'VENDOR_HARVEST')),
    source_ref          VARCHAR(256),
    file_name           VARCHAR(256) NOT NULL,
    expected_bytes      BIGINT,
    received_bytes      BIGINT NOT NULL DEFAULT 0,
    expected_sha256     VARCHAR(64),
    staging_path        TEXT,
    status              VARCHAR(24) NOT NULL DEFAULT 'UPLOADING'
                        CHECK (status IN ('UPLOADING', 'VERIFYING', 'NORMALIZING', 'COMPLETED', 'FAILED')),
    target_item_id      UUID,
    error_message       TEXT,
    lease_expires_at    TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_ingest_jobs_status ON cc_ingest_jobs (status, created_at DESC);

-- 7. 模型数据集版本快照与关联表（对接训练采样与 cangling-daemon 推理流水线）
CREATE TABLE IF NOT EXISTS cc_model_datasets (
    dataset_id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code                VARCHAR(64) NOT NULL UNIQUE,
    name                VARCHAR(128) NOT NULL,
    task_type           VARCHAR(32) NOT NULL,
    aoi_geom            GEOMETRY(MultiPolygon, 4326),
    filter_criteria     JSONB NOT NULL DEFAULT '{}'::jsonb,
    patch_spec          JSONB NOT NULL DEFAULT '{}'::jsonb,
    item_count          INTEGER NOT NULL DEFAULT 0,
    is_frozen           BOOLEAN NOT NULL DEFAULT FALSE,
    manifest_sha256     VARCHAR(64),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS cc_model_dataset_items (
    dataset_id          UUID NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    item_id             UUID NOT NULL,
    item_acq_time       TIMESTAMPTZ NOT NULL,
    role                VARCHAR(24) NOT NULL DEFAULT 'train'
                        CHECK (role IN ('train', 'val', 'test', 'inference')),
    label_asset_id      UUID,
    added_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (dataset_id, item_id)
);
