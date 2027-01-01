// =============================================================================
// ImageBot 国家测绘地物编码与图式符号规范参考中心
// 覆盖 GB/T 21010-2017 (DLBM)、GB/T 13923-2022 (CC)、GB/T 20257 / GB/T 35634
// (js/modules/gb_standards.js)
// =============================================================================

import { $, escapeHtml } from "../core/utils.js";

/** GB/T 21010-2017《土地利用现状分类》核心遥感地类 + 三调标准色表 + ImageBot 映射 */
export const GB_21010_ITEMS = [
  { dlbm: "0101", l1: "01 耕地", name: "水田", color: "#F7F29E", cc: "810101", suggestId: 11, key: "paddy_field", icon: "\u{F07EA}", group: "agri_forest", desc: "筑有田埂、可经常蓄水种植水稻等水生作物的耕地；春季灌水期呈深蓝/暗色，生长季呈高 NDVI 均质格网" },
  { dlbm: "0102", l1: "01 耕地", name: "水浇地", color: "#E8F5A3", cc: "810103", suggestId: 15, key: "irrigated_land", icon: "\u{F0073}", group: "agri_forest", desc: "有水源保证和灌溉设施的耕地；常见于华北平原冬小麦-夏玉米轮作区，地块规整、双时相物候差异显著" },
  { dlbm: "0103", l1: "01 耕地", name: "旱地", color: "#FBF8CC", cc: "810102", suggestId: 12, key: "dry_farmland", icon: "\u{F0073}", group: "agri_forest", desc: "无灌溉设施、主要靠天然降水种植旱生农作物的耕地；丘陵梯田呈等高线带状纹理" },
  { dlbm: "0201", l1: "02 园地", name: "果园 / 茶园", color: "#D6E89C", cc: "810200", suggestId: 14, key: "orchard_tea", icon: "\u{F0E66}", group: "agri_forest", desc: "多年生果树、茶树等经济作物园地；亚米级影像可见规则行列状树冠或梯带" },
  { dlbm: "0301", l1: "03 林地", name: "乔木林地", color: "#38A800", cc: "810301", suggestId: 21, key: "arbor_forest", icon: "\u{F0405}", group: "agri_forest", desc: "郁闭度 ≥0.2 的乔木林与防护林带；真彩色深绿、粗糙颗粒纹理、常年高 NDVI" },
  { dlbm: "0302", l1: "03 林地", name: "竹林地", color: "#2E8B57", cc: "810303", suggestId: 23, key: "bamboo_forest", icon: "\u{F0405}", group: "agri_forest", desc: "生长竹类植物、郁闭度 ≥0.2 的林地；南方丘陵呈均质亮绿色绒毯纹理" },
  { dlbm: "0305", l1: "03 林地", name: "灌木林地", color: "#73B273", cc: "810302", suggestId: 22, key: "shrub_wood", icon: "\u{F032A}", group: "agri_forest", desc: "覆盖度 ≥40% 的灌木丛与低矮林地；色调较乔木林略浅、冠层细碎" },
  { dlbm: "0307", l1: "03 林地", name: "其他林地", color: "#98E600", cc: "810309", suggestId: 24, key: "other_woodland", icon: "\u{F032A}", group: "agri_forest", desc: "疏林地、未成林造林地、迹地及苗圃地" },
  { dlbm: "0401", l1: "04 草地", name: "天然牧草地", color: "#B4D79E", cc: "810400", suggestId: 25, key: "grassland", icon: "\u{F1510}", group: "agri_forest", desc: "以天然草本植物为主的草原、草甸与牧草地；纹理细腻无明显田埂" },
  { dlbm: "0402", l1: "04 草地", name: "沼泽草地与湿地", color: "#73DFFF", cc: "240200", suggestId: 34, key: "marsh_wetland", icon: "\u{F04E3}", group: "water_wetland", desc: "常年积水或渍水、生长湿生草本植物的沼泽湿地" },
  { dlbm: "0501", l1: "05 商服用地", name: "商业服务业设施", color: "#FF7F7F", cc: "310200", suggestId: 52, key: "commercial_bldg", icon: "\u{F015}", group: "building_facility", desc: "大型商业综合体、市场与商服建筑群；多为大跨度平顶建筑与配套广场" },
  { dlbm: "0601", l1: "06 工矿仓储", name: "工业用地 / 厂房", color: "#C59BFF", cc: "310400", suggestId: 71, key: "industrial_plant", icon: "\u{F020F}", group: "energy_industry", desc: "彩钢瓦连片厂房、工业园区及光伏/风电新能源场站" },
  { dlbm: "0602", l1: "06 工矿仓储", name: "采矿用地 / 露天矿", color: "#B45309", cc: "350100", suggestId: 78, key: "open_pit_mine", icon: "\u{F0DDA}", group: "energy_industry", desc: "露天采矿坑、台阶状采场、尾矿库与排土场；高亮裸岩伴随明显高差阴影" },
  { dlbm: "0603", l1: "06 工矿仓储", name: "仓储用地 / 储罐", color: "#D946EF", cc: "350500", suggestId: 74, key: "storage_tank", icon: "\u{F03C7}", group: "energy_industry", desc: "物流仓库及圆形油气储罐区" },
  { dlbm: "0701", l1: "07 住宅用地", name: "城镇住宅 / 居民地", color: "#F5A6A6", cc: "310100", suggestId: 51, key: "residential_bldg", icon: "\u{F015}", group: "building_facility", desc: "城镇居住小区、成排多层/高层住宅及农村宅基地院落" },
  { dlbm: "0802", l1: "08 公共管理", name: "科教文卫园区", color: "#FFBEE8", cc: "310300", suggestId: 58, key: "campus_hospital", icon: "\u{F0474}", group: "building_facility", desc: "学校（常伴标准操场）、医院及科研院所建筑群" },
  { dlbm: "0809", l1: "08 公共管理", name: "公用设施 / 变电站", color: "#F97316", cc: "510100", suggestId: 75, key: "power_substation", icon: "\u{F0D3E}", group: "energy_industry", desc: "变电站、水厂、污水处理厂及高压输电铁塔" },
  { dlbm: "0810", l1: "08 公共管理", name: "公园与城市绿地", color: "#2DD4BF", cc: "810405", suggestId: 26, key: "urban_green", icon: "\u{F024A}", group: "agri_forest", desc: "城市公园、防护绿地与景观绿化带" },
  { dlbm: "1001", l1: "10 交通运输", name: "铁路用地", color: "#78716C", cc: "410100", suggestId: 93, key: "railway_track", icon: "\u{F052C}", group: "transport_target", desc: "高铁与普速铁路线、路基及站场股道；线型平顺、转弯半径大" },
  { dlbm: "1003", l1: "10 交通运输", name: "高速与主干公路", color: "#F59E0B", cc: "420100", suggestId: 91, key: "highway_arterial", icon: "\u{F05F7}", group: "transport_target", desc: "高速公路、国省道及城市主干路；双幅带中央隔离带与互通立交" },
  { dlbm: "1004", l1: "10 交通运输", name: "停车场 / 货场", color: "#94A3B8", cc: "430600", suggestId: 97, key: "parking_lot", icon: "\u{F03E3}", group: "transport_target", desc: "露天集中停车场、广场与物流硬化货场" },
  { dlbm: "1005", l1: "10 交通运输", name: "机场跑道与停机坪", color: "#CBD5E1", cc: "460100", suggestId: 96, key: "airport_runway", icon: "\u{F084B}", group: "transport_target", desc: "民航与通航机场长直跑道、滑行道与停机坪标线" },
  { dlbm: "1006", l1: "10 交通运输", name: "农村道路 / 机耕路", color: "#FBBF24", cc: "420500", suggestId: 92, key: "rural_street", icon: "\u{F018}", group: "transport_target", desc: "贯穿农田的县乡道路、机耕道与村内街巷" },
  { dlbm: "1007", l1: "10 交通运输", name: "港口码头", color: "#0369A1", cc: "260100", suggestId: 38, key: "port_harbor", icon: "\u{F0031}", group: "water_wetland", desc: "海港与内河港口岸线、防波堤、泊位与集装箱堆场" },
  { dlbm: "1101", l1: "11 水域水利", name: "河流水面", color: "#97DBF2", cc: "210100", suggestId: 31, key: "river_canal", icon: "\u{F078D}", group: "water_wetland", desc: "天然河道及大型人工运河；近红外波段强吸收、NDWI 显著为正" },
  { dlbm: "1102", l1: "11 水域水利", name: "湖泊 / 水库水面", color: "#0284C7", cc: "230100", suggestId: 32, key: "lake_reservoir", icon: "\u{F058C}", group: "water_wetland", desc: "天然湖泊及人工拦蓄水库；水库常伴直线型坝体" },
  { dlbm: "1104", l1: "11 水域水利", name: "坑塘水面 / 养殖塘", color: "#06B6D4", cc: "230300", suggestId: 33, key: "aquaculture_pond", icon: "\u{F023A}", group: "water_wetland", desc: "规则矩形水产养殖塘与农村蓄水坑塘" },
  { dlbm: "1105", l1: "11 水域水利", name: "沿海滩涂 / 潮间带", color: "#38BDF8", cc: "240100", suggestId: 36, key: "tidal_wetland", icon: "\u{F04E3}", group: "water_wetland", desc: "沿海潮间带滩涂与河口泥沙淤积带" },
  { dlbm: "1107", l1: "11 水域水利", name: "农田沟渠", color: "#7DD3FC", cc: "220100", suggestId: 35, key: "irrigation_ditch", icon: "\u{F078D}", group: "water_wetland", desc: "人工修建的农田干支排灌渠系" },
  { dlbm: "1110", l1: "11 水域水利", name: "冰川及永久积雪", color: "#E2E8F0", cc: "250100", suggestId: 133, key: "snow_glacier", icon: "\u{F02F5}", group: "terrain_change", desc: "高山永久冰川与常年积雪区；可见光高亮、NDSI 极高" },
  { dlbm: "1202", l1: "12 其他土地", name: "设施农用地 / 大棚", color: "#F59E0B", cc: "310700", suggestId: 13, key: "greenhouse", icon: "\u{F002D}", group: "agri_forest", desc: "连片塑料蔬菜大棚、日光温室与畜禽养殖设施" },
  { dlbm: "1205", l1: "12 其他土地", name: "盐碱地", color: "#D6D3D1", cc: "820300", suggestId: 132, key: "saline_alkali", icon: "\u{EF08}", group: "terrain_change", desc: "表层盐碱结晶泛白、植被稀疏的退化地表" },
  { dlbm: "1206", l1: "12 其他土地", name: "沙地", color: "#FDE68A", cc: "820200", suggestId: 134, key: "sandy_land", icon: "\u{EF08}", group: "terrain_change", desc: "沙覆盖地表、沙丘与河滩沙地" },
  { dlbm: "1207", l1: "12 其他土地", name: "裸土地与裸岩", color: "#A16207", cc: "820100", suggestId: 131, key: "bare_land_rock", icon: "\u{EF08}", group: "terrain_change", desc: "无植被覆盖的裸露土层、岩石及荒漠" },
];

/** GB/T 13923-2022《基础地理信息要素分类与代码》8 大类核心 6 位层次编码 */
export const GB_13923_ITEMS = [
  { cc: "110000", major: "1 测量控制点", name: "测量控制点（GNSS / 三角点 / 水准点）", geom: "点", dlbm: "-", desc: "国家大地控制网点、高程水准点与 CORS 基准站" },
  { cc: "210100", major: "2 水系", name: "河流（常年河 / 时令河）", geom: "线 / 面", dlbm: "1101", desc: "单线河与双线河流水域及岸线" },
  { cc: "220100", major: "2 水系", name: "运河与人工沟渠", geom: "线 / 面", dlbm: "1107", desc: "灌渠、引水渠、干渠与支渠" },
  { cc: "230100", major: "2 水系", name: "湖泊与水库", geom: "面", dlbm: "1102", desc: "天然湖泊、人工水库及蓄水区" },
  { cc: "230300", major: "2 水系", name: "池塘 / 养殖坑塘", geom: "面", dlbm: "1104", desc: "水产养殖鱼塘、池塘与蓄水池" },
  { cc: "240100", major: "2 水系", name: "滩涂与沼泽湿地", geom: "面", dlbm: "1105", desc: "海岸滩涂、河滩与沼泽湿地" },
  { cc: "250100", major: "2 水系", name: "冰川与常年积雪", geom: "面", dlbm: "1110", desc: "冰川、雪线以上常年积雪范围" },
  { cc: "260100", major: "2 水系", name: "水利设施 / 港口码头", geom: "点 / 线 / 面", dlbm: "1007", desc: "水坝、船闸、堤防、港口岸线与码头" },
  { cc: "310100", major: "3 居民地及设施", name: "居民住宅房屋", geom: "面", dlbm: "0701", desc: "城镇住宅、农村宅基地与一般房屋轮廓" },
  { cc: "310200", major: "3 居民地及设施", name: "商业与公共建筑", geom: "面", dlbm: "0501", desc: "商业大厦、商场、场馆与办公建筑" },
  { cc: "310400", major: "3 居民地及设施", name: "工业厂房与生产建筑", geom: "面", dlbm: "0601", desc: "工业生产车间、厂房与园区设施" },
  { cc: "310700", major: "3 居民地及设施", name: "温室大棚与农业构筑物", geom: "面", dlbm: "1202", desc: "连片温室、塑料大棚与农用棚舍" },
  { cc: "350100", major: "3 居民地及设施", name: "露天矿采场与工矿设施", geom: "面", dlbm: "0602", desc: "采矿区、尾矿库、光伏电站 (350400)、储罐 (350500)" },
  { cc: "410100", major: "4 交通", name: "铁路与高铁线路", geom: "线", dlbm: "1001", desc: "高速铁路、普速铁路及编组站股道" },
  { cc: "420100", major: "4 交通", name: "高速公路与等级公路", geom: "线 / 面", dlbm: "1003", desc: "高速、国道、省道及城市快速路" },
  { cc: "420500", major: "4 交通", name: "乡村道路与机耕路", geom: "线", dlbm: "1006", desc: "县乡支路、田间机耕路与街巷" },
  { cc: "450100", major: "4 交通", name: "桥梁与立交桥", geom: "线 / 面", dlbm: "1003", desc: "跨河大桥、高架桥与互通立交" },
  { cc: "460100", major: "4 交通", name: "机场跑道与停机坪", geom: "面", dlbm: "1005", desc: "民航及通用航空机场跑道、滑行道" },
  { cc: "510100", major: "5 管线", name: "电力输电线与变电站", geom: "点 / 线 / 面", dlbm: "0809", desc: "高压输电铁塔、变电站与通信基站" },
  { cc: "610100", major: "6 境界与政区", name: "省/市/县/乡级行政界线", geom: "线 / 面", dlbm: "-", desc: "国界、省界、地市界、县区界（与平台行政区划库对齐）" },
  { cc: "710100", major: "7 地貌", name: "等高线、陡坎与地形特征", geom: "线 / 点", dlbm: "-", desc: "首曲线、计曲线、冲沟、梯田坎与高程注记点" },
  { cc: "810100", major: "8 植被与土质", name: "耕地（810101 水田 / 810102 旱地 / 810103 水浇地）", geom: "面", dlbm: "0101-0103", desc: "农业耕作地块边界，FTW / 农情解译核心目标" },
  { cc: "810200", major: "8 植被与土质", name: "园地（果园 / 茶园）", geom: "面", dlbm: "0201", desc: "多年生木本及草本经济作物园地" },
  { cc: "810300", major: "8 植被与土质", name: "林地（810301 乔木 / 810302 灌木 / 810303 竹林）", geom: "面", dlbm: "0301-0307", desc: "郁闭林、灌木丛、竹林与疏林地" },
  { cc: "810400", major: "8 植被与土质", name: "草地与城市绿地", geom: "面", dlbm: "0401 / 0810", desc: "天然草原、草甸及城市绿地" },
  { cc: "820100", major: "8 植被与土质", name: "裸岩、沙地与盐碱地", geom: "面", dlbm: "1205-1207", desc: "820100 裸岩裸土、820200 沙地、820300 盐碱地" },
];

/** GB/T 20257 比例尺图式 × 遥感卫星分辨率选型对照 */
const GB_SCALE_MATRIX = [
  { std: "GB/T 20257.1-2017", scale: "1:500 / 1:1000 / 1:2000", gsd: "0.05m – 0.5m", sats: "无人机航摄、GF-7、WorldView、吉林一号", usage: "精细建筑物轮廓、田埂沟渠、电力铁塔、单株树冠与城建核查" },
  { std: "GB/T 20257.2-2017", scale: "1:5000 / 1:10000", gsd: "0.5m – 2.0m", sats: "GF-2、GF-7、SuperView、Planet", usage: "县域国土三调、耕地“非农化/非粮化”图斑核查、设施大棚提取" },
  { std: "GB/T 20257.3-2017", scale: "1:25000 / 1:50000 / 1:100000", gsd: "2.0m – 10.0m", sats: "Sentinel-2 (10m)、GF-1/6、CBERS", usage: "市县/省级耕地地块边界分割 (FTW)、主粮长势 NDVI 监测、流域水体变化" },
  { std: "GB/T 20257.4-2017", scale: "1:250000 / 1:500000 / 1:1000000", gsd: "10.0m – 30.0m+", sats: "Sentinel-2、Landsat-8/9 (30m)", usage: "大区域土地覆盖分类、荒漠化/冰雪监测、宏观生态评估" },
];

/** 典型国标地图符号视觉样式参考 */
const GB_SYMBOL_GALLERY = [
  {
    name: "水田 (0101 / 810101)",
    spec: "浅黄绿底 #F7F29E · 细蓝水纹符号 · 边界 0.15mm",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#F7F29E" stroke="#6b7280" stroke-width="1"/><path d="M10 12h16M36 12h16M62 12h16M22 24h16M48 24h16" stroke="#0284c7" stroke-width="1.2"/><path d="M15 12v-4M21 12v-4M41 12v-4M47 12v-4M67 12v-4M73 12v-4M27 24v-4M33 24v-4M53 24v-4M59 24v-4" stroke="#15803d" stroke-width="1.1"/></svg>`,
  },
  {
    name: "旱地耕地 (0103 / 810102)",
    spec: "淡黄底 #FBF8CC · 虚线/细实线田埂 0.12mm",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#FBF8CC" stroke="#92400e" stroke-width="1" stroke-dasharray="3 2"/><path d="M29 1v34M58 1v34M1 18h86" stroke="#b45309" stroke-width="0.7" stroke-dasharray="2 2"/></svg>`,
  },
  {
    name: "乔木林地 (0301 / 810301)",
    spec: "翠绿底 #38A800 (20%) · 品字形针/阔叶树符号",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#dcfce7" stroke="#15803d" stroke-width="1"/><g stroke="#15803d" fill="none" stroke-width="1.2"><circle cx="20" cy="14" r="4.5"/><path d="M20 18.5v5"/><circle cx="46" cy="20" r="4.5"/><path d="M46 24.5v5"/><circle cx="70" cy="13" r="4.5"/><path d="M70 17.5v5"/></g></svg>`,
  },
  {
    name: "双线河流 (1101 / 210100)",
    spec: "浅蓝水体填充 #97DBF2 · 岸线蓝色 0.2mm",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><path d="M1 12 C24 6, 56 22, 87 10 L87 24 C56 34, 24 18, 1 26 Z" fill="#97DBF2" stroke="#0284c7" stroke-width="1.3"/></svg>`,
  },
  {
    name: "高速公路 (1003 / 420100)",
    spec: "橘黄填充 #F59E0B · 双黑外边 0.25mm + 中央隔离线",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="2" y="12" width="84" height="12" fill="#F59E0B"/><path d="M2 12h84M2 24h84" stroke="#1f2937" stroke-width="1.5"/><path d="M2 18h84" stroke="#ffffff" stroke-width="1.1" stroke-dasharray="6 4"/></svg>`,
  },
  {
    name: "铁路线路 (1001 / 410100)",
    spec: "黑白交替节段线（节长 6mm · 线宽 0.8mm）",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="2" y="15" width="84" height="6" fill="#ffffff" stroke="#111827" stroke-width="1.2"/><path d="M2 18h84" stroke="#111827" stroke-width="4.5" stroke-dasharray="10 10"/></svg>`,
  },
  {
    name: "居民地房屋 (0701 / 310100)",
    spec: "淡粉红底 #F5A6A6 · 深灰轮廓 0.2mm",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="8" y="8" width="28" height="20" fill="#F5A6A6" stroke="#374151" stroke-width="1.2"/><rect x="44" y="6" width="34" height="12" fill="#F5A6A6" stroke="#374151" stroke-width="1.2"/><rect x="44" y="21" width="22" height="9" fill="#F5A6A6" stroke="#374151" stroke-width="1.2"/></svg>`,
  },
  {
    name: "高压输电线 (0809 / 510100)",
    spec: "橘红/黑细线 0.15mm + 铁塔节点方框",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><path d="M6 18h76" stroke="#ea580c" stroke-width="1.3"/><rect x="18" y="14" width="8" height="8" fill="#ffffff" stroke="#ea580c" stroke-width="1.3"/><path d="M18 14l8 8M26 14l-8 8" stroke="#ea580c" stroke-width="1"/><rect x="60" y="14" width="8" height="8" fill="#ffffff" stroke="#ea580c" stroke-width="1.3"/><path d="M60 14l8 8M68 14l-8 8" stroke="#ea580c" stroke-width="1"/></svg>`,
  },
  {
    name: "果园 / 经济园地 (0201 / 810201)",
    spec: "浅黄绿底 #E7F7C6 · 行列整齐果树圆点阵",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#e7f7c6" stroke="#65a30d" stroke-width="1"/><g fill="none" stroke="#4d7c0f" stroke-width="1.15"><circle cx="15" cy="11" r="2.6"/><circle cx="34" cy="11" r="2.6"/><circle cx="54" cy="11" r="2.6"/><circle cx="73" cy="11" r="2.6"/><circle cx="15" cy="25" r="2.6"/><circle cx="34" cy="25" r="2.6"/><circle cx="54" cy="25" r="2.6"/><circle cx="73" cy="25" r="2.6"/></g></svg>`,
  },
  {
    name: "温室大棚 / 设施农业 (1202 / 340500)",
    spec: "浅蓝白底 #E0F2FE · 平行拱棚排线网格",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#f0f9ff" stroke="#0284c7" stroke-width="1"/><g fill="#e0f2fe" stroke="#0369a1" stroke-width="1"><rect x="7" y="6" width="74" height="6" rx="2"/><rect x="7" y="15" width="74" height="6" rx="2"/><rect x="7" y="24" width="74" height="6" rx="2"/></g><path d="M25 6v6M44 6v6M63 6v6M25 15v6M44 15v6M63 15v6M25 24v6M44 24v6M63 24v6" stroke="#0284c7" stroke-width="0.7"/></svg>`,
  },
  {
    name: "灌木林地 (0305 / 810302)",
    spec: "浅绿底 #DCFCE7 · 成对点状灌丛短枝符号",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#dcfce7" stroke="#16a34a" stroke-width="1"/><g fill="#15803d"><circle cx="16" cy="14" r="2.1"/><circle cx="23" cy="16" r="1.8"/><circle cx="44" cy="22" r="2.1"/><circle cx="51" cy="24" r="1.8"/><circle cx="67" cy="12" r="2.1"/><circle cx="74" cy="14" r="1.8"/></g><path d="M13 18h13M41 26h13M64 16h13" stroke="#15803d" stroke-width="0.9"/></svg>`,
  },
  {
    name: "天然草地 / 牧草地 (0401 / 810401)",
    spec: "嫩绿底 #ECFCCB · 三叉草芒短线符号",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#ecfccb" stroke="#65a30d" stroke-width="1"/><g stroke="#4d7c0f" stroke-width="1.15" stroke-linecap="round"><path d="M14 16l-2-5M17 16v-6M20 16l2-5"/><path d="M41 25l-2-5M44 25v-6M47 25l2-5"/><path d="M68 15l-2-5M71 15v-6M74 15l2-5"/></g></svg>`,
  },
  {
    name: "湖泊与水库 (1102 / 230100)",
    spec: "浅蓝水体 #7DD3FC · 岸线蓝色 0.2mm + 坝体粗边",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><path d="M10 18 C10 8, 28 5, 48 7 C66 9, 76 11, 78 18 C76 26, 62 30, 42 29 C22 28, 10 26, 10 18 Z" fill="#97DBF2" stroke="#0284c7" stroke-width="1.3"/><path d="M24 16c6-2 12 2 18 0M44 22c6-2 12 2 18 0" fill="none" stroke="#0369a1" stroke-width="0.9"/><path d="M76 11v14" stroke="#1f2937" stroke-width="2.4"/></svg>`,
  },
  {
    name: "沼泽湿地 / 滩涂 (1105 / 240100)",
    spec: "浅青底 #CCFBF1 · 蓝色平行水纹 + 水草丛符号",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#ccfbf1" stroke="#0d9488" stroke-width="1"/><path d="M6 12h24M38 12h22M66 12h16M12 20h26M46 20h30M8 28h28M44 28h34" stroke="#0284c7" stroke-width="1"/><path d="M20 12l-2-5M22 12v-6M24 12l2-5M60 20l-2-5M62 20v-6M64 20l2-5M30 28l-2-5M32 28v-6M34 28l2-5" stroke="#0f766e" stroke-width="1"/></svg>`,
  },
  {
    name: "运河与人工沟渠 (1107 / 220100)",
    spec: "蓝色双平行岸线 #0284C7 + 流向箭头",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="2" y="13" width="84" height="10" fill="#bae6fd"/><path d="M2 13h84M2 23h84" stroke="#0284c7" stroke-width="1.4"/><path d="M26 18h18M40 15.5l4 2.5-4 2.5M54 18h16M66 15.5l4 2.5-4 2.5" fill="none" stroke="#0369a1" stroke-width="1.15" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  },
  {
    name: "大坝 / 堤防 (1109 / 260100)",
    spec: "主堤黑实线 0.3mm + 垂直斜坡示坡短齿",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><path d="M4 15h80" stroke="#1f2937" stroke-width="2"/><path d="M10 15v8M18 15v5M26 15v8M34 15v5M42 15v8M50 15v5M58 15v8M66 15v5M74 15v8" stroke="#374151" stroke-width="1.2"/></svg>`,
  },
  {
    name: "国道 / 省道干线 (1003 / 420200)",
    spec: "橘红/大红填充 #EF4444 · 双黑外边 0.2mm",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="2" y="13" width="84" height="10" fill="#ef4444"/><path d="M2 13h84M2 23h84" stroke="#1f2937" stroke-width="1.3"/></svg>`,
  },
  {
    name: "桥梁 / 跨河通道 (1003 / 450100)",
    spec: "双侧八字桥台翼墙 + 跨河通道双实线",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><path d="M32 2h24v32H32z" fill="#bae6fd"/><path d="M32 2v32M56 2v32" stroke="#0284c7" stroke-width="1.1"/><rect x="22" y="13" width="44" height="10" fill="#ffffff"/><path d="M18 10l6 3h40l6-3M18 26l6-3h40l6 3" fill="none" stroke="#111827" stroke-width="1.5" stroke-linejoin="round"/></svg>`,
  },
  {
    name: "机场跑道 (1005 / 440100)",
    spec: "深灰跑道带 #4B5563 · 白色端标与中线虚线",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="4" y="10" width="80" height="16" fill="#4b5563" stroke="#1f2937" stroke-width="1"/><path d="M9 13h6M9 18h6M9 23h6M73 13h6M73 18h6M73 23h6" stroke="#ffffff" stroke-width="1.4"/><path d="M21 18h46" stroke="#ffffff" stroke-width="1.2" stroke-dasharray="6 4"/></svg>`,
  },
  {
    name: "港口码头 (1006 / 460100)",
    spec: "蓝灰水域 + 突堤矩形泊位与岸线粗边",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#bae6fd" stroke="#0284c7" stroke-width="1"/><path d="M1 24h86v11H1z" fill="#e5e7eb"/><path d="M1 24h16V10h12v14h16V10h12v14h30" fill="#d1d5db" stroke="#374151" stroke-width="1.4"/></svg>`,
  },
  {
    name: "工业厂房 / 仓储 (0601 / 320100)",
    spec: "浅紫灰底 #DDD6FE · 45° 斜线阴影 + 粗轮廓",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="8" y="7" width="72" height="22" fill="#ddd6fe" stroke="#4c1d95" stroke-width="1.3"/><path d="M16 29L32 7M30 29L46 7M44 29L60 7M58 29L74 7" stroke="#6d28d9" stroke-width="0.9" opacity="0.65"/></svg>`,
  },
  {
    name: "光伏发电站 (0809 / 520100)",
    spec: "深蓝组件阵列 #1D4ED8 · 等距倾角方阵网格",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#eff6ff" stroke="#1d4ed8" stroke-width="1"/><g fill="#2563eb" stroke="#1e3a8a" stroke-width="0.8"><rect x="8" y="6" width="21" height="9"/><rect x="33" y="6" width="21" height="9"/><rect x="58" y="6" width="21" height="9"/><rect x="8" y="20" width="21" height="9"/><rect x="33" y="20" width="21" height="9"/><rect x="58" y="20" width="21" height="9"/></g><path d="M18.5 6v9M43.5 6v9M68.5 6v9M18.5 20v9M43.5 20v9M68.5 20v9" stroke="#bfdbfe" stroke-width="0.7"/></svg>`,
  },
  {
    name: "裸土地 / 沙地 (1206 / 720100)",
    spec: "浅棕黄底 #FEF3C7 · 细密沙粒点阵符号",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#fef3c7" stroke="#b45309" stroke-width="1"/><g fill="#92400e"><circle cx="12" cy="10" r="1"/><circle cx="24" cy="15" r="1"/><circle cx="36" cy="9" r="1"/><circle cx="50" cy="14" r="1"/><circle cx="64" cy="10" r="1"/><circle cx="76" cy="16" r="1"/><circle cx="18" cy="24" r="1"/><circle cx="32" cy="27" r="1"/><circle cx="46" cy="23" r="1"/><circle cx="60" cy="27" r="1"/><circle cx="73" cy="24" r="1"/></g></svg>`,
  },
  {
    name: "等高线与三角控制点 (710100 / 110000)",
    spec: "棕色计曲线 0.25mm + 首曲线 0.12mm + 三角点",
    svg: `<svg viewBox="0 0 88 36" width="88" height="36"><rect x="1" y="1" width="86" height="34" fill="#fffbeb" stroke="#d97706" stroke-width="0.8"/><path d="M4 28 C22 22, 54 30, 84 20" fill="none" stroke="#92400e" stroke-width="1.6"/><path d="M4 19 C24 13, 56 21, 84 11" fill="none" stroke="#b45309" stroke-width="0.9"/><path d="M4 10 C26 5, 58 12, 84 5" fill="none" stroke="#b45309" stroke-width="0.9"/><polygon points="44,11 39,20 49,20" fill="#ffffff" stroke="#111827" stroke-width="1.2"/><circle cx="44" cy="17" r="1.2" fill="#111827"/></svg>`,
  },
];

export function initGbStandardsModule(ctx) {
  const {
    state,
    openModal,
    closeModal,
    showToast,
    isAdminUser,
    ensureGlobalLabelCatalogLoaded,
    openGlobalLabelCatalogModal,
    setUserMenuOpen,
  } = ctx;

  const gbState = {
    activeTab: "dlbm", // "dlbm" | "cc" | "symbols" | "catalog"
    query: "",
    importing: false,
  };

  function getCatalogByDlbmOrId() {
    const list = Array.isArray(state.globalLabelCatalog) ? state.globalLabelCatalog : [];
    const byDlbm = new Map();
    const byKey = new Map();
    const byId = new Map();
    for (const item of list) {
      if (item.gb_dlbm) byDlbm.set(String(item.gb_dlbm).trim(), item);
      if (item.class_key) byKey.set(String(item.class_key).trim(), item);
      byId.set(Number(item.class_id), item);
    }
    return { list, byDlbm, byKey, byId };
  }

  async function importSingleGbClass(item) {
    if (!isAdminUser()) {
      showToast("仅管理员可将国标地类写入全局样本分类库");
      return;
    }
    const { byId, byKey } = getCatalogByDlbmOrId();
    const existingByKey = byKey.get(item.key);
    let targetId = existingByKey ? Number(existingByKey.class_id) : item.suggestId;
    if (!existingByKey && byId.has(targetId) && byId.get(targetId).gb_dlbm !== item.dlbm) {
      targetId = 200;
      while (targetId <= 254 && byId.has(targetId)) targetId += 1;
      if (targetId > 254) {
        showToast("全局分类库 200~254 扩展号段已满，请先清理后再导入");
        return;
      }
    }
    try {
      const resp = await fetch("/api/v1/model/label-catalog", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        credentials: "same-origin",
        body: JSON.stringify({
          class_id: targetId,
          class_key: item.key,
          name: existingByKey?.name || item.name,
          category_group: existingByKey?.category_group || item.group || "custom",
          color: existingByKey?.color || item.color,
          icon: existingByKey?.icon || item.icon || "",
          recommended_tasks: existingByKey?.recommended_tasks || ["segmentation", "classification"],
          description: existingByKey?.description || `GB/T 21010 [${item.dlbm}] ${item.desc}`.slice(0, 195),
          sort_order: existingByKey?.sort_order ?? targetId,
          gb_dlbm: item.dlbm,
          gb_cc: item.cc,
        }),
      });
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) throw new Error(data.error || `HTTP ${resp.status}`);
      await ensureGlobalLabelCatalogLoaded(true);
      renderGbStandardsModalBody();
      showToast(`已并入全局样本分类库：#${targetId} ${item.name} (${item.dlbm})`);
    } catch (err) {
      showToast(`并入失败: ${err.message}`);
    }
  }

  async function importAllMissingGbClasses() {
    if (!isAdminUser()) {
      showToast("仅管理员可执行一键补齐国标地类");
      return;
    }
    if (gbState.importing) return;
    gbState.importing = true;
    renderGbStandardsModalBody();
    let added = 0;
    let skipped = 0;
    let failed = 0;
    let lastErr = "";
    try {
      await ensureGlobalLabelCatalogLoaded(true);
      for (const item of GB_21010_ITEMS) {
        const { byDlbm, byKey, byId } = getCatalogByDlbmOrId();
        if (byDlbm.has(item.dlbm)) {
          skipped += 1;
          continue;
        }
        const curByKey = byKey.get(item.key);
        const curById = byId.get(item.suggestId);
        const cur = curByKey || (curById && !curById.gb_dlbm ? curById : null);
        let targetId = cur ? Number(cur.class_id) : item.suggestId;
        if (!cur && byId.has(targetId)) {
          targetId = 200;
          while (targetId <= 254 && byId.has(targetId)) targetId += 1;
          if (targetId > 254) {
            failed += 1;
            lastErr = "200~254 扩展号段已满";
            break;
          }
        }
        const resp = await fetch("/api/v1/model/label-catalog", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          credentials: "same-origin",
          body: JSON.stringify({
            class_id: targetId,
            class_key: cur?.class_key || item.key,
            name: cur?.name || item.name,
            category_group: cur?.category_group || item.group || "custom",
            color: cur?.color || item.color,
            icon: cur?.icon || item.icon || "",
            recommended_tasks: cur?.recommended_tasks || ["segmentation", "classification"],
            description: cur?.description || `GB/T 21010 [${item.dlbm}] ${item.desc}`.slice(0, 195),
            sort_order: cur?.sort_order ?? targetId,
            gb_dlbm: item.dlbm,
            gb_cc: item.cc,
          }),
        });
        if (resp.ok) {
          added += 1;
          await ensureGlobalLabelCatalogLoaded(true);
        } else {
          failed += 1;
          const errData = await resp.json().catch(() => ({}));
          lastErr = errData.error || `HTTP ${resp.status}`;
        }
      }
      if (failed > 0) {
        showToast(`国标补齐结束：成功 ${added} 项，已有 ${skipped} 项，失败 ${failed} 项（${lastErr}）`);
      } else {
        showToast(`国标地类补齐完成：新增/关联 ${added} 项，已有 ${skipped} 项`);
      }
    } catch (err) {
      showToast(`批量补齐异常: ${err.message}`);
    } finally {
      gbState.importing = false;
      renderGbStandardsModalBody();
    }
  }

  function renderGbStandardsModalBody() {
    const bodyEl = $("gb-std-body");
    if (!bodyEl) return;

    document.querySelectorAll("[data-gb-std-tab]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.gbStdTab === gbState.activeTab);
    });

    const syncBtn = $("btn-gb-std-sync-all");
    if (syncBtn) {
      syncBtn.hidden = !isAdminUser();
      syncBtn.disabled = gbState.importing;
      syncBtn.textContent = gbState.importing ? "正在并入分类库…" : "一键补齐国标地类";
    }

    const q = gbState.query.trim().toLowerCase();
    const { list: catalogList, byDlbm, byKey, byId } = getCatalogByDlbmOrId();
    const admin = isAdminUser();

    if (gbState.activeTab === "dlbm") {
      const rows = GB_21010_ITEMS.filter(
        (it) =>
          !q ||
          `${it.dlbm} ${it.l1} ${it.name} ${it.cc} ${it.desc} ${it.key}`.toLowerCase().includes(q)
      );
      bodyEl.innerHTML = `
        <div class="gb-std-intro">
          <strong>GB/T 21010-2017《土地利用现状分类》</strong>与自然资源部三调规程（TD/T 1055-2019）是国内遥感解译、农情耕地监测与国土空间调查最核心的地类编码体系。共收录 <strong>${GB_21010_ITEMS.length}</strong> 项遥感高频地类及官方标准配色。
        </div>
        <div class="gb-std-table-wrap">
          <table class="gb-std-table">
            <thead>
              <tr>
                <th style="width:76px">DLBM 码</th>
                <th style="width:118px">一级类</th>
                <th style="width:130px">地类名称</th>
                <th style="width:108px">国标标准色</th>
                <th style="width:82px">GB/T 13923</th>
                <th>遥感目视与解译特征</th>
                <th style="width:132px;text-align:right">分类库映射</th>
              </tr>
            </thead>
            <tbody>
              ${
                rows.length === 0
                  ? `<tr><td colspan="7" class="empty-hint" style="padding:28px;text-align:center">未匹配到符合条件的地类编码</td></tr>`
                  : rows
                      .map((it) => {
                        const mapped =
                          byDlbm.get(it.dlbm) ||
                          byKey.get(it.key) ||
                          (byId.get(it.suggestId)?.gb_dlbm === it.dlbm
                            ? byId.get(it.suggestId)
                            : null);
                        const actionHtml = mapped
                          ? `<span class="gb-std-mapped-pill" title="已映射至全局分类库 #${mapped.class_id} ${escapeHtml(
                              mapped.name
                            )}">已并入 #${mapped.class_id}</span>`
                          : admin
                            ? `<button type="button" class="btn btn-xs" data-gb-import-dlbm="${escapeHtml(
                                it.dlbm
                              )}">+ 并入分类库</button>`
                            : `<span class="muted-text" style="font-size:11px">未入库</span>`;
                        return `<tr>
                          <td><code class="mono-text gb-std-code">${escapeHtml(it.dlbm)}</code></td>
                          <td class="muted-text">${escapeHtml(it.l1)}</td>
                          <td><strong>${escapeHtml(it.name)}</strong></td>
                          <td><span class="gb-std-swatch"><i style="background:${escapeHtml(
                            it.color
                          )}"></i><code class="mono-text">${escapeHtml(it.color)}</code></span></td>
                          <td><code class="mono-text">${escapeHtml(it.cc)}</code></td>
                          <td class="gb-std-desc">${escapeHtml(it.desc)}</td>
                          <td style="text-align:right">${actionHtml}</td>
                        </tr>`;
                      })
                      .join("")
              }
            </tbody>
          </table>
        </div>
      `;
      bodyEl.querySelectorAll("[data-gb-import-dlbm]").forEach((btn) => {
        btn.addEventListener("click", () => {
          const item = GB_21010_ITEMS.find((x) => x.dlbm === btn.dataset.gbImportDlbm);
          if (item) importSingleGbClass(item);
        });
      });
      return;
    }

    if (gbState.activeTab === "cc") {
      const rows = GB_13923_ITEMS.filter(
        (it) =>
          !q ||
          `${it.cc} ${it.major} ${it.name} ${it.geom} ${it.dlbm} ${it.desc}`
            .toLowerCase()
            .includes(q)
      );
      bodyEl.innerHTML = `
        <div class="gb-std-intro">
          <strong>GB/T 13923-2022《基础地理信息要素分类与代码》</strong>（原国家测绘局核心建库标准）采用 <strong>6 位数字层次码</strong>（2 位大类 + 2 位中类 + 2 位小类），规定基础测绘要素的唯一索引码与几何表达类型。
        </div>
        <div class="gb-std-table-wrap">
          <table class="gb-std-table">
            <thead>
              <tr>
                <th style="width:92px">6 位分类码</th>
                <th style="width:130px">要素大类</th>
                <th style="width:210px">要素名称</th>
                <th style="width:118px">几何类型</th>
                <th style="width:96px">对应 DLBM</th>
                <th>说明</th>
              </tr>
            </thead>
            <tbody>
              ${
                rows.length === 0
                  ? `<tr><td colspan="6" class="empty-hint" style="padding:28px;text-align:center">未匹配到符合条件的要素编码</td></tr>`
                  : rows
                      .map(
                        (it) => `<tr>
                          <td><code class="mono-text gb-std-code">${escapeHtml(it.cc)}</code></td>
                          <td class="muted-text">${escapeHtml(it.major)}</td>
                          <td><strong>${escapeHtml(it.name)}</strong></td>
                          <td style="white-space:nowrap"><span class="ds-badge-mini">${escapeHtml(it.geom)}</span></td>
                          <td><code class="mono-text">${escapeHtml(it.dlbm)}</code></td>
                          <td class="gb-std-desc">${escapeHtml(it.desc)}</td>
                        </tr>`
                      )
                      .join("")
              }
            </tbody>
          </table>
        </div>
      `;
      return;
    }

    if (gbState.activeTab === "symbols") {
      const symList = GB_SYMBOL_GALLERY.filter(
        (s) => !q || `${s.name} ${s.spec}`.toLowerCase().includes(q)
      );
      bodyEl.innerHTML = `
        <div class="gb-std-intro">
          <strong>国家基本比例尺地图图式（GB/T 20257.1 ~ .4-2017）</strong>与 <strong>GB/T 35634-2017《公共地理信息通用地图符号》</strong>、<strong>CH/T 4015-2001《地图符号库建立的基本规定》</strong> 共同规范纸质地形图与 Web GIS 电子地图的符号化渲染。
        </div>
        <h4 class="gb-std-sec-title">1. 图式比例尺 × 遥感卫星分辨率选型对照</h4>
        <div class="gb-std-table-wrap" style="margin-bottom:14px">
          <table class="gb-std-table">
            <thead>
              <tr>
                <th style="width:165px">国家标准号</th>
                <th style="width:175px">适用比例尺</th>
                <th style="width:105px">对应分辨率</th>
                <th style="width:210px">典型遥感数据源</th>
                <th>典型业务应用</th>
              </tr>
            </thead>
            <tbody>
              ${GB_SCALE_MATRIX.map(
                (r) => `<tr>
                  <td><code class="mono-text gb-std-code">${escapeHtml(r.std)}</code></td>
                  <td><strong>${escapeHtml(r.scale)}</strong></td>
                  <td><code class="mono-text">${escapeHtml(r.gsd)}</code></td>
                  <td>${escapeHtml(r.sats)}</td>
                  <td class="gb-std-desc">${escapeHtml(r.usage)}</td>
                </tr>`
              ).join("")}
            </tbody>
          </table>
        </div>
        <h4 class="gb-std-sec-title">2. 典型国标地物符号样式速查（共 ${symList.length} 类 · 矢量渲染参考）</h4>
        <div class="gb-std-sym-grid">
          ${symList
            .map(
              (s) => `<div class="gb-std-sym-card">
                <div class="gb-std-sym-preview">${s.svg}</div>
                <div class="gb-std-sym-info">
                  <strong>${escapeHtml(s.name)}</strong>
                  <span class="muted-text">${escapeHtml(s.spec)}</span>
                </div>
              </div>`
            )
            .join("")}
        </div>
      `;
      return;
    }

    // Tab 4: ImageBot 1~254 实库对照总表
    const filteredCat = catalogList.filter(
      (c) =>
        !q ||
        `${c.class_id} ${c.name} ${c.class_key} ${c.gb_dlbm || ""} ${c.gb_cc || ""} ${
          c.description || ""
        }`
          .toLowerCase()
          .includes(q)
    );
    const mappedCnt = catalogList.filter((c) => c.gb_dlbm || c.gb_cc).length;
    bodyEl.innerHTML = `
      <div class="gb-std-intro" style="display:flex;align-items:center;justify-content:space-between;gap:12px">
        <span>当前全局样本分类库共 <strong>${catalogList.length}</strong> 项（其中 <strong>${mappedCnt}</strong> 项已绑定国标 <code>DLBM</code> / <code>CC</code> 编码；<code>0</code> 保留背景，<code>255</code> 保留忽略区）。</span>
        ${
          state.authenticated
            ? `<button type="button" id="btn-gb-open-label-catalog" class="btn btn-xs">打开全局样本分类库</button>`
            : ""
        }
      </div>
      <div class="gb-std-table-wrap">
        <table class="gb-std-table">
          <thead>
            <tr>
              <th style="width:58px">ID</th>
              <th style="width:54px;text-align:center">图标</th>
              <th style="width:124px">类别名称</th>
              <th style="width:128px">英文 Key</th>
              <th style="width:94px">配色</th>
              <th style="width:80px">DLBM</th>
              <th style="width:84px">GB/T 13923</th>
              <th>说明</th>
            </tr>
          </thead>
          <tbody>
            ${
              filteredCat.length === 0
                ? `<tr><td colspan="8" class="empty-hint" style="padding:28px;text-align:center">暂无匹配的分类库记录</td></tr>`
                : filteredCat
                    .map(
                      (c) => `<tr>
                        <td><code class="mono-text gb-std-code">#${c.class_id}</code></td>
                        <td style="text-align:center"><span class="ds-class-icon-badge" style="--cls-color:${escapeHtml(
                          c.color || "#2ecc71"
                        )}"><i class="nf-icon" aria-hidden="true">${escapeHtml(
                          c.icon || "\uF02B"
                        )}</i></span></td>
                        <td><strong>${escapeHtml(c.name)}</strong></td>
                        <td><code class="mono-text muted-text">${escapeHtml(c.class_key)}</code></td>
                        <td><span class="gb-std-swatch"><i style="background:${escapeHtml(
                          c.color
                        )}"></i><code class="mono-text">${escapeHtml(c.color)}</code></span></td>
                        <td>${
                          c.gb_dlbm
                            ? `<code class="mono-text gb-std-code">${escapeHtml(c.gb_dlbm)}</code>`
                            : `<span class="muted-text">-</span>`
                        }</td>
                        <td>${
                          c.gb_cc
                            ? `<code class="mono-text">${escapeHtml(c.gb_cc)}</code>`
                            : `<span class="muted-text">-</span>`
                        }</td>
                        <td class="gb-std-desc">${escapeHtml(c.description || "-")}</td>
                      </tr>`
                    )
                    .join("")
            }
          </tbody>
        </table>
      </div>
    `;
    $("btn-gb-open-label-catalog")?.addEventListener("click", () => {
      closeModal("modal-gb-geo-standards");
      openGlobalLabelCatalogModal?.();
    });
  }

  async function openGbStandardsModal(initialTab = "dlbm") {
    gbState.activeTab = initialTab;
    setUserMenuOpen?.(false);
    openModal("modal-gb-geo-standards");
    await ensureGlobalLabelCatalogLoaded(false);
    renderGbStandardsModalBody();
  }

  function bindGbStandardsEvents() {
    $("btn-gb-geo-standards")?.addEventListener("click", () => {
      openGbStandardsModal("dlbm");
    });
    document.querySelectorAll("[data-gb-std-tab]").forEach((btn) => {
      btn.addEventListener("click", () => {
        gbState.activeTab = btn.dataset.gbStdTab || "dlbm";
        renderGbStandardsModalBody();
      });
    });
    $("inp-gb-std-search")?.addEventListener("input", (e) => {
      gbState.query = e.target.value || "";
      renderGbStandardsModalBody();
    });
    $("btn-gb-std-sync-all")?.addEventListener("click", importAllMissingGbClasses);
  }

  return {
    openGbStandardsModal,
    bindGbStandardsEvents,
    renderGbStandardsModalBody,
  };
}
