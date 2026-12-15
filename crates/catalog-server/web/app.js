/* global ol */

const BASEMAP_STORAGE_KEY = "cangling_catalog_xyz_basemap";
const THEME_STORAGE_KEY = "cangling-catalog-theme";
const AOI_HISTORY_STORAGE_KEY = "cangling_catalog_aoi_history_v1";
const MAX_AOI_HISTORY = 5;
const GOTO_HISTORY_STORAGE_KEY = "cangling_catalog_goto_history_v1";
const MAX_GOTO_HISTORY = 5;

const state = {
  authenticated: false,
  adminConfigured: true,
  username: null,
  health: null,
  constellationNames: new Map(),
  activePullJobs: new Map(),
  pullTargetItem: null,
  jobsPollTimer: null,
  searchHits: [],
  matchedHitIds: new Set(),
  searchCompleted: false,
  hasActiveSearchFilter: false,
  searchSeq: 0,
  selectedIds: new Set(),
  activeItemId: null,
  activeItemHasLocalCog: false,
  activeItemHasQuicklook: false,
  activeItemBbox: null,
  activeMosaicDatasetCode: null,
  activeMosaicDatasetName: null,
  drawAoiActive: false,
  selectedRegion: null,
  map: null,
  layers: {
    basemap: null,
    graticule: null,
    mvtFootprints: null,
    quicklook: null,
    cogTiles: null,
    datasetMosaic: null,
    highlightVector: null,
    aoiVector: null,
    gotoPinVector: null,
  },
};

const METADATA_SVG_ICON =
  '<svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path fill="currentColor" d="M3.75 1A1.75 1.75 0 0 0 2 2.75v10.5C2 14.216 2.784 15 3.75 15h8.5A1.75 1.75 0 0 0 14 13.25V5.06a1.75 1.75 0 0 0-.513-1.237l-2.31-2.31A1.75 1.75 0 0 0 9.94 1Zm6.5 1.56L12.44 4.75h-1.69a.5.5 0 0 1-.5-.5ZM3.5 2.75a.25.25 0 0 1 .25-.25h5v1.75c0 1.105.895 2 2 2h1.75v7a.25.25 0 0 1-.25.25h-8.5a.25.25 0 0 1-.25-.25Zm2.25 4.75a.75.75 0 0 0 0 1.5h4.5a.75.75 0 0 0 0-1.5Zm0 3a.75.75 0 0 0 0 1.5h3a.75.75 0 0 0 0-1.5Z"/></svg>';

function $(id) {
  return document.getElementById(id);
}

function escapeHtml(str) {
  return String(str ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function showToast(msg) {
  const wrap = $("toast-container");
  const el = document.createElement("div");
  el.className = "toast";
  el.textContent = msg;
  wrap.appendChild(el);
  setTimeout(() => el.remove(), 2800);
}

function openModal(id) {
  $(id).classList.remove("hidden");
}

function closeModal(id) {
  $(id).classList.add("hidden");
}

function clampLatForMercator(lat) {
  return Math.max(-85.0511, Math.min(85.0511, lat));
}

function formatBytes(bytes) {
  if (bytes == null) return "-";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

// ---------------- 内部枚举转直白中文显示 ----------------

const SENSOR_LABELS = {
  OPTICAL: "光学可见光",
  SAR: "雷达影像",
  HYPERSPECTRAL: "高光谱影像",
  THERMAL: "热红外影像",
  MULTISPECTRAL: "多光谱影像",
};

const PRODUCT_LEVEL_LABELS = {
  L1C: "L1C 大气表观反射率",
  L2A: "L2A 地表反射率",
  L2A_COG: "标准切片原图",
  GRD: "雷达地距图像",
  SLC: "雷达单视复数",
};

const ASSET_KEY_LABELS = {
  raw_archive: "原始卫星影像",
  visual_cog: "高清无级缩放原图",
  analytic_cog: "多光谱分析原图",
  quicklook: "透明缩略预览图",
  remote_thumbnail: "外部缩略预览图",
  remote_rendered_preview: "外部渲染预览图",
  thumbnail: "外部缩略图",
  visual: "外部真彩原图",
  true_color: "外部真彩原图",
  red: "红光波段原图 (B04)",
  green: "绿光波段原图 (B03)",
  blue: "蓝光波段原图 (B02)",
  nir: "近红外波段原图 (B08)",
  B04: "红光波段原图 (B04)",
  B03: "绿光波段原图 (B03)",
  B02: "蓝光波段原图 (B02)",
  B08: "近红外波段原图 (B08)",
  vv: "雷达 VV 极化原图",
  vh: "雷达 VH 极化原图",
  granule_metadata: "传感器原始元数据",
  metadata: "原始元数据文件",
};

const ASSET_ROLE_LABELS = {
  archive: "原始归档",
  data: "高清主图",
  overview: "快速预览",
  thumbnail: "缩略图",
  visual: "可见光图",
  label: "解译掩膜",
  labels: "解译掩膜",
  metadata: "说明文件",
};

const JOB_STATUS_LABELS = {
  COMPLETED: "已完成",
  NORMALIZING: "正在转码切片",
  VERIFYING: "正在校验文件",
  PROCESSING: "正在转码切片",
  UPLOADING: "正在上传",
  PENDING: "排队中",
  FAILED: "入库失败",
};

const JOB_SOURCE_LABELS = {
  KEEPER_UPLOAD: "客户端上传",
  SHARED_DIR_SCAN: "文件夹扫描",
  VENDOR_HARVEST: "外部目录同步",
  REMOTE_PULL: "远程原图拉取",
};

const TASK_TYPE_LABELS = {
  segmentation: "地物分割",
  farmland: "耕地提取",
  detection: "目标检测",
  classification: "场景分类",
  change_detection: "变化检测",
};

function labelSensor(v) {
  return SENSOR_LABELS[String(v || "").toUpperCase()] || v || "-";
}

function labelProductLevel(v) {
  return PRODUCT_LEVEL_LABELS[String(v || "").toUpperCase()] || v || "-";
}

function labelAssetKey(v) {
  if (String(v || "").startsWith("label_")) return `AI 解译结果 (${v.slice(6)})`;
  return ASSET_KEY_LABELS[v] || v;
}

function labelAssetRole(v) {
  return ASSET_ROLE_LABELS[v] || v;
}

function labelJobStatus(v, sourceKind = "") {
  const up = String(v || "").toUpperCase();
  if (up === "UPLOADING" && String(sourceKind || "").toUpperCase() === "REMOTE_PULL") {
    return "正在拉取原图";
  }
  if (up === "FAILED" && String(sourceKind || "").toUpperCase() === "REMOTE_PULL") {
    return "拉取失败";
  }
  return JOB_STATUS_LABELS[up] || v;
}

function isJobRunningStatus(v) {
  const up = String(v || "").toUpperCase();
  return up === "UPLOADING" || up === "VERIFYING" || up === "NORMALIZING" || up === "PROCESSING";
}

function labelJobSource(v) {
  return JOB_SOURCE_LABELS[String(v || "").toUpperCase()] || v;
}

function labelConstellation(code) {
  return state.constellationNames.get(code) || code || "-";
}

function labelTaskType(v) {
  return TASK_TYPE_LABELS[String(v || "").toLowerCase()] || v;
}

// ---------------- Primer 深浅色主题切换（对齐 cangling-update） ----------------

function currentTheme() {
  return document.documentElement.getAttribute("data-theme") === "light" ? "light" : "dark";
}

function createThemedGraticuleLayer() {
  const isLight = currentTheme() === "light";
  const lineColor = isLight ? "rgba(33, 139, 255, 0.48)" : "rgba(121, 192, 255, 0.42)";
  const textColor = isLight ? "#1f2328" : "#e6edf3";
  const haloColor = isLight ? "rgba(255, 255, 255, 0.92)" : "rgba(9, 14, 20, 0.92)";
  const visible = $("chk-layer-graticule") ? $("chk-layer-graticule").checked : true;

  return new ol.layer.Graticule({
    visible,
    strokeStyle: new ol.style.Stroke({
      color: lineColor,
      width: 1.1,
      lineDash: [4, 5],
    }),
    showLabels: true,
    wrapX: true,
    lonLabelStyle: new ol.style.Text({
      font: "600 10.5px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
      fill: new ol.style.Fill({ color: textColor }),
      stroke: new ol.style.Stroke({ color: haloColor, width: 3 }),
    }),
    latLabelStyle: new ol.style.Text({
      font: "600 10.5px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
      fill: new ol.style.Fill({ color: textColor }),
      stroke: new ol.style.Stroke({ color: haloColor, width: 3 }),
    }),
  });
}

function renderThemeButton() {
  const btn = $("theme-toggle");
  if (btn) {
    btn.textContent = currentTheme() === "dark" ? "浅色" : "深色";
  }
}

function toggleTheme() {
  const next = currentTheme() === "dark" ? "light" : "dark";
  document.documentElement.setAttribute("data-theme", next);
  localStorage.setItem(THEME_STORAGE_KEY, next);
  renderThemeButton();

  if (state.map && state.layers.graticule) {
    const layers = state.map.getLayers();
    const idx = layers.getArray().indexOf(state.layers.graticule);
    const nextGrat = createThemedGraticuleLayer();
    if (idx >= 0) {
      layers.setAt(idx, nextGrat);
    }
    state.layers.graticule = nextGrat;
    state.layers.mvtFootprints?.changed();
  }
}

// ---------------- 顶栏“更多 ▾”菜单与“系统信息”浮层 ----------------

function setUserMenuOpen(open) {
  const panel = $("user-menu-panel");
  const btn = $("btn-user-menu");
  if (!panel || !btn) return;
  panel.hidden = !open;
  btn.setAttribute("aria-expanded", open ? "true" : "false");
}

function setMetaPanelOpen(open) {
  const panel = $("meta-panel");
  const btn = $("btn-meta");
  if (!panel || !btn) return;
  panel.hidden = !open;
  btn.setAttribute("aria-expanded", open ? "true" : "false");
}

function renderMetaPanel() {
  const metaEl = $("meta");
  if (!metaEl) return;
  const h = state.health;
  const origin = window.location.origin;
  if (!h) {
    metaEl.innerHTML = `<span class="bad">无法连接数据资产服务</span>`;
    return;
  }
  const dbOk = Boolean(h.database_connected);
  const tileDesc = h.remote_tile_cache ? "实时出图 + 切片缓存服务" : "本地实时出图";
  const storageDesc =
    h.storage_backend === "S3_INTERNAL"
      ? `S3 对象存储 (${h.s3_bucket || "cangling-imagery"})`
      : "本地文件目录";
  const adminRegionDesc = h.admin_regions_available
    ? h.admin_regions_source === "cangling-map+local-sqlite"
      ? "cangling-map + 本地库兜底"
      : h.admin_regions_source === "cangling-map"
        ? "cangling-map 服务"
        : "本地行政区划库"
    : "未挂载";
  const deployOnlineAllowed = h.online_search_deployment_allowed !== false;
  const onlineEnabled = Boolean(h.online_search_enabled);
  let onlineHtml = "";
  if (!deployOnlineAllowed) {
    onlineHtml = `<b class="bad">已禁止 (部署离线锁定)</b>`;
  } else {
    const statusText = onlineEnabled ? "允许联网查询" : "已全局禁止";
    const toggleBtn = state.authenticated
      ? `<button type="button" id="btn-toggle-global-online" class="btn btn-xs">${onlineEnabled ? "禁止联网" : "允许联网"}</button>`
      : "";
    onlineHtml = `<span class="meta-inline-action"><b class="${onlineEnabled ? "ok" : "bad"}">${statusText}</b>${toggleBtn}</span>`;
  }
  const roleDesc = state.authenticated ? `${state.username} (管理员已登录)` : "访客只读";

  metaEl.innerHTML =
    `<div class="meta-row"><span>服务版本</span><b>数据资产 v${escapeHtml(h.version)}</b></div>` +
    `<div class="meta-row"><span>空间数据库</span><b class="${dbOk ? "ok" : "bad"}">${dbOk ? "连接正常" : "未连接数据库"}</b></div>` +
    `<div class="meta-row"><span>存储引擎</span><b>${escapeHtml(storageDesc)}</b></div>` +
    `<div class="meta-row"><span>行政区划库</span><b>${escapeHtml(adminRegionDesc)}</b></div>` +
    `<div class="meta-row"><span>全局联网查询</span>${onlineHtml}</div>` +
    `<div class="meta-row"><span>地图出图</span><b>${escapeHtml(tileDesc)}</b></div>` +
    `<div class="meta-row"><span>当前身份</span><b>${escapeHtml(roleDesc)}</b></div>` +
    `<div class="meta-row"><span>元数据接口</span><b>${escapeHtml(origin)}/stac/v1</b></div>` +
    `<div class="meta-row"><span>智能体接口</span><b>${escapeHtml(origin)}/mcp</b></div>`;

  const toggleOnlineBtn = $("btn-toggle-global-online");
  if (toggleOnlineBtn) {
    toggleOnlineBtn.addEventListener("click", async (e) => {
      e.stopPropagation();
      await toggleGlobalOnlineSearch(!onlineEnabled);
    });
  }

  syncOnlineSearchControlsVisibility();

  const btnMeta = $("btn-meta");
  if (btnMeta) {
    btnMeta.classList.toggle("warn", !dbOk);
  }
}

function syncOnlineSearchControlsVisibility() {
  const lbl = $("lbl-auto-online");
  const chkOnline = $("f-auto-online");
  const chkLocal = $("f-local-only");
  const syncBtn = $("btn-trigger-stac-sync");
  const globalOnlineAllowed = Boolean(state.health?.online_search_enabled);
  const deployAllowed = state.health?.online_search_deployment_allowed !== false;

  if (lbl) {
    lbl.classList.toggle("hidden", !globalOnlineAllowed);
  }
  if (chkOnline && chkLocal) {
    chkOnline.disabled = chkLocal.checked || !globalOnlineAllowed;
  }
  if (syncBtn) {
    syncBtn.disabled = !deployAllowed;
    syncBtn.title = deployAllowed ? "" : "当前部署已配置 CATALOG_ALLOW_ONLINE_SEARCH=false 禁止外部联网操作";
  }
}

async function toggleGlobalOnlineSearch(nextEnabled) {
  try {
    const resp = await fetch("/api/v1/settings/online-search", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ enabled: nextEnabled }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "切换全局联网查询配置失败");
      return;
    }
    await refreshHealthAndAuth();
    showToast(nextEnabled ? "已开启全局联网查询" : "已全局禁止联网查询");
  } catch (err) {
    showToast(`切换联网配置异常: ${err}`);
  }
}

// ---------------- OpenLayers 离线地图初始化 ----------------

function initMap() {
  const savedBasemap = localStorage.getItem(BASEMAP_STORAGE_KEY) || "";
  $("inp-basemap-url").value = savedBasemap;

  const basemapLayer = new ol.layer.Tile({
    visible: Boolean(savedBasemap),
    source: savedBasemap ? new ol.source.XYZ({ url: savedBasemap, crossOrigin: "anonymous" }) : null,
  });

  const graticuleLayer = createThemedGraticuleLayer();

  const mvtFootprintsLayer = new ol.layer.VectorTile({
    declutter: false,
    source: new ol.source.VectorTile({
      format: new ol.format.MVT(),
      url: "/tiles/footprints/{z}/{x}/{y}.pbf",
      maxZoom: 14,
    }),
    style: (feature) => {
      const featId = feature.get("id");
      if (
        state.searchCompleted &&
        (state.searchHits.length === 0 ||
          (state.hasActiveSearchFilter && !state.matchedHitIds.has(featId)))
      ) {
        return null;
      }
      const isLight = currentTheme() === "light";
      const status = feature.get("availability_status");
      const isLocal = status === "LOCAL_ARCHIVE";
      const isSelected = featId === state.activeItemId;
      return new ol.style.Style({
        stroke: new ol.style.Stroke({
          color: isSelected
            ? "#d29922"
            : isLocal
              ? isLight
                ? "rgba(26, 127, 55, 0.92)"
                : "rgba(63, 185, 80, 0.90)"
              : isLight
                ? "rgba(9, 105, 218, 0.80)"
                : "rgba(68, 147, 248, 0.80)",
          width: isSelected ? 2.6 : 1.5,
        }),
      });
    },
  });

  const quicklookLayer = new ol.layer.Group({
    visible: true,
    opacity: 0.96,
    layers: [],
  });

  const cogTilesLayer = new ol.layer.Tile({
    visible: true,
    opacity: 0.96,
  });

  const datasetMosaicLayer = new ol.layer.Tile({
    visible: true,
    opacity: 0.96,
  });

  const highlightSource = new ol.source.Vector({ wrapX: true });
  const highlightVector = new ol.layer.Vector({
    source: highlightSource,
    style: new ol.style.Style({
      stroke: new ol.style.Stroke({ color: "#d29922", width: 2.5 }),
    }),
  });

  const aoiBoxStyle = new ol.style.Style({
    stroke: new ol.style.Stroke({
      color: "#d29922",
      width: 2,
      lineDash: [6, 4],
    }),
    fill: new ol.style.Fill({ color: "rgba(210, 153, 34, 0.06)" }),
  });

  const adminBoundaryStyle = new ol.style.Style({
    stroke: new ol.style.Stroke({
      color: "#1f6feb",
      width: 2.3,
      lineDash: [8, 4],
    }),
    fill: new ol.style.Fill({ color: "rgba(31, 111, 235, 0.05)" }),
  });

  const aoiSource = new ol.source.Vector({ wrapX: true });
  const aoiVector = new ol.layer.Vector({
    source: aoiSource,
    style: (feature) =>
      feature.get("aoiKind") === "admin-region" ? adminBoundaryStyle : aoiBoxStyle,
  });

  const gotoPinSource = new ol.source.Vector({ wrapX: true });
  const gotoPinVector = new ol.layer.Vector({
    source: gotoPinSource,
    style: (feature) => {
      const label = feature.get("coordLabel") || "";
      return [
        new ol.style.Style({
          image: new ol.style.Circle({
            radius: 10,
            stroke: new ol.style.Stroke({ color: "#1f6feb", width: 2 }),
            fill: new ol.style.Fill({ color: "rgba(31, 111, 235, 0.16)" }),
          }),
        }),
        new ol.style.Style({
          image: new ol.style.Circle({
            radius: 3.5,
            fill: new ol.style.Fill({ color: "#1f6feb" }),
            stroke: new ol.style.Stroke({ color: "#ffffff", width: 1.5 }),
          }),
          text: new ol.style.Text({
            text: label,
            offsetY: -20,
            font: '600 11.5px ui-monospace, SFMono-Regular, "SF Mono", Menlo, Consolas, monospace',
            fill: new ol.style.Fill({ color: "#ffffff" }),
            backgroundFill: new ol.style.Fill({ color: "rgba(13, 17, 23, 0.84)" }),
            backgroundStroke: new ol.style.Stroke({ color: "#1f6feb", width: 1 }),
            padding: [2, 6, 2, 6],
          }),
        }),
      ];
    },
  });

  const map = new ol.Map({
    target: "map",
    layers: [
      basemapLayer,
      quicklookLayer,
      datasetMosaicLayer,
      cogTilesLayer,
      graticuleLayer,
      mvtFootprintsLayer,
      aoiVector,
      highlightVector,
      gotoPinVector,
    ],
    view: new ol.View({
      center: ol.proj.fromLonLat([112.5, 34.5]),
      zoom: 4.2,
      minZoom: 1.5,
      maxZoom: 20,
    }),
  });

  state.map = map;
  state.layers = {
    basemap: basemapLayer,
    graticule: graticuleLayer,
    mvtFootprints: mvtFootprintsLayer,
    quicklook: quicklookLayer,
    cogTiles: cogTilesLayer,
    datasetMosaic: datasetMosaicLayer,
    highlightVector,
    aoiVector,
    gotoPinVector,
  };

  map.on("pointermove", (evt) => {
    if (evt.dragging) return;
    const [lon, lat] = ol.proj.toLonLat(evt.coordinate);
    const normLon = ((((lon + 180) % 360) + 360) % 360) - 180;
    $("cursor-coords").textContent = `经纬度: ${normLon.toFixed(5)}°, ${lat.toFixed(5)}°`;
  });

  map.getView().on("change:resolution", () => {
    const z = map.getView().getZoom();
    if (z != null) {
      $("map-zoom-label").textContent = `缩放级别: ${z.toFixed(1)}`;
    }
  });

  map.on("singleclick", (evt) => {
    if (state.drawAoiActive) return;
    map.forEachFeatureAtPixel(
      evt.pixel,
      (feat) => {
        const itemId = feat.get("id") || feat.get("itemId");
        if (!itemId) return false;
        if (
          state.searchCompleted &&
          (state.searchHits.length === 0 ||
            (state.hasActiveSearchFilter && !state.matchedHitIds.has(itemId)))
        ) {
          return false;
        }
        selectAndInspectScene(itemId, { flyTo: false });
        return true;
      },
      {
        hitTolerance: 6,
        layerFilter: (layer) => layer === mvtFootprintsLayer,
      }
    );
  });

  const dragBox = new ol.interaction.DragBox({
    condition: (evt) => state.drawAoiActive || ol.events.condition.shiftKeyOnly(evt),
  });

  dragBox.on("boxend", () => {
    const extent3857 = dragBox.getGeometry().getExtent();
    const [minLon, minLat, maxLon, maxLat] = ol.proj.transformExtent(
      extent3857,
      "EPSG:3857",
      "EPSG:4326"
    );
    const w = Math.max(-180, Math.min(180, minLon));
    const s = Math.max(-90, Math.min(90, minLat));
    const e = Math.max(-180, Math.min(180, maxLon));
    const n = Math.max(-90, Math.min(90, maxLat));
    const bboxStr = `${w.toFixed(4)},${s.toFixed(4)},${e.toFixed(4)},${n.toFixed(4)}`;
    state.selectedRegion = null;
    closeRegionSuggestPopover();
    $("f-bbox").value = bboxStr;
    updateAoiInputVisualState();
    renderAoiBoxOnMap([w, s, e, n]);
    setDrawAoiMode(false);
    runSearch();
  });

  map.addInteraction(dragBox);
}

function setDrawAoiMode(active) {
  state.drawAoiActive = active;
  const btn = $("btn-draw-aoi");
  if (btn) {
    btn.classList.toggle("active", active);
    const tip = active ? "正在框选区域（在地图上拖拽画框，再次点击取消）" : "在地图上框选区域";
    btn.title = tip;
    btn.setAttribute("aria-label", tip);
    btn.setAttribute("aria-pressed", active ? "true" : "false");
  }
  $("map").style.cursor = active ? "crosshair" : "";
}

function renderAoiBoxOnMap(bbox, { fitView = false } = {}) {
  const src = state.layers.aoiVector.getSource();
  src.clear();
  if (!bbox || bbox.length !== 4) return;
  const [w, s, e, n] = bbox;
  const extent3857 = ol.proj.transformExtent(
    [w, clampLatForMercator(s), e, clampLatForMercator(n)],
    "EPSG:4326",
    "EPSG:3857"
  );
  const poly = ol.geom.Polygon.fromExtent(extent3857);
  const feat = new ol.Feature({ geometry: poly });
  feat.set("aoiKind", "bbox");
  src.addFeature(feat);
  if (fitView && state.map) {
    state.map.getView().fit(extent3857, {
      padding: [48, 48, 48, 48],
      maxZoom: 13.5,
      duration: 350,
    });
  }
}

function renderAdminRegionOnMap(geometryGeojson, fallbackBbox, { fitView = true } = {}) {
  const src = state.layers.aoiVector.getSource();
  src.clear();
  if (geometryGeojson) {
    try {
      const fmt = new ol.format.GeoJSON();
      const geom3857 = fmt.readGeometry(geometryGeojson, {
        dataProjection: "EPSG:4326",
        featureProjection: "EPSG:3857",
      });
      const feat = new ol.Feature({ geometry: geom3857 });
      feat.set("aoiKind", "admin-region");
      src.addFeature(feat);
      if (fitView && state.map) {
        const ext = geom3857.getExtent();
        if (ext && ext.every((v) => Number.isFinite(v))) {
          state.map.getView().fit(ext, {
            padding: [48, 48, 48, 48],
            maxZoom: 13.5,
            duration: 350,
          });
        }
      }
      return;
    } catch {
      // 解析几何异常时自动退回包络框显示
    }
  }
  renderAoiBoxOnMap(fallbackBbox, { fitView });
}

function refreshMvtTiles() {
  const src = state.layers.mvtFootprints?.getSource();
  if (src) {
    src.clear();
    src.refresh();
  }
}

function parseLonLatJumpInput(raw) {
  const cleaned = String(raw || "")
    .trim()
    .replaceAll("，", ",")
    .replaceAll("°", "")
    .replace(/[EWNSewns]/g, "");
  if (!cleaned) {
    throw new Error("请输入经度,纬度（例如 130.0,40.3）");
  }
  const parts = cleaned.includes(",")
    ? cleaned.split(",").map((s) => s.trim()).filter(Boolean)
    : cleaned.split(/\s+/).filter(Boolean);
  if (parts.length !== 2) {
    throw new Error("格式应为“经度,纬度”（两个数字，例如 130.0,40.3）");
  }
  const lon = Number(parts[0]);
  const lat = Number(parts[1]);
  if (!Number.isFinite(lon) || !Number.isFinite(lat)) {
    throw new Error("经纬度必须为有效数字（例如 130.0,40.3）");
  }
  if (lon < -180 || lon > 180 || lat < -90 || lat > 90) {
    throw new Error("经度范围须在 [-180, 180]，纬度范围须在 [-90, 90]");
  }
  return [lon, lat];
}

const gotoHistoryState = {
  items: [],
  activeIndex: -1,
};

function loadMapGotoHistory() {
  try {
    const raw = localStorage.getItem(GOTO_HISTORY_STORAGE_KEY);
    if (!raw) return [];
    const arr = JSON.parse(raw);
    return Array.isArray(arr)
      ? arr
          .filter((x) => x && x.key && Number.isFinite(x.lon) && Number.isFinite(x.lat))
          .slice(0, MAX_GOTO_HISTORY)
      : [];
  } catch {
    return [];
  }
}

function saveMapGotoHistory(list) {
  try {
    localStorage.setItem(
      GOTO_HISTORY_STORAGE_KEY,
      JSON.stringify(list.slice(0, MAX_GOTO_HISTORY))
    );
  } catch {
    // ignore
  }
}

function recordMapGotoHistory(lon, lat) {
  const key = `${lon.toFixed(4)},${lat.toFixed(4)}`;
  const list = loadMapGotoHistory().filter((item) => item.key !== key);
  list.unshift({ key, lon, lat, label: key, ts: Date.now() });
  saveMapGotoHistory(list);
}

function removeMapGotoHistoryKey(targetKey) {
  saveMapGotoHistory(loadMapGotoHistory().filter((item) => item.key !== targetKey));
}

function clearAllMapGotoHistory() {
  try {
    localStorage.removeItem(GOTO_HISTORY_STORAGE_KEY);
  } catch {
    // ignore
  }
}

function closeMapGotoHistoryPopover() {
  gotoHistoryState.items = [];
  gotoHistoryState.activeIndex = -1;
  const pop = $("map-goto-history-popover");
  if (pop) pop.hidden = true;
}

function renderMapGotoHistoryPopover() {
  const pop = $("map-goto-history-popover");
  if (!pop) return;
  const list = loadMapGotoHistory();
  gotoHistoryState.items = list;
  gotoHistoryState.activeIndex = list.length > 0 ? 0 : -1;

  if (!list.length) {
    pop.innerHTML =
      `<div class="region-suggest-head"><span>历史定位位置</span></div>` +
      `<div class="region-suggest-empty">暂无历史定位记录</div>`;
    pop.hidden = false;
    return;
  }

  const rowsHtml = list
    .map(
      (item, idx) => `
      <button type="button" class="goto-history-item${idx === 0 ? " active" : ""}" data-idx="${idx}">
        <span>${escapeHtml(item.label)}</span>
        <span class="region-history-del" data-goto-del="${escapeHtml(item.key)}" title="移除此条记录">×</span>
      </button>
    `
    )
    .join("");

  pop.innerHTML =
    `<div class="region-suggest-head">` +
    `<span>历史定位位置</span>` +
    `<button type="button" class="region-history-clear-all" id="btn-clear-goto-history">清空历史</button>` +
    `</div>` +
    rowsHtml;

  $("btn-clear-goto-history")?.addEventListener("mousedown", (e) => {
    e.preventDefault();
    e.stopPropagation();
    clearAllMapGotoHistory();
    renderMapGotoHistoryPopover();
  });

  pop.querySelectorAll("[data-goto-del]").forEach((delEl) => {
    delEl.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      removeMapGotoHistoryKey(delEl.dataset.gotoDel);
      renderMapGotoHistoryPopover();
    });
  });

  pop.querySelectorAll(".goto-history-item").forEach((btn) => {
    btn.addEventListener("mousedown", (e) => {
      if (e.target.closest("[data-goto-del]")) return;
      e.preventDefault();
      e.stopPropagation();
      const picked = gotoHistoryState.items[Number(btn.dataset.idx)];
      if (picked) {
        $("inp-map-goto").value = picked.label;
        closeMapGotoHistoryPopover();
        jumpMapToLonLat(picked.label);
      }
    });
  });

  pop.hidden = false;
}

function updateMapGotoHistoryActiveRow() {
  const pop = $("map-goto-history-popover");
  if (!pop) return;
  pop.querySelectorAll(".goto-history-item").forEach((btn, idx) => {
    const active = idx === gotoHistoryState.activeIndex;
    btn.classList.toggle("active", active);
  });
}

function jumpMapToLonLat(rawInput) {
  let coords;
  try {
    coords = parseLonLatJumpInput(rawInput);
  } catch (err) {
    showToast(err.message);
    return;
  }
  const [lon, lat] = coords;
  recordMapGotoHistory(lon, lat);
  closeMapGotoHistoryPopover();
  const clampedLat = clampLatForMercator(lat);
  const pt3857 = ol.proj.fromLonLat([lon, clampedLat]);

  const pinSrc = state.layers.gotoPinVector?.getSource();
  if (pinSrc) {
    pinSrc.clear();
    const feat = new ol.Feature({
      geometry: new ol.geom.Point(pt3857),
    });
    feat.set("coordLabel", `${lon.toFixed(4)}°, ${lat.toFixed(4)}°`);
    pinSrc.addFeature(feat);
  }

  $("btn-map-goto-clear")?.classList.remove("hidden");

  if (state.map) {
    const view = state.map.getView();
    const curZoom = view.getZoom() || 4.2;
    view.animate({
      center: pt3857,
      zoom: Math.max(curZoom, 10.5),
      duration: 420,
    });
  }
}

function clearMapGotoPin() {
  state.layers.gotoPinVector?.getSource()?.clear();
  const inp = $("inp-map-goto");
  if (inp) inp.value = "";
  $("btn-map-goto-clear")?.classList.add("hidden");
}

// ---------------- 健康检查与管理员会话鉴权 ----------------

async function refreshHealthAndAuth() {
  const origin = window.location.origin;
  $("mcp-snippet").textContent = JSON.stringify({
    mcpServers: { "cangling-catalog": { type: "http", url: `${origin}/mcp` } },
  });
  $("daemon-snippet").textContent = `${origin}/api/v1/model/items/{item_id}/raster-source`;
  $("patch-snippet").textContent = `${origin}/api/v1/model/items/{item_id}/patch?bbox=W,S,E,N&width=512&height=512&format=png`;

  try {
    const [hResp, aResp] = await Promise.all([
      fetch("/health"),
      fetch("/api/v1/auth/status"),
    ]);
    const h = await hResp.json();
    state.health = h;

    const verLabel = `v${h.version}`;
    $("app-ver").textContent = verLabel;
    $("user-menu-ver").textContent = verLabel;

    const pill = $("status-pill");
    pill.innerHTML = h.database_connected
      ? `<span class="dot online"></span>数据库正常`
      : `<span class="dot offline"></span>未连数据库`;
    pill.className = `pill ${h.database_connected ? "ok" : "warn"}`;

    const tilePill = $("tile-pill");
    tilePill.textContent = h.remote_tile_cache
      ? "切片缓存已启用"
      : "本地实时出图";
    tilePill.className = "pill hide-narrow";

    if (aResp.ok) {
      const auth = await aResp.json();
      applyAuthState(auth);
    }
    renderMetaPanel();
  } catch {
    state.health = null;
    const pill = $("status-pill");
    pill.innerHTML = `<span class="dot offline"></span>服务离线`;
    pill.className = "pill warn";
    renderMetaPanel();
  }
}

function applyAuthState(auth) {
  state.authenticated = Boolean(auth.authenticated);
  state.adminConfigured = Boolean(auth.configured);
  state.username = auth.username || null;

  const badge = $("auth-badge");
  const headerLoginBtn = $("btn-header-login");
  const menuAuthBtn = $("btn-auth-action");
  const passBtn = $("btn-pass");
  const whoEl = $("who");
  const notice = $("ingest-auth-notice");

  if (state.authenticated) {
    badge.innerHTML = `<span class="dot online"></span>管理员: ${escapeHtml(state.username)}`;
    badge.className = "pill ok";
    headerLoginBtn.classList.add("hidden");
    whoEl.textContent = state.username;
    passBtn.hidden = false;
    menuAuthBtn.textContent = "退出";
    menuAuthBtn.classList.add("danger");
    notice.classList.add("hidden");
  } else {
    badge.textContent = state.adminConfigured ? "访客只读" : "未设管理员密码";
    badge.className = "pill";
    headerLoginBtn.classList.remove("hidden");
    whoEl.textContent = "访客只读";
    passBtn.hidden = true;
    menuAuthBtn.textContent = "管理员登录";
    menuAuthBtn.classList.remove("danger");
    notice.classList.remove("hidden");
  }
}

async function handleLoginSubmit(evt) {
  evt.preventDefault();
  const errEl = $("login-error");
  errEl.classList.add("hidden");

  const username = $("login-username").value.trim() || "admin";
  const password = $("login-password").value;

  try {
    const resp = await fetch("/api/v1/auth/login", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username, password }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      errEl.textContent = data.error || `登录失败 (HTTP ${resp.status})`;
      errEl.classList.remove("hidden");
      return;
    }
    $("login-password").value = "";
    closeModal("modal-login");
    await refreshHealthAndAuth();
    loadIngestJobs();
    showToast("管理员登录成功，已启用写操作与目录扫描权限");
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  }
}

async function handlePasswordChangeSubmit(evt) {
  evt.preventDefault();
  const errEl = $("pass-error");
  errEl.classList.add("hidden");

  const current_password = $("pass-current").value;
  const new_password = $("pass-new").value;
  const confirm_password = $("pass-confirm").value;

  if (new_password.length < 8) {
    errEl.textContent = "新密码长度不得少于 8 个字符";
    errEl.classList.remove("hidden");
    return;
  }
  if (new_password !== confirm_password) {
    errEl.textContent = "两次输入的新密码不一致";
    errEl.classList.remove("hidden");
    return;
  }

  try {
    const resp = await fetch("/api/v1/auth/change-password", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ current_password, new_password }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      errEl.textContent = data.error || `修改密码失败 (HTTP ${resp.status})`;
      errEl.classList.remove("hidden");
      return;
    }
    $("pass-current").value = "";
    $("pass-new").value = "";
    $("pass-confirm").value = "";
    closeModal("modal-password");
    showToast("管理员密码已更新并重新签发安全会话");
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  }
}

async function handleLogout() {
  await fetch("/api/v1/auth/logout", { method: "POST" });
  await refreshHealthAndAuth();
  showToast("已安全退出管理员会话");
}

// ---------------- 全中文日期时间选择器 (UTC) ----------------

const dtPicker = {
  viewYear: 2026,
  viewMonth: 10, // 左侧面板月份 (0-based, 右侧自动为下一月)
  startDate: null, // { y, m0, d } | null
  endDate: null, // { y, m0, d } | null
  hoverDate: null, // { y, m0, d } | null
  picking: "start", // "start" | "end"
  startHour: 0,
  startMinute: 0,
  endHour: 23,
  endMinute: 59,
  backupStart: "",
  backupEnd: "",
};

function pad2(n) {
  return String(n).padStart(2, "0");
}

function formatZhPickerValue(y, m0, d, hh, mm) {
  return `${y}-${pad2(m0 + 1)}-${pad2(d)} ${pad2(hh)}:${pad2(mm)}`;
}

function dayKey(part) {
  if (!part) return 0;
  return part.y * 10000 + (part.m0 + 1) * 100 + part.d;
}

function shiftYearMonth(y, m0, deltaMonths) {
  const total = y * 12 + m0 + deltaMonths;
  const ny = Math.floor(total / 12);
  const nm0 = ((total % 12) + 12) % 12;
  return { y: ny, m0: nm0 };
}

function parseFlexibleDateTimeParts(raw, isEnd = false) {
  const s = String(raw || "").trim();
  if (!s) return null;
  const m = s.match(
    /^(\d{4})[-/年](\d{1,2})[-/月](\d{1,2})日?(?:[T\s]+(\d{1,2}):(\d{1,2})(?::(\d{1,2}))?)?Z?$/
  );
  if (!m) {
    throw new Error("日期时间格式应为 YYYY-MM-DD HH:mm（例如 2026-11-29 03:18）");
  }
  const year = Number(m[1]);
  const month = Number(m[2]);
  const day = Number(m[3]);
  const hasTime = m[4] != null;
  const hour = hasTime ? Number(m[4]) : isEnd ? 23 : 0;
  const minute = hasTime ? Number(m[5]) : isEnd ? 59 : 0;
  const second =
    m[6] != null ? Number(m[6]) : isEnd && (!hasTime || (hour === 23 && minute === 59)) ? 59 : 0;

  if (
    month < 1 ||
    month > 12 ||
    day < 1 ||
    day > 31 ||
    hour < 0 ||
    hour > 23 ||
    minute < 0 ||
    minute > 59 ||
    second < 0 ||
    second > 59
  ) {
    throw new Error("日期或时间数值超出合法范围");
  }
  const ts = Date.UTC(year, month - 1, day, hour, minute, second);
  const check = new Date(ts);
  if (
    check.getUTCFullYear() !== year ||
    check.getUTCMonth() !== month - 1 ||
    check.getUTCDate() !== day
  ) {
    throw new Error(`无效的公历日期: ${year}-${pad2(month)}-${pad2(day)}`);
  }
  return { year, month0: month - 1, day, hour, minute, second, isoUtc: check.toISOString() };
}

function initZhDateTimePicker() {
  const sHour = $("dt-start-hour");
  const sMin = $("dt-start-minute");
  const eHour = $("dt-end-hour");
  const eMin = $("dt-end-minute");
  if (!sHour || !sMin || !eHour || !eMin) return;

  const hourOpts = Array.from(
    { length: 24 },
    (_, h) => `<option value="${h}">${pad2(h)}时</option>`
  ).join("");
  const minOpts = Array.from(
    { length: 60 },
    (_, m) => `<option value="${m}">${pad2(m)}分</option>`
  ).join("");

  sHour.innerHTML = hourOpts;
  eHour.innerHTML = hourOpts;
  sMin.innerHTML = minOpts;
  eMin.innerHTML = minOpts;

  const shiftView = (deltaMonths) => {
    const next = shiftYearMonth(dtPicker.viewYear, dtPicker.viewMonth, deltaMonths);
    dtPicker.viewYear = next.y;
    dtPicker.viewMonth = next.m0;
    renderZhDateTimeRangeCalendars();
  };

  $("dt-prev-year").addEventListener("click", (e) => {
    e.stopPropagation();
    shiftView(-12);
  });
  $("dt-next-year").addEventListener("click", (e) => {
    e.stopPropagation();
    shiftView(12);
  });
  $("dt-prev-month").addEventListener("click", (e) => {
    e.stopPropagation();
    shiftView(-1);
  });
  $("dt-next-month").addEventListener("click", (e) => {
    e.stopPropagation();
    shiftView(1);
  });

  const onTimeSelectChange = () => {
    dtPicker.startHour = Number(sHour.value) || 0;
    dtPicker.startMinute = Number(sMin.value) || 0;
    dtPicker.endHour = Number(eHour.value) || 0;
    dtPicker.endMinute = Number(eMin.value) || 0;
    syncRangePickerToInputs();
    updateRangeStatusLabel();
  };
  [sHour, sMin, eHour, eMin].forEach((sel) => sel.addEventListener("change", onTimeSelectChange));

  document.querySelectorAll(".dt-preset-btn").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      applyDateRangePreset(btn.dataset.preset);
    });
  });

  $("dt-btn-clear").addEventListener("click", (e) => {
    e.stopPropagation();
    clearDateRangeInputs();
    closeZhDateTimePicker();
  });

  $("dt-btn-cancel").addEventListener("click", (e) => {
    e.stopPropagation();
    $("f-start").value = dtPicker.backupStart;
    $("f-end").value = dtPicker.backupEnd;
    updateInlineClearVisibility();
    closeZhDateTimePicker();
  });

  $("dt-btn-ok").addEventListener("click", (e) => {
    e.stopPropagation();
    syncRangePickerToInputs();
    closeZhDateTimePicker();
  });

  const inlineClear = $("dt-range-inline-clear");
  if (inlineClear) {
    inlineClear.addEventListener("click", (e) => {
      e.stopPropagation();
      clearDateRangeInputs();
      closeZhDateTimePicker();
    });
  }

  ["f-start", "f-end"].forEach((id) => {
    const inp = $(id);
    if (!inp) return;
    const role = inp.dataset.dtRole || "start";
    inp.addEventListener("focus", () => openZhDateTimePicker(role));
    inp.addEventListener("click", (e) => {
      e.stopPropagation();
      openZhDateTimePicker(role);
    });
    inp.addEventListener("input", () => {
      updateInlineClearVisibility();
      syncInputsIntoOpenRangePicker();
    });
  });

  const triggerBtn = $("dt-range-trigger");
  if (triggerBtn) {
    triggerBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      const pop = $("zh-dt-popover");
      if (pop && !pop.hidden) {
        closeZhDateTimePicker();
      } else {
        openZhDateTimePicker("start");
      }
    });
  }

  const calWrap = document.querySelector(".dt-calendars");
  if (calWrap) {
    calWrap.addEventListener("mouseleave", () => {
      if (dtPicker.picking === "end" && dtPicker.hoverDate) {
        dtPicker.hoverDate = null;
        updateRangeHighlightClasses();
      }
    });
  }

  if (!$("f-start")?.value.trim() && !$("f-end")?.value.trim()) {
    applyDateRangePreset("7d");
  } else {
    updateInlineClearVisibility();
  }
}

function updateInlineClearVisibility() {
  const clearBtn = $("dt-range-inline-clear");
  if (!clearBtn) return;
  const hasVal = Boolean($("f-start")?.value.trim() || $("f-end")?.value.trim());
  clearBtn.classList.toggle("hidden", !hasVal);
}

function clearDateRangeInputs() {
  $("f-start").value = "";
  $("f-end").value = "";
  dtPicker.startDate = null;
  dtPicker.endDate = null;
  dtPicker.hoverDate = null;
  dtPicker.picking = "start";
  updateInlineClearVisibility();
}

function applyDateRangePreset(presetKey) {
  const now = new Date();
  const endUtc = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate()));
  let startUtc = new Date(endUtc.getTime());

  switch (presetKey) {
    case "today":
      break;
    case "7d":
      startUtc.setUTCDate(startUtc.getUTCDate() - 6);
      break;
    case "30d":
      startUtc.setUTCDate(startUtc.getUTCDate() - 29);
      break;
    case "90d":
      startUtc.setUTCDate(startUtc.getUTCDate() - 89);
      break;
    case "180d":
      startUtc.setUTCDate(startUtc.getUTCDate() - 182);
      break;
    case "1y":
      startUtc.setUTCDate(startUtc.getUTCDate() - 364);
      break;
    case "ytd":
      startUtc = new Date(Date.UTC(now.getUTCFullYear(), 0, 1));
      break;
    default:
      break;
  }

  dtPicker.startDate = {
    y: startUtc.getUTCFullYear(),
    m0: startUtc.getUTCMonth(),
    d: startUtc.getUTCDate(),
  };
  dtPicker.endDate = {
    y: endUtc.getUTCFullYear(),
    m0: endUtc.getUTCMonth(),
    d: endUtc.getUTCDate(),
  };
  dtPicker.hoverDate = null;
  dtPicker.picking = "start";
  dtPicker.startHour = 0;
  dtPicker.startMinute = 0;
  dtPicker.endHour = 23;
  dtPicker.endMinute = 59;

  $("dt-start-hour").value = "0";
  $("dt-start-minute").value = "0";
  $("dt-end-hour").value = "23";
  $("dt-end-minute").value = "59";

  const leftMonth = shiftYearMonth(dtPicker.endDate.y, dtPicker.endDate.m0, -1);
  dtPicker.viewYear = leftMonth.y;
  dtPicker.viewMonth = leftMonth.m0;

  syncRangePickerToInputs();
  renderZhDateTimeRangeCalendars();
}

function syncInputsIntoOpenRangePicker() {
  const pop = $("zh-dt-popover");
  if (!pop || pop.hidden) return;
  let sParsed = null;
  let eParsed = null;
  try {
    sParsed = parseFlexibleDateTimeParts($("f-start").value, false);
  } catch {
    sParsed = null;
  }
  try {
    eParsed = parseFlexibleDateTimeParts($("f-end").value, true);
  } catch {
    eParsed = null;
  }
  if (sParsed) {
    dtPicker.startDate = { y: sParsed.year, m0: sParsed.month0, d: sParsed.day };
    dtPicker.startHour = sParsed.hour;
    dtPicker.startMinute = sParsed.minute;
    $("dt-start-hour").value = String(dtPicker.startHour);
    $("dt-start-minute").value = String(dtPicker.startMinute);
  } else if (!$("f-start").value.trim()) {
    dtPicker.startDate = null;
  }
  if (eParsed) {
    dtPicker.endDate = { y: eParsed.year, m0: eParsed.month0, d: eParsed.day };
    dtPicker.endHour = eParsed.hour;
    dtPicker.endMinute = eParsed.minute;
    $("dt-end-hour").value = String(dtPicker.endHour);
    $("dt-end-minute").value = String(dtPicker.endMinute);
  } else if (!$("f-end").value.trim()) {
    dtPicker.endDate = null;
  }
  updateRangeHighlightClasses();
  updateRangeStatusLabel();
}

function openZhDateTimePicker(focusRole = "start") {
  const bar = $("dt-range-bar");
  const pop = $("zh-dt-popover");
  if (!bar || !pop) return;

  const wasHidden = pop.hidden;
  if (wasHidden) {
    dtPicker.backupStart = $("f-start").value;
    dtPicker.backupEnd = $("f-end").value;

    let sParsed = null;
    let eParsed = null;
    try {
      sParsed = parseFlexibleDateTimeParts($("f-start").value, false);
    } catch {
      sParsed = null;
    }
    try {
      eParsed = parseFlexibleDateTimeParts($("f-end").value, true);
    } catch {
      eParsed = null;
    }

    if (sParsed) {
      dtPicker.startDate = { y: sParsed.year, m0: sParsed.month0, d: sParsed.day };
      dtPicker.startHour = sParsed.hour;
      dtPicker.startMinute = sParsed.minute;
    } else {
      dtPicker.startDate = null;
      dtPicker.startHour = 0;
      dtPicker.startMinute = 0;
    }

    if (eParsed) {
      dtPicker.endDate = { y: eParsed.year, m0: eParsed.month0, d: eParsed.day };
      dtPicker.endHour = eParsed.hour;
      dtPicker.endMinute = eParsed.minute;
    } else {
      dtPicker.endDate = null;
      dtPicker.endHour = 23;
      dtPicker.endMinute = 59;
    }

    const now = new Date();
    const curY = now.getUTCFullYear();
    const curM0 = now.getUTCMonth();

    if (dtPicker.startDate) {
      const sameAsCur = dtPicker.startDate.y === curY && dtPicker.startDate.m0 === curM0;
      const singleMonth =
        !dtPicker.endDate ||
        (dtPicker.endDate.y === dtPicker.startDate.y &&
          dtPicker.endDate.m0 === dtPicker.startDate.m0);
      if (sameAsCur && singleMonth) {
        const prev = shiftYearMonth(curY, curM0, -1);
        dtPicker.viewYear = prev.y;
        dtPicker.viewMonth = prev.m0;
      } else {
        dtPicker.viewYear = dtPicker.startDate.y;
        dtPicker.viewMonth = dtPicker.startDate.m0;
      }
    } else {
      const prev = shiftYearMonth(curY, curM0, -1);
      dtPicker.viewYear = prev.y;
      dtPicker.viewMonth = prev.m0;
    }
  }

  dtPicker.hoverDate = null;
  dtPicker.picking =
    focusRole === "end" && dtPicker.startDate && !dtPicker.endDate ? "end" : "start";

  $("dt-start-hour").value = String(dtPicker.startHour);
  $("dt-start-minute").value = String(dtPicker.startMinute);
  $("dt-end-hour").value = String(dtPicker.endHour);
  $("dt-end-minute").value = String(dtPicker.endMinute);

  renderZhDateTimeRangeCalendars();

  bar.classList.add("active");
  pop.hidden = false;

  const rect = bar.getBoundingClientRect();
  const popW = pop.offsetWidth || 588;
  const popH = pop.offsetHeight || 342;
  let left = rect.left;
  if (left + popW > window.innerWidth - 8) {
    left = Math.max(8, window.innerWidth - popW - 8);
  }
  let top = rect.bottom + 4;
  if (top + popH > window.innerHeight - 8) {
    top = Math.max(8, rect.top - popH - 4);
  }
  pop.style.left = `${left}px`;
  pop.style.top = `${top}px`;
}

function closeZhDateTimePicker() {
  const pop = $("zh-dt-popover");
  if (pop) pop.hidden = true;
  const bar = $("dt-range-bar");
  if (bar) bar.classList.remove("active");
  dtPicker.hoverDate = null;
  dtPicker.picking = "start";
}

function syncRangePickerToInputs() {
  if (dtPicker.startDate) {
    $("f-start").value = formatZhPickerValue(
      dtPicker.startDate.y,
      dtPicker.startDate.m0,
      dtPicker.startDate.d,
      dtPicker.startHour,
      dtPicker.startMinute
    );
  }
  if (dtPicker.endDate) {
    $("f-end").value = formatZhPickerValue(
      dtPicker.endDate.y,
      dtPicker.endDate.m0,
      dtPicker.endDate.d,
      dtPicker.endHour,
      dtPicker.endMinute
    );
  }
  updateInlineClearVisibility();
}

function updateRangeStatusLabel() {
  const el = $("dt-range-status");
  if (!el) return;
  if (dtPicker.startDate && dtPicker.endDate) {
    const s = formatZhPickerValue(
      dtPicker.startDate.y,
      dtPicker.startDate.m0,
      dtPicker.startDate.d,
      dtPicker.startHour,
      dtPicker.startMinute
    );
    const e = formatZhPickerValue(
      dtPicker.endDate.y,
      dtPicker.endDate.m0,
      dtPicker.endDate.d,
      dtPicker.endHour,
      dtPicker.endMinute
    );
    el.textContent = `${s} 至 ${e}`;
  } else if (dtPicker.startDate && dtPicker.picking === "end") {
    const s = `${dtPicker.startDate.y}-${pad2(dtPicker.startDate.m0 + 1)}-${pad2(dtPicker.startDate.d)}`;
    el.textContent = `已选起点 ${s}，请点击结束日期`;
  } else {
    el.textContent = "请依次点击开始日期与结束日期";
  }
}

function renderSingleMonthGrid(gridEl, titleEl, year, month0) {
  titleEl.textContent = `${year}年 ${month0 + 1}月`;
  const firstDow = new Date(Date.UTC(year, month0, 1)).getUTCDay();
  const daysInMonth = new Date(Date.UTC(year, month0 + 1, 0)).getUTCDate();
  const prevMonthDays = new Date(Date.UTC(year, month0, 0)).getUTCDate();

  const now = new Date();
  const todayKey = dayKey({
    y: now.getUTCFullYear(),
    m0: now.getUTCMonth(),
    d: now.getUTCDate(),
  });

  const cells = [];
  for (let i = 0; i < 42; i += 1) {
    let y = year;
    let m0 = month0;
    let d = 0;
    let outside = false;

    if (i < firstDow) {
      outside = true;
      d = prevMonthDays - firstDow + 1 + i;
      const prev = shiftYearMonth(year, month0, -1);
      y = prev.y;
      m0 = prev.m0;
    } else if (i >= firstDow + daysInMonth) {
      outside = true;
      d = i - firstDow - daysInMonth + 1;
      const next = shiftYearMonth(year, month0, 1);
      y = next.y;
      m0 = next.m0;
    } else {
      d = i - firstDow + 1;
    }

    const k = dayKey({ y, m0, d });
    const isToday = !outside && k === todayKey;
    const cls = ["dt-day", outside ? "outside" : "", isToday ? "today" : ""]
      .filter(Boolean)
      .join(" ");

    cells.push(
      `<button type="button" class="${cls}" data-y="${y}" data-m="${m0}" data-d="${d}" data-key="${k}" data-outside="${outside ? "1" : "0"}">${d}</button>`
    );
  }

  gridEl.innerHTML = cells.join("");

  gridEl.querySelectorAll(".dt-day").forEach((btn) => {
    btn.addEventListener("mouseenter", () => {
      if (dtPicker.picking !== "end" || !dtPicker.startDate) return;
      dtPicker.hoverDate = {
        y: Number(btn.dataset.y),
        m0: Number(btn.dataset.m),
        d: Number(btn.dataset.d),
      };
      updateRangeHighlightClasses();
    });

    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const clicked = {
        y: Number(btn.dataset.y),
        m0: Number(btn.dataset.m),
        d: Number(btn.dataset.d),
      };
      handleRangeDayClick(clicked);
    });
  });
}

function handleRangeDayClick(clicked) {
  if (dtPicker.picking === "start" || !dtPicker.startDate) {
    dtPicker.startDate = clicked;
    dtPicker.endDate = null;
    dtPicker.hoverDate = null;
    dtPicker.picking = "end";
    $("f-start").value = formatZhPickerValue(
      clicked.y,
      clicked.m0,
      clicked.d,
      dtPicker.startHour,
      dtPicker.startMinute
    );
    $("f-end").value = "";
    updateInlineClearVisibility();
  } else {
    const aKey = dayKey(dtPicker.startDate);
    const bKey = dayKey(clicked);
    if (bKey < aKey) {
      dtPicker.endDate = dtPicker.startDate;
      dtPicker.startDate = clicked;
    } else {
      dtPicker.endDate = clicked;
    }
    if (
      dayKey(dtPicker.startDate) === dayKey(dtPicker.endDate) &&
      dtPicker.startHour * 60 + dtPicker.startMinute >
        dtPicker.endHour * 60 + dtPicker.endMinute
    ) {
      dtPicker.endHour = 23;
      dtPicker.endMinute = 59;
      $("dt-end-hour").value = "23";
      $("dt-end-minute").value = "59";
    }
    dtPicker.hoverDate = null;
    dtPicker.picking = "start";
    syncRangePickerToInputs();
  }
  updateRangeHighlightClasses();
  updateRangeStatusLabel();
}

function updateRangeHighlightClasses() {
  const sPart = dtPicker.startDate;
  const rawEnd =
    dtPicker.picking === "end" && dtPicker.hoverDate ? dtPicker.hoverDate : dtPicker.endDate;

  let loKey = sPart ? dayKey(sPart) : 0;
  let hiKey = rawEnd ? dayKey(rawEnd) : loKey;
  if (loKey && hiKey && hiKey < loKey) {
    const tmp = loKey;
    loKey = hiKey;
    hiKey = tmp;
  }

  ["dt-days-left", "dt-days-right"].forEach((gridId) => {
    const grid = $(gridId);
    if (!grid) return;
    grid.querySelectorAll(".dt-day").forEach((btn) => {
      const outside = btn.dataset.outside === "1";
      const k = Number(btn.dataset.key);
      const isStart = !outside && loKey > 0 && k === loKey;
      const isEnd = !outside && hiKey > 0 && rawEnd != null && k === hiKey;
      const inRange = !outside && loKey > 0 && hiKey > loKey && k > loKey && k < hiKey;

      btn.classList.toggle("is-start", isStart);
      btn.classList.toggle("is-end", isEnd);
      btn.classList.toggle("in-range", inRange);
    });
  });
}

function renderZhDateTimeRangeCalendars() {
  const right = shiftYearMonth(dtPicker.viewYear, dtPicker.viewMonth, 1);
  renderSingleMonthGrid(
    $("dt-days-left"),
    $("dt-month-title-left"),
    dtPicker.viewYear,
    dtPicker.viewMonth
  );
  renderSingleMonthGrid(
    $("dt-days-right"),
    $("dt-month-title-right"),
    right.y,
    right.m0
  );
  updateRangeHighlightClasses();
  updateRangeStatusLabel();
}

// ---------------- 行政区划联想与时空检索联动 ----------------

const regionSuggest = {
  mode: "suggest", // "suggest" | "history"
  items: [],
  activeIndex: -1,
  seq: 0,
  timer: null,
};

function loadAoiSearchHistory() {
  try {
    const raw = localStorage.getItem(AOI_HISTORY_STORAGE_KEY);
    if (!raw) return [];
    const arr = JSON.parse(raw);
    return Array.isArray(arr)
      ? arr.filter((x) => x && x.key && x.kind).slice(0, MAX_AOI_HISTORY)
      : [];
  } catch {
    return [];
  }
}

function saveAoiSearchHistory(list) {
  try {
    localStorage.setItem(
      AOI_HISTORY_STORAGE_KEY,
      JSON.stringify(list.slice(0, MAX_AOI_HISTORY))
    );
  } catch {
    // 忽略隐私模式配额限制
  }
}

function pushAoiSearchHistoryEntry(entry) {
  const list = loadAoiSearchHistory().filter((item) => item.key !== entry.key);
  list.unshift({ ...entry, ts: Date.now() });
  saveAoiSearchHistory(list);
}

function recordRegionSearchHistory(summaryItem) {
  if (!summaryItem || summaryItem.id == null) return;
  pushAoiSearchHistoryEntry({
    kind: "region",
    key: `region:${summaryItem.id}`,
    id: summaryItem.id,
    region_id: summaryItem.region_id || "",
    name: summaryItem.name,
    display_name: summaryItem.display_name || summaryItem.name,
    level_label: summaryItem.level_label || "区划",
    adcode: summaryItem.adcode || null,
    parent_label: summaryItem.parent_label || null,
    bbox: summaryItem.bbox,
    center: summaryItem.center || [0, 0],
    has_boundary: Boolean(summaryItem.has_boundary),
    revision: summaryItem.revision || "",
    label: formatRegionInputLabel(summaryItem),
  });
}

function recordBboxSearchHistory(bbox) {
  if (!Array.isArray(bbox) || bbox.length !== 4) return;
  const formatted = bbox.map((v) => Number(v).toFixed(4)).join(",");
  pushAoiSearchHistoryEntry({
    kind: "bbox",
    key: `bbox:${formatted}`,
    bbox: bbox.map(Number),
    label: formatted,
  });
}

function removeAoiSearchHistoryKey(targetKey) {
  const next = loadAoiSearchHistory().filter((item) => item.key !== targetKey);
  saveAoiSearchHistory(next);
}

function clearAllAoiSearchHistory() {
  try {
    localStorage.removeItem(AOI_HISTORY_STORAGE_KEY);
  } catch {
    // ignore
  }
}

function isCoordinateBboxText(raw) {
  const s = String(raw || "").trim();
  if (!s) return false;
  return s.includes(",") || s.includes("，");
}

function parseBboxCoordinates(raw) {
  const normalized = String(raw || "")
    .trim()
    .replaceAll("，", ",");
  if (!normalized) return null;
  const parts = normalized.split(",").map((s) => Number(s.trim()));
  if (parts.length !== 4 || parts.some((n) => Number.isNaN(n))) {
    throw new Error("经纬度范围须填写 4 个逗号分隔数字（西,南,东,北），或直接输入行政区划名称");
  }
  const [w, s, e, n] = parts;
  if (w < -180 || e > 180 || s < -90 || n > 90 || w > e || s > n) {
    throw new Error("经纬度数值超出合法范围（西≤东 ∈ [-180,180]，南≤北 ∈ [-90,90]）");
  }
  return parts;
}

function formatRegionInputLabel(region) {
  const base = region.display_name || region.name;
  return region.adcode ? `${base} (${region.adcode})` : base;
}

function updateAoiInputVisualState() {
  const inp = $("f-bbox");
  const wrap = $("aoi-input-wrap");
  const clearBtn = $("aoi-inline-clear");
  if (!inp) return;
  const val = inp.value.trim();
  if (clearBtn) {
    clearBtn.classList.toggle("hidden", !val);
  }
  if (wrap) {
    const locked = Boolean(state.selectedRegion && val === state.selectedRegion.inputLabel);
    wrap.classList.toggle("region-locked", locked);
  }
}

function clearAoiInputAndMap({ triggerSearch = true } = {}) {
  state.selectedRegion = null;
  closeRegionSuggestPopover();
  const inp = $("f-bbox");
  if (inp) inp.value = "";
  updateAoiInputVisualState();
  renderAoiBoxOnMap(null);
  if (triggerSearch) runSearch();
}

function closeRegionSuggestPopover() {
  if (regionSuggest.timer) {
    clearTimeout(regionSuggest.timer);
    regionSuggest.timer = null;
  }
  regionSuggest.items = [];
  regionSuggest.activeIndex = -1;
  const pop = $("region-suggest-popover");
  if (pop) pop.hidden = true;
}

function initAdminRegionAutocomplete() {
  const inp = $("f-bbox");
  const clearBtn = $("aoi-inline-clear");
  if (!inp) return;

  if (clearBtn) {
    clearBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      clearAoiInputAndMap({ triggerSearch: true });
    });
  }

  inp.addEventListener("input", () => {
    const val = inp.value.trim();
    if (state.selectedRegion && val !== state.selectedRegion.inputLabel) {
      state.selectedRegion = null;
    }
    updateAoiInputVisualState();

    if (!val) {
      if (regionSuggest.timer) clearTimeout(regionSuggest.timer);
      renderAoiSearchHistoryPopover();
      return;
    }
    if (isCoordinateBboxText(val)) {
      closeRegionSuggestPopover();
      return;
    }

    if (regionSuggest.timer) clearTimeout(regionSuggest.timer);
    regionSuggest.timer = setTimeout(() => {
      queryRegionSuggestions(val);
    }, 160);
  });

  const openHistoryOrSuggestOnFocus = () => {
    const val = inp.value.trim();
    const isCommittedRegion = Boolean(
      state.selectedRegion && val === state.selectedRegion.inputLabel
    );
    if (!val || isCommittedRegion || isCoordinateBboxText(val)) {
      renderAoiSearchHistoryPopover();
    } else {
      queryRegionSuggestions(val);
    }
  };

  inp.addEventListener("focus", openHistoryOrSuggestOnFocus);
  inp.addEventListener("click", (e) => {
    e.stopPropagation();
    const pop = $("region-suggest-popover");
    if (pop && pop.hidden) {
      openHistoryOrSuggestOnFocus();
    }
  });

  inp.addEventListener("keydown", (e) => {
    const pop = $("region-suggest-popover");
    const open = pop && !pop.hidden && regionSuggest.items.length > 0;
    if (e.key === "ArrowDown" && open) {
      e.preventDefault();
      regionSuggest.activeIndex =
        (regionSuggest.activeIndex + 1) % regionSuggest.items.length;
      updateRegionSuggestActiveRow();
    } else if (e.key === "ArrowUp" && open) {
      e.preventDefault();
      regionSuggest.activeIndex =
        (regionSuggest.activeIndex - 1 + regionSuggest.items.length) %
        regionSuggest.items.length;
      updateRegionSuggestActiveRow();
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (open && regionSuggest.activeIndex >= 0) {
        const picked = regionSuggest.items[regionSuggest.activeIndex];
        if (picked) {
          if (regionSuggest.mode === "history") {
            applyAoiHistoryItem(picked);
          } else {
            selectAdminRegionAndSearch(picked);
          }
        }
      } else {
        closeRegionSuggestPopover();
        runSearch();
      }
    } else if (e.key === "Escape" && pop && !pop.hidden) {
      e.stopPropagation();
      closeRegionSuggestPopover();
    }
  });

  updateAoiInputVisualState();
}

function renderAoiSearchHistoryPopover() {
  const pop = $("region-suggest-popover");
  if (!pop) return;
  regionSuggest.seq += 1;
  regionSuggest.mode = "history";

  const history = loadAoiSearchHistory();
  regionSuggest.items = history;
  regionSuggest.activeIndex = history.length > 0 ? 0 : -1;

  if (!history.length) {
    pop.innerHTML =
      `<div class="region-suggest-head"><span>历史空间搜索</span></div>` +
      `<div class="region-suggest-empty">暂无历史记录（搜索行政区划或框选区域后自动保存）</div>`;
    pop.hidden = false;
    return;
  }

  const rowsHtml = history
    .map((entry, idx) => {
      if (entry.kind === "bbox") {
        return `
          <button type="button" class="region-suggest-item${idx === 0 ? " active" : ""}" data-idx="${idx}">
            <div class="region-suggest-main">
              <span class="region-suggest-name">${escapeHtml(entry.label)}</span>
              <span class="region-suggest-sub">经纬度框选范围</span>
            </div>
            <div class="region-suggest-meta">
              <span class="region-level-tag">坐标框</span>
              <span class="region-history-del" data-del-key="${escapeHtml(entry.key)}" title="移除此条历史">×</span>
            </div>
          </button>
        `;
      }
      const sub = entry.parent_label
        ? entry.parent_label
        : Array.isArray(entry.center) && entry.center.length === 2
          ? `${Number(entry.center[0]).toFixed(2)}°E, ${Number(entry.center[1]).toFixed(2)}°N`
          : "行政区划";
      const codeHtml = entry.adcode
        ? `<span class="region-code">${escapeHtml(entry.adcode)}</span>`
        : "";
      return `
        <button type="button" class="region-suggest-item${idx === 0 ? " active" : ""}" data-idx="${idx}">
          <div class="region-suggest-main">
            <span class="region-suggest-name">${escapeHtml(entry.name)}</span>
            <span class="region-suggest-sub">${escapeHtml(sub)}</span>
          </div>
          <div class="region-suggest-meta">
            ${codeHtml}
            <span class="region-level-tag">${escapeHtml(entry.level_label || "区划")}</span>
            <span class="region-history-del" data-del-key="${escapeHtml(entry.key)}" title="移除此条历史">×</span>
          </div>
        </button>
      `;
    })
    .join("");

  pop.innerHTML =
    `<div class="region-suggest-head">` +
    `<span>历史空间搜索</span>` +
    `<button type="button" class="region-history-clear-all" id="btn-clear-aoi-history">清空历史</button>` +
    `</div>` +
    rowsHtml;

  const clearAllBtn = $("btn-clear-aoi-history");
  if (clearAllBtn) {
    clearAllBtn.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      clearAllAoiSearchHistory();
      renderAoiSearchHistoryPopover();
    });
  }

  pop.querySelectorAll(".region-history-del").forEach((delEl) => {
    delEl.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      removeAoiSearchHistoryKey(delEl.dataset.delKey);
      renderAoiSearchHistoryPopover();
    });
  });

  pop.querySelectorAll(".region-suggest-item").forEach((btn) => {
    btn.addEventListener("mousedown", (e) => {
      if (e.target.closest(".region-history-del")) return;
      e.preventDefault();
      e.stopPropagation();
      const idx = Number(btn.dataset.idx);
      const picked = regionSuggest.items[idx];
      if (picked) applyAoiHistoryItem(picked);
    });
  });

  pop.hidden = false;
}

async function applyAoiHistoryItem(entry) {
  closeRegionSuggestPopover();
  if (entry.kind === "bbox" && Array.isArray(entry.bbox) && entry.bbox.length === 4) {
    state.selectedRegion = null;
    $("f-bbox").value = entry.label;
    updateAoiInputVisualState();
    renderAoiBoxOnMap(entry.bbox, { fitView: true });
    await runSearch();
    return;
  }
  await selectAdminRegionAndSearch(entry);
}

async function queryRegionSuggestions(keyword) {
  const pop = $("region-suggest-popover");
  if (!pop) return;
  const reqSeq = ++regionSuggest.seq;
  regionSuggest.mode = "suggest";

  try {
    const resp = await fetch(
      `/api/v1/admin/regions/search?q=${encodeURIComponent(keyword)}&limit=12`
    );
    if (reqSeq !== regionSuggest.seq) return;
    if (!resp.ok) {
      closeRegionSuggestPopover();
      return;
    }
    const data = await resp.json();
    if (reqSeq !== regionSuggest.seq) return;
    if (!data.available) {
      pop.innerHTML = `<div class="region-suggest-empty">未连接行政区划库，可直接输入 西,南,东,北 经纬度</div>`;
      regionSuggest.items = [];
      regionSuggest.activeIndex = -1;
      pop.hidden = false;
      return;
    }
    const list = Array.isArray(data.regions) ? data.regions : [];
    regionSuggest.items = list;
    regionSuggest.activeIndex = list.length > 0 ? 0 : -1;

    if (!list.length) {
      pop.innerHTML = `<div class="region-suggest-empty">未找到匹配的行政区划“${escapeHtml(keyword)}”</div>`;
      pop.hidden = false;
      return;
    }

    pop.innerHTML = list
      .map((r, idx) => {
        const sub = r.parent_label
          ? r.parent_label
          : `${r.center[0].toFixed(2)}°E, ${r.center[1].toFixed(2)}°N`;
        const codeHtml = r.adcode
          ? `<span class="region-code">${escapeHtml(r.adcode)}</span>`
          : "";
        return `
          <button type="button" class="region-suggest-item${idx === 0 ? " active" : ""}" data-idx="${idx}">
            <div class="region-suggest-main">
              <span class="region-suggest-name">${escapeHtml(r.name)}</span>
              <span class="region-suggest-sub">${escapeHtml(sub)}</span>
            </div>
            <div class="region-suggest-meta">
              ${codeHtml}
              <span class="region-level-tag">${escapeHtml(r.level_label)}</span>
            </div>
          </button>
        `;
      })
      .join("");

    pop.querySelectorAll(".region-suggest-item").forEach((btn) => {
      btn.addEventListener("mousedown", (e) => {
        e.preventDefault();
        e.stopPropagation();
        const idx = Number(btn.dataset.idx);
        const picked = regionSuggest.items[idx];
        if (picked) selectAdminRegionAndSearch(picked);
      });
    });

    pop.hidden = false;
  } catch {
    if (reqSeq === regionSuggest.seq) {
      closeRegionSuggestPopover();
    }
  }
}

function updateRegionSuggestActiveRow() {
  const pop = $("region-suggest-popover");
  if (!pop) return;
  pop.querySelectorAll(".region-suggest-item").forEach((btn, idx) => {
    const active = idx === regionSuggest.activeIndex;
    btn.classList.toggle("active", active);
    if (active) btn.scrollIntoView({ block: "nearest" });
  });
}

async function resolveAdminRegionSelection(summaryItem, { fitView = true } = {}) {
  const inputLabel = formatRegionInputLabel(summaryItem);
  let geometry = null;
  let bbox = summaryItem.bbox;
  let areaKm2 = null;

  if (summaryItem.has_boundary) {
    try {
      const revParam = summaryItem.revision
        ? `?revision=${encodeURIComponent(summaryItem.revision)}`
        : "";
      const bResp = await fetch(
        `/api/v1/admin/regions/${summaryItem.id}/boundary${revParam}`
      );
      if (bResp.ok) {
        const bData = await bResp.json();
        geometry = bData.geometry || null;
        if (Array.isArray(bData.bbox) && bData.bbox.length === 4) {
          bbox = bData.bbox;
        }
        areaKm2 = bData.area_km2 ?? null;
      }
    } catch {
      geometry = null;
    }
  }

  state.selectedRegion = {
    id: summaryItem.id,
    name: summaryItem.name,
    display_name: summaryItem.display_name || summaryItem.name,
    level_label: summaryItem.level_label,
    adcode: summaryItem.adcode || null,
    bbox,
    geometry,
    area_km2: areaKm2,
    inputLabel,
  };

  $("f-bbox").value = inputLabel;
  updateAoiInputVisualState();
  recordRegionSearchHistory(summaryItem);
  renderAdminRegionOnMap(geometry, bbox, { fitView });
}

async function selectAdminRegionAndSearch(summaryItem) {
  closeRegionSuggestPopover();
  $("search-summary").textContent = `正在加载 ${summaryItem.name} 行政边界...`;
  await resolveAdminRegionSelection(summaryItem, { fitView: true });
  await runSearch();
}

function clearActiveSceneInspection() {
  state.activeItemId = null;
  state.activeItemHasLocalCog = false;
  state.activeItemHasQuicklook = false;
  state.activeItemBbox = null;
  if (state.layers.highlightVector) {
    state.layers.highlightVector.getSource().clear();
  }
  const card = $("inspector-card");
  if (card) card.classList.add("hidden");
}

function getCurrentMapViewportSpatialScope() {
  if (!state.map) {
    return { bbox: null, intersects: null, onlineEligible: false, label: "" };
  }
  const size = state.map.getSize();
  if (!size || !size[0] || !size[1]) {
    return { bbox: null, intersects: null, onlineEligible: false, label: "" };
  }
  const ext3857 = state.map.getView().calculateExtent(size);
  if (!ext3857 || ext3857.some((v) => !Number.isFinite(v))) {
    return { bbox: null, intersects: null, onlineEligible: false, label: "" };
  }
  const [w0, s0, e0, n0] = ol.proj.transformExtent(ext3857, "EPSG:3857", "EPSG:4326");
  const lonSpan = e0 - w0;
  const s = Math.max(-90, Math.min(90, s0));
  const n = Math.max(-90, Math.min(90, n0));
  if (lonSpan <= 0 || n - s <= 0) {
    return { bbox: null, intersects: null, onlineEligible: false, label: "" };
  }

  // 全景极小缩放级别覆盖近乎全球时直接查全库，避免跨度超过 360°
  if (lonSpan >= 350) {
    return { bbox: null, intersects: null, onlineEligible: false, label: "当前全景范围" };
  }

  const w = Math.max(-180, Math.min(180, w0));
  const e = Math.max(-180, Math.min(180, e0));
  if (e - w <= 0) {
    return { bbox: null, intersects: null, onlineEligible: false, label: "" };
  }

  // 当视野经度跨度在 175°~350° 之间时插入中点，避免 >180° 单边被误判为跨反子午线短弧
  if (e - w >= 175) {
    const mid = 0.5 * (w + e);
    return {
      bbox: null,
      intersects: {
        type: "Polygon",
        coordinates: [
          [
            [w, s],
            [mid, s],
            [e, s],
            [e, n],
            [mid, n],
            [w, n],
            [w, s],
          ],
        ],
      },
      onlineEligible: false,
      label: "当前地图范围",
    };
  }

  return {
    bbox: [w, s, e, n],
    intersects: null,
    onlineEligible: e - w <= 25 && n - s <= 25,
    label: "当前地图范围",
  };
}

async function runSearch() {
  const reqSeq = ++state.searchSeq;
  const summary = $("search-summary");
  summary.textContent = "检索中...";
  closeRegionSuggestPopover();

  if (state.activeMosaicDatasetCode) {
    state.activeMosaicDatasetCode = null;
    state.activeMosaicDatasetName = null;
    $("mosaic-active-banner")?.classList.add("hidden");
  }

  const rawAoi = $("f-bbox").value.trim();
  const payload = { limit: Number($("f-limit").value) || 50 };
  let scopeLabel = "";
  let onlineScopeEligible = true;

  if (!rawAoi) {
    state.selectedRegion = null;
    updateAoiInputVisualState();
    renderAoiBoxOnMap(null);
    const vp = getCurrentMapViewportSpatialScope();
    if (vp.intersects) payload.intersects = vp.intersects;
    else if (vp.bbox) payload.bbox = vp.bbox;
    scopeLabel = vp.label;
    onlineScopeEligible = vp.onlineEligible;
  } else if (state.selectedRegion && rawAoi === state.selectedRegion.inputLabel) {
    if (state.selectedRegion.geometry) {
      payload.intersects = state.selectedRegion.geometry;
    } else if (state.selectedRegion.bbox) {
      payload.bbox = state.selectedRegion.bbox;
    }
    scopeLabel = state.selectedRegion.name;
    const b = state.selectedRegion.bbox;
    if (b) onlineScopeEligible = Math.abs(b[2] - b[0]) <= 25 && Math.abs(b[3] - b[1]) <= 25;
  } else if (isCoordinateBboxText(rawAoi)) {
    state.selectedRegion = null;
    updateAoiInputVisualState();
    try {
      const bbox = parseBboxCoordinates(rawAoi);
      recordBboxSearchHistory(bbox);
      renderAoiBoxOnMap(bbox);
      payload.bbox = bbox;
      onlineScopeEligible = Math.abs(bbox[2] - bbox[0]) <= 25 && Math.abs(bbox[3] - bbox[1]) <= 25;
    } catch (e) {
      showToast(e.message);
      summary.textContent = e.message;
      return;
    }
  } else {
    // 用户直接输入区划名后回车或点击“查询影像”，自动解析最佳匹配行政区划
    try {
      const rResp = await fetch(
        `/api/v1/admin/regions/search?q=${encodeURIComponent(rawAoi)}&limit=1`
      );
      const rData = rResp.ok ? await rResp.json() : null;
      const top = rData?.regions?.[0];
      if (!top) {
        const msg = `未找到匹配的行政区划“${rawAoi}”，也可输入 西,南,东,北 经纬度`;
        showToast(msg);
        summary.textContent = msg;
        return;
      }
      await resolveAdminRegionSelection(top, { fitView: true });
      if (state.selectedRegion.geometry) {
        payload.intersects = state.selectedRegion.geometry;
      } else if (state.selectedRegion.bbox) {
        payload.bbox = state.selectedRegion.bbox;
      }
      scopeLabel = state.selectedRegion.name;
      const b = state.selectedRegion.bbox;
      if (b) onlineScopeEligible = Math.abs(b[2] - b[0]) <= 25 && Math.abs(b[3] - b[1]) <= 25;
    } catch (err) {
      const msg = `查询行政区划失败: ${err}`;
      showToast(msg);
      summary.textContent = msg;
      return;
    }
  }

  try {
    const startParts = parseFlexibleDateTimeParts($("f-start").value, false);
    if (startParts) payload.start_datetime = startParts.isoUtc;
    const endParts = parseFlexibleDateTimeParts($("f-end").value, true);
    if (endParts) payload.end_datetime = endParts.isoUtc;
  } catch (e) {
    showToast(e.message);
    summary.textContent = e.message;
    return;
  }

  const constellation = $("f-constellation").value;
  if (constellation) {
    payload.constellation = constellation;
    payload.constellations = [constellation];
  }

  const sensor = $("f-sensor").value;
  if (sensor) payload.sensor_type = sensor;

  const gsd = $("f-gsd").value.trim();
  if (gsd) payload.max_gsd = Number(gsd);

  const cloud = $("f-cloud").value.trim();
  if (cloud) payload.max_cloud_cover = Number(cloud);

  if ($("f-local-only").checked) {
    payload.availability_status = "LOCAL_ARCHIVE";
  }

  try {
    const resp = await fetch("/api/v1/items/search", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (reqSeq !== state.searchSeq) return;
    const data = await resp.json();
    if (reqSeq !== state.searchSeq) return;
    if (!resp.ok) {
      summary.textContent = data.error || "检索失败";
      return;
    }
    state.searchHits = Array.isArray(data) ? data : [];
    state.matchedHitIds = new Set(state.searchHits.map((h) => h.item.id));
    state.hasActiveSearchFilter = Boolean(
      payload.intersects ||
        payload.bbox ||
        payload.start_datetime ||
        payload.end_datetime ||
        payload.constellation ||
        payload.sensor_type ||
        payload.max_gsd != null ||
        payload.max_cloud_cover != null ||
        payload.availability_status
    );
    state.searchCompleted = true;

    if (
      !state.searchHits.length ||
      (state.activeItemId && !state.matchedHitIds.has(state.activeItemId))
    ) {
      clearActiveSceneInspection();
    }

    const regionSuffix = scopeLabel ? ` · ${scopeLabel}` : "";
    summary.textContent = `命中 ${state.searchHits.length} 景影像${regionSuffix}`;
    renderSearchResults();

    // Plan A：本地库未命中且系统全局允许联网、用户勾选“无结果时联网查”、且空间范围在合理跨度内时自动联网发现
    const canAutoOnline =
      state.searchHits.length === 0 &&
      onlineScopeEligible &&
      Boolean(state.health?.online_search_enabled) &&
      !$("f-local-only").checked &&
      Boolean($("f-auto-online")?.checked) &&
      Boolean(payload.intersects || payload.bbox);

    if (canAutoOnline) {
      const targetName = state.selectedRegion ? `“${state.selectedRegion.name}”` : "当前地图范围";
      summary.textContent = `本地未命中，正在联网检索${targetName}公开卫星...`;
      $("results-list").innerHTML =
        `<div class="empty-hint">本地暂无${escapeHtml(targetName)}缓存，正在联网查询公开卫星目录（Sentinel-2）...</div>`;

      const discResp = await fetch("/api/v1/items/online-discover", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      if (reqSeq !== state.searchSeq) return;
      const discData = await discResp.json().catch(() => ({}));
      if (reqSeq !== state.searchSeq) return;

      if (discResp.ok && Array.isArray(discData.hits)) {
        state.searchHits = discData.hits;
        state.matchedHitIds = new Set(state.searchHits.map((h) => h.item.id));
        if (Number(discData.synced_count) > 0) {
          refreshMvtTiles();
        }
        if (state.searchHits.length > 0) {
          summary.textContent = `联网发现 ${state.searchHits.length} 景影像${regionSuffix}`;
        } else {
          summary.textContent = `本地与公开目录均未命中影像${regionSuffix}`;
        }
        renderSearchResults();
      } else {
        summary.textContent = `命中 0 景影像${regionSuffix}`;
        $("results-list").innerHTML = `<div class="empty-hint">本地未命中，联网检索暂不可用（${escapeHtml(discData.error || `HTTP ${discResp.status}`)}）。</div>`;
      }
    }
  } catch (err) {
    summary.textContent = `检索异常: ${err}`;
  }
}

function renderSearchResults() {
  const wrap = $("results-list");
  if (!state.searchHits.length) {
    wrap.innerHTML = `<div class="empty-hint">当前时空与质量过滤条件下未命中影像。</div>`;
    updateSelectionToolbar();
    applyActiveRasterLayers();
    state.layers.mvtFootprints?.changed();
    return;
  }

  wrap.innerHTML = state.searchHits
    .map((hit) => {
      const it = hit.item;
      const isLocal = it.availability_status === "LOCAL_ARCHIVE";
      const isActive = it.id === state.activeItemId;
      const isChecked = state.selectedIds.has(it.id);
      const acq = (it.acquisition_time || "").replace("T", " ").slice(0, 19);
      const gsdText = it.gsd != null ? `${Number(it.gsd).toFixed(2)}米` : "-";
      const cloudText =
        it.cloud_cover != null
          ? `云量 ${Number(it.cloud_cover).toFixed(1)}%`
          : String(it.sensor_type).toUpperCase() === "SAR"
            ? "雷达无云遮挡"
            : "未记录云量";
      const areaText = it.area_km2 != null ? `${Number(it.area_km2).toFixed(1)} 平方公里` : "";
      const covBadge =
        hit.aoi_coverage_pct != null
          ? `<span class="tag tag-cov">区域覆盖 ${Number(hit.aoi_coverage_pct).toFixed(1)}%</span>`
          : "";
      const fallbackText = `${escapeHtml(labelSensor(it.sensor_type))}<br/>仅范围框`;
      const thumbHtml = it.has_quicklook
        ? `<img src="/api/v1/items/${encodeURIComponent(it.id)}/quicklook.webp" alt="预览缩略图" loading="lazy" data-fallback="${escapeHtml(labelSensor(it.sensor_type))}" />`
        : `<span>${fallbackText}</span>`;

      return `
        <article class="scene-card ${isActive ? "selected" : ""}" data-item-id="${escapeHtml(it.id)}">
          <div class="scene-thumb">${thumbHtml}</div>
          <div class="scene-body">
            <div class="scene-top">
              <span class="scene-title" title="${escapeHtml(it.stac_id)}">${escapeHtml(it.stac_id)}</span>
              <span class="tag ${isLocal ? "tag-archive" : "tag-remote"}" title="${isLocal ? "本地磁盘已存有高清切片原图，支持无级缩放、假彩色分析与组建样本集" : "仅同步了外部卫星目录的拍摄时间与范围框，尚未下载原图到本地"}">${isLocal ? "本地有原图" : "外部目录"}</span>
            </div>
            <div class="scene-metrics">
              <span>${escapeHtml(it.satellite_id)}</span>
              <span>· 分辨率 ${gsdText}</span>
              <span>· ${cloudText}</span>
              ${areaText ? `<span>· ${areaText}</span>` : ""}
            </div>
            <div class="scene-actions">
              <span class="muted-text" style="font-size:11px">${escapeHtml(acq)} ${covBadge}</span>
              <div class="btn-row" onclick="event.stopPropagation()">
                <label class="checkbox-inline" title="勾选加入 AI 训练样本集">
                  <input type="checkbox" class="chk-select-scene" data-id="${escapeHtml(it.id)}" ${isChecked ? "checked" : ""} />
                </label>
                <button type="button" class="btn btn-xs ghost btn-icon btn-view-stac" data-id="${escapeHtml(it.id)}" title="查看元数据" aria-label="查看元数据">${METADATA_SVG_ICON}</button>
              </div>
            </div>
          </div>
        </article>
      `;
    })
    .join("");

  wrap.querySelectorAll(".scene-card").forEach((card) => {
    card.addEventListener("click", () => {
      selectAndInspectScene(card.dataset.itemId, { flyTo: true });
    });
  });

  wrap.querySelectorAll(".chk-select-scene").forEach((chk) => {
    chk.addEventListener("change", (e) => {
      const id = e.target.dataset.id;
      if (e.target.checked) state.selectedIds.add(id);
      else state.selectedIds.delete(id);
      updateSelectionToolbar();
    });
  });

  wrap.querySelectorAll(".btn-view-stac").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const id = btn.dataset.id;
      const resp = await fetch(`/stac/v1/items/${encodeURIComponent(id)}`);
      const stac = await resp.json();
      openJsonModal(`影像标准元数据 — ${stac.id || id}`, stac);
    });
  });

  wrap.querySelectorAll(".scene-thumb img").forEach((img) => {
    img.addEventListener("error", () => {
      const sensorLabel = img.dataset.fallback || "无预览";
      img.parentElement.innerHTML = `<span>${escapeHtml(sensorLabel)}<br/>仅范围框</span>`;
    });
  });

  updateSelectionToolbar();
  applyActiveRasterLayers();
  state.layers.mvtFootprints?.changed();
}

function getCurrentRasterStyleQuery() {
  const bandPreset = $("sel-band-preset").value;
  const bands =
    bandPreset === "custom" ? $("inp-custom-bands").value.trim() : bandPreset.trim();
  const stretch = $("sel-stretch-preset").value.trim();
  const params = new URLSearchParams();
  if (bands) params.set("bands", bands);
  if (stretch) params.set("stretch", stretch);
  const qs = params.toString();
  return qs ? `?${qs}` : "";
}

function applyActiveRasterLayers() {
  const qs = getCurrentRasterStyleQuery();
  const nonDefaultStyle = qs.length > 0;

  if (state.activeMosaicDatasetCode) {
    state.layers.datasetMosaic.setSource(
      new ol.source.XYZ({
        url: `/tiles/dataset/${encodeURIComponent(state.activeMosaicDatasetCode)}/{z}/{x}/{y}.webp${qs}`,
        maxZoom: 20,
      })
    );
  } else {
    state.layers.datasetMosaic.setSource(null);
  }

  if (state.activeItemId && state.activeItemHasLocalCog) {
    state.layers.cogTiles.setSource(
      new ol.source.XYZ({
        url: `/tiles/raster/${encodeURIComponent(state.activeItemId)}/{z}/{x}/{y}.webp${qs}`,
        maxZoom: 20,
      })
    );
  } else {
    state.layers.cogTiles.setSource(null);
  }

  const qlCollection = state.layers.quicklook.getLayers();
  qlCollection.clear();

  if (state.activeMosaicDatasetCode) {
    return;
  }

  const makeQuicklookImageLayer = (itemId, box, opacity = 1.0) => {
    const ext3857 = ol.proj.transformExtent(
      [
        box[0],
        clampLatForMercator(box[1]),
        box[2],
        clampLatForMercator(box[3]),
      ],
      "EPSG:4326",
      "EPSG:3857"
    );
    return new ol.layer.Image({
      opacity,
      source: new ol.source.ImageStatic({
        url: `/api/v1/items/${encodeURIComponent(itemId)}/quicklook.webp`,
        imageExtent: ext3857,
        projection: "EPSG:3857",
      }),
    });
  };

  // 1. 为当前检索结果中的“外部目录”条目自动铺设快视图（按 0.8° 空间格网聚合去重，优先挑选低云量且覆盖完整的景）
  const bestRemoteByCell = new Map();
  for (const hit of state.searchHits) {
    const it = hit.item;
    if (
      !it ||
      it.id === state.activeItemId ||
      it.availability_status !== "REMOTE_CATALOG" ||
      !it.has_quicklook ||
      !it.bbox ||
      it.bbox.length !== 4 ||
      it.bbox[2] - it.bbox[0] > 180
    ) {
      continue;
    }
    const cx = Math.round((0.5 * (Number(it.bbox[0]) + Number(it.bbox[2]))) / 0.8);
    const cy = Math.round((0.5 * (Number(it.bbox[1]) + Number(it.bbox[3]))) / 0.8);
    const cellKey = `${cx}:${cy}`;
    const prev = bestRemoteByCell.get(cellKey);
    const curCloud = it.cloud_cover != null ? Number(it.cloud_cover) : 50.0;
    const prevCloud = prev && prev.cloud_cover != null ? Number(prev.cloud_cover) : 50.0;
    const curScore = curCloud - Math.min(12, Number(it.area_km2 || 0) / 1200);
    const prevScore = prev ? prevCloud - Math.min(12, Number(prev.area_km2 || 0) / 1200) : 9999;
    if (!prev || curScore < prevScore) {
      bestRemoteByCell.set(cellKey, it);
    }
  }

  let bgCount = 0;
  for (const it of bestRemoteByCell.values()) {
    if (bgCount >= 10) break;
    qlCollection.push(makeQuicklookImageLayer(it.id, it.bbox, 0.88));
    bgCount += 1;
  }

  // 2. 当前用户点击选中的影像快视图始终置顶渲染
  const bbox = state.activeItemBbox;
  const crossesAntimeridian = bbox && bbox[2] - bbox[0] > 180;
  const shouldShowActiveQuicklook =
    state.activeItemId &&
    state.activeItemHasQuicklook &&
    bbox &&
    !crossesAntimeridian &&
    !(state.activeItemHasLocalCog && nonDefaultStyle);

  if (shouldShowActiveQuicklook) {
    qlCollection.push(makeQuicklookImageLayer(state.activeItemId, bbox, 1.0));
  }
}

async function activateDatasetMosaic(code) {
  if (state.activeMosaicDatasetCode === code) {
    exitDatasetMosaic();
    return;
  }
  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}/mosaic-info`);
    const info = await resp.json();
    if (!resp.ok) {
      showToast(info.error || "获取数据集镶嵌范围失败");
      return;
    }
    state.activeItemId = null;
    state.activeItemHasLocalCog = false;
    state.activeItemHasQuicklook = false;
    state.activeItemBbox = null;
    state.layers.highlightVector.getSource().clear();
    $("inspector-card").classList.add("hidden");
    document.querySelectorAll(".scene-card").forEach((el) => el.classList.remove("selected"));

    state.activeMosaicDatasetCode = info.code;
    state.activeMosaicDatasetName = info.name;
    $("mosaic-banner-text").textContent = `多景拼接预览中: ${info.name}（共 ${info.itemCount} 景）`;
    $("mosaic-active-banner").classList.remove("hidden");

    applyActiveRasterLayers();
    loadModelDatasets();

    if (info.bbox && info.bbox[2] - info.bbox[0] <= 180) {
      const ext3857 = ol.proj.transformExtent(
        [
          info.bbox[0],
          clampLatForMercator(info.bbox[1]),
          info.bbox[2],
          clampLatForMercator(info.bbox[3]),
        ],
        "EPSG:4326",
        "EPSG:3857"
      );
      state.map.getView().fit(ext3857, {
        padding: [80, 80, 80, 80],
        maxZoom: 14,
        duration: 450,
      });
    }
    showToast(`已开启“${info.name}”多景拼接画面，可在顶部切换色彩模式`);
  } catch (err) {
    showToast(`加载数据集镶嵌失败: ${err}`);
  }
}

function exitDatasetMosaic() {
  state.activeMosaicDatasetCode = null;
  state.activeMosaicDatasetName = null;
  $("mosaic-active-banner").classList.add("hidden");
  applyActiveRasterLayers();
  loadModelDatasets();
}

function updateSelectionToolbar() {
  const count = state.selectedIds.size;
  $("selected-count").textContent = String(count);
  $("btn-open-create-ds").disabled = count === 0;
}

async function selectAndInspectScene(itemId, { flyTo = true } = {}) {
  state.activeItemId = itemId;
  document.querySelectorAll(".scene-card").forEach((el) => {
    el.classList.toggle("selected", el.dataset.itemId === itemId);
  });
  state.layers.mvtFootprints?.changed();

  try {
    const [detailResp, fpResp] = await Promise.all([
      fetch(`/api/v1/items/${encodeURIComponent(itemId)}`),
      fetch(`/api/v1/items/${encodeURIComponent(itemId)}/footprint.geojson`),
    ]);
    if (!detailResp.ok) return;
    const { item, assets, offerings } = await detailResp.json();

    const hlSrc = state.layers.highlightVector.getSource();
    hlSrc.clear();
    if (fpResp.ok) {
      const fc = await fpResp.json();
      const feats = new ol.format.GeoJSON().readFeatures(fc, {
        dataProjection: "EPSG:4326",
        featureProjection: "EPSG:3857",
      });
      hlSrc.addFeatures(feats);
    }

    const bbox = item.bbox;
    const crossesAntimeridian = bbox && bbox[2] - bbox[0] > 180;
    const hasLocalCog = assets.some(
      (a) =>
        (a.storage_backend === "POSIX_SHARED" || a.storage_backend === "S3_INTERNAL") &&
        ["visual_cog", "analytic_cog", "raw_archive"].includes(a.asset_key)
    );
    state.activeItemHasLocalCog = hasLocalCog;
    state.activeItemHasQuicklook = Boolean(item.has_quicklook);
    state.activeItemBbox = bbox || null;
    applyActiveRasterLayers();

    if (flyTo && bbox) {
      if (crossesAntimeridian) {
        state.map.getView().animate({
          center: ol.proj.fromLonLat([180, 0.5 * (bbox[1] + bbox[3])]),
          zoom: 7,
          duration: 450,
        });
      } else {
        const ext3857 = ol.proj.transformExtent(
          [
            bbox[0],
            clampLatForMercator(bbox[1]),
            bbox[2],
            clampLatForMercator(bbox[3]),
          ],
          "EPSG:4326",
          "EPSG:3857"
        );
        state.map.getView().fit(ext3857, {
          padding: [70, 390, 60, 70],
          maxZoom: 14,
          duration: 450,
        });
      }
    }

    renderInspectorDrawer(item, assets, offerings || [], hasLocalCog);
  } catch (err) {
    showToast(`加载影像详情失败: ${err}`);
  }
}

function renderInspectorDrawer(item, assets, offerings, hasLocalCog) {
  const card = $("inspector-card");
  card.classList.remove("hidden");

  const isLocal = item.availability_status === "LOCAL_ARCHIVE";
  const badge = $("insp-status-badge");
  badge.textContent = isLocal ? "本地有原图" : "外部目录（未下载原图）";
  badge.className = `tag ${isLocal ? "tag-archive" : "tag-remote"}`;

  $("insp-title").textContent = item.stac_id;
  $("insp-meta-grid").innerHTML = `
    <div class="insp-kv"><span>卫星系列 / 编号</span><strong>${escapeHtml(labelConstellation(item.constellation))} / ${escapeHtml(item.satellite_id)}</strong></div>
    <div class="insp-kv"><span>拍摄时间</span><strong>${escapeHtml((item.acquisition_time || "").slice(0, 19).replace("T", " "))}</strong></div>
    <div class="insp-kv"><span>空间分辨率 (单像素)</span><strong>${item.gsd != null ? Number(item.gsd).toFixed(2) + " 米" : "-"}</strong></div>
    <div class="insp-kv"><span>覆盖面积</span><strong>${item.area_km2 != null ? Number(item.area_km2).toFixed(2) + " 平方公里" : "-"}</strong></div>
    <div class="insp-kv"><span>成像类型 / 产品</span><strong>${escapeHtml(labelSensor(item.sensor_type))} · ${escapeHtml(labelProductLevel(item.product_level))}</strong></div>
    <div class="insp-kv"><span>云量 / 侧视角</span><strong>${item.cloud_cover != null ? item.cloud_cover + "%" : "无"} / ${item.off_nadir != null ? item.off_nadir + "°" : "-"}</strong></div>
  `;

  const origin = window.location.origin;
  const linksWrap = $("insp-links");
  const qs = getCurrentRasterStyleQuery();
  const tileTemplate = `${origin}/tiles/raster/${item.id}/{z}/{x}/{y}.webp${qs}`;
  const rsUrl = `${origin}/api/v1/model/items/${item.id}/raster-source`;

  const canPullRemote =
    !isLocal &&
    assets.some((a) => {
      if (a.storage_backend === "POSIX_SHARED" || a.storage_backend === "S3_INTERNAL") return false;
      const k = String(a.asset_key || "").toLowerCase();
      const m = String(a.mime_type || "").toLowerCase();
      const h = String(a.href || "").toLowerCase();
      return (
        ["visual", "true_color", "red", "b04", "vv", "vh"].includes(k) ||
        m.includes("tiff") ||
        h.endsWith(".tif") ||
        h.endsWith(".tiff")
      );
    });

  linksWrap.innerHTML = `
    ${canPullRemote ? `<button type="button" class="btn btn-xs primary" id="btn-open-pull">拉取原图入库</button>` : ""}
    <button type="button" class="btn btn-xs btn-icon" id="btn-insp-stac" title="查看原始元数据" aria-label="查看原始元数据">${METADATA_SVG_ICON}</button>
    ${hasLocalCog ? `<button type="button" class="btn btn-xs" id="btn-copy-xyz">复制地图切片地址</button>` : ""}
    ${hasLocalCog ? `<button type="button" class="btn btn-xs" id="btn-view-rs">推理服务直读参数</button>` : ""}
  `;

  if (canPullRemote) {
    $("btn-open-pull").onclick = () => openRemotePullModal(item, assets);
  }
  renderInspectorPullProgress(item.id);

  $("btn-insp-stac").onclick = async () => {
    const r = await fetch(`/stac/v1/items/${encodeURIComponent(item.id)}`);
    openJsonModal(`影像原始元数据 — ${item.stac_id}`, await r.json());
  };
  if (hasLocalCog) {
    $("btn-copy-xyz").onclick = async () => {
      await navigator.clipboard.writeText(tileTemplate);
      showToast("已复制地图高清切片地址模板");
    };
    $("btn-view-rs").onclick = async () => {
      const r = await fetch(rsUrl);
      openJsonModal(`推理服务直读参数 — ${item.stac_id}`, await r.json());
    };
  }

  const assetsList = $("insp-assets-list");
  if (!assets.length) {
    assetsList.innerHTML = `<div class="muted-text">本地暂无实体文件（仅同步了外部目录索引）</div>`;
  } else {
    assetsList.innerHTML = assets
      .map((a) => {
        const isManaged =
          a.storage_backend === "POSIX_SHARED" || a.storage_backend === "S3_INTERNAL";
        const storageLabel =
          a.storage_backend === "S3_INTERNAL"
            ? "S3 对象存储"
            : a.storage_backend === "POSIX_SHARED"
              ? "本地目录存储"
              : "外部链接";
        const dlHref = isManaged
          ? `/api/v1/items/${encodeURIComponent(item.id)}/assets/${encodeURIComponent(a.asset_key)}`
          : a.href;
        return `
          <div class="asset-item">
            <div>
              <strong>${escapeHtml(labelAssetKey(a.asset_key))}</strong>
              <span class="tag">${escapeHtml(labelAssetRole(a.asset_role))}</span>
              <div class="muted-text" style="font-size:11px;margin-top:2px">${storageLabel} · ${formatBytes(a.file_size_bytes)}</div>
            </div>
            <a class="btn btn-xs" href="${escapeHtml(dlHref)}" target="_blank" rel="noopener">${isManaged ? "下载" : "打开链接"}</a>
          </div>
        `;
      })
      .join("");
  }

  const offWrap = $("insp-offerings-wrap");
  const offList = $("insp-offerings-list");
  if (!offerings.length) {
    offWrap.classList.add("hidden");
  } else {
    offWrap.classList.remove("hidden");
    offList.innerHTML = offerings
      .map(
        (o) => `
          <div class="asset-item">
            <div>
              <strong>${escapeHtml(o.vendor_code)}</strong>
              <span class="tag">${o.unit_price_per_km2 === 0 ? "开源免费" : o.unit_price_per_km2 != null ? o.unit_price_per_km2 + " " + escapeHtml(o.currency) + "/km²" : "商业询价"}</span>
              <div class="muted-text" style="font-size:11px;margin-top:2px">${escapeHtml(o.vendor_scene_id)}</div>
            </div>
          </div>
        `
      )
      .join("");
  }
}

// ---------------- 入库与目录扫描 ----------------

async function triggerDirectoryScan() {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  const dir = $("scan-dir").value.trim();
  if (!dir) {
    showToast("请填写待扫描的服务端共享目录路径");
    return;
  }
  const box = $("scan-result-box");
  box.classList.remove("hidden");
  box.textContent = "正在执行递归扫描、COG 转码与 WebP 快视图生成...";

  const options = {};
  const c = $("scan-constellation").value.trim();
  if (c) options.constellation = c;
  const s = $("scan-satellite").value.trim();
  if (s) options.satellite_id = s;

  try {
    const resp = await fetch("/api/v1/ingest/scan-directory", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        directory: dir,
        options,
        max_files: Number($("scan-max-files").value) || 200,
      }),
    });
    const data = await resp.json();
    box.textContent = JSON.stringify(data, null, 2);
    if (resp.ok) {
      showToast(
        `扫描完成：新增入库 ${data.ingested_count} 景，幂等跳过 ${data.deduplicated_count} 景`
      );
      refreshMvtTiles();
      loadIngestJobs();
      runSearch();
    }
  } catch (err) {
    box.textContent = `扫描请求异常: ${err}`;
  }
}

async function triggerStacSync() {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  const search_url = $("stac-sync-url").value.trim();
  if (!search_url) {
    showToast("请填写外部 STAC Search URL");
    return;
  }
  const box = $("stac-sync-result-box");
  box.classList.remove("hidden");
  box.textContent = "正在拉取并清洗外部 STAC 编目元数据...";

  const payload = {
    search_url,
    vendor_code: $("stac-sync-vendor").value.trim() || "EXTERNAL_STAC",
    collections: $("stac-sync-collections")
      .value.split(",")
      .map((s) => s.trim())
      .filter(Boolean),
    limit: Number($("stac-sync-limit").value) || 15,
  };
  const bboxRaw = $("stac-sync-bbox").value.trim();
  if (bboxRaw) {
    const parts = bboxRaw.split(",").map((s) => Number(s.trim()));
    if (parts.length !== 4 || parts.some((n) => Number.isNaN(n))) {
      box.textContent = "Bounds 须为 4 个英文逗号分隔数字: west,south,east,north";
      return;
    }
    payload.bbox = parts;
  }
  const dtRaw = $("stac-sync-datetime").value.trim();
  if (dtRaw) payload.datetime = dtRaw;

  try {
    const resp = await fetch("/api/v1/ingest/sync-stac", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const data = await resp.json();
    box.textContent = JSON.stringify(data, null, 2);
    if (resp.ok) {
      showToast(`STAC 同步完成：入库/归并 ${data.synced_count} 景远端编目`);
      refreshMvtTiles();
      loadIngestJobs();
      runSearch();
    }
  } catch (err) {
    box.textContent = `STAC 同步异常: ${err}`;
  }
}

// ---------------- 外部目录原图后台异步拉取与任务追踪 ----------------

function computeCenterCropBbox(itemBbox, halfDeg = 0.04) {
  if (!itemBbox || itemBbox.length !== 4) return "";
  const [w, s, e, n] = itemBbox;
  if (e - w > 180) return "";
  const cx = 0.5 * (w + e);
  const cy = 0.5 * (s + n);
  const cw = Math.max(w, cx - halfDeg);
  const cs = Math.max(s, cy - halfDeg);
  const ce = Math.min(e, cx + halfDeg);
  const cn = Math.min(n, cy + halfDeg);
  return `${cw.toFixed(4)},${cs.toFixed(4)},${ce.toFixed(4)},${cn.toFixed(4)}`;
}

function intersectBboxes(a, b) {
  if (!a || !b) return null;
  const w = Math.max(a[0], b[0]);
  const s = Math.max(a[1], b[1]);
  const e = Math.min(a[2], b[2]);
  const n = Math.min(a[3], b[3]);
  if (w >= e || s >= n) return null;
  return [w, s, e, n];
}

function openRemotePullModal(item, assets) {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  state.pullTargetItem = item;
  $("pull-error").classList.add("hidden");

  const hasMs =
    assets.some((a) => ["red", "B04"].includes(a.asset_key)) &&
    assets.some((a) => ["green", "B03"].includes(a.asset_key)) &&
    assets.some((a) => ["blue", "B02"].includes(a.asset_key));
  const hasNir = assets.some((a) => ["nir", "B08", "nir08"].includes(a.asset_key));
  const srcDesc = hasMs
    ? `已识别公开多光谱原图源（红/绿/蓝${hasNir ? "/近红外 4 波段" : " 3 波段"} 16位数据）`
    : "已识别公开单文件 GeoTIFF 原图源";

  $("pull-scene-summary").innerHTML =
    `<div><strong>目标影像：</strong><code>${escapeHtml(item.stac_id)}</code></div>` +
    `<div class="muted-text" style="margin-top:3px">${escapeHtml(labelConstellation(item.constellation))} / ${escapeHtml(item.satellite_id)} · ${srcDesc}</div>`;

  $("pull-prefer-ms").checked = hasMs;
  $("pull-scope-crop").checked = true;
  $("pull-crop-fields").classList.remove("hidden");

  // 若用户左侧填了经纬度检索框且与该景相交，优先带入交集范围；否则默认取该景中心 ~9×9 公里窗口
  let prefill = "";
  try {
    const filterBbox = parseBboxInput();
    const inter = intersectBboxes(filterBbox, item.bbox);
    if (inter) {
      prefill = inter.map((v) => v.toFixed(4)).join(",");
    }
  } catch {
    prefill = "";
  }
  if (!prefill) {
    prefill = computeCenterCropBbox(item.bbox, 0.04);
  }
  $("pull-crop-bbox").value = prefill;

  openModal("modal-pull");
}

function renderInspectorPullProgress(itemId) {
  const box = $("insp-pull-progress");
  if (!box) return;
  const job = state.activePullJobs.get(itemId);
  if (!job) {
    box.classList.add("hidden");
    box.innerHTML = "";
    return;
  }
  box.classList.remove("hidden");
  const running = isJobRunningStatus(job.status);
  const statusLabel = labelJobStatus(job.status, job.source_kind);
  const bytesText = job.received_bytes > 0 ? ` · 已传输 ${formatBytes(job.received_bytes)}` : "";
  const errHtml =
    job.status === "FAILED" && job.error_message
      ? `<div class="job-err-msg">${escapeHtml(job.error_message)}</div>`
      : "";

  box.innerHTML = `
    <div class="scene-top">
      <span><span class="dot ${running ? "pending" : job.status === "FAILED" ? "offline" : "online"}"></span> <strong>${escapeHtml(statusLabel)}</strong>${escapeHtml(bytesText)}</span>
      <button type="button" class="btn btn-xs" id="btn-jump-pull-jobs">查看任务列表</button>
    </div>
    ${errHtml}
  `;
  $("btn-jump-pull-jobs").onclick = () => {
    switchTab("ingest");
  };
}

async function handlePullRemoteSubmit(evt) {
  evt.preventDefault();
  const errEl = $("pull-error");
  errEl.classList.add("hidden");

  const item = state.pullTargetItem;
  if (!item) return;

  const isCrop = $("pull-scope-crop").checked;
  let crop_bbox = null;
  if (isCrop) {
    const raw = $("pull-crop-bbox").value.trim();
    const parts = raw.split(",").map((s) => Number(s.trim()));
    if (parts.length !== 4 || parts.some((n) => Number.isNaN(n)) || parts[0] >= parts[2] || parts[1] >= parts[3]) {
      errEl.textContent = "请填写合法的 4 个经纬度数字：西经,南纬,东经,北纬（西<东 且 南<北）";
      errEl.classList.remove("hidden");
      return;
    }
    crop_bbox = parts;
  }

  const submitBtn = $("btn-submit-pull");
  submitBtn.disabled = true;
  try {
    const resp = await fetch(`/api/v1/items/${encodeURIComponent(item.id)}/pull`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        crop_bbox,
        prefer_multispectral: $("pull-prefer-ms").checked,
      }),
    });
    const job = await resp.json();
    if (!resp.ok) {
      errEl.textContent = job.error || `创建拉取任务失败 (HTTP ${resp.status})`;
      errEl.classList.remove("hidden");
      return;
    }

    closeModal("modal-pull");
    state.activePullJobs.set(item.id, job);
    if (state.activeItemId === item.id) {
      renderInspectorPullProgress(item.id);
    }
    showToast("已提交后台原图拉取任务，可在“数据入库 → 最近入库记录”查看实时进度");
    await loadIngestJobs();
    ensureJobsPolling();
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  } finally {
    submitBtn.disabled = false;
  }
}

function updateNavActiveJobsBadge(runningCount) {
  const badge = $("nav-active-jobs-badge");
  if (!badge) return;
  if (runningCount > 0) {
    badge.textContent = `${runningCount}进行中`;
    badge.classList.remove("hidden");
  } else {
    badge.classList.add("hidden");
  }
}

function ensureJobsPolling() {
  if (state.jobsPollTimer) return;
  state.jobsPollTimer = setInterval(() => {
    loadIngestJobs({ silent: true });
  }, 1500);
}

function stopJobsPolling() {
  if (state.jobsPollTimer) {
    clearInterval(state.jobsPollTimer);
    state.jobsPollTimer = null;
  }
}

async function loadIngestJobs({ silent = false } = {}) {
  const wrap = $("jobs-list");
  try {
    const resp = await fetch("/api/v1/ingest/jobs?limit=30");
    if (resp.status === 401) {
      if (!silent) {
        wrap.innerHTML = `<div class="empty-hint">请先点击右上角“管理员登录”查看入库任务记录。</div>`;
      }
      stopJobsPolling();
      updateNavActiveJobsBadge(0);
      return;
    }
    const jobs = await resp.json();
    if (!Array.isArray(jobs) || !jobs.length) {
      wrap.innerHTML = `<div class="empty-hint">暂无入库任务记录。</div>`;
      stopJobsPolling();
      updateNavActiveJobsBadge(0);
      return;
    }

    let runningCount = 0;
    for (const j of jobs) {
      if (isJobRunningStatus(j.status)) {
        runningCount += 1;
      }
      if (j.target_item_id && state.activePullJobs.has(j.target_item_id)) {
        const prev = state.activePullJobs.get(j.target_item_id);
        if (prev.job_id === j.job_id) {
          if (j.status === "COMPLETED") {
            state.activePullJobs.delete(j.target_item_id);
            showToast("外部原图拉取与切片转码完成！已自动升级为“本地有原图”");
            refreshMvtTiles();
            runSearch();
            if (state.activeItemId === j.target_item_id) {
              selectAndInspectScene(j.target_item_id, { flyTo: true });
            }
          } else {
            state.activePullJobs.set(j.target_item_id, j);
            if (state.activeItemId === j.target_item_id) {
              renderInspectorPullProgress(j.target_item_id);
            }
            if (j.status === "FAILED") {
              showToast(`远程拉取失败: ${j.error_message || "请查看任务记录"}`);
            }
          }
        }
      } else if (j.source_kind === "REMOTE_PULL" && isJobRunningStatus(j.status) && j.target_item_id) {
        state.activePullJobs.set(j.target_item_id, j);
        if (state.activeItemId === j.target_item_id) {
          renderInspectorPullProgress(j.target_item_id);
        }
      }
    }

    updateNavActiveJobsBadge(runningCount);
    if (runningCount > 0) {
      ensureJobsPolling();
    } else {
      stopJobsPolling();
    }

    wrap.innerHTML = jobs
      .map((j) => {
        const ok = j.status === "COMPLETED";
        const failed = j.status === "FAILED";
        const running = isJobRunningStatus(j.status);
        const tagCls = ok ? "tag-archive" : failed ? "tag-err" : running ? "tag-running" : "";
        const sizeLabel = running
          ? `已传输 ${formatBytes(j.received_bytes)}`
          : formatBytes(j.received_bytes);
        return `
          <div class="job-row">
            <div class="scene-top">
              <strong>${escapeHtml(j.file_name)}</strong>
              <span class="tag ${tagCls}">${escapeHtml(labelJobStatus(j.status, j.source_kind))}</span>
            </div>
            <div class="scene-metrics">
              <span>${escapeHtml(labelJobSource(j.source_kind))}</span>
              <span>· ${sizeLabel}</span>
              <span>· ${escapeHtml((j.updated_at || "").slice(0, 19).replace("T", " "))}</span>
            </div>
            ${
              failed && j.error_message
                ? `<div class="job-err-msg">${escapeHtml(j.error_message)}</div>`
                : ""
            }
            ${
              j.target_item_id
                ? `<div><button type="button" class="btn btn-xs btn-jump-item" data-id="${escapeHtml(j.target_item_id)}">在地图上查看</button></div>`
                : ""
            }
          </div>
        `;
      })
      .join("");

    wrap.querySelectorAll(".btn-jump-item").forEach((b) => {
      b.addEventListener("click", () => selectAndInspectScene(b.dataset.id, { flyTo: true }));
    });
  } catch (err) {
    if (!silent) {
      wrap.innerHTML = `<div class="empty-hint">读取记录失败: ${escapeHtml(err)}</div>`;
    }
  }
}

// ---------------- 版本化模型数据集 ----------------

async function loadModelDatasets() {
  const wrap = $("datasets-list");
  try {
    const resp = await fetch("/api/v1/model/datasets");
    const list = await resp.json();
    if (!resp.ok) {
      wrap.innerHTML = `<div class="empty-hint">${escapeHtml(list.error || "加载失败")}</div>`;
      return;
    }
    if (!list.length) {
      wrap.innerHTML = `<div class="empty-hint">暂无训练样本集。可在“影像检索”中勾选带原图的影像后点击“加入样本集”。</div>`;
      return;
    }
    wrap.innerHTML = list
      .map((ds) => {
        const shaShort = ds.manifest_sha256 ? ds.manifest_sha256.slice(0, 16) + "…" : "未锁定";
        const isMosaicking = state.activeMosaicDatasetCode === ds.code;
        return `
          <div class="ds-card">
            <div class="scene-top">
              <strong>${escapeHtml(ds.name)} (${escapeHtml(ds.code)})</strong>
              <span class="tag ${ds.is_frozen ? "tag-archive" : "tag-cov"}">${ds.is_frozen ? "已锁定版本" : "草稿"}</span>
            </div>
            <div class="scene-metrics">
              <span>用途: ${escapeHtml(labelTaskType(ds.task_type))}</span>
              <span>· 包含影像: ${ds.item_count} 景</span>
              <span>· 校验码: <code>${escapeHtml(shaShort)}</code></span>
            </div>
            <div class="btn-row">
              <button type="button" class="btn btn-xs ${isMosaicking ? "accent" : "primary"} btn-ds-mosaic" data-code="${escapeHtml(ds.code)}" data-mosaic-ds="${escapeHtml(ds.code)}">
                ${isMosaicking ? "退出拼接预览" : "在地图拼接预览"}
              </button>
              <button type="button" class="btn btn-xs btn-ds-manifest" data-code="${escapeHtml(ds.code)}">样本清单</button>
              ${
                !ds.is_frozen
                  ? `<button type="button" class="btn btn-xs accent btn-ds-freeze" data-code="${escapeHtml(ds.code)}">锁定版本</button>`
                  : ""
              }
            </div>
          </div>
        `;
      })
      .join("");

    wrap.querySelectorAll(".btn-ds-mosaic").forEach((btn) => {
      btn.addEventListener("click", () => activateDatasetMosaic(btn.dataset.code));
    });

    wrap.querySelectorAll(".btn-ds-manifest").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const code = btn.dataset.code;
        const r = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}/manifest`);
        openJsonModal(`样本集文件清单 — ${code}`, await r.json());
      });
    });

    wrap.querySelectorAll(".btn-ds-freeze").forEach((btn) => {
      btn.addEventListener("click", async () => {
        if (!state.authenticated) {
          openModal("modal-login");
          return;
        }
        const code = btn.dataset.code;
        const r = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}/freeze`, {
          method: "POST",
        });
        if (r.ok) {
          showToast(`数据集 ${code} 已固化冻结并锁定 SHA-256 指纹`);
          loadModelDatasets();
        } else {
          const e = await r.json();
          showToast(e.error || "冻结失败");
        }
      });
    });
  } catch (err) {
    wrap.innerHTML = `<div class="empty-hint">加载数据集异常: ${escapeHtml(err)}</div>`;
  }
}

async function handleCreateDatasetSubmit(evt) {
  evt.preventDefault();
  const errEl = $("ds-create-error");
  errEl.classList.add("hidden");

  if (!state.authenticated) {
    closeModal("modal-dataset");
    openModal("modal-login");
    return;
  }

  const item_ids = Array.from(state.selectedIds);
  const payload = {
    code: $("ds-code").value.trim(),
    name: $("ds-name").value.trim(),
    task_type: $("ds-task").value.trim() || "segmentation",
    item_ids,
    patch_spec: {
      tile_size: Number($("ds-tile-size").value) || 512,
      overlap: Number($("ds-overlap").value) || 64,
      format: "png",
    },
    freeze: $("ds-freeze").checked,
  };

  try {
    const resp = await fetch("/api/v1/model/datasets", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const data = await resp.json();
    if (!resp.ok) {
      errEl.textContent = data.error || "创建数据集失败";
      errEl.classList.remove("hidden");
      return;
    }
    closeModal("modal-dataset");
    showToast(`数据集 ${data.code} 创建成功（共 ${data.item_count} 景）`);
    switchTab("datasets");
    loadModelDatasets();
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  }
}

// ---------------- 星座与卫星载荷字典 ----------------

async function loadDictionary() {
  const wrap = $("dict-table-wrap");
  try {
    const [cResp, sResp] = await Promise.all([
      fetch("/api/v1/constellations"),
      fetch("/api/v1/satellites"),
    ]);
    if (!cResp.ok || !sResp.ok) {
      wrap.innerHTML = `<div class="empty-hint">未连接 PostGIS 数据库</div>`;
      return;
    }
    const constellations = await cResp.json();
    const satellites = await sResp.json();
    state.constellationNames = new Map(constellations.map((c) => [c.code, c.name]));

    const sel = $("f-constellation");
    const current = sel.value;
    sel.innerHTML =
      `<option value="">全部卫星系列 (${constellations.length})</option>` +
      constellations
        .map(
          (c) =>
            `<option value="${escapeHtml(c.code)}">${escapeHtml(c.name)}</option>`
        )
        .join("");
    sel.value = current;

    const rows = satellites
      .map(
        (s) => `
        <tr>
          <td><strong>${escapeHtml(s.satellite_id)}</strong></td>
          <td>${escapeHtml(labelConstellation(s.constellation))}</td>
          <td><span class="tag">${escapeHtml(labelSensor(s.sensor_type))}</span></td>
          <td>${s.native_gsd_m != null ? s.native_gsd_m + " 米" : "-"}</td>
        </tr>`
      )
      .join("");

    wrap.innerHTML = `
      <table>
        <thead>
          <tr><th>卫星编号</th><th>所属系列</th><th>成像类型</th><th>设计分辨率</th></tr>
        </thead>
        <tbody>${rows}</tbody>
      </table>`;
    if (state.searchHits.length) renderSearchResults();
  } catch (err) {
    wrap.innerHTML = `<div class="empty-hint">读取字典异常: ${escapeHtml(err)}</div>`;
  }
}

// ---------------- UI 事件绑定 ----------------

function openJsonModal(title, obj) {
  $("json-modal-title").textContent = title;
  $("json-modal-content").textContent = JSON.stringify(obj, null, 2);
  openModal("modal-json");
}

function switchTab(tabName) {
  document.querySelectorAll(".tab").forEach((b) => {
    b.classList.toggle("active", b.dataset.tab === tabName);
  });
  document.querySelectorAll(".tab-pane").forEach((p) => {
    p.classList.toggle("active", p.id === `tab-${tabName}`);
  });
  if (tabName === "ingest") loadIngestJobs();
  if (tabName === "datasets") loadModelDatasets();
}

function bindEvents() {
  renderThemeButton();
  initZhDateTimePicker();

  document.querySelectorAll(".tab").forEach((btn) => {
    btn.addEventListener("click", () => switchTab(btn.dataset.tab));
  });

  document.querySelectorAll("[data-close-modal]").forEach((btn) => {
    btn.addEventListener("click", () => closeModal(btn.dataset.closeModal));
  });

  // 顶栏“更多 ▾”与“系统信息”菜单（对齐 cangling-update 交互）
  $("btn-user-menu").addEventListener("click", (e) => {
    e.stopPropagation();
    const next = $("user-menu-panel").hidden;
    setMetaPanelOpen(false);
    setUserMenuOpen(next);
  });

  $("btn-meta").addEventListener("click", (e) => {
    e.stopPropagation();
    setUserMenuOpen(false);
    renderMetaPanel();
    setMetaPanelOpen($("meta-panel").hidden);
  });

  $("theme-toggle").addEventListener("click", () => {
    toggleTheme();
    setUserMenuOpen(false);
  });

  $("btn-pass").addEventListener("click", () => {
    setUserMenuOpen(false);
    $("pass-error").classList.add("hidden");
    openModal("modal-password");
  });

  $("btn-header-login").addEventListener("click", () => openModal("modal-login"));
  $("btn-auth-action").addEventListener("click", () => {
    setUserMenuOpen(false);
    if (state.authenticated) handleLogout();
    else openModal("modal-login");
  });
  $("btn-ingest-login").addEventListener("click", () => openModal("modal-login"));
  $("form-login").addEventListener("submit", handleLoginSubmit);
  $("form-password").addEventListener("submit", handlePasswordChangeSubmit);
  $("form-pull-remote").addEventListener("submit", handlePullRemoteSubmit);

  $("pull-scope-crop").addEventListener("change", () => {
    $("pull-crop-fields").classList.remove("hidden");
  });
  $("pull-scope-full").addEventListener("change", () => {
    $("pull-crop-fields").classList.add("hidden");
  });
  $("btn-pull-use-center").addEventListener("click", () => {
    if (state.pullTargetItem) {
      $("pull-crop-bbox").value = computeCenterCropBbox(state.pullTargetItem.bbox, 0.045);
    }
  });
  $("btn-pull-use-view").addEventListener("click", () => {
    if (!state.map) return;
    const ext3857 = state.map.getView().calculateExtent(state.map.getSize());
    const [w0, s0, e0, n0] = ol.proj.transformExtent(ext3857, "EPSG:3857", "EPSG:4326");
    let box = [
      Math.max(-180, w0),
      Math.max(-90, s0),
      Math.min(180, e0),
      Math.min(90, n0),
    ];
    if (state.pullTargetItem && state.pullTargetItem.bbox) {
      const inter = intersectBboxes(box, state.pullTargetItem.bbox);
      if (inter) box = inter;
      else {
        showToast("当前地图视野与该影像范围不重叠，已自动截取该景中心范围");
        $("pull-crop-bbox").value = computeCenterCropBbox(state.pullTargetItem.bbox, 0.045);
        return;
      }
    }
    $("pull-crop-bbox").value = box.map((v) => v.toFixed(4)).join(",");
  });

  document.addEventListener("click", (e) => {
    const wrap = document.querySelector(".user-menu-wrap");
    if (wrap && !wrap.contains(e.target)) {
      setUserMenuOpen(false);
      setMetaPanelOpen(false);
    }
    const dtPop = $("zh-dt-popover");
    if (
      dtPop &&
      !dtPop.hidden &&
      !dtPop.contains(e.target) &&
      !e.target.closest(".dt-range-bar")
    ) {
      closeZhDateTimePicker();
    }
    const regPop = $("region-suggest-popover");
    if (
      regPop &&
      !regPop.hidden &&
      !regPop.contains(e.target) &&
      !e.target.closest("#aoi-input-wrap")
    ) {
      closeRegionSuggestPopover();
    }
    const gotoPop = $("map-goto-history-popover");
    if (
      gotoPop &&
      !gotoPop.hidden &&
      !gotoPop.contains(e.target) &&
      !e.target.closest("#form-map-goto")
    ) {
      closeMapGotoHistoryPopover();
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      setUserMenuOpen(false);
      setMetaPanelOpen(false);
      closeZhDateTimePicker();
      closeRegionSuggestPopover();
      closeMapGotoHistoryPopover();
      ["modal-login", "modal-password", "modal-dataset", "modal-json", "modal-pull"].forEach(
        closeModal
      );
    }
  });

  initAdminRegionAutocomplete();
  $("f-local-only").addEventListener("change", syncOnlineSearchControlsVisibility);
  $("btn-search").addEventListener("click", runSearch);
  $("btn-draw-aoi").addEventListener("click", () => setDrawAoiMode(!state.drawAoiActive));
  $("btn-clear-aoi").addEventListener("click", () => {
    clearAoiInputAndMap({ triggerSearch: true });
  });
  $("btn-fit-world").addEventListener("click", () => {
    state.map.getView().animate({
      center: ol.proj.fromLonLat([105, 28]),
      zoom: 2.6,
      duration: 400,
    });
  });

  const gotoForm = $("form-map-goto");
  if (gotoForm) {
    gotoForm.addEventListener("submit", (e) => {
      e.preventDefault();
      jumpMapToLonLat($("inp-map-goto").value);
    });
  }
  const gotoInp = $("inp-map-goto");
  if (gotoInp) {
    gotoInp.addEventListener("focus", () => {
      renderMapGotoHistoryPopover();
    });
    gotoInp.addEventListener("click", (e) => {
      e.stopPropagation();
      const pop = $("map-goto-history-popover");
      if (pop && pop.hidden) {
        renderMapGotoHistoryPopover();
      }
    });
    gotoInp.addEventListener("input", () => {
      const hasText = Boolean(gotoInp.value.trim());
      const hasPin = (state.layers.gotoPinVector?.getSource()?.getFeatures()?.length || 0) > 0;
      $("btn-map-goto-clear")?.classList.toggle("hidden", !hasText && !hasPin);
      if (hasText) closeMapGotoHistoryPopover();
      else renderMapGotoHistoryPopover();
    });
    gotoInp.addEventListener("keydown", (e) => {
      const pop = $("map-goto-history-popover");
      const open = pop && !pop.hidden && gotoHistoryState.items.length > 0;
      if (e.key === "ArrowDown" && open) {
        e.preventDefault();
        gotoHistoryState.activeIndex =
          (gotoHistoryState.activeIndex + 1) % gotoHistoryState.items.length;
        updateMapGotoHistoryActiveRow();
      } else if (e.key === "ArrowUp" && open) {
        e.preventDefault();
        gotoHistoryState.activeIndex =
          (gotoHistoryState.activeIndex - 1 + gotoHistoryState.items.length) %
          gotoHistoryState.items.length;
        updateMapGotoHistoryActiveRow();
      } else if (e.key === "Enter" && open && !gotoInp.value.trim()) {
        e.preventDefault();
        const picked = gotoHistoryState.items[Math.max(0, gotoHistoryState.activeIndex)];
        if (picked) {
          gotoInp.value = picked.label;
          closeMapGotoHistoryPopover();
          jumpMapToLonLat(picked.label);
        }
      } else if (e.key === "Escape" && pop && !pop.hidden) {
        e.stopPropagation();
        closeMapGotoHistoryPopover();
      }
    });
  }
  $("btn-map-goto-clear")?.addEventListener("click", (e) => {
    e.stopPropagation();
    clearMapGotoPin();
  });

  $("btn-select-all").addEventListener("click", () => {
    const allSelected =
      state.searchHits.length > 0 &&
      state.searchHits.every((h) => state.selectedIds.has(h.item.id));
    state.searchHits.forEach((h) => {
      if (allSelected) state.selectedIds.delete(h.item.id);
      else state.selectedIds.add(h.item.id);
    });
    renderSearchResults();
  });

  $("btn-open-create-ds").addEventListener("click", () => {
    if (!state.authenticated) {
      openModal("modal-login");
      return;
    }
    $("ds-selected-preview").textContent = `已勾选 ${state.selectedIds.size} 景空间影像加入该样本集`;
    if (!$("ds-code").value) {
      $("ds-code").value = `dataset-${new Date().toISOString().slice(0, 10)}`;
    }
    openModal("modal-dataset");
  });
  $("form-create-dataset").addEventListener("submit", handleCreateDatasetSubmit);

  $("btn-trigger-scan").addEventListener("click", triggerDirectoryScan);
  $("btn-trigger-stac-sync").addEventListener("click", triggerStacSync);
  $("btn-refresh-jobs").addEventListener("click", loadIngestJobs);
  $("btn-refresh-datasets").addEventListener("click", loadModelDatasets);
  $("btn-refresh-dict").addEventListener("click", loadDictionary);

  $("chk-layer-mvt").addEventListener("change", (e) =>
    state.layers.mvtFootprints.setVisible(e.target.checked)
  );
  $("chk-layer-quicklook").addEventListener("change", (e) =>
    state.layers.quicklook.setVisible(e.target.checked)
  );
  $("chk-layer-cog").addEventListener("change", (e) => {
    state.layers.cogTiles.setVisible(e.target.checked);
    state.layers.datasetMosaic.setVisible(e.target.checked);
  });
  $("chk-layer-graticule").addEventListener("change", (e) =>
    state.layers.graticule.setVisible(e.target.checked)
  );
  $("rng-raster-opacity").addEventListener("input", (e) => {
    const op = Number(e.target.value) / 100;
    state.layers.quicklook.setOpacity(op);
    state.layers.cogTiles.setOpacity(op);
    state.layers.datasetMosaic.setOpacity(op);
  });

  $("sel-band-preset").addEventListener("change", (e) => {
    const isCustom = e.target.value === "custom";
    $("inp-custom-bands").classList.toggle("hidden", !isCustom);
    if (!isCustom) applyActiveRasterLayers();
  });
  $("inp-custom-bands").addEventListener("change", () => applyActiveRasterLayers());
  $("sel-stretch-preset").addEventListener("change", () => applyActiveRasterLayers());
  $("btn-exit-mosaic").addEventListener("click", exitDatasetMosaic);

  $("btn-basemap-cfg").addEventListener("click", () => {
    $("basemap-popover").classList.toggle("hidden");
  });
  $("btn-apply-basemap").addEventListener("click", () => {
    const url = $("inp-basemap-url").value.trim();
    if (!url) {
      localStorage.removeItem(BASEMAP_STORAGE_KEY);
      state.layers.basemap.setSource(null);
      state.layers.basemap.setVisible(false);
    } else {
      localStorage.setItem(BASEMAP_STORAGE_KEY, url);
      state.layers.basemap.setSource(new ol.source.XYZ({ url, crossOrigin: "anonymous" }));
      state.layers.basemap.setVisible(true);
    }
    $("basemap-popover").classList.add("hidden");
    showToast(url ? "已切换自定义 XYZ 底图" : "已切回离线经纬网模式");
  });
  $("btn-clear-basemap").addEventListener("click", () => {
    $("inp-basemap-url").value = "";
    localStorage.removeItem(BASEMAP_STORAGE_KEY);
    state.layers.basemap.setSource(null);
    state.layers.basemap.setVisible(false);
    $("basemap-popover").classList.add("hidden");
    showToast("已停用外部底图，当前为 100% 离线经纬网模式");
  });

  $("btn-close-inspector").addEventListener("click", () => {
    $("inspector-card").classList.add("hidden");
  });

  $("btn-copy-modal-json").addEventListener("click", async () => {
    await navigator.clipboard.writeText($("json-modal-content").textContent);
    showToast("已复制 JSON 到剪贴板");
  });

  document.querySelectorAll("[data-copy-target]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const txt = $(btn.dataset.copyTarget).textContent;
      await navigator.clipboard.writeText(txt);
      showToast("已复制到剪贴板");
    });
  });
}

// ---------------- 启动入口 ----------------

initMap();
bindEvents();
refreshHealthAndAuth();
loadDictionary();
runSearch();
