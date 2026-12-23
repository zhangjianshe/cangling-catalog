// Pure pipeline truth & kinematics model for the Cangling Automated Photogrammetric Transfer Bench.
// Every stage ID, percentage window, resolution, CRS, RMSE drop, and tag payload size comes directly
// from `cangling-data` (src/pipeline.rs, src/cog_writer.rs) and `cangling-catalog` (crates/catalog-ingest).

export const SCENE_TRUTH = {
  sceneId: "GF7_BWD_E117.1_N37.4_20250117_L1A0001835671",
  satellite: "GF-7",
  sensor: "BWD",
  acqUtc: "2025-01-17T02:49:12Z",
  rawBytesGb: 2.21,
  cogBytesGb: 6.50,
  widthPx: 43645,
  heightPx: 48836,
  targetCrs: "EPSG:4490",
  tileCrs: "EPSG:3857",
  panGsdM: 0.65,
  mssGsdM: 2.60,
  areaKm2: 444.12,
  cloudPct: 1.0,
  offNadirDeg: 0.15,
  demName: "china_cop30.vrt",
  geoidName: "EGM2008",
  elevMinM: -5.7,
  elevMaxM: 26.2,
  elevMeanM: 6.0,
  refDomName: "google_base.vrt",
  tieCandidates: 46,
  ransacInliers: 31,
  rmseBeforeM: 4.60,
  rmseAfterM: 2.25,
  rmseAfterPx: 0.87,
  canglingJsonBytes: 1463,
  warmTileMs: 3.9,
  warmTileKb: 9.4,
};

// Carriage travel along the X rail axis: 8 physical stations spaced by 30 world units (-126 .. +84)
export const STATION_START_X = -126;
export const STATION_STEP_X = 30;

export const STATIONS = [
  {
    index: 0,
    num: "01",
    id: "unpack_and_probe",
    pct: 2,
    x: STATION_START_X + 0 * STATION_STEP_X,
    cnName: "盯盘解包与 RPC 探查",
    shortCn: "解包探查",
    rmseM: 4.60,
    detail: "L1A 2.21GB · PAN+MSS+90项RPC00B",
    screenSub: "PAN 0.65m + MSS 2.60m",
  },
  {
    index: 1,
    num: "02",
    id: "load_dem",
    pct: 10,
    x: STATION_START_X + 1 * STATION_STEP_X,
    cnName: "DEM 地形与椭球高修正",
    shortCn: "高程修正",
    rmseM: 4.15,
    detail: "COP30 + EGM2008 (-5.7..26.2m)",
    screenSub: "h = H + N · 外扩 25m 画布",
  },
  {
    index: 2,
    num: "03",
    id: "auto_coregister",
    pct: 18,
    x: STATION_START_X + 2 * STATION_STEP_X,
    cnName: "基准 DOM 亚像素精配准",
    shortCn: "亚像素配准",
    rmseM: 2.25,
    detail: "google_base z16 · 内点 31/46 · RMSE 2.25m",
    screenSub: "ZNCC + RANSAC 6参仿射锁死",
  },
  {
    index: 3,
    num: "04",
    id: "fit_pan_fusion",
    pct: 26,
    x: STATION_START_X + 3 * STATION_STEP_X,
    cnName: "4 波段近红外补偿锐化拟合",
    shortCn: "光谱拟合",
    rmseM: 2.25,
    detail: "BGRN 485/555/660/830nm GS 回归",
    screenSub: "消除植被近红外色彩偏移",
  },
  {
    index: 4,
    num: "05",
    id: "ortho_and_fuse",
    pct: 56,
    x: STATION_START_X + 4 * STATION_STEP_X,
    cnName: "wgpu 正射纠正与 PAN∩MSS 融合",
    shortCn: "GPU 正射融合",
    rmseM: 2.25,
    detail: "preproc.wgsl · 1024px 瓦片流 · 四角直角",
    screenSub: "43645×48836 · EPSG:4490 · 0.65m",
  },
  {
    index: 5,
    num: "06",
    id: "radiometric_and_gpu_overviews",
    pct: 85,
    x: STATION_START_X + 5 * STATION_STEP_X,
    cnName: "Auto-DOS 去雾、金字塔与 TAG 注入",
    shortCn: "金字塔与TAG",
    rmseM: 2.25,
    detail: "1/2..1/64 概览 · Level-0 吸附 · TAG 1.46KB",
    screenSub: "TIFF 42112 CANGLING_JSON 写入头部",
  },
  {
    index: 6,
    num: "07",
    id: "encode_cog_and_quicklook",
    pct: 95,
    x: STATION_START_X + 6 * STATION_STEP_X,
    cnName: "单遍 ZSTD 双轨 COG 与精度报告",
    shortCn: "双轨COG编码",
    rmseM: 2.25,
    detail: "16-bit 分析 + 8-bit 真彩 · 单页 HTML 报告",
    screenSub: "ZSTD L3 · 512px · PREDICTOR=2",
  },
  {
    index: 7,
    num: "08",
    id: "catalog_archive_and_tiles",
    pct: 100,
    x: STATION_START_X + 7 * STATION_STEP_X,
    cnName: "S3 归档、cc_* 编目与 3857 瓦片四叉树",
    shortCn: "编目与瓦片",
    rmseM: 2.25,
    detail: "S3 6.50GB · PostGIS MultiPolygon · 3.9ms/块",
    screenSub: "cangling-tile 二级缓存 · 9.4KB WebP",
  },
];

export const RAIL_RANGE = [STATIONS[0].x - 6, STATIONS[STATIONS.length - 1].x + 6];

export function clamp(v, lo, hi) {
  return Math.min(hi, Math.max(lo, v));
}

// Continuous pipeline state interpolated at any carriage world position `cx`
export function pipelineStateAt(cx) {
  const x = clamp(cx, RAIL_RANGE[0], RAIL_RANGE[1]);
  const rawIdx = (x - STATION_START_X) / STATION_STEP_X;
  const clampedIdx = clamp(rawIdx, 0, STATIONS.length - 1);
  const i0 = Math.min(STATIONS.length - 2, Math.max(0, Math.floor(clampedIdx)));
  const frac = clamp(clampedIdx - i0, 0, 1);
  const s0 = STATIONS[i0];
  const s1 = STATIONS[i0 + 1];

  const nearestIdx = Math.round(clampedIdx);
  const nearest = STATIONS[nearestIdx];
  const distToNearest = Math.abs(rawIdx - nearestIdx);

  // Smooth step between adjacent stations for physical gauges
  const ease = frac * frac * (3 - 2 * frac);
  const pct = Math.round(s0.pct + (s1.pct - s0.pct) * ease);
  const rmseM = s0.rmseM + (s1.rmseM - s0.rmseM) * ease;

  // Press/stamper engagement envelope when wafer dwells under Station 5 (GPU press) or Station 6 (TAG stamper)
  const gpuEngage = Math.max(0, 1 - Math.abs(rawIdx - 4) / 0.55);
  const tagStampEngage = Math.max(0, 1 - Math.abs(rawIdx - 5) / 0.48);
  const coregLock = clamp((clampedIdx - 1.55) / 0.55, 0, 1);

  return {
    x,
    rawIdx,
    nearestIdx,
    nearest,
    locked: distToNearest < 0.24,
    pct,
    rmseM,
    gpuEngage: gpuEngage * gpuEngage * (3 - 2 * gpuEngage),
    tagStampEngage: tagStampEngage * tagStampEngage * (3 - 2 * tagStampEngage),
    coregLock: coregLock * coregLock * (3 - 2 * coregLock),
  };
}

export function formatReadout(state, lifted = false) {
  const s = state.nearest;
  const liftTag = lifted ? " · 检修抬升" : "";
  return `${s.num} ${s.shortCn} · ${state.pct}% · RMSE ${state.rmseM.toFixed(2)} m${liftTag}`;
}
