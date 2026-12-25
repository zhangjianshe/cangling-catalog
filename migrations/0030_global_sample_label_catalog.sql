-- 0030: 全局预定义 1~254 遥感样本分类字典表（支持非连续分段标准编码、Nerd Fonts 图标与 200~254 自定义扩展号段）
-- 0 固定保留为可靠背景（background），255 固定保留为未标注忽略区（ignore_index）
-- 设计说明见 design/02-metadata-schema-and-storage.md §3.10 与 design/talks.md #173

CREATE TABLE IF NOT EXISTS cc_sample_label_catalog (
    class_id            INTEGER NOT NULL
                        CONSTRAINT cc_sample_label_catalog_pkey PRIMARY KEY
                        CONSTRAINT cc_sample_label_catalog_id_chk CHECK (class_id BETWEEN 1 AND 254),
    class_key           VARCHAR(64) NOT NULL
                        CONSTRAINT cc_sample_label_catalog_key_unique UNIQUE,
    name                VARCHAR(64) NOT NULL,
    category_group      VARCHAR(32) NOT NULL DEFAULT 'custom'
                        CONSTRAINT cc_sample_label_catalog_group_chk
                        CHECK (category_group IN (
                            'agri_forest', 'water_wetland', 'building_facility',
                            'energy_industry', 'transport_target', 'terrain_change', 'custom'
                        )),
    color               VARCHAR(16) NOT NULL DEFAULT '#2ecc71',
    icon                VARCHAR(32) NOT NULL DEFAULT '',
    recommended_tasks   TEXT[] NOT NULL DEFAULT ARRAY['segmentation']::TEXT[],
    description         VARCHAR(200),
    is_builtin          BOOLEAN NOT NULL DEFAULT FALSE,
    sort_order          INTEGER NOT NULL DEFAULT 0,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_sample_label_catalog_group
    ON cc_sample_label_catalog (category_group, sort_order ASC, class_id ASC);

INSERT INTO cc_sample_label_catalog (
    class_id, class_key, name, category_group, color, icon, recommended_tasks, description, is_builtin, sort_order
) VALUES
    -- 1. 耕地与农林植被 (10 ~ 29)
    (11, 'paddy_field', '水田', 'agri_forest', '#10b981', chr(985066), ARRAY['segmentation','classification'], '水稻及水生作物耕作地块 (U+F07EA md-rice)', TRUE, 11),
    (12, 'dry_farmland', '旱地耕地', 'agri_forest', '#22c55e', chr(983155), ARRAY['segmentation','classification'], '小麦、玉米等旱作农田图斑 (U+F0073 md-barley)', TRUE, 12),
    (13, 'greenhouse', '设施大棚', 'agri_forest', '#f59e0b', chr(983085), ARRAY['segmentation','detection'], '农业塑料大棚与玻璃温室 (U+F002D md-greenhouse)', TRUE, 13),
    (14, 'orchard_tea', '果园茶园', 'agri_forest', '#84cc16', chr(986726), ARRAY['segmentation','classification'], '果园、茶园等多年生经济作物园地 (U+F0E66 md-sprout)', TRUE, 14),
    (21, 'arbor_forest', '乔木林地', 'agri_forest', '#15803d', chr(984069), ARRAY['segmentation','classification'], '郁闭乔木林与防护林带 (U+F0405 md-pine_tree)', TRUE, 21),
    (22, 'shrub_wood', '灌木林地', 'agri_forest', '#16a34a', chr(983850), ARRAY['segmentation','classification'], '低矮灌木丛与疏林地 (U+F032A md-leaf)', TRUE, 22),
    (25, 'grassland', '天然草地', 'agri_forest', '#4ade80', chr(988432), ARRAY['segmentation','classification'], '草原、草甸及人工牧草地 (U+F1510 md-grass)', TRUE, 25),
    (26, 'urban_green', '城市绿地', 'agri_forest', '#2dd4bf', chr(983626), ARRAY['segmentation','classification'], '公园绿地与景观绿化带 (U+F024A md-flower)', TRUE, 26),

    -- 2. 水体与海洋湿地 (30 ~ 49)
    (31, 'river_canal', '河流渠系', 'water_wetland', '#0ea5e9', chr(984973), ARRAY['segmentation','classification'], '天然河道与人工干支渠水体 (U+F078D md-waves)', TRUE, 31),
    (32, 'lake_reservoir', '湖泊水库', 'water_wetland', '#0284c7', chr(984460), ARRAY['segmentation','classification'], '湖泊、水库及大型蓄水面 (U+F058C md-water)', TRUE, 32),
    (33, 'aquaculture_pond', '坑塘养殖', 'water_wetland', '#06b6d4', chr(983610), ARRAY['segmentation','classification'], '规则养殖鱼塘、虾塘与坑塘水面 (U+F023A md-fish)', TRUE, 33),
    (36, 'tidal_wetland', '滩涂湿地', 'water_wetland', '#38bdf8', chr(984291), ARRAY['segmentation','classification'], '沿海滩涂、沼泽与河口湿地 (U+F04E3 md-swim)', TRUE, 36),
    (38, 'port_harbor', '港口码头', 'water_wetland', '#0369a1', chr(983089), ARRAY['segmentation','classification'], '海港、内河码头岸线与泊位区 (U+F0031 md-anchor)', TRUE, 38),

    -- 3. 建筑与城镇设施 (50 ~ 69)
    (51, 'residential_bldg', '居民住宅', 'building_facility', '#3b82f6', chr(61461), ARRAY['segmentation','classification'], '城镇住宅小区与农村宅基地房屋 (U+F015 fa-house)', TRUE, 51),
    (52, 'commercial_office', '商业办公楼', 'building_facility', '#2563eb', chr(985489), ARRAY['segmentation','classification'], '写字楼、商场及高层公共建筑 (U+F0991 md-office_building)', TRUE, 52),
    (53, 'urban_dense_block', '城镇密集区', 'building_facility', '#6366f1', chr(983366), ARRAY['classification','segmentation'], '城中村或高密度建成街区 (U+F0146 md-city)', TRUE, 53),
    (55, 'warehouse_shed', '仓储物流棚', 'building_facility', '#60a5fa', chr(987009), ARRAY['segmentation','detection'], '大跨度蓝顶/白顶彩钢物流仓库 (U+F0F81 md-warehouse)', TRUE, 55),
    (57, 'stadium_playground', '体育场馆', 'building_facility', '#ec4899', chr(987129), ARRAY['segmentation','detection','classification'], '标准田径场、球场与大型体育馆 (U+F0FF9 md-stadium)', TRUE, 57),
    (58, 'public_campus', '学校医院园区', 'building_facility', '#818cf8', chr(984180), ARRAY['classification','segmentation'], '学校校区、医院与科研院所园区 (U+F0474 md-school)', TRUE, 58),

    -- 4. 能源与工矿设施 (70 ~ 89)
    (71, 'industrial_plant', '工矿厂房', 'energy_industry', '#8b5cf6', chr(983567), ARRAY['segmentation','classification'], '重工业厂区、化工装置与生产车间 (U+F020F md-factory)', TRUE, 71),
    (72, 'solar_pv', '光伏阵列', 'energy_industry', '#eab308', chr(986523), ARRAY['segmentation','classification'], '集中式光伏电站与分布式屋顶光伏板 (U+F0D9B md-solar_panel)', TRUE, 72),
    (73, 'wind_turbine', '风力发电机', 'energy_industry', '#a855f7', chr(986533), ARRAY['detection','segmentation'], '陆上与海上风电机组塔筒及机位 (U+F0DA5 md-wind_turbine)', TRUE, 73),
    (74, 'storage_tank', '油气储罐', 'energy_industry', '#d946ef', chr(984007), ARRAY['detection','segmentation'], '圆形石化储油罐与球罐设施 (U+F03C7 md-oil)', TRUE, 74),
    (75, 'power_substation', '变电站与铁塔', 'energy_industry', '#f97316', chr(986430), ARRAY['detection','segmentation'], '高压输电铁塔与变电站场区 (U+F0D3E md-transmission_tower)', TRUE, 75),
    (78, 'open_pit_mine', '露天矿采场', 'energy_industry', '#b45309', chr(986586), ARRAY['segmentation','change_detection','classification'], '露天采矿坑、尾矿库与排土场 (U+F0DDA md-mine)', TRUE, 78),

    -- 5. 交通路网与移动目标 (90 ~ 129)
    (91, 'highway_arterial', '高速与主干道', 'transport_target', '#f59e0b', chr(984567), ARRAY['segmentation','classification'], '高速公路、国道省道与城市主干路 (U+F05F7 md-highway)', TRUE, 91),
    (92, 'rural_street', '街巷与乡村路', 'transport_target', '#fbbf24', chr(61464), ARRAY['segmentation'], '机耕路、县乡支路与内部道路 (U+F018 fa-road)', TRUE, 92),
    (93, 'railway_track', '铁路轨道', 'transport_target', '#78716c', chr(984364), ARRAY['segmentation'], '高铁线路、普速铁路及编组站股道 (U+F052C md-train)', TRUE, 93),
    (95, 'bridge_overpass', '跨江大桥与立交', 'transport_target', '#fb923c', chr(984600), ARRAY['detection','segmentation'], '跨河跨海桥梁与城市互通立交桥 (U+F0618 md-bridge)', TRUE, 95),
    (96, 'airport_runway', '机场跑道停机坪', 'transport_target', '#94a3b8', chr(985163), ARRAY['segmentation','classification'], '民航及通用机场跑道、滑行道与停机坪 (U+F084B md-airport)', TRUE, 96),
    (97, 'parking_lot', '停车场', 'transport_target', '#64748b', chr(984035), ARRAY['segmentation','classification'], '露天集中停车场与物流货场 (U+F03E3 md-parking)', TRUE, 97),
    (101, 'ship_vessel', '船舶舰艇', 'transport_target', '#06b6d4', chr(61978), ARRAY['detection'], '货运船、渔船、游轮等水面船舶有向目标 (U+F21A fa-ship)', TRUE, 101),
    (102, 'airplane_target', '固定翼飞机', 'transport_target', '#ef4444', chr(983069), ARRAY['detection'], '停机坪与跑道上的各类固定翼飞机目标 (U+F001D md-airplane)', TRUE, 102),
    (103, 'helicopter', '直升机', 'transport_target', '#f43f5e', chr(985794), ARRAY['detection'], '旋翼直升机目标 (U+F0AC2 md-helicopter)', TRUE, 103),
    (105, 'small_vehicle', '小型车辆', 'transport_target', '#f59e0b', chr(983307), ARRAY['detection'], '轿车、SUV 及轻型乘用车辆 (U+F010B md-car)', TRUE, 105),
    (106, 'heavy_truck', '重型货车工程车', 'transport_target', '#ea580c', chr(986215), ARRAY['detection'], '集卡、重型渣土车及货运卡车 (U+F0C67 md-dump_truck)', TRUE, 106),
    (108, 'port_crane', '港口龙门吊', 'transport_target', '#c084fc', chr(985224), ARRAY['detection'], '集装箱岸桥与轨道龙门起重机 (U+F0888 md-pier_crane)', TRUE, 108),

    -- 6. 自然裸地与变化监测 (130 ~ 179)
    (131, 'bare_land_rock', '裸土与裸岩', 'terrain_change', '#a16207', chr(61192), ARRAY['segmentation','classification'], '荒漠、沙地、裸露岩石与未植被覆盖地表 (U+EF08 fa-mountain)', TRUE, 131),
    (133, 'snow_glacier', '积雪与冰川', 'terrain_change', '#e2e8f0', chr(983797), ARRAY['segmentation','classification'], '高山常年积雪与冰川覆盖区 (U+F02F5 md-image_filter_hdr)', TRUE, 133),
    (151, 'new_construction', '新增建设图斑', 'terrain_change', '#ef4444', chr(987173), ARRAY['change_detection'], '前后期对比新增建筑物、硬化路面或构筑物 (U+F1025 md-excavator)', TRUE, 151),
    (152, 'demolition_change', '拆除与复垦变化', 'terrain_change', '#f97316', chr(983078), ARRAY['change_detection'], '建筑物拆除、违建腾退或复耕恢复图斑 (U+F0026 md-alert)', TRUE, 152),
    (153, 'earthwork_fill', '动土推填施工区', 'terrain_change', '#eab308', chr(983462), ARRAY['change_detection'], '场地平整、土方开挖填筑与在建工地变化 (U+F01A6 md-cube)', TRUE, 153)
ON CONFLICT (class_id) DO NOTHING;
