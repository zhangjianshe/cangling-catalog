-- 0012_dataset_region_coverage_overlap.sql
-- 为 cc_model_datasets 增加关联行政区划元数据及椭球覆盖度 (coverage_pct) / 多景重叠度 (overlap_pct) 持久化字段，并回填存量数据集指标

ALTER TABLE cc_model_datasets
    ADD COLUMN IF NOT EXISTS region_code     VARCHAR(32),
    ADD COLUMN IF NOT EXISTS region_name     VARCHAR(128),
    ADD COLUMN IF NOT EXISTS region_area_km2 NUMERIC(12, 3),
    ADD COLUMN IF NOT EXISTS coverage_pct    NUMERIC(6, 2),
    ADD COLUMN IF NOT EXISTS overlap_pct     NUMERIC(6, 2);

-- 为存量数据集基于 PostGIS ::geography 椭球面积回填 region_area_km2、coverage_pct 与 overlap_pct
UPDATE cc_model_datasets d
SET
    region_area_km2 = CASE
        WHEN d.aoi_geom IS NOT NULL AND NOT ST_IsEmpty(d.aoi_geom)
            THEN ROUND((COALESCE(NULLIF(ST_Area(d.aoi_geom::geography), 'NaN'::float8), 0.0) / 1000000.0)::numeric, 3)
        ELSE NULL
    END,
    coverage_pct = sub.cov_pct,
    overlap_pct = sub.ovl_pct
FROM (
    SELECT
        ds.dataset_id,
        CASE
            WHEN ds.aoi_geom IS NULL OR ST_IsEmpty(ds.aoi_geom) THEN NULL
            WHEN COALESCE(NULLIF(ST_Area(ds.aoi_geom::geography), 'NaN'::float8), 0.0) <= 0.0 THEN 0.00
            ELSE LEAST(
                100.00,
                GREATEST(
                    0.00,
                    ROUND(
                        (
                            (CASE
                                WHEN u.ugeom IS NULL OR ST_IsEmpty(u.ugeom) THEN 0.0
                                ELSE COALESCE(NULLIF(ST_Area(u.ugeom::geography), 'NaN'::float8), 0.0)
                             END)
                            / NULLIF(ST_Area(ds.aoi_geom::geography), 'NaN'::float8)
                            * 100.0
                        )::numeric,
                        2
                    )
                )
            )
        END AS cov_pct,
        CASE
            WHEN u.ugeom IS NULL OR ST_IsEmpty(u.ugeom) THEN 0.00
            WHEN COALESCE(NULLIF(ST_Area(u.ugeom::geography), 'NaN'::float8), 0.0) <= 0.0 THEN 0.00
            ELSE LEAST(
                100.00,
                GREATEST(
                    0.00,
                    ROUND(
                        (
                            (CASE
                                WHEN ov.ogeom IS NULL OR ST_IsEmpty(ov.ogeom) THEN 0.0
                                ELSE COALESCE(NULLIF(ST_Area(ov.ogeom::geography), 'NaN'::float8), 0.0)
                             END)
                            / NULLIF(ST_Area(u.ugeom::geography), 'NaN'::float8)
                            * 100.0
                        )::numeric,
                        2
                    )
                )
            )
        END AS ovl_pct
    FROM cc_model_datasets ds
    LEFT JOIN LATERAL (
        SELECT ST_CollectionExtract(
            ST_MakeValid(
                ST_UnaryUnion(
                    ST_Collect(
                        CASE
                            WHEN ds.aoi_geom IS NOT NULL THEN
                                ST_CollectionExtract(ST_MakeValid(ST_Intersection(i.footprint, ds.aoi_geom)), 3)
                            ELSE
                                i.footprint
                        END
                    )
                )
            ),
            3
        ) AS ugeom
        FROM cc_model_dataset_items di
        JOIN cc_imagery_items i ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
        WHERE di.dataset_id = ds.dataset_id AND i.is_visible = TRUE
    ) u ON TRUE
    LEFT JOIN LATERAL (
        WITH clipped AS (
            SELECT
                di.item_id,
                CASE
                    WHEN ds.aoi_geom IS NOT NULL THEN
                        ST_CollectionExtract(ST_MakeValid(ST_Intersection(i.footprint, ds.aoi_geom)), 3)
                    ELSE
                        i.footprint
                END AS geom
            FROM cc_model_dataset_items di
            JOIN cc_imagery_items i ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
            WHERE di.dataset_id = ds.dataset_id AND i.is_visible = TRUE
        ),
        valid_c AS (
            SELECT item_id, geom FROM clipped WHERE geom IS NOT NULL AND NOT ST_IsEmpty(geom)
        )
        SELECT ST_CollectionExtract(
            ST_MakeValid(
                ST_UnaryUnion(
                    ST_Collect(ST_Intersection(a.geom, b.geom))
                )
            ),
            3
        ) AS ogeom
        FROM valid_c a
        JOIN valid_c b
          ON a.item_id < b.item_id
         AND a.geom && b.geom
         AND ST_Intersects(a.geom, b.geom)
    ) ov ON TRUE
) sub
WHERE d.dataset_id = sub.dataset_id;
