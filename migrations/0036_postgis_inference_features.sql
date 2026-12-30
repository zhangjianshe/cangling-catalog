-- 0036_postgis_inference_features.sql
-- 大规模 AI 解译矢量成果 PostGIS 空间特征表：支撑视口流式抽稀查询、ST_AsMVT 矢量瓦片、单图斑在线修编与 GPKG/FGB 多格式导出

CREATE TABLE IF NOT EXISTS cc_inference_features (
    feature_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    asset_id UUID NOT NULL,
    dataset_id UUID NOT NULL,
    class_id INTEGER NOT NULL DEFAULT 1,
    class_name TEXT,
    confidence DOUBLE PRECISION,
    area_m2 DOUBLE PRECISION NOT NULL DEFAULT 0,
    geom GEOMETRY(MultiPolygon, 4326) NOT NULL,
    properties JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_inf_feat_asset_fk FOREIGN KEY (asset_id)
        REFERENCES cc_dataset_assets(asset_id) ON DELETE CASCADE,
    CONSTRAINT cc_inf_feat_dataset_fk FOREIGN KEY (dataset_id)
        REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_cc_inf_feat_geom_gist
    ON cc_inference_features USING GIST (geom);

CREATE INDEX IF NOT EXISTS idx_cc_inf_feat_asset_area
    ON cc_inference_features (asset_id, area_m2 DESC);

CREATE INDEX IF NOT EXISTS idx_cc_inf_feat_dataset
    ON cc_inference_features (dataset_id);
