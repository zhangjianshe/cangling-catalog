-- 0028_repair_sample_geometry_collections.sql
-- 修复因多边形 ST_MakeValid 产生退化尖刺线而落库的 GEOMETRYCOLLECTION 样本几何（提取有效面/线/点并归一化单部件 MultiPolygon），
-- 并添加表级约束 cc_dataset_samples_geom_no_collection_check 严禁 GEOMETRYCOLLECTION 进入样本表（防止三维地球 WASM 矢量渲染器拒收）。

WITH extracted AS (
    SELECT
        s.sample_id,
        CASE
            WHEN NOT ST_IsEmpty(ST_CollectionExtract(ST_MakeValid(s.geom), 3))
            THEN ST_CollectionExtract(ST_MakeValid(s.geom), 3)
            WHEN NOT ST_IsEmpty(ST_CollectionExtract(ST_MakeValid(s.geom), 2))
            THEN ST_CollectionExtract(ST_MakeValid(s.geom), 2)
            ELSE ST_CollectionExtract(ST_MakeValid(s.geom), 1)
        END AS raw_g
    FROM cc_dataset_samples s
    WHERE GeometryType(s.geom) = 'GEOMETRYCOLLECTION'
),
normalized AS (
    SELECT
        e.sample_id,
        CASE
            WHEN GeometryType(e.raw_g) IN ('MULTIPOLYGON', 'MULTILINESTRING', 'MULTIPOINT')
                 AND ST_NumGeometries(e.raw_g) = 1
            THEN ST_GeometryN(e.raw_g, 1)
            ELSE e.raw_g
        END AS clean_g
    FROM extracted e
    WHERE e.raw_g IS NOT NULL AND NOT ST_IsEmpty(e.raw_g)
)
UPDATE cc_dataset_samples s
SET geom = n.clean_g,
    bbox = ARRAY[
        ST_XMin(n.clean_g)::float8,
        ST_YMin(n.clean_g)::float8,
        ST_XMax(n.clean_g)::float8,
        ST_YMax(n.clean_g)::float8
    ],
    area_m2 = COALESCE(ST_Area(n.clean_g::geography)::float8, 0.0),
    updated_at = NOW()
FROM normalized n
WHERE s.sample_id = n.sample_id;

DELETE FROM cc_dataset_samples
WHERE GeometryType(geom) = 'GEOMETRYCOLLECTION' OR ST_IsEmpty(geom);

ALTER TABLE cc_dataset_samples
    DROP CONSTRAINT IF EXISTS cc_dataset_samples_geom_no_collection_check;

ALTER TABLE cc_dataset_samples
    ADD CONSTRAINT cc_dataset_samples_geom_no_collection_check
    CHECK (GeometryType(geom) <> 'GEOMETRYCOLLECTION' AND NOT ST_IsEmpty(geom));
