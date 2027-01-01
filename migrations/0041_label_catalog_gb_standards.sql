-- 0039: 为全局 1~254 样本分类字典并入国家测绘/自然资源标准编码映射
-- gb_dlbm: GB/T 21010-2017《土地利用现状分类》（三调地类编码 DLBM）
-- gb_cc  : GB/T 13923-2022《基础地理信息要素分类与代码》（6位层次码 CC）

ALTER TABLE cc_sample_label_catalog
    ADD COLUMN IF NOT EXISTS gb_dlbm VARCHAR(16),
    ADD COLUMN IF NOT EXISTS gb_cc   VARCHAR(16);

CREATE INDEX IF NOT EXISTS idx_cc_sample_label_catalog_gb_dlbm
    ON cc_sample_label_catalog (gb_dlbm)
    WHERE gb_dlbm IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_cc_sample_label_catalog_gb_cc
    ON cc_sample_label_catalog (gb_cc)
    WHERE gb_cc IS NOT NULL;

-- 为内置核心地物回填国标编码映射
UPDATE cc_sample_label_catalog SET gb_dlbm = '0101', gb_cc = '810101' WHERE class_id = 11 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0103', gb_cc = '810102' WHERE class_id = 12 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1202', gb_cc = '310700' WHERE class_id = 13 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0201', gb_cc = '810200' WHERE class_id = 14 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0301', gb_cc = '810301' WHERE class_id = 21 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0305', gb_cc = '810302' WHERE class_id = 22 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0401', gb_cc = '810400' WHERE class_id = 25 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0810', gb_cc = '810405' WHERE class_id = 26 AND gb_dlbm IS NULL;

UPDATE cc_sample_label_catalog SET gb_dlbm = '1101', gb_cc = '210100' WHERE class_id = 31 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1102', gb_cc = '230100' WHERE class_id = 32 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1104', gb_cc = '230300' WHERE class_id = 33 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1105', gb_cc = '240100' WHERE class_id = 36 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1007', gb_cc = '260100' WHERE class_id = 38 AND gb_dlbm IS NULL;

UPDATE cc_sample_label_catalog SET gb_dlbm = '0701', gb_cc = '310100' WHERE class_id = 51 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0501', gb_cc = '310200' WHERE class_id = 52 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0802', gb_cc = '310300' WHERE class_id = 58 AND gb_dlbm IS NULL;

UPDATE cc_sample_label_catalog SET gb_dlbm = '0601', gb_cc = '310400' WHERE class_id = 71 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0601', gb_cc = '350400' WHERE class_id = 72 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0601', gb_cc = '350300' WHERE class_id = 73 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0603', gb_cc = '350500' WHERE class_id = 74 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0809', gb_cc = '510100' WHERE class_id = 75 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '0602', gb_cc = '350100' WHERE class_id = 78 AND gb_dlbm IS NULL;

UPDATE cc_sample_label_catalog SET gb_dlbm = '1003', gb_cc = '420100' WHERE class_id = 91 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1006', gb_cc = '420500' WHERE class_id = 92 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1001', gb_cc = '410100' WHERE class_id = 93 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1003', gb_cc = '450100' WHERE class_id = 95 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1005', gb_cc = '460100' WHERE class_id = 96 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1004', gb_cc = '430600' WHERE class_id = 97 AND gb_dlbm IS NULL;

UPDATE cc_sample_label_catalog SET gb_dlbm = '1207', gb_cc = '820100' WHERE class_id = 131 AND gb_dlbm IS NULL;
UPDATE cc_sample_label_catalog SET gb_dlbm = '1110', gb_cc = '250100' WHERE class_id = 133 AND gb_dlbm IS NULL;

-- 补齐 GB/T 21010-2017 常用遥感地类（若编号空闲则自动并入）
INSERT INTO cc_sample_label_catalog (
    class_id, class_key, name, category_group, color, icon, recommended_tasks, description, is_builtin, sort_order, gb_dlbm, gb_cc
) VALUES
    (15, 'irrigated_land', '水浇地', 'agri_forest', '#e8f5a3', chr(983155), ARRAY['segmentation','classification'], 'GB/T 21010 [0102] 有水源保证和灌溉设施的耕地', TRUE, 15, '0102', '810103'),
    (23, 'bamboo_forest', '竹林地', 'agri_forest', '#2e8b57', chr(984069), ARRAY['segmentation','classification'], 'GB/T 21010 [0302] 生长竹类植物郁闭度 ≥0.2 的林地', TRUE, 23, '0302', '810303'),
    (24, 'other_woodland', '其他林地', 'agri_forest', '#4d7c0f', chr(983850), ARRAY['segmentation','classification'], 'GB/T 21010 [0307] 疏林地、未成林地、迹地及苗圃', TRUE, 24, '0307', '810309'),
    (34, 'marsh_wetland', '沼泽草地与湿地', 'water_wetland', '#20b2aa', chr(984291), ARRAY['segmentation','classification'], 'GB/T 21010 [0402/1105] 沼泽湿地与常年积水草甸', TRUE, 34, '0402', '240200'),
    (35, 'irrigation_ditch', '农田沟渠', 'water_wetland', '#38bdf8', chr(984973), ARRAY['segmentation'], 'GB/T 21010 [1107] 人工修建的农田排灌沟渠', TRUE, 35, '1107', '220100'),
    (132, 'saline_alkali', '盐碱地', 'terrain_change', '#d6d3d1', chr(61192), ARRAY['segmentation','classification'], 'GB/T 21010 [1205] 表层盐碱聚集、仅生长耐盐植物的土地', TRUE, 132, '1205', '820300'),
    (134, 'sandy_land', '沙地', 'terrain_change', '#fde68a', chr(61192), ARRAY['segmentation','classification'], 'GB/T 21010 [1206] 表层为沙覆盖、基本无植被的土地', TRUE, 134, '1206', '820200')
ON CONFLICT (class_id) DO NOTHING;
