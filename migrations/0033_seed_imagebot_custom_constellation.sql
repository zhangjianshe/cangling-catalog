-- 0033_seed_imagebot_custom_constellation.sql
-- 新增平台自有缺省星座字典项（IMAGEBOT），供用户直接上传无伴随元数据的已校准正射 GeoTIFF / 航飞与融合栅格影像自动归类入库。
-- 不写入 cc_satellites 轨道表（无 NORAD TLE），保持「卫星轨道」页签仅展示真实在轨卫星。

INSERT INTO cc_constellations (code, name, operator, is_commercial, description)
VALUES (
    'IMAGEBOT',
    'ImageBot 自有校准影像',
    'ImageBot Platform',
    FALSE,
    '用户上传或第三方已几何校准的标准正射 GeoTIFF、无人机航飞与多源融合栅格影像'
)
ON CONFLICT (code) DO UPDATE SET
    name = EXCLUDED.name,
    operator = EXCLUDED.operator,
    is_commercial = EXCLUDED.is_commercial,
    description = EXCLUDED.description;
