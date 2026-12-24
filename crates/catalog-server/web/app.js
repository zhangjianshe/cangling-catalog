const EARTH_SOURCE_STORAGE_KEY = "cangling_catalog_earth_source_v1";
const EARTH_CUSTOM_BASEMAP_STORAGE_KEY = "cangling_catalog_earth_custom_basemap_v1";
const THEME_STORAGE_KEY = "cangling-catalog-theme";
const AOI_HISTORY_STORAGE_KEY = "cangling_catalog_aoi_history_v1";
const MAX_AOI_HISTORY = 5;
const GOTO_HISTORY_STORAGE_KEY = "cangling_catalog_goto_history_v1";
const MAX_GOTO_HISTORY = 5;

const state = {
  satellites: [],
  satQuery: "",
  orbit: null,
  orbitSatId: null,
  orbitTimer: null,
  orbitFollow: false,
  orbitLoading: false,
  orbitLastFetchMs: 0,
  orbitLive: null,
  authenticated: false,
  adminConfigured: true,
  username: null,
  role: null,
  displayName: null,
  authSource: null,
  oidcEnabled: false,
  oidcIssuer: null,
  oidcAutoRedirect: false,
  health: null,
  onlineSettings: null,
  editingPublicSourceId: null,
  createDsRegion: null,
  constellationNames: new Map(),
  activePullJobs: new Map(),
  pullTargetItem: null,
  jobsPollTimer: null,
  ingestPollIntervalMs: 0,
  manualScanInFlight: false,
  ingestStatsDays: 14,
  ingestJobFilter: "ACTIVE",
  ingestStats: null,
  ingestJobsCache: [],
  ingestJobsPage: 1,
  ingestJobsPageSize: 10,
  reviewTargetJob: null,
  selectedStatsDay: null,
  searchHits: [],
  matchedHitIds: new Set(),
  searchCompleted: false,
  hasActiveSearchFilter: false,
  searchSeq: 0,
  selectedIds: new Set(),
  activeItemId: null,
  activeItemHasLocalCog: false,
  activeItemHasQuicklook: false,
  activeItemGsd: null,
  activeItemRev: "",
  activeItemBbox: null,
  activeItemFootprintFc: null,
  activeMosaicDatasetCode: null,
  activeMosaicDatasetName: null,
  activeMosaicDatasetBbox: null,
  activeMosaicInfo: null,
  activeMosaicScenes: [],
  mosaicInspectorTab: "scenes",
  mosaicScenesPage: 1,
  mosaicScenesPageSize: 10,
  mosaicHistoryPage: 1,
  mosaicHistoryPageSize: 10,
  dsAddLocalOpen: false,
  dsAddLocalLoading: false,
  dsAddLocalCandidates: [],
  dsAddLocalQuery: "",
  dsAddLocalSort: "date_desc",
  dsAddLocalCheckedIds: new Set(),
  dsAddLocalScopeLabel: "",
  mosaicReorderBusy: false,
  datasetsAll: [],
  datasetsQuery: "",
  datasetsScope: "all",
  datasetsPage: 1,
  datasetsPageSize: 10,
  dsAddMode: "create",
  dsModalStandaloneCreate: false,
  appendCandidatesAll: [],
  appendQuery: "",
  appendSelectedCode: null,
  editDatasetState: null,
  deleteDatasetTarget: null,
  resetPasswordTargetUser: null,
  drawAoiActive: false,
  selectedRegion: null,
  earth: null,
  earthBasemapSource: 0,
  earthCustomBasemap: {
    url: "",
    name: "自定义地图",
    maxLevel: 19,
  },
  overlaySwipeEnabled: false,
  overlaySwipeAxis: "x",
  overlaySwipeRatioX: null,
  overlaySwipeRatioY: null,
  overlaySwipeFlippedX: false,
  overlaySwipeFlippedY: false,
  aoiOverlay: null,
  earthSearchVectorsVisible: true,
  gotoPinCoords: null,
  lastVectorClipBox: null,
};

function isAdminUser() {
  return Boolean(state.authenticated && state.role === "admin");
}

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

let activeConfirmResolver = null;

function resolveConfirmDialog(accepted) {
  const modal = $("modal-confirm-dialog");
  if (modal) {
    modal.classList.add("hidden");
  }
  if (activeConfirmResolver) {
    const fn = activeConfirmResolver;
    activeConfirmResolver = null;
    fn(Boolean(accepted));
  }
}

function ensureConfirmDialogDom() {
  let modal = $("modal-confirm-dialog");
  if (modal) return modal;
  modal = document.createElement("div");
  modal.id = "modal-confirm-dialog";
  modal.className = "overlay overlay-top hidden";
  modal.style.zIndex = "95";
  modal.setAttribute("role", "dialog");
  modal.setAttribute("aria-modal", "true");
  modal.setAttribute("aria-labelledby", "confirm-dialog-title");
  modal.innerHTML = `
    <div class="modal modal-md" style="width: min(460px, 100%)">
      <div class="modal-head">
        <h3 id="confirm-dialog-title">操作确认</h3>
        <button type="button" id="btn-confirm-dialog-close" class="close-btn" aria-label="关闭" title="关闭">
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path fill="currentColor" d="M3.72 3.72a.75.75 0 0 1 1.06 0L8 6.94l3.22-3.22a.75.75 0 1 1 1.06 1.06L9.06 8l3.22 3.22a.75.75 0 1 1-1.06 1.06L8 9.06l-3.22 3.22a.75.75 0 0 1-1.06-1.06L6.94 8 3.72 4.78a.75.75 0 0 1 0-1.06Z"/></svg>
        </button>
      </div>
      <div class="modal-body-pad">
        <div id="confirm-dialog-target" class="pull-summary-box hidden"></div>
        <div id="confirm-dialog-body" class="subcard-desc" style="margin: 0; line-height: 1.65"></div>
      </div>
      <div class="modal-foot">
        <button type="button" id="btn-confirm-dialog-cancel" class="btn">取消</button>
        <button type="button" id="btn-confirm-dialog-ok" class="btn primary">确认</button>
      </div>
    </div>
  `;
  document.body.appendChild(modal);
  return modal;
}

function showConfirmDialog({
  title = "操作确认",
  targetHtml = "",
  bodyHtml = "",
  message = "",
  confirmLabel = "确认",
  cancelLabel = "取消",
  danger = false,
} = {}) {
  const modal = ensureConfirmDialogDom();
  if (activeConfirmResolver) {
    resolveConfirmDialog(false);
  }

  const titleEl = $("confirm-dialog-title");
  const targetEl = $("confirm-dialog-target");
  const bodyEl = $("confirm-dialog-body");
  const okBtn = $("btn-confirm-dialog-ok");
  const cancelBtn = $("btn-confirm-dialog-cancel");
  const closeBtn = $("btn-confirm-dialog-close");

  if (titleEl) titleEl.textContent = title;
  if (targetEl) {
    if (targetHtml) {
      targetEl.innerHTML = targetHtml;
      targetEl.classList.remove("hidden");
    } else {
      targetEl.innerHTML = "";
      targetEl.classList.add("hidden");
    }
  }
  if (bodyEl) {
    if (bodyHtml) {
      bodyEl.innerHTML = bodyHtml;
    } else {
      bodyEl.innerHTML = escapeHtml(message).replace(/\n/g, "<br/>");
    }
  }
  if (cancelBtn) cancelBtn.textContent = cancelLabel;
  if (okBtn) {
    okBtn.textContent = confirmLabel;
    okBtn.className = danger ? "btn danger-outline" : "btn primary";
  }

  return new Promise((resolve) => {
    activeConfirmResolver = resolve;

    const cleanupAndResolve = (val) => {
      document.removeEventListener("keydown", onKeyDown, true);
      resolveConfirmDialog(val);
    };
    const onKeyDown = (ev) => {
      if (ev.key === "Escape") {
        ev.preventDefault();
        ev.stopPropagation();
        cleanupAndResolve(false);
      }
    };

    if (okBtn) okBtn.onclick = () => cleanupAndResolve(true);
    if (cancelBtn) cancelBtn.onclick = () => cleanupAndResolve(false);
    if (closeBtn) closeBtn.onclick = () => cleanupAndResolve(false);
    modal.onclick = (ev) => {
      if (ev.target === modal) {
        cleanupAndResolve(false);
      }
    };

    document.addEventListener("keydown", onKeyDown, true);
    modal.classList.remove("hidden");
    setTimeout(() => (danger ? cancelBtn : okBtn)?.focus(), 20);
  });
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

function formatCompactBytes(bytes) {
  const n = Number(bytes) || 0;
  if (n <= 0) return "0 B";
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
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
  accuracy_report_html: "精度与溯源报告 (单页 HTML)",
  accuracy_report: "精度与溯源报告 (Markdown)",
  accuracy_report_json: "精度报告数据 (JSON)",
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
  COMPLETED: "已标准化入库",
  NORMALIZING: "正在转码切片",
  VERIFYING: "正在空间预检",
  PROCESSING: "正在转码切片",
  UPLOADING: "正在传输接入",
  PENDING: "排队待处理",
  NEEDS_REVIEW: "待人工审核",
  REJECTED: "已人工驳回",
  FAILED: "入库失败",
};

const JOB_SOURCE_LABELS = {
  AUTO_WATCH_DIR: "自动盯盘",
  KEEPER_UPLOAD: "客户端推送",
  SHARED_DIR_SCAN: "目录扫描",
  VENDOR_HARVEST: "外部目录同步",
  REMOTE_PULL: "外部原图拉取",
  GF_PREPROC: "高分 GPU 预处理",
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
  return (
    up === "PENDING" ||
    up === "UPLOADING" ||
    up === "VERIFYING" ||
    up === "NORMALIZING" ||
    up === "PROCESSING"
  );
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

function syncEarthThemeBackground() {
  const isLight = currentTheme() === "light";
  getEarth()?.setBackground(isLight ? "#dce6f2" : "#081924");
}

function renderThemeButton() {
  const isDark = currentTheme() === "dark";
  const lbl = $("theme-toggle-label");
  if (lbl) {
    lbl.textContent = isDark ? "浅色" : "深色";
  } else {
    const btn = $("theme-toggle");
    if (btn) btn.textContent = isDark ? "浅色" : "深色";
  }
  $("theme-icon-sun")?.classList.toggle("hidden", !isDark);
  $("theme-icon-moon")?.classList.toggle("hidden", isDark);
}

function toggleTheme() {
  const next = currentTheme() === "dark" ? "light" : "dark";
  document.documentElement.setAttribute("data-theme", next);
  localStorage.setItem(THEME_STORAGE_KEY, next);
  renderThemeButton();
  syncEarthThemeBackground();
  syncEarthVectorScene();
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
    const toggleBtn = isAdminUser()
      ? `<button type="button" id="btn-toggle-global-online" class="btn btn-xs">${onlineEnabled ? "禁止联网" : "允许联网"}</button>`
      : "";
    onlineHtml = `<span class="meta-inline-action"><b class="${onlineEnabled ? "ok" : "bad"}">${statusText}</b>${toggleBtn}</span>`;
  }
  const roleDesc = state.authenticated
    ? `${state.displayName ? `${state.displayName} (${state.username})` : state.username} · ${
        isAdminUser() ? "管理员已登录" : "普通用户已登录"
      }`
    : "访客只读";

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
    showToast(nextEnabled ? "已开启全局在线搜索" : "已全局关闭在线搜索");
  } catch (err) {
    showToast(`切换联网配置异常: ${err}`);
  }
}

// ---------------- cangling-desktop WebAssembly 三维地球桥接与交互控制 ----------------

function getEarth() {
  if (state.earth) return state.earth;
  const frame = $("earth-frame");
  const bridge = frame?.contentWindow?.catalogEarth || null;
  if (bridge) {
    state.earth = bridge;
  }
  return bridge;
}

function bboxToEarthQuad(bbox) {
  const [w, s, e, n] = bbox;
  return [
    [w, n],
    [e, n],
    [e, s],
    [w, s],
  ];
}

function bboxToGeojsonPolygon(bbox) {
  const [w, s, e, n] = bbox;
  return {
    type: "Polygon",
    coordinates: [
      [
        [w, s],
        [e, s],
        [e, n],
        [w, n],
        [w, s],
      ],
    ],
  };
}

function computeGeojsonBbox(geom) {
  if (!geom || typeof geom !== "object") return null;
  let minLon = Infinity;
  let minLat = Infinity;
  let maxLon = -Infinity;
  let maxLat = -Infinity;

  const visitCoords = (coords) => {
    if (!Array.isArray(coords) || coords.length === 0) return;
    if (typeof coords[0] === "number" && typeof coords[1] === "number") {
      const lon = Number(coords[0]);
      const lat = Number(coords[1]);
      if (Number.isFinite(lon) && Number.isFinite(lat)) {
        if (lon < minLon) minLon = lon;
        if (lon > maxLon) maxLon = lon;
        if (lat < minLat) minLat = lat;
        if (lat > maxLat) maxLat = lat;
      }
      return;
    }
    for (const child of coords) {
      visitCoords(child);
    }
  };

  const visitNode = (node) => {
    if (!node || typeof node !== "object") return;
    if (node.type === "FeatureCollection" && Array.isArray(node.features)) {
      for (const f of node.features) visitNode(f);
    } else if (node.type === "Feature") {
      visitNode(node.geometry);
    } else if (node.type === "GeometryCollection" && Array.isArray(node.geometries)) {
      for (const g of node.geometries) visitNode(g);
    } else if (Array.isArray(node.coordinates)) {
      visitCoords(node.coordinates);
    }
  };

  visitNode(geom);
  if (
    !Number.isFinite(minLon) ||
    !Number.isFinite(minLat) ||
    !Number.isFinite(maxLon) ||
    !Number.isFinite(maxLat)
  ) {
    return null;
  }
  return [minLon, minLat, maxLon, maxLat];
}

function countRingVertices(ring) {
  return Array.isArray(ring) ? ring.length : 0;
}

function countGeojsonVertices(geom) {
  if (!geom || !geom.type) return 0;
  if (geom.type === "Point") return 1;
  if (geom.type === "MultiPoint" || geom.type === "LineString") {
    return countRingVertices(geom.coordinates);
  }
  if (geom.type === "MultiLineString" || geom.type === "Polygon") {
    return (geom.coordinates || []).reduce((acc, r) => acc + countRingVertices(r), 0);
  }
  if (geom.type === "MultiPolygon") {
    return (geom.coordinates || []).reduce(
      (acc, poly) => acc + (poly || []).reduce((s, r) => s + countRingVertices(r), 0),
      0
    );
  }
  return 0;
}

function decimateLinearRing(ring, stride, closed = true) {
  if (!Array.isArray(ring) || ring.length <= 6 || stride <= 1) {
    return ring;
  }
  const out = [ring[0]];
  const limit = closed ? ring.length - 1 : ring.length;
  for (let i = stride; i < limit; i += stride) {
    out.push(ring[i]);
  }
  if (closed) {
    // 保证闭合环至少包含 4 个顶点（首尾闭合三角形/四边形）
    if (out.length < 3 && ring.length >= 4) {
      const mid1 = ring[Math.floor(ring.length / 3)];
      const mid2 = ring[Math.floor((ring.length * 2) / 3)];
      out.push(mid1, mid2);
    }
    const first = ring[0];
    const last = out[out.length - 1];
    if (!last || last[0] !== first[0] || last[1] !== first[1]) {
      out.push([first[0], first[1]]);
    }
  } else if (ring.length > 1) {
    out.push(ring[ring.length - 1]);
  }
  return out;
}

function decimateGeojsonGeometry(geom, maxVertices = 2500) {
  if (!geom || !geom.type) return null;
  const total = countGeojsonVertices(geom);
  if (total <= maxVertices) return geom;
  const stride = Math.max(2, Math.ceil(total / Math.max(8, maxVertices)));
  if (geom.type === "LineString") {
    return {
      type: "LineString",
      coordinates: decimateLinearRing(geom.coordinates, stride, false),
    };
  }
  if (geom.type === "MultiLineString") {
    return {
      type: "MultiLineString",
      coordinates: (geom.coordinates || []).map((r) => decimateLinearRing(r, stride, false)),
    };
  }
  if (geom.type === "Polygon") {
    return {
      type: "Polygon",
      coordinates: (geom.coordinates || []).map((r) => decimateLinearRing(r, stride, true)),
    };
  }
  if (geom.type === "MultiPolygon") {
    return {
      type: "MultiPolygon",
      coordinates: (geom.coordinates || []).map((poly) =>
        (poly || []).map((r) => decimateLinearRing(r, stride, true))
      ),
    };
  }
  return geom;
}

function pointInRing(lon, lat, ring) {
  if (!Array.isArray(ring) || ring.length < 3) return false;
  let inside = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const xi = ring[i][0];
    const yi = ring[i][1];
    const xj = ring[j][0];
    const yj = ring[j][1];
    const intersect =
      yi > lat !== yj > lat && lon < ((xj - xi) * (lat - yi)) / (yj - yi + 1e-15) + xi;
    if (intersect) inside = !inside;
  }
  return inside;
}

function pointInPolygonRings(lon, lat, rings) {
  if (!Array.isArray(rings) || !rings.length) return false;
  if (!pointInRing(lon, lat, rings[0])) return false;
  for (let k = 1; k < rings.length; k++) {
    if (pointInRing(lon, lat, rings[k])) return false;
  }
  return true;
}

function pointInGeojsonGeometry(lon, lat, geom) {
  if (!geom || !geom.type) return false;
  if (geom.type === "Polygon") {
    return pointInPolygonRings(lon, lat, geom.coordinates);
  }
  if (geom.type === "MultiPolygon") {
    return (geom.coordinates || []).some((poly) => pointInPolygonRings(lon, lat, poly));
  }
  return false;
}

function flyEarthToBbox(bbox, { padFactor = 2.05 } = {}) {
  if (!Array.isArray(bbox) || bbox.length !== 4) return;
  const earth = getEarth();
  if (!earth) return;
  const [w, s, e, n] = bbox.map(Number);
  if ([w, s, e, n].some((v) => !Number.isFinite(v))) return;

  if (e - w > 180) {
    earth.setView({
      longitude: 180.0,
      latitude: 0.5 * (s + n),
      height: 1_100_000,
    });
    return;
  }

  const centerLon = 0.5 * (w + e);
  const centerLat = 0.5 * (s + n);
  const latSpanM = Math.abs(n - s) * 111_320;
  const lonSpanM =
    Math.abs(e - w) * 111_320 * Math.max(0.2, Math.cos((centerLat * Math.PI) / 180));
  const maxSpanM = Math.max(latSpanM, lonSpanM, 1200);
  const height = Math.min(18_500_000, Math.max(2400, maxSpanM * padFactor));
  earth.setView({
    longitude: centerLon,
    latitude: centerLat,
    height,
  });
}

function buildGotoPinFeatures(coords) {
  if (!Array.isArray(coords) || coords.length !== 2) return [];
  const [lon, lat] = coords;
  const camHeight = getEarth()?.getView()?.height || 45_000;
  const radiusLat = Math.min(2.2, Math.max(0.0025, (camHeight * 0.022) / 111_320));
  const cosLat = Math.max(0.2, Math.cos((lat * Math.PI) / 180));
  const radiusLon = radiusLat / cosLat;

  const ring = [];
  const steps = 16;
  for (let i = 0; i <= steps; i++) {
    const ang = (i / steps) * Math.PI * 2;
    ring.push([lon + Math.cos(ang) * radiusLon, lat + Math.sin(ang) * radiusLat]);
  }
  const armLat = radiusLat * 1.65;
  const armLon = radiusLon * 1.65;

  return [
    {
      type: "Feature",
      properties: { kind: "goto-pin" },
      geometry: { type: "Point", coordinates: [lon, lat] },
    },
    {
      type: "Feature",
      properties: { kind: "goto-reticle" },
      geometry: {
        type: "MultiLineString",
        coordinates: [
          ring,
          [
            [lon - armLon, lat],
            [lon + armLon, lat],
          ],
          [
            [lon, lat - armLat],
            [lon, lat + armLat],
          ],
        ],
      },
    },
  ];
}

function computeVectorViewportClipBox(cam) {
  if (!cam || !Number.isFinite(cam.height) || cam.height >= 420_000) {
    return null;
  }
  const camLon = Number(cam.longitude);
  const camLat = Number(cam.latitude);
  if (!Number.isFinite(camLon) || !Number.isFinite(camLat)) {
    return null;
  }
  const tilt = Number(cam.tilt) || 0;
  const radiusFactor = tilt > 15 ? 4.8 : 2.15;
  const radiusM = Math.max(1800, cam.height * radiusFactor);
  const dLat = radiusM / 111_320;
  const cosLat = Math.max(0.15, Math.cos((camLat * Math.PI) / 180));
  const dLon = dLat / cosLat;
  const w = camLon - dLon;
  const e = camLon + dLon;
  if (w < -180 || e > 180) {
    return null;
  }
  const s = Math.max(-89.95, camLat - dLat);
  const n = Math.min(89.95, camLat + dLat);
  return { w, s, e, n, camLon, camLat, camHeight: cam.height, dLon, dLat };
}

function clipSegmentLiangBarsky(x0, y0, x1, y1, w, s, e, n) {
  const dx = x1 - x0;
  const dy = y1 - y0;
  if (Math.abs(dx) > 180) return null;
  let t0 = 0.0;
  let t1 = 1.0;
  const p = [-dx, dx, -dy, dy];
  const q = [x0 - w, e - x0, y0 - s, n - y0];
  for (let i = 0; i < 4; i++) {
    const pi = p[i];
    const qi = q[i];
    if (Math.abs(pi) < 1e-15) {
      if (qi < 0) return null;
    } else {
      const r = qi / pi;
      if (pi < 0) {
        if (r > t1) return null;
        if (r > t0) t0 = r;
      } else {
        if (r < t0) return null;
        if (r < t1) t1 = r;
      }
    }
  }
  if (t0 > t1) return null;
  return [
    [x0 + t0 * dx, y0 + t0 * dy],
    [x0 + t1 * dx, y0 + t1 * dy],
  ];
}

function clipRingToViewportLines(ring, box, outLines) {
  if (!Array.isArray(ring) || ring.length < 2) return;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (let i = 0; i < ring.length; i++) {
    const pt = ring[i];
    const x = pt[0];
    const y = pt[1];
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  }
  if (maxX < box.w || minX > box.e || maxY < box.s || minY > box.n) {
    return;
  }
  if (minX >= box.w && maxX <= box.e && minY >= box.s && maxY <= box.n) {
    outLines.push(ring);
    return;
  }

  let currentChain = null;
  for (let i = 0; i < ring.length - 1; i++) {
    const a = ring[i];
    const b = ring[i + 1];
    const clipped = clipSegmentLiangBarsky(a[0], a[1], b[0], b[1], box.w, box.s, box.e, box.n);
    if (!clipped) {
      if (currentChain && currentChain.length >= 2) {
        outLines.push(currentChain);
      }
      currentChain = null;
      continue;
    }
    const [p0, p1] = clipped;
    if (Math.abs(p1[0] - p0[0]) < 1e-11 && Math.abs(p1[1] - p0[1]) < 1e-11) {
      continue;
    }
    if (!currentChain) {
      currentChain = [p0, p1];
    } else {
      const last = currentChain[currentChain.length - 1];
      if (Math.abs(last[0] - p0[0]) < 1e-9 && Math.abs(last[1] - p0[1]) < 1e-9) {
        currentChain.push(p1);
      } else {
        if (currentChain.length >= 2) outLines.push(currentChain);
        currentChain = [p0, p1];
      }
    }
  }
  if (currentChain && currentChain.length >= 2) {
    outLines.push(currentChain);
  }
}

function clipWireframeGeometryToBox(geom, clipBox) {
  if (!geom || !geom.type) return null;
  if (!clipBox || geom.type === "Point" || geom.type === "MultiPoint") {
    return geom;
  }
  const outLines = [];
  if (geom.type === "LineString") {
    clipRingToViewportLines(geom.coordinates, clipBox, outLines);
  } else if (geom.type === "MultiLineString" || geom.type === "Polygon") {
    for (const ring of geom.coordinates || []) {
      clipRingToViewportLines(ring, clipBox, outLines);
    }
  } else if (geom.type === "MultiPolygon") {
    for (const poly of geom.coordinates || []) {
      for (const ring of poly || []) {
        clipRingToViewportLines(ring, clipBox, outLines);
      }
    }
  } else {
    return geom;
  }
  if (outLines.length === 0) return null;
  if (outLines.length === 1) {
    return { type: "LineString", coordinates: outLines[0] };
  }
  return { type: "MultiLineString", coordinates: outLines };
}

function shouldReclipVectorSceneForCamera(cam) {
  const prev = state.lastVectorClipBox;
  const curNeedsClip = Boolean(cam && Number.isFinite(cam.height) && cam.height < 420_000);
  if (!curNeedsClip && !prev) return false;
  if (curNeedsClip !== Boolean(prev)) return true;
  if (!prev) return false;
  if (
    Math.abs((Number(cam.longitude) || 0) - prev.camLon) > prev.dLon * 0.35 ||
    Math.abs((Number(cam.latitude) || 0) - prev.camLat) > prev.dLat * 0.35
  ) {
    return true;
  }
  const ratio = (Number(cam.height) || 1) / Math.max(1, prev.camHeight);
  return ratio > 1.38 || ratio < 0.72;
}

function syncEarthVectorScene() {
  const earth = getEarth();
  if (!earth) return;

  const cam = earth.getView();
  const clipBox = computeVectorViewportClipBox(cam);
  state.lastVectorClipBox = clipBox;

  const isLight = currentTheme() === "light";
  const showFootprints = $("chk-layer-mvt") ? $("chk-layer-mvt").checked : true;
  const layers = [];

  const inSearchTabWithVectors =
    Boolean($("tab-search")?.classList.contains("active")) && state.earthSearchVectorsVisible;

  if (showFootprints && state.searchHits.length > 0 && inSearchTabWithVectors) {
    const visibleHits = state.searchHits.slice(0, 60);
    const perHitBudget = Math.max(8, Math.min(24, Math.floor(960 / Math.max(1, visibleHits.length))));
    const remoteFeatures = [];
    const localFeatures = [];
    const seenFootprintBoxes = new Set();

    for (const hit of visibleHits) {
      const it = hit?.item;
      if (!it || it.id === state.activeItemId) continue;
      if (Array.isArray(it.bbox) && it.bbox.length === 4) {
        const boxKey = `${it.availability_status}:${it.bbox.map((v) => Number(v).toFixed(4)).join(",")}`;
        if (seenFootprintBoxes.has(boxKey)) continue;
        seenFootprintBoxes.add(boxKey);
      }
      if (
        clipBox &&
        Array.isArray(it.bbox) &&
        it.bbox.length === 4 &&
        it.bbox[2] - it.bbox[0] <= 180 &&
        (it.bbox[2] < clipBox.w ||
          it.bbox[0] > clipBox.e ||
          it.bbox[3] < clipBox.s ||
          it.bbox[1] > clipBox.n)
      ) {
        continue;
      }
      const rawGeom =
        it.footprint_geojson && it.footprint_geojson.type
          ? it.footprint_geojson
          : Array.isArray(it.bbox) && it.bbox.length === 4 && it.bbox[2] - it.bbox[0] <= 180
            ? bboxToGeojsonPolygon(it.bbox)
            : null;
      const decimated = decimateGeojsonGeometry(rawGeom, perHitBudget);
      const geom = clipWireframeGeometryToBox(decimated, clipBox);
      if (!geom) continue;
      const feat = {
        type: "Feature",
        properties: {
          itemId: it.id,
          stacId: it.stac_id,
          availability_status: it.availability_status,
        },
        geometry: geom,
      };
      if (it.availability_status === "LOCAL_ARCHIVE") {
        localFeatures.push(feat);
      } else {
        remoteFeatures.push(feat);
      }
    }

    if (remoteFeatures.length > 0) {
      layers.push({
        path: "footprints-remote",
        visible: true,
        style: {
          strokeColor: isLight ? "#0969da" : "#4493f8",
          strokeOpacity: 0.84,
          fillColor: "#000000",
          fillOpacity: 0.0,
        },
        data: { type: "FeatureCollection", features: remoteFeatures },
      });
    }

    if (localFeatures.length > 0) {
      layers.push({
        path: "footprints-local",
        visible: true,
        style: {
          strokeColor: isLight ? "#1a7f37" : "#3fb950",
          strokeOpacity: 0.94,
          fillColor: "#000000",
          fillOpacity: 0.0,
        },
        data: { type: "FeatureCollection", features: localFeatures },
      });
    }
  }

  if (inSearchTabWithVectors && state.aoiOverlay && state.aoiOverlay.geometry) {
    const decimatedAoi = decimateGeojsonGeometry(state.aoiOverlay.geometry, clipBox ? 900 : 320);
    const simplifiedAoi = clipWireframeGeometryToBox(decimatedAoi, clipBox);
    if (simplifiedAoi) {
      const isAdmin = state.aoiOverlay.kind === "admin-region";
      layers.push({
        path: "aoi-boundary",
        visible: true,
        style: {
          strokeColor: isAdmin ? "#2f81f7" : "#d29922",
          strokeOpacity: 0.96,
          fillColor: isAdmin ? "#2f81f7" : "#d29922",
          fillOpacity: 0.0,
        },
        data: {
          type: "FeatureCollection",
          features: [
            {
              type: "Feature",
              properties: { aoiKind: state.aoiOverlay.kind },
              geometry: simplifiedAoi,
            },
          ],
        },
      });
    }
  }

  if (showFootprints && state.activeMosaicDatasetCode && state.activeMosaicScenes.length > 0) {
    const mosaicLocalFeats = [];
    const mosaicRemoteFeats = [];
    for (const sc of state.activeMosaicScenes) {
      if (!sc || (sc.id === state.activeItemId && state.activeItemFootprintFc)) {
        continue;
      }
      if (!Array.isArray(sc.bbox) || sc.bbox.length !== 4 || sc.bbox[2] - sc.bbox[0] > 180) {
        continue;
      }
      if (
        clipBox &&
        (sc.bbox[2] < clipBox.w ||
          sc.bbox[0] > clipBox.e ||
          sc.bbox[3] < clipBox.s ||
          sc.bbox[1] > clipBox.n)
      ) {
        continue;
      }
      const rawGeom =
        sc.footprint_geojson && sc.footprint_geojson.type
          ? sc.footprint_geojson
          : bboxToGeojsonPolygon(sc.bbox);
      const decimated = decimateGeojsonGeometry(rawGeom, 120);
      const geom = clipWireframeGeometryToBox(decimated, clipBox);
      if (!geom) continue;
      const feat = {
        type: "Feature",
        properties: { itemId: sc.id, stacId: sc.stac_id, mosaicScene: true },
        geometry: geom,
      };
      if (sc.has_local_cog) mosaicLocalFeats.push(feat);
      else mosaicRemoteFeats.push(feat);
    }
    if (mosaicRemoteFeats.length > 0) {
      layers.push({
        path: "dataset-mosaic-remote",
        visible: true,
        style: {
          strokeColor: "#4493f8",
          strokeOpacity: 0.55,
          fillColor: "#000000",
          fillOpacity: 0.0,
        },
        data: { type: "FeatureCollection", features: mosaicRemoteFeats },
      });
    }
    if (mosaicLocalFeats.length > 0) {
      layers.push({
        path: "dataset-mosaic-local",
        visible: true,
        style: {
          strokeColor: "#f0b429",
          strokeOpacity: 1.0,
          fillColor: "#000000",
          fillOpacity: 0.0,
        },
        data: { type: "FeatureCollection", features: mosaicLocalFeats },
      });
    }
  }

  if (state.activeMosaicDatasetCode && state.dsAddLocalOpen && state.dsAddLocalCandidates.length > 0) {
    const existingSet = new Set((state.activeMosaicScenes || []).map((s) => String(s.id)));
    const candFeats = [];
    for (const hit of state.dsAddLocalCandidates.slice(0, 50)) {
      const it = hit?.item;
      if (!it || existingSet.has(String(it.id)) || it.id === state.activeItemId) continue;
      const rawGeom =
        it.footprint_geojson && it.footprint_geojson.type
          ? it.footprint_geojson
          : Array.isArray(it.bbox) && it.bbox.length === 4 && it.bbox[2] - it.bbox[0] <= 180
            ? bboxToGeojsonPolygon(it.bbox)
            : null;
      const decimated = decimateGeojsonGeometry(rawGeom, 32);
      const geom = clipWireframeGeometryToBox(decimated, clipBox);
      if (!geom) continue;
      candFeats.push({
        type: "Feature",
        properties: { itemId: it.id, stacId: it.stac_id, candidateForDataset: state.activeMosaicDatasetCode },
        geometry: geom,
      });
    }
    if (candFeats.length > 0) {
      layers.push({
        path: "dataset-candidate-footprints",
        visible: true,
        style: {
          strokeColor: isLight ? "#b45309" : "#f0b429",
          strokeOpacity: 0.78,
          fillColor: "#000000",
          fillOpacity: 0.0,
        },
        data: { type: "FeatureCollection", features: candFeats },
      });
    }
  }

  if (state.activeMosaicDatasetCode && state.activeMosaicInfo?.aoiGeojson) {
    const decimatedRegion = decimateGeojsonGeometry(
      state.activeMosaicInfo.aoiGeojson,
      clipBox ? 1200 : 480
    );
    const clippedRegion = clipWireframeGeometryToBox(decimatedRegion, clipBox);
    if (clippedRegion) {
      layers.push({
        path: "dataset-region-boundary",
        visible: true,
        style: {
          strokeColor: isLight ? "#0969da" : "#38bdf8",
          strokeOpacity: 0.98,
          fillColor: "#38bdf8",
          fillOpacity: 0.0,
        },
        data: {
          type: "FeatureCollection",
          features: [
            {
              type: "Feature",
              properties: { datasetRegion: state.activeMosaicDatasetCode },
              geometry: clippedRegion,
            },
          ],
        },
      });
    }
  }

  if (state.activeItemId && state.activeItemFootprintFc) {
    const rawFeats = Array.isArray(state.activeItemFootprintFc.features)
      ? state.activeItemFootprintFc.features
      : [];
    const hlFeatures = rawFeats
      .map((f) => {
        const decimated = decimateGeojsonGeometry(f.geometry || f, 240);
        const g = clipWireframeGeometryToBox(decimated, clipBox);
        return g
          ? {
              type: "Feature",
              properties: { itemId: state.activeItemId },
              geometry: g,
            }
          : null;
      })
      .filter(Boolean);
    if (hlFeatures.length > 0) {
      const highlightColor = state.activeMosaicDatasetCode ? "#22d3ee" : "#f0b429";
      layers.push({
        path: "selected-scene",
        visible: true,
        style: {
          strokeColor: highlightColor,
          strokeOpacity: 1.0,
          fillColor: "#000000",
          fillOpacity: 0.0,
        },
        data: { type: "FeatureCollection", features: hlFeatures },
      });
    }
  }

  if (state.gotoPinCoords) {
    layers.push({
      path: "goto-pin",
      visible: true,
      style: {
        strokeColor: "#2f81f7",
        strokeOpacity: 0.98,
        fillColor: "#2f81f7",
        fillOpacity: 0.0,
      },
      data: {
        type: "FeatureCollection",
        features: buildGotoPinFeatures(state.gotoPinCoords),
      },
    });
  }

  layers.push(...buildOrbitVectorLayers());

  try {
    earth.setVectorScene(layers);
  } catch (err) {
    console.warn("[syncEarthVectorScene]", err);
  }
}

function loadSavedCustomBasemap() {
  try {
    const raw = localStorage.getItem(EARTH_CUSTOM_BASEMAP_STORAGE_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw);
    if (parsed && typeof parsed === "object") {
      const url = typeof parsed.url === "string" ? parsed.url.trim() : "";
      const name =
        typeof parsed.name === "string" && parsed.name.trim()
          ? parsed.name.trim()
          : "自定义地图";
      const maxLevel = Math.min(22, Math.max(2, Number(parsed.maxLevel) || 19));
      state.earthCustomBasemap = { url, name, maxLevel };
    }
  } catch {
    // ignore malformed localStorage
  }
}

function updateCustomBasemapPopoverUi(errorMsg = "", { syncInputs = true } = {}) {
  const nameInp = $("inp-custom-basemap-name");
  const maxzInp = $("inp-custom-basemap-maxz");
  const urlInp = $("inp-custom-basemap-url");
  const statusEl = $("custom-basemap-status");
  const cfgBtn = $("btn-basemap-cfg");
  const custom = state.earthCustomBasemap || { url: "", name: "自定义地图", maxLevel: 19 };

  if (syncInputs) {
    if (nameInp && document.activeElement !== nameInp) {
      nameInp.value = custom.name || "";
    }
    if (maxzInp && document.activeElement !== maxzInp) {
      maxzInp.value = String(custom.maxLevel || 19);
    }
    if (urlInp && document.activeElement !== urlInp) {
      urlInp.value = custom.url || "";
    }
  }

  document.querySelectorAll(".earth-basemap-opt").forEach((btn) => {
    const active = Number(btn.dataset.earthSource) === state.earthBasemapSource;
    btn.classList.toggle("primary", active);
  });

  if (cfgBtn) {
    const bmLabel =
      state.earthBasemapSource === 2
        ? `地球底图 · ${custom.name || "自定义"}`
        : state.earthBasemapSource === 1
          ? "地球底图 · OpenStreetMap 街道"
          : "地球底图 · 苍灵全球卫星影像";
    cfgBtn.title = bmLabel;
    cfgBtn.setAttribute("aria-label", bmLabel);
  }

  if (statusEl) {
    statusEl.classList.remove("is-active", "is-error");
    if (errorMsg) {
      statusEl.textContent = errorMsg;
      statusEl.classList.add("is-error");
    } else if (state.earthBasemapSource === 2 && custom.url) {
      statusEl.textContent = `当前启用：${custom.name || "自定义地图"} (Z≤${custom.maxLevel})`;
      statusEl.classList.add("is-active");
    } else if (custom.url) {
      statusEl.textContent = `已保存：${custom.name || "自定义地图"}`;
    } else {
      statusEl.textContent = "未配置自定义底图";
    }
  }
}

function isHudIconTogglePressed(btnId) {
  const el = $(btnId);
  return Boolean(el && el.getAttribute("aria-pressed") === "true");
}

function setHudIconTogglePressed(btnId, pressed) {
  const el = $(btnId);
  if (!el) return;
  const on = Boolean(pressed);
  el.setAttribute("aria-pressed", on ? "true" : "false");
  el.classList.toggle("is-pressed", on);
  if (btnId === "btn-layer-boundaries") {
    el.title = on
      ? "行政疆界（已按下开启 · 点击弹起关闭）"
      : "行政疆界（未按下 · 点击显示全国省市县多级行政边界线）";
  } else if (btnId === "btn-layer-graticule") {
    el.title = on
      ? "经纬网格（已按下开启 · 点击弹起关闭）"
      : "经纬网格（未按下 · 点击显示三维地球经纬度参考网格线）";
  } else if (btnId === "btn-layer-swipe") {
    el.title = on
      ? "左右卷帘对比（已按下开启 · 点击弹起关闭）"
      : "左右卷帘对比（未按下 · 点击开启数据集/影像与地球底图左右拉动对比，与上下卷帘互斥）";
  } else if (btnId === "btn-layer-swipe-y") {
    el.title = on
      ? "上下卷帘对比（已按下开启 · 点击弹起关闭）"
      : "上下卷帘对比（未按下 · 点击开启数据集/影像与地球底图上下拉动对比，与左右卷帘互斥）";
  }
}

function computeExposedMapCenterRatioX() {
  const areaEl = document.querySelector(".map-canvas-area");
  const dsCardEl = $("dataset-inspector-card");
  const areaWidth = areaEl ? areaEl.clientWidth : 0;
  if (areaWidth > 640 && dsCardEl && !dsCardEl.classList.contains("hidden")) {
    const cardRight = dsCardEl.offsetLeft + dsCardEl.offsetWidth;
    if (cardRight > 0 && cardRight < areaWidth - 180) {
      const visualCenterRatio = (cardRight + areaWidth) / (2 * areaWidth);
      return Math.min(0.75, Math.max(0.35, visualCenterRatio));
    }
  }
  return 0.5;
}

function computeDefaultOverlaySwipeRatio(axis = state.overlaySwipeAxis) {
  if (axis === "y") {
    return 0.5;
  }
  return computeExposedMapCenterRatioX();
}

function getCurrentBasemapShortLabel() {
  const custom = state.earthCustomBasemap || {};
  if (state.earthBasemapSource === 2 && custom.url) {
    return custom.name ? `底图 · ${custom.name}` : "地球底图";
  }
  if (state.earthBasemapSource === 1) {
    return "底图 · OpenStreetMap";
  }
  return "地球底图";
}

function getCurrentOverlaySwipeOverlayLabel() {
  if (state.activeMosaicDatasetCode) {
    const dsName = (state.activeMosaicDatasetName || state.activeMosaicDatasetCode || "").trim();
    return dsName ? `数据集 · ${dsName}` : "数据集影像";
  }
  if (state.activeItemId) {
    return "当前预览影像";
  }
  return "叠加影像层";
}

function syncOverlaySwipeState() {
  const enabled = Boolean(state.overlaySwipeEnabled);
  const axis = state.overlaySwipeAxis === "y" ? "y" : "x";
  const isAxisY = axis === "y";

  if (enabled) {
    if (isAxisY && !Number.isFinite(state.overlaySwipeRatioY)) {
      state.overlaySwipeRatioY = computeDefaultOverlaySwipeRatio("y");
    } else if (!isAxisY && !Number.isFinite(state.overlaySwipeRatioX)) {
      state.overlaySwipeRatioX = computeDefaultOverlaySwipeRatio("x");
    }
  }
  const rawRatio = isAxisY ? state.overlaySwipeRatioY : state.overlaySwipeRatioX;
  const ratio = Number.isFinite(rawRatio)
    ? Math.min(0.985, Math.max(0.015, rawRatio))
    : 0.5;
  const isSwapped = Boolean(
    isAxisY ? state.overlaySwipeFlippedY : state.overlaySwipeFlippedX
  );

  // 左右卷帘与上下卷帘互斥按下状态
  setHudIconTogglePressed("btn-layer-swipe", enabled && !isAxisY);
  setHudIconTogglePressed("btn-layer-swipe-y", enabled && isAxisY);

  const curtainEl = $("map-swipe-curtain");
  const lineEl = $("map-swipe-line");
  const handleEl = $("map-swipe-handle");
  const swapBtnEl = $("btn-swipe-swap");
  const leftBadgeEl = $("map-swipe-badge-left");
  const rightBadgeEl = $("map-swipe-badge-right");
  if (curtainEl) {
    curtainEl.classList.toggle("hidden", !enabled);
    curtainEl.classList.toggle("is-axis-y", isAxisY);
  }
  if (lineEl) {
    lineEl.style.setProperty("--swipe-pct", `${(ratio * 100).toFixed(2)}%`);
    if (isAxisY) {
      const centerX = computeExposedMapCenterRatioX();
      // 避让右侧上下标签列（约距右边缘 108px）
      const safeCenterX = Math.min(0.66, centerX);
      lineEl.style.setProperty("--swipe-center-x", `${(safeCenterX * 100).toFixed(2)}%`);
    }
  }
  if (handleEl) {
    handleEl.setAttribute("aria-valuenow", String(Math.round(ratio * 100)));
    handleEl.setAttribute(
      "aria-label",
      isAxisY ? "上下拖动对比数据集影像与地球底图" : "左右拖动对比数据集影像与地球底图"
    );
    handleEl.title = isAxisY
      ? "上下拖动卷帘对比（双击恢复垂直居中）"
      : "左右拖动卷帘对比（双击恢复可视居中）";
  }
  if (swapBtnEl) {
    swapBtnEl.setAttribute("aria-pressed", isSwapped ? "true" : "false");
    swapBtnEl.classList.toggle("is-swapped", isSwapped);
    swapBtnEl.setAttribute(
      "aria-label",
      isAxisY ? "上下切换数据集与底图显示位置" : "左右切换数据集与底图显示位置"
    );
    if (isAxisY) {
      swapBtnEl.title = isSwapped
        ? "当前：上方底图 / 下方数据集（点击切换为上方数据集 / 下方底图）"
        : "当前：上方数据集 / 下方底图（点击上下互换显示侧）";
    } else {
      swapBtnEl.title = isSwapped
        ? "当前：左侧底图 / 右侧数据集（点击切换为左侧数据集 / 右侧底图）"
        : "当前：左侧数据集 / 右侧底图（点击左右互换显示侧）";
    }
  }
  const overlayLabel = getCurrentOverlaySwipeOverlayLabel();
  const basemapLabel = getCurrentBasemapShortLabel();
  if (leftBadgeEl) {
    leftBadgeEl.textContent = isSwapped ? basemapLabel : overlayLabel;
    leftBadgeEl.style.opacity = ratio < 0.08 ? "0" : "1";
  }
  if (rightBadgeEl) {
    rightBadgeEl.textContent = isSwapped ? overlayLabel : basemapLabel;
    rightBadgeEl.style.opacity = ratio > 0.91 ? "0" : "1";
  }

  const earth = getEarth();
  if (earth && typeof earth.setOverlaySplit === "function") {
    earth.setOverlaySplit({ enabled, axis, ratio, flipped: isSwapped });
  }
}

function setOverlaySwipeEnabled(nextEnabled, options = {}) {
  const on = Boolean(nextEnabled);
  const wasOn = Boolean(state.overlaySwipeEnabled);
  const prevAxis = state.overlaySwipeAxis === "y" ? "y" : "x";
  const nextAxis = options.axis === "y" ? "y" : options.axis === "x" ? "x" : prevAxis;
  state.overlaySwipeAxis = nextAxis;
  state.overlaySwipeEnabled = on;
  if (on) {
    if (nextAxis === "y" && (!Number.isFinite(state.overlaySwipeRatioY) || options.resetCenter)) {
      state.overlaySwipeRatioY = computeDefaultOverlaySwipeRatio("y");
    } else if (
      nextAxis === "x" &&
      (!wasOn || !Number.isFinite(state.overlaySwipeRatioX) || options.resetCenter)
    ) {
      if (!Number.isFinite(state.overlaySwipeRatioX) || options.resetCenter) {
        state.overlaySwipeRatioX = computeDefaultOverlaySwipeRatio("x");
      }
    }
  }
  syncOverlaySwipeState();
  if (on && !wasOn && !options.silent && !state.activeMosaicDatasetCode && !state.activeItemId) {
    showToast("已开启卷帘对比 · 打开数据集或预览影像即可比对底图");
  }
}

function toggleOverlaySwipeAxis(targetAxis) {
  const axis = targetAxis === "y" ? "y" : "x";
  if (state.overlaySwipeEnabled && state.overlaySwipeAxis === axis) {
    setOverlaySwipeEnabled(false);
    return;
  }
  setOverlaySwipeEnabled(true, { axis });
}

function initOverlaySwipeDragController() {
  const handleEl = $("map-swipe-handle");
  const curtainEl = $("map-swipe-curtain");
  const areaEl = document.querySelector(".map-canvas-area");
  if (!handleEl || !curtainEl || !areaEl || handleEl.__swipeBound) return;
  handleEl.__swipeBound = true;

  let activePointerId = null;

  const updateRatioFromPointer = (clientX, clientY) => {
    const rect = areaEl.getBoundingClientRect();
    if (!rect || rect.width <= 1 || rect.height <= 1) return;
    if (state.overlaySwipeAxis === "y") {
      const rawY = (clientY - rect.top) / rect.height;
      state.overlaySwipeRatioY = Math.min(0.985, Math.max(0.015, rawY));
    } else {
      const rawX = (clientX - rect.left) / rect.width;
      state.overlaySwipeRatioX = Math.min(0.985, Math.max(0.015, rawX));
    }
    syncOverlaySwipeState();
  };

  const endDrag = (evt) => {
    if (activePointerId === null) return;
    if (evt && evt.pointerId !== undefined && evt.pointerId !== activePointerId) return;
    try {
      if (handleEl.hasPointerCapture?.(activePointerId)) {
        handleEl.releasePointerCapture(activePointerId);
      }
    } catch {
      // ignore pointer capture release error
    }
    activePointerId = null;
    curtainEl.classList.remove("is-dragging");
    areaEl.classList.remove("is-swipe-dragging", "is-swipe-dragging-y");
  };

  handleEl.addEventListener("pointerdown", (evt) => {
    if (evt.button !== 0 && evt.pointerType === "mouse") return;
    evt.preventDefault();
    evt.stopPropagation();
    activePointerId = evt.pointerId;
    curtainEl.classList.add("is-dragging");
    areaEl.classList.add(
      state.overlaySwipeAxis === "y" ? "is-swipe-dragging-y" : "is-swipe-dragging"
    );
    try {
      handleEl.setPointerCapture(evt.pointerId);
    } catch {
      // ignore
    }
    updateRatioFromPointer(evt.clientX, evt.clientY);
  });

  handleEl.addEventListener("pointermove", (evt) => {
    if (activePointerId === null || evt.pointerId !== activePointerId) return;
    evt.preventDefault();
    updateRatioFromPointer(evt.clientX, evt.clientY);
  });

  handleEl.addEventListener("pointerup", endDrag);
  handleEl.addEventListener("pointercancel", endDrag);
  handleEl.addEventListener("lostpointercapture", endDrag);

  handleEl.addEventListener("dblclick", (evt) => {
    evt.preventDefault();
    evt.stopPropagation();
    if (state.overlaySwipeAxis === "y") {
      state.overlaySwipeRatioY = computeDefaultOverlaySwipeRatio("y");
    } else {
      state.overlaySwipeRatioX = computeDefaultOverlaySwipeRatio("x");
    }
    syncOverlaySwipeState();
  });

  handleEl.addEventListener("keydown", (evt) => {
    if (!state.overlaySwipeEnabled) return;
    const step = evt.shiftKey ? 0.05 : 0.02;
    const isY = state.overlaySwipeAxis === "y";
    if ((!isY && evt.key === "ArrowLeft") || (isY && evt.key === "ArrowUp")) {
      evt.preventDefault();
      if (isY) {
        state.overlaySwipeRatioY = Math.max(0.015, (state.overlaySwipeRatioY ?? 0.5) - step);
      } else {
        state.overlaySwipeRatioX = Math.max(0.015, (state.overlaySwipeRatioX ?? 0.5) - step);
      }
      syncOverlaySwipeState();
    } else if ((!isY && evt.key === "ArrowRight") || (isY && evt.key === "ArrowDown")) {
      evt.preventDefault();
      if (isY) {
        state.overlaySwipeRatioY = Math.min(0.985, (state.overlaySwipeRatioY ?? 0.5) + step);
      } else {
        state.overlaySwipeRatioX = Math.min(0.985, (state.overlaySwipeRatioX ?? 0.5) + step);
      }
      syncOverlaySwipeState();
    } else if (evt.key === "Home" || evt.key === "0") {
      evt.preventDefault();
      if (isY) {
        state.overlaySwipeRatioY = computeDefaultOverlaySwipeRatio("y");
      } else {
        state.overlaySwipeRatioX = computeDefaultOverlaySwipeRatio("x");
      }
      syncOverlaySwipeState();
    }
  });
}

function syncEarthBaseLayers() {
  updateCustomBasemapPopoverUi();
  const earth = getEarth();
  if (!earth) return;
  const boundaries = isHudIconTogglePressed("btn-layer-boundaries");
  const graticule = isHudIconTogglePressed("btn-layer-graticule");
  const custom = state.earthCustomBasemap || { url: "", name: "自定义地图", maxLevel: 19 };
  const effectiveSource =
    state.earthBasemapSource === 2 && !custom.url ? 0 : state.earthBasemapSource;
  const payload = {
    boundaries,
    graticule,
    source: effectiveSource,
  };
  if (custom.url) {
    payload.customUrl = custom.url;
    payload.customLabel = custom.name || "自定义地图";
    payload.customMaxLevel = Math.min(22, Math.max(2, Number(custom.maxLevel) || 19));
  }
  try {
    earth.setLayers(payload);
  } catch (err) {
    console.warn("[syncEarthBaseLayers]", err);
    updateCustomBasemapPopoverUi(String(err?.message || err));
  }
  if (state.overlaySwipeEnabled) {
    syncOverlaySwipeState();
  }
}

function updateEarthStatusBarFromCamera(cam) {
  if (!cam) return;
  const h = Number(cam.height) || 0;
  const altStr =
    h >= 100_000
      ? `${Math.round(h / 1000)} km`
      : h >= 2000
        ? `${(h / 1000).toFixed(1)} km`
        : `${Math.round(h)} m`;
  const tilt = Math.round(Number(cam.tilt) || 0);
  const tiltStr = tilt <= 2 ? "俯视 0°" : `倾斜 ${tilt}°`;
  const lbl = $("map-zoom-label");
  if (lbl) {
    lbl.textContent = `视角高度: ${altStr} · ${tiltStr}`;
  }
}

function restoreActiveDatasetInspector() {
  if (!state.activeMosaicDatasetCode) return false;
  const hadSelectedScene = Boolean(state.activeItemId);
  state.activeItemId = null;
  state.activeItemHasLocalCog = false;
  state.activeItemHasQuicklook = false;
  state.activeItemGsd = null;
  state.activeItemRev = "";
  state.activeItemBbox = null;
  state.activeItemFootprintFc = null;
  $("inspector-card")?.classList.add("hidden");
  if (state.activeMosaicInfo) {
    renderDatasetMosaicInspector(state.activeMosaicInfo);
  } else {
    $("dataset-inspector-card")?.classList.remove("hidden");
  }
  if (hadSelectedScene) {
    applyActiveRasterLayers();
    syncEarthVectorScene();
  }
  return true;
}

function handleEarthScenePickByItemId(itemId) {
  if (!itemId || state.drawAoiActive) return;
  closeFloatingPopoversOnEarthClick();
  if (state.activeMosaicDatasetCode) {
    const mosaicHit = (state.activeMosaicScenes || []).find((s) => s && s.id === itemId);
    const candHit =
      state.dsAddLocalOpen &&
      (state.dsAddLocalCandidates || []).find((h) => h?.item && h.item.id === itemId);
    if (mosaicHit || candHit) {
      selectAndInspectScene(itemId, { flyTo: false, preserveDatasetMosaic: true });
      if (candHit) {
        renderDatasetLocalCandidatesList();
      }
    } else {
      restoreActiveDatasetInspector();
    }
    return;
  }
  if (
    state.searchCompleted &&
    (state.searchHits.length === 0 ||
      (state.hasActiveSearchFilter && !state.matchedHitIds.has(itemId)))
  ) {
    return;
  }
  selectAndInspectScene(itemId, { flyTo: false });
}

function handleEarthGroundClick(pt) {
  if (!pt || state.drawAoiActive) return;
  closeFloatingPopoversOnEarthClick();
  const lon = Number(pt.longitude);
  const lat = Number(pt.latitude);
  if (!Number.isFinite(lon) || !Number.isFinite(lat)) return;

  const showAnyScene =
    Boolean($("chk-layer-mvt")?.checked) ||
    Boolean($("chk-layer-quicklook")?.checked) ||
    Boolean($("chk-layer-cog")?.checked);

  if (state.activeMosaicDatasetCode) {
    if (showAnyScene && state.activeMosaicScenes.length > 0) {
      let bestMosaic = null;
      let bestMosaicScore = Infinity;
      for (const sc of state.activeMosaicScenes) {
        if (!sc) continue;
        const [w, s, e, n] = sc.bbox || [];
        if (
          Array.isArray(sc.bbox) &&
          e - w <= 180 &&
          (lon < w - 0.02 || lon > e + 0.02 || lat < s - 0.02 || lat > n + 0.02)
        ) {
          continue;
        }
        const inside =
          sc.footprint_geojson && sc.footprint_geojson.type
            ? pointInGeojsonGeometry(lon, lat, sc.footprint_geojson)
            : Array.isArray(sc.bbox) && lon >= w && lon <= e && lat >= s && lat <= n;
        if (!inside) continue;
        const localBonus = sc.has_local_cog ? 0.5 : 1.0;
        const approxArea =
          Array.isArray(sc.bbox) && sc.bbox.length === 4
            ? Math.max(1e-6, Math.abs((e - w) * (n - s)))
            : 100;
        const score = approxArea * localBonus;
        if (score < bestMosaicScore) {
          bestMosaicScore = score;
          bestMosaic = sc;
        }
      }
      if (bestMosaic) {
        selectAndInspectScene(bestMosaic.id, { flyTo: false, preserveDatasetMosaic: true });
        return;
      }
    }
    restoreActiveDatasetInspector();
    return;
  }

  if (!state.searchHits.length || !showAnyScene) return;

  let bestHit = null;
  let bestScore = Infinity;
  for (const hit of state.searchHits) {
    const it = hit?.item;
    if (!it) continue;
    const [w, s, e, n] = it.bbox || [];
    if (
      Array.isArray(it.bbox) &&
      e - w <= 180 &&
      (lon < w - 0.02 || lon > e + 0.02 || lat < s - 0.02 || lat > n + 0.02)
    ) {
      continue;
    }
    const inside =
      it.footprint_geojson && it.footprint_geojson.type
        ? pointInGeojsonGeometry(lon, lat, it.footprint_geojson)
        : Array.isArray(it.bbox) && lon >= w && lon <= e && lat >= s && lat <= n;
    if (!inside) continue;

    // 优先命中本地有原图且面积更精细的景
    const localBonus = it.availability_status === "LOCAL_ARCHIVE" ? 0.5 : 1.0;
    const score = (Number(it.area_km2) || 10_000) * localBonus;
    if (score < bestScore) {
      bestScore = score;
      bestHit = it;
    }
  }

  if (bestHit) {
    selectAndInspectScene(bestHit.id, { flyTo: false });
  }
}

function closeFloatingPopoversOnEarthClick() {
  setUserMenuOpen(false);
  setMetaPanelOpen(false);
  closeZhDateTimePicker();
  closeRegionSuggestPopover();
  closeMapGotoHistoryPopover();
  $("basemap-popover")?.classList.add("hidden");
}

function initEarthAoiDragGlass() {
  const glass = $("aoi-drag-glass");
  const rectEl = $("aoi-drag-rect");
  if (!glass || !rectEl) return;

  let dragStart = null;

  glass.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    closeFloatingPopoversOnEarthClick();
    const bounds = glass.getBoundingClientRect();
    dragStart = {
      x: e.clientX - bounds.left,
      y: e.clientY - bounds.top,
      width: bounds.width,
      height: bounds.height,
    };
    glass.setPointerCapture?.(e.pointerId);
    rectEl.style.left = `${dragStart.x}px`;
    rectEl.style.top = `${dragStart.y}px`;
    rectEl.style.width = "0px";
    rectEl.style.height = "0px";
    rectEl.classList.remove("hidden");
  });

  glass.addEventListener("pointermove", (e) => {
    if (!dragStart) return;
    const bounds = glass.getBoundingClientRect();
    const curX = Math.min(bounds.width, Math.max(0, e.clientX - bounds.left));
    const curY = Math.min(bounds.height, Math.max(0, e.clientY - bounds.top));
    const left = Math.min(dragStart.x, curX);
    const top = Math.min(dragStart.y, curY);
    const w = Math.abs(curX - dragStart.x);
    const h = Math.abs(curY - dragStart.y);
    rectEl.style.left = `${left}px`;
    rectEl.style.top = `${top}px`;
    rectEl.style.width = `${w}px`;
    rectEl.style.height = `${h}px`;
  });

  const finishDrag = (e) => {
    if (!dragStart) return;
    const start = dragStart;
    dragStart = null;
    rectEl.classList.add("hidden");

    const bounds = glass.getBoundingClientRect();
    const endX = Math.min(bounds.width, Math.max(0, e.clientX - bounds.left));
    const endY = Math.min(bounds.height, Math.max(0, e.clientY - bounds.top));
    const minX = Math.min(start.x, endX);
    const maxX = Math.max(start.x, endX);
    const minY = Math.min(start.y, endY);
    const maxY = Math.max(start.y, endY);

    if (maxX - minX < 8 || maxY - minY < 8 || !bounds.width || !bounds.height) {
      return;
    }

    const earth = getEarth();
    if (!earth || !earth.isReady()) {
      showToast("三维地球正在初始化，请稍后再试");
      setDrawAoiMode(false);
      return;
    }

    // 在屏幕框选矩形内采样 4×4 射线与三维椭球地形求交，精确提取球面 WGS84 包络框
    const lons = [];
    const lats = [];
    const gridN = 3;
    for (let gx = 0; gx <= gridN; gx++) {
      for (let gy = 0; gy <= gridN; gy++) {
        const px = minX + ((maxX - minX) * gx) / gridN;
        const py = minY + ((maxY - minY) * gy) / gridN;
        const hit = earth.pickNormalized(px / bounds.width, py / bounds.height);
        if (hit && Number.isFinite(hit.longitude) && Number.isFinite(hit.latitude)) {
          lons.push(hit.longitude);
          lats.push(hit.latitude);
        }
      }
    }

    if (lons.length < 2) {
      showToast("框选区域未命中地球表面（请将框选落在球面陆地/海洋范围内）");
      return;
    }

    const w = Math.max(-180, Math.min(180, Math.min(...lons)));
    const s = Math.max(-90, Math.min(90, Math.min(...lats)));
    const east = Math.max(-180, Math.min(180, Math.max(...lons)));
    const n = Math.max(-90, Math.min(90, Math.max(...lats)));
    if (east - w <= 1e-5 || n - s <= 1e-5) {
      return;
    }

    const bboxStr = `${w.toFixed(4)},${s.toFixed(4)},${east.toFixed(4)},${n.toFixed(4)}`;
    state.selectedRegion = null;
    closeRegionSuggestPopover();
    $("f-bbox").value = bboxStr;
    updateAoiInputVisualState();
    recordBboxSearchHistory([w, s, east, n]);
    renderAoiBoxOnMap([w, s, east, n]);
    setDrawAoiMode(false);
    runSearch();
  };

  glass.addEventListener("pointerup", finishDrag);
  glass.addEventListener("pointercancel", () => {
    dragStart = null;
    rectEl.classList.add("hidden");
  });
}

function attachEarthBridgeListeners(bridge, iframeWin) {
  state.earth = bridge;
  syncEarthThemeBackground();
  syncEarthBaseLayers();

  if (iframeWin && !iframeWin.__catalogPopoverDismissBound) {
    iframeWin.__catalogPopoverDismissBound = true;
    iframeWin.addEventListener(
      "pointerdown",
      () => {
        closeFloatingPopoversOnEarthClick();
      },
      { passive: true }
    );
  }

  bridge.on("ready", (cam) => {
    syncEarthThemeBackground();
    syncEarthBaseLayers();
    updateEarthStatusBarFromCamera(cam);
    syncEarthVectorScene();
    applyActiveRasterLayers();
    syncOverlaySwipeState();
    if (
      !state.initialEarthViewportSearchDone &&
      document.querySelector(".tab.active")?.dataset.tab === "search" &&
      !$("f-bbox")?.value.trim() &&
      Number(cam?.height) < 12_500_000
    ) {
      state.initialEarthViewportSearchDone = true;
      runSearch({ isInitialLoad: true });
    }
  });

  bridge.on("camera", (cam) => {
    updateEarthStatusBarFromCamera(cam);
    if (shouldReclipVectorSceneForCamera(cam)) {
      syncEarthVectorScene();
    }
  });

  bridge.on("pointer", (hit) => {
    const el = $("cursor-coords");
    if (!el) return;
    if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) {
      el.textContent = "经纬度: --, --";
      return;
    }
    const normLon = ((((hit.longitude + 180) % 360) + 360) % 360) - 180;
    const elev = Number.isFinite(hit.height) ? ` · 海拔 ${Math.round(hit.height)} m` : "";
    el.textContent = `经纬度: ${normLon.toFixed(5)}°, ${hit.latitude.toFixed(5)}°${elev}`;
  });

  bridge.on("vectorPick", (picked) => {
    const itemId = picked?.properties?.itemId || picked?.properties?.id;
    if (itemId) {
      handleEarthScenePickByItemId(itemId);
    }
  });

  bridge.on("groundClick", (pt) => {
    handleEarthGroundClick(pt);
  });

  bridge.on("emptyClick", () => {
    if (state.drawAoiActive) return;
    closeFloatingPopoversOnEarthClick();
    restoreActiveDatasetInspector();
  });
}

function initMap() {
  loadSavedCustomBasemap();
  const savedSource = Number(localStorage.getItem(EARTH_SOURCE_STORAGE_KEY) || "0");
  if (savedSource === 2 && state.earthCustomBasemap.url) {
    state.earthBasemapSource = 2;
  } else if (savedSource === 1) {
    state.earthBasemapSource = 1;
  } else {
    state.earthBasemapSource = 0;
  }
  updateCustomBasemapPopoverUi();

  initEarthAoiDragGlass();

  const frame = $("earth-frame");
  if (!frame) return;

  const tryConnectBridge = () => {
    const win = frame.contentWindow;
    const bridge = win?.catalogEarth;
    if (bridge && state.earth !== bridge) {
      attachEarthBridgeListeners(bridge, win);
      return true;
    }
    return false;
  };

  frame.addEventListener("load", () => {
    if (!tryConnectBridge()) {
      let attempts = 0;
      const timer = setInterval(() => {
        attempts += 1;
        if (tryConnectBridge() || attempts > 60) {
          clearInterval(timer);
        }
      }, 80);
    }
  });
  tryConnectBridge();
}

function setDrawAoiMode(active) {
  state.drawAoiActive = Boolean(active);
  const btn = $("btn-draw-aoi");
  if (btn) {
    btn.classList.toggle("active", state.drawAoiActive);
    const tip = state.drawAoiActive
      ? "正在框选区域（在三维地球上拖拽画框，再次点击或按 Esc 取消）"
      : "在地图上框选区域";
    btn.title = tip;
    btn.setAttribute("aria-label", tip);
    btn.setAttribute("aria-pressed", state.drawAoiActive ? "true" : "false");
  }
  $("aoi-drag-glass")?.classList.toggle("hidden", !state.drawAoiActive);
}

function renderAoiBoxOnMap(bbox, { fitView = false } = {}) {
  if (!bbox || bbox.length !== 4) {
    state.aoiOverlay = null;
    syncEarthVectorScene();
    return;
  }
  const [w, s, e, n] = bbox.map(Number);
  state.earthSearchVectorsVisible = true;
  state.aoiOverlay = {
    kind: "bbox",
    geometry: bboxToGeojsonPolygon([w, s, e, n]),
  };
  syncEarthVectorScene();
  if (fitView) {
    flyEarthToBbox([w, s, e, n], { padFactor: 2.0 });
  }
}

function renderAdminRegionOnMap(geometryGeojson, fallbackBbox, { fitView = true } = {}) {
  state.earthSearchVectorsVisible = true;
  if (geometryGeojson && geometryGeojson.type) {
    state.aoiOverlay = {
      kind: "admin-region",
      geometry: geometryGeojson,
    };
    syncEarthVectorScene();
    if (fitView && Array.isArray(fallbackBbox) && fallbackBbox.length === 4) {
      flyEarthToBbox(fallbackBbox, { padFactor: 1.95 });
    }
    return;
  }
  renderAoiBoxOnMap(fallbackBbox, { fitView });
}

function refreshMvtTiles() {
  syncEarthVectorScene();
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

  state.gotoPinCoords = [lon, lat];
  $("btn-map-goto-clear")?.classList.remove("hidden");

  const earth = getEarth();
  if (earth) {
    const cur = earth.getView();
    earth.setView({
      longitude: lon,
      latitude: lat,
      height: Math.min(cur.height || 45_000, 38_000),
    });
  }
  syncEarthVectorScene();
}

function clearMapGotoPin() {
  state.gotoPinCoords = null;
  syncEarthVectorScene();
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
  $("orbit-snippet").textContent = `${origin}/api/v1/satellites/{satellite_id}/orbit?before_min=50&after_min=150&step_sec=30`;
  $("patch-snippet").textContent = `${origin}/api/v1/model/items/{item_id}/patch?bbox=W,S,E,N&width=512&height=512&format=png`;

  try {
    const [hResp, aResp] = await Promise.all([
      fetch("/health"),
      fetch("/api/v1/auth/status"),
    ]);
    const h = await hResp.json();
    state.health = h;

    const verLabel = `v${h.version}`;
    if ($("app-ver")) $("app-ver").textContent = verLabel;

    if (aResp.ok) {
      const auth = await aResp.json();
      applyAuthState(auth);
    }
    renderMetaPanel();
    loadPublicSourcesSettings();
    if (isIngestTabActive()) {
      refreshIngestDashboard({ silent: true });
    } else {
      loadIngestStats({ silent: true });
    }
  } catch {
    state.health = null;
    renderMetaPanel();
  }
}

function syncLoginModalButtons() {
  const ssoBtn = $("btn-oidc-sso-login");
  const localSubmitBtn = $("btn-local-login-submit");

  if (ssoBtn) {
    ssoBtn.classList.toggle("hidden", !state.oidcEnabled);
  }
  if (localSubmitBtn) {
    localSubmitBtn.classList.toggle("primary", !state.oidcEnabled);
  }
}

function triggerLoginPrompt({ allowAutoRedirect = true } = {}) {
  if (allowAutoRedirect && state.oidcEnabled && state.oidcAutoRedirect) {
    window.location.href = "/api/v1/auth/oidc/login";
    return;
  }
  $("login-error")?.classList.add("hidden");
  openModal("modal-login");
}

function consumeOidcCallbackQueryNotice() {
  const url = new URL(window.location.href);
  const loginOk = url.searchParams.get("oidc_login");
  const oidcErr = url.searchParams.get("oidc_error");
  const logoutOk =
    url.searchParams.get("state") === "oidc_logout_ok" ||
    url.searchParams.get("oidc_logout") === "ok";
  if (!loginOk && !oidcErr && !logoutOk) return;

  url.searchParams.delete("oidc_login");
  url.searchParams.delete("oidc_error");
  url.searchParams.delete("oidc_logout");
  if (url.searchParams.get("state") === "oidc_logout_ok") {
    url.searchParams.delete("state");
  }
  const cleanSearch = url.searchParams.toString();
  const cleanHref = `${url.pathname}${cleanSearch ? `?${cleanSearch}` : ""}${url.hash}`;
  window.history.replaceState({}, "", cleanHref);

  if (loginOk === "ok") {
    showToast("已通过苍灵统一身份认证 (SSO) 登录");
  } else if (logoutOk) {
    showToast("已同步退出编目中心与苍灵统一身份会话");
  } else if (oidcErr) {
    openModal("modal-login");
    const errEl = $("login-error");
    if (errEl) {
      errEl.textContent = oidcErr;
      errEl.classList.remove("hidden");
    }
  }
}

function applyAuthState(auth) {
  state.authenticated = Boolean(auth.authenticated);
  state.adminConfigured = Boolean(auth.configured);
  state.username = auth.username || null;
  state.role = state.authenticated ? auth.role || "admin" : null;
  state.displayName = state.authenticated ? auth.display_name || null : null;
  state.email = state.authenticated ? auth.email || null : null;
  state.authSource = state.authenticated ? auth.auth_source || "local" : null;
  state.oidcEnabled = Boolean(auth.oidc_enabled);
  state.oidcIssuer = auth.oidc_issuer || null;
  state.oidcAutoRedirect = Boolean(auth.oidc_auto_redirect);
  syncLoginModalButtons();

  const headerLoginBtn = $("btn-header-login");
  const headerUserPill = $("header-user-pill");
  const menuAuthBtn = $("btn-auth-action");
  const userProfileBtn = $("btn-user-profile");
  const passBtn = $("btn-pass");
  const myTokensBtn = $("btn-my-tokens");
  const usersMgmtBtn = $("btn-users-mgmt");
  const sysParamsBtn = $("btn-system-params");
  const whoBox = $("user-menu-who-box");
  const whoEl = $("who");
  const notice = $("ingest-auth-notice");
  const noticeText = $("ingest-auth-notice-text");
  const noticeBtn = $("btn-ingest-login");
  const dsAdminScopeTabs = $("ds-admin-scope-tabs");

  if (state.authenticated) {
    headerLoginBtn.classList.add("hidden");
    const roleLabel = isAdminUser() ? "管理员" : "普通用户";
    const displayLabel =
      state.displayName && state.displayName !== state.username
        ? `${state.displayName} (${state.username})`
        : state.username;
    const srcSuffix = state.authSource === "oidc" ? " · OIDC" : "";
    if (whoEl) whoEl.textContent = `${displayLabel} · ${roleLabel}${srcSuffix}`;
    if (whoBox) {
      whoBox.classList.add("is-clickable");
      whoBox.title = "点击打开用户信息与 Token 管理";
    }
    if (headerUserPill) {
      headerUserPill.classList.remove("hidden");
      headerUserPill.innerHTML = `${escapeHtml(
        state.displayName || state.username
      )}<span class="role-badge${isAdminUser() ? " is-admin" : ""}">${roleLabel}</span>`;
    }
    if (userProfileBtn) userProfileBtn.hidden = false;
    if (passBtn) passBtn.hidden = false;
    if (myTokensBtn) myTokensBtn.hidden = false;
    if (usersMgmtBtn) usersMgmtBtn.hidden = !isAdminUser();
    if (sysParamsBtn) sysParamsBtn.hidden = !isAdminUser();
    if (dsAdminScopeTabs) dsAdminScopeTabs.classList.remove("hidden");
    if ($("auth-action-label")) $("auth-action-label").textContent = "退出";
    else menuAuthBtn.textContent = "退出";
    $("auth-icon-login")?.classList.add("hidden");
    $("auth-icon-logout")?.classList.remove("hidden");
    menuAuthBtn.classList.add("danger");
    if (isAdminUser()) {
      notice.classList.add("hidden");
    } else {
      notice.classList.remove("hidden");
      if (noticeText) {
        noticeText.textContent =
          "当前账号为普通用户，可创建与管理个人专属数据集；数据入库扫描与人工审核仅限管理员。";
      }
      if (noticeBtn) noticeBtn.textContent = "切换账号";
    }
  } else {
    headerLoginBtn.classList.remove("hidden");
    if (headerUserPill) {
      headerUserPill.classList.add("hidden");
      headerUserPill.innerHTML = "";
    }
    if (whoEl) whoEl.textContent = "访客只读";
    if (whoBox) {
      whoBox.classList.remove("is-clickable");
      whoBox.removeAttribute("title");
    }
    if (userProfileBtn) userProfileBtn.hidden = true;
    if (passBtn) passBtn.hidden = true;
    if (myTokensBtn) myTokensBtn.hidden = true;
    if (usersMgmtBtn) usersMgmtBtn.hidden = true;
    if (sysParamsBtn) sysParamsBtn.hidden = true;
    if (dsAdminScopeTabs) dsAdminScopeTabs.classList.add("hidden");
    if ($("auth-action-label")) $("auth-action-label").textContent = "账号登录";
    else menuAuthBtn.textContent = "账号登录";
    $("auth-icon-login")?.classList.remove("hidden");
    $("auth-icon-logout")?.classList.add("hidden");
    menuAuthBtn.classList.remove("danger");
    notice.classList.remove("hidden");
    if (noticeText) {
      noticeText.textContent = "控制自动盯盘、人工审核补全与扫描目录需登录管理员账号。";
    }
    if (noticeBtn) noticeBtn.textContent = "账号登录";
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
    if (state.activeMosaicDatasetCode) {
      exitDatasetMosaic();
    }
    await refreshHealthAndAuth();
    refreshIngestDashboard({ silent: true });
    loadModelDatasets({ preservePage: false });
    if (isAdminUser()) {
      showToast("管理员登录成功，已启用数据入库、用户管理与全量数据集权限");
    } else {
      showToast(
        `账号 ${state.displayName || state.username} 登录成功，可创建与管理您的专属数据集`
      );
    }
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
    showToast("账号密码已更新并重新签发安全会话");
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  }
}

async function handleLogout() {
  let ssoLogoutUrl = null;
  try {
    const resp = await fetch("/api/v1/auth/logout", { method: "POST" });
    const data = await resp.json().catch(() => ({}));
    if (data && typeof data.sso_logout_url === "string" && data.sso_logout_url.trim()) {
      ssoLogoutUrl = data.sso_logout_url.trim();
    }
  } catch (_) {}
  if (state.activeMosaicDatasetCode) {
    exitDatasetMosaic();
  }
  if (ssoLogoutUrl) {
    window.location.assign(ssoLogoutUrl);
    return;
  }
  await refreshHealthAndAuth();
  refreshIngestDashboard({ silent: true });
  loadModelDatasets({ preservePage: false });
  showToast("已安全退出当前账号会话");
}

// ---------------- 用户信息中心（个人资料 / 修改密码 / 我的 Token） ----------------

function setFlashBanner(el, msg, isOk) {
  if (!el) return;
  if (!msg) {
    el.classList.add("hidden");
    el.textContent = "";
    return;
  }
  el.textContent = msg;
  el.className = isOk ? "flash ok" : "flash err";
}

function updateProfilePasswordBanner(authSource) {
  const banner = $("prof-pwd-source-banner");
  const dot = $("prof-pwd-source-dot");
  const txt = $("prof-pwd-source-text");
  const isOidc = authSource === "oidc";
  ["prof-pass-current", "prof-pass-new", "prof-pass-confirm", "btn-save-profile-password"].forEach(
    (id) => {
      const el = $(id);
      if (el) el.disabled = isOidc;
    }
  );
  if (!banner || !txt) return;
  if (isOidc) {
    banner.classList.add("is-enabled");
    if (dot) dot.className = "insp-dot ok";
    const issHint = state.oidcIssuer ? ` (${state.oidcIssuer})` : "";
    txt.textContent = `当前为苍灵统一身份认证 (OIDC) 账号${issHint}，登录口令由统一身份中心集中托管；您仍可在“我的 Token”页签签发个人访问令牌。`;
  } else {
    banner.classList.remove("is-enabled");
    if (dot) dot.className = "insp-dot ok";
    txt.textContent =
      "当前为本地账号，新密码采用 Argon2id 哈希加密存储；更新后其他终端旧会话将自动失效。";
  }
}

function switchUserProfileTab(tabName) {
  const valid = ["profile", "password", "tokens"].includes(tabName) ? tabName : "profile";
  state.activeProfileTab = valid;
  document.querySelectorAll("#modal-user-profile [data-profile-tab]").forEach((btn) => {
    const active = btn.dataset.profileTab === valid;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  const paneMap = {
    profile: $("profile-tab-profile"),
    password: $("profile-tab-password"),
    tokens: $("profile-tab-tokens"),
  };
  Object.entries(paneMap).forEach(([k, el]) => {
    if (el) el.hidden = k !== valid;
  });
}

async function openUserProfileModal(initialTab = "profile") {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  setFlashBanner($("prof-save-feedback"), "", true);
  setFlashBanner($("prof-pass-feedback"), "", true);
  setFlashBanner($("pat-token-error"), "", false);
  $("pat-token-created-box")?.classList.add("hidden");
  if ($("prof-pass-current")) $("prof-pass-current").value = "";
  if ($("prof-pass-new")) $("prof-pass-new").value = "";
  if ($("prof-pass-confirm")) $("prof-pass-confirm").value = "";

  updateProfilePasswordBanner(state.authSource);
  switchUserProfileTab(initialTab);
  openModal("modal-user-profile");

  await Promise.all([loadMyUserProfile(), loadMyPersonalAndDatasetTokens()]);
}

async function loadMyUserProfile() {
  try {
    const resp = await fetch("/api/v1/auth/profile");
    const data = await resp.json();
    if (!resp.ok) {
      setFlashBanner($("prof-save-feedback"), data.error || "读取个人资料失败", false);
      return;
    }
    state.userProfileCache = data;
    if ($("prof-meta-username")) $("prof-meta-username").textContent = data.username || "--";
    if ($("prof-meta-role")) {
      $("prof-meta-role").textContent = data.role === "admin" ? "管理员 (admin)" : "普通用户 (user)";
    }
    const isOidc = data.auth_source === "oidc";
    if ($("prof-meta-source")) {
      $("prof-meta-source").textContent = isOidc ? "苍灵统一身份 (OIDC)" : "本地账号";
    }
    if ($("prof-meta-created")) {
      $("prof-meta-created").textContent = data.created_at ? formatDsDate(data.created_at) : "--";
    }
    $("prof-oidc-lock-hint")?.classList.toggle("hidden", !isOidc);
    if ($("prof-display-name")) $("prof-display-name").value = data.display_name || "";
    if ($("prof-email")) $("prof-email").value = data.email || "";
    updateProfilePasswordBanner(data.auth_source);
  } catch (err) {
    setFlashBanner($("prof-save-feedback"), `读取个人资料异常: ${err}`, false);
  }
}

async function handleSaveUserProfile(evt) {
  evt.preventDefault();
  const fb = $("prof-save-feedback");
  setFlashBanner(fb, "", true);
  const display_name = ($("prof-display-name")?.value || "").trim();
  const email = ($("prof-email")?.value || "").trim();
  const btn = $("btn-save-user-profile");
  if (btn) btn.disabled = true;
  try {
    const resp = await fetch("/api/v1/auth/profile", {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        display_name: display_name || null,
        email: email || null,
      }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      setFlashBanner(fb, data.error || `保存个人资料失败 (HTTP ${resp.status})`, false);
      return;
    }
    setFlashBanner(fb, "个人资料已保存并实时生效", true);
    showToast("个人资料已更新");
    await refreshHealthAndAuth();
  } catch (err) {
    setFlashBanner(fb, `保存异常: ${err}`, false);
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function handleProfilePasswordSubmit(evt) {
  evt.preventDefault();
  const fb = $("prof-pass-feedback");
  setFlashBanner(fb, "", true);

  const current_password = $("prof-pass-current")?.value || "";
  const new_password = $("prof-pass-new")?.value || "";
  const confirm_password = $("prof-pass-confirm")?.value || "";

  if (new_password.length < 8) {
    setFlashBanner(fb, "新密码长度不得少于 8 个字符", false);
    return;
  }
  if (new_password !== confirm_password) {
    setFlashBanner(fb, "两次输入的新密码不一致", false);
    return;
  }

  const btn = $("btn-save-profile-password");
  if (btn) btn.disabled = true;
  try {
    const resp = await fetch("/api/v1/auth/change-password", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ current_password, new_password }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      setFlashBanner(fb, data.error || `更新密码失败 (HTTP ${resp.status})`, false);
      return;
    }
    if ($("prof-pass-current")) $("prof-pass-current").value = "";
    if ($("prof-pass-new")) $("prof-pass-new").value = "";
    if ($("prof-pass-confirm")) $("prof-pass-confirm").value = "";
    const msg = "账号密码已更新并重新签发安全会话";
    setFlashBanner(fb, msg, true);
    showToast(msg);
  } catch (err) {
    setFlashBanner(fb, `更新密码异常: ${err}`, false);
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function loadMyPersonalAndDatasetTokens() {
  const patListEl = $("pat-tokens-list");
  const dsSecEl = $("my-ds-tokens-section");
  const dsListEl = $("my-ds-tokens-list");
  if (!patListEl) return;

  try {
    const resp = await fetch("/api/v1/auth/tokens");
    const data = await resp.json();
    if (!resp.ok) {
      patListEl.innerHTML = `<div class="insp-empty-row">${escapeHtml(
        data.error || "加载我的 Token 失败"
      )}</div>`;
      return;
    }
    const patTokens = Array.isArray(data.personal_tokens) ? data.personal_tokens : [];
    const dsTokens = Array.isArray(data.dataset_tokens) ? data.dataset_tokens : [];
    const totalCount = patTokens.length + dsTokens.length;
    if ($("prof-tokens-count")) {
      $("prof-tokens-count").textContent = String(totalCount);
    }
    if ($("pat-list-meta")) {
      $("pat-list-meta").textContent = patTokens.length ? `共 ${patTokens.length} 个` : "";
    }

    if (!patTokens.length) {
      patListEl.innerHTML = `<div class="insp-empty-row">暂无个人访问令牌，可在上方按可读 / 可写权限签发。</div>`;
    } else {
      patListEl.innerHTML = patTokens
        .map((t) => {
          const isWrite = t.permission === "write";
          const expText = t.expires_at ? `过期: ${formatDsDate(t.expires_at)}` : "永不过期";
          const usedText = t.last_used_at
            ? `最近使用: ${formatDsDate(t.last_used_at)}`
            : "尚未使用";
          return `
            <div class="ds-token-row">
              <div class="ds-token-info">
                <div class="ds-token-primary">
                  <strong>${escapeHtml(t.name)}</strong>
                  <span class="ds-perm-tag ${isWrite ? "is-write" : ""}">${
                    isWrite ? "可写" : "可读"
                  }</span>
                  <code class="insp-code-token" translate="no">${escapeHtml(t.token_prefix)}</code>
                </div>
                <div class="ds-token-sub">${escapeHtml(
                  `创建: ${formatDsDate(t.created_at)} · ${expText} · ${usedText}`
                )}</div>
              </div>
              <button type="button" class="btn btn-xs danger-outline btn-revoke-my-pat" data-token-id="${escapeHtml(
                t.token_id
              )}" data-token-name="${escapeHtml(t.name)}">吊销</button>
            </div>
          `;
        })
        .join("");

      patListEl.querySelectorAll(".btn-revoke-my-pat").forEach((btn) => {
        btn.addEventListener("click", async () => {
          const tid = btn.dataset.tokenId;
          const tname = btn.dataset.tokenName || tid;
          const ok = await showConfirmDialog({
            title: "吊销个人访问令牌",
            targetHtml: `<strong translate="no">${escapeHtml(tname)}</strong>`,
            message: "吊销后携带该个人访问令牌的外部调用将立即失效，且无法恢复。",
            confirmLabel: "立即吊销",
            danger: true,
          });
          if (!ok) {
            return;
          }
          await revokeMyPersonalToken(tid, tname);
        });
      });
    }

    if (dsSecEl && dsListEl) {
      if (!dsTokens.length) {
        dsSecEl.classList.add("hidden");
        dsListEl.innerHTML = "";
      } else {
        dsSecEl.classList.remove("hidden");
        if ($("my-ds-tokens-meta")) {
          $("my-ds-tokens-meta").textContent = `共 ${dsTokens.length} 个`;
        }
        dsListEl.innerHTML = dsTokens
          .map((t) => {
            const isWrite = t.permission === "write";
            const expText = t.expires_at ? `过期: ${formatDsDate(t.expires_at)}` : "永不过期";
            const usedText = t.last_used_at
              ? `最近使用: ${formatDsDate(t.last_used_at)}`
              : "尚未使用";
            return `
              <div class="ds-token-row">
                <div class="ds-token-info">
                  <div class="ds-token-primary">
                    <strong>${escapeHtml(t.name)}</strong>
                    <span class="ds-perm-tag ${isWrite ? "is-write" : ""}">${
                      isWrite ? "可写" : "可读"
                    }</span>
                    <code class="insp-code-token" translate="no">${escapeHtml(t.token_prefix)}</code>
                  </div>
                  <div class="ds-token-sub">${escapeHtml(
                    `所属数据集: ${t.dataset_name} (${t.dataset_code}) · ${expText} · ${usedText}`
                  )}</div>
                </div>
                <button type="button" class="btn btn-xs danger-outline btn-revoke-my-ds-tok" data-token-id="${escapeHtml(
                  t.token_id
                )}" data-token-name="${escapeHtml(t.name)}">吊销</button>
              </div>
            `;
          })
          .join("");

        dsListEl.querySelectorAll(".btn-revoke-my-ds-tok").forEach((btn) => {
          btn.addEventListener("click", async () => {
            const tid = btn.dataset.tokenId;
            const tname = btn.dataset.tokenName || tid;
            const ok = await showConfirmDialog({
              title: "吊销数据集专属令牌",
              targetHtml: `<strong translate="no">${escapeHtml(tname)}</strong>`,
              message: "确定立即吊销该数据集专属访问令牌？吊销后对应调用将立即失效。",
              confirmLabel: "立即吊销",
              danger: true,
            });
            if (!ok) {
              return;
            }
            await revokeMyIssuedDatasetToken(tid, tname);
          });
        });
      }
    }
  } catch (err) {
    patListEl.innerHTML = `<div class="insp-empty-row">加载 Token 异常: ${escapeHtml(err)}</div>`;
  }
}

async function handleCreatePersonalToken(evt) {
  evt.preventDefault();
  const errEl = $("pat-token-error");
  setFlashBanner(errEl, "", false);
  const name = ($("pat-token-name")?.value || "").trim();
  const permission = $("pat-token-perm")?.value === "write" ? "write" : "read";
  const expDays = Number($("pat-token-ttl")?.value || "0");
  if (!name) {
    setFlashBanner(errEl, "请输入个人 Token 名称 / 用途", false);
    $("pat-token-name")?.focus();
    return;
  }
  const btn = $("btn-create-personal-token");
  if (btn) btn.disabled = true;
  try {
    const resp = await fetch("/api/v1/auth/tokens", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        name,
        permission,
        expires_in_days: expDays > 0 ? expDays : null,
      }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      setFlashBanner(errEl, data.error || `生成个人 Token 失败 (HTTP ${resp.status})`, false);
      return;
    }
    if ($("pat-token-name")) $("pat-token-name").value = "";
    state.lastCreatedPersonalToken = data.plainToken || "";
    if ($("pat-token-plain-val")) {
      $("pat-token-plain-val").textContent = state.lastCreatedPersonalToken;
    }
    $("pat-token-created-box")?.classList.remove("hidden");
    showToast(`已签发${permission === "write" ? "可写" : "可读"}个人访问令牌`);
    await loadMyPersonalAndDatasetTokens();
  } catch (err) {
    setFlashBanner(errEl, `生成个人 Token 异常: ${err}`, false);
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function revokeMyPersonalToken(tokenId, tokenName) {
  if (!tokenId) return;
  try {
    const resp = await fetch(`/api/v1/auth/tokens/${encodeURIComponent(tokenId)}`, {
      method: "DELETE",
    });
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "吊销个人访问令牌失败");
      return;
    }
    showToast(`已吊销个人访问令牌「${tokenName}」`);
    await loadMyPersonalAndDatasetTokens();
  } catch (err) {
    showToast(`吊销个人访问令牌异常: ${err}`);
  }
}

async function revokeMyIssuedDatasetToken(tokenId, tokenName) {
  if (!tokenId) return;
  try {
    const resp = await fetch(`/api/v1/auth/dataset-tokens/${encodeURIComponent(tokenId)}`, {
      method: "DELETE",
    });
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "吊销数据集令牌失败");
      return;
    }
    showToast(`已吊销数据集令牌「${tokenName}」`);
    await loadMyPersonalAndDatasetTokens();
  } catch (err) {
    showToast(`吊销数据集令牌异常: ${err}`);
  }
}

// ---------------- 多用户账号管理（管理员专属） ----------------

async function openUsersManagementModal() {
  if (!isAdminUser()) {
    showToast("仅管理员可管理用户账号");
    return;
  }
  $("user-create-error")?.classList.add("hidden");
  $("user-reset-pwd-box")?.classList.add("hidden");
  state.resetPasswordTargetUser = null;
  openModal("modal-users");
  await loadConsoleUsers();
}

function setSystemParamsFeedback(elId, msg, isOk = true) {
  const el = $(elId);
  if (!el) return;
  if (!msg) {
    el.textContent = "";
    el.classList.add("hidden");
    return;
  }
  el.textContent = msg;
  el.className = `flash ${isOk ? "ok" : "err"}`;
}

function switchSystemParamsTab(tabId) {
  const target = ["base-data", "tile-cache", "oidc"].includes(tabId) ? tabId : "base-data";
  document.querySelectorAll("[data-sysparam-tab]").forEach((btn) => {
    const active = btn.dataset.sysparamTab === target;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  document.querySelectorAll("[data-sysparam-pane]").forEach((pane) => {
    const active = pane.dataset.sysparamPane === target;
    pane.hidden = !active;
  });
  setSystemParamsFeedback("sysparams-flash", "", true);
}

function renderBaseDataInventory(inv) {
  const badge = $("sysparam-basedata-badge");
  const demEl = $("sysparam-inv-dem");
  const geoidEl = $("sysparam-inv-geoid");
  const refEl = $("sysparam-inv-ref");
  const navSub = $("sysparam-nav-sub-basedata");
  if (!inv || typeof inv !== "object") return;

  if (badge) {
    if (!inv.configured) {
      badge.textContent = "未配置";
      badge.className = "sysparams-status-tag";
    } else if (!inv.exists) {
      badge.textContent = "目录不存在";
      badge.className = "sysparams-status-tag is-warn";
    } else if (inv.dem_ready) {
      badge.textContent = "已就绪";
      badge.className = "sysparams-status-tag is-ok";
    } else {
      badge.textContent = "缺少高程";
      badge.className = "sysparams-status-tag is-warn";
    }
  }

  const demParts = [];
  if (inv.china_cop30_vrt) demParts.push("china_cop30.vrt (30m)");
  if (inv.global_etopo_vrt) demParts.push("global_etopo2022.vrt");
  if (Array.isArray(inv.custom_dem_files) && inv.custom_dem_files.length > 0) {
    demParts.push(`custom×${inv.custom_dem_files.length}`);
  }
  if (inv.dem_override_exists) demParts.push("显式覆盖文件就绪");
  if (demEl) {
    demEl.textContent = demParts.length > 0 ? demParts.join(" · ") : "未检测到 DEM";
  }

  const geoidFiles = Array.isArray(inv.geoid_files) ? inv.geoid_files : [];
  if (geoidEl) {
    geoidEl.textContent = geoidFiles.length > 0 ? geoidFiles.join(" · ") : "未检测到水准面格网";
  }

  const refFiles = Array.isArray(inv.ref_dom_files) ? inv.ref_dom_files : [];
  if (refEl) {
    if (refFiles.length > 0) {
      refEl.textContent =
        refFiles.length <= 2
          ? refFiles.join(" · ")
          : `${refFiles.slice(0, 2).join(" · ")} 等 ${refFiles.length} 项`;
    } else if (inv.ref_override_exists) {
      refEl.textContent = "显式覆盖文件就绪";
    } else {
      refEl.textContent = "未放置（仅执行 RPC+DEM 正射）";
    }
  }

  if (navSub) {
    if (inv.configured && inv.exists && inv.dem_ready) {
      navSub.textContent = `已就绪 · DEM${refFiles.length > 0 ? " + 基准DOM" : ""}`;
    } else if (inv.configured && !inv.exists) {
      navSub.textContent = "路径不存在";
    } else {
      navSub.textContent = "DEM · 水准面 · 基准影像";
    }
  }
}

function populateSystemParamsForm(data) {
  const bd = (data && data.base_data) || {};
  const tc = (data && data.tile_cache) || {};

  if ($("sysparam-base-data-dir")) $("sysparam-base-data-dir").value = bd.base_data_dir || "";
  if ($("sysparam-default-dem")) $("sysparam-default-dem").value = bd.default_dem || "";
  if ($("sysparam-default-ref")) $("sysparam-default-ref").value = bd.default_ref_raster || "";
  renderBaseDataInventory(bd.inventory || {});

  if ($("sysparam-tile-remote-enabled")) {
    $("sysparam-tile-remote-enabled").checked = Boolean(tc.remote_enabled);
  }
  if ($("sysparam-tile-url")) $("sysparam-tile-url").value = tc.base_url || "";
  if ($("sysparam-tile-db")) $("sysparam-tile-db").value = tc.database || "catalog";
  if ($("sysparam-tile-token")) {
    $("sysparam-tile-token").value = "";
    $("sysparam-tile-token").placeholder = tc.has_auth_token
      ? "已保存 Token（留空保持不变，输入新值即更新）"
      : "免鉴权只读或未启用写入可留空";
  }
  if ($("sysparam-tile-token-label")) {
    $("sysparam-tile-token-label").textContent = tc.has_auth_token
      ? "写入鉴权 Bearer Token（已配置）"
      : "写入鉴权 Bearer Token（可选）";
  }
  if ($("sysparam-tile-clear-token")) $("sysparam-tile-clear-token").checked = false;
  $("sysparam-tile-clear-token-wrap")?.classList.toggle("hidden", !tc.has_auth_token);

  if ($("sysparam-earth-cache-enabled")) {
    $("sysparam-earth-cache-enabled").checked = tc.earth_disk_cache_enabled !== false;
  }
  const filesCount = Number(tc.earth_cache_files) || 0;
  const bytesCount = Number(tc.earth_cache_bytes) || 0;
  if ($("sysparam-earth-cache-stats")) {
    $("sysparam-earth-cache-stats").textContent = `本地已缓存 ${filesCount} 个瓦片 · 占用 ${formatBytes(
      bytesCount
    )}`;
  }
  const navTileSub = $("sysparam-nav-sub-tilecache");
  if (navTileSub) {
    navTileSub.textContent = tc.remote_effective
      ? `远程已启用 · ${tc.database || "catalog"}`
      : tc.earth_disk_cache_enabled !== false
      ? "仅本地磁盘缓存"
      : "缓存已停用";
  }

  const oc = (data && data.oidc) || {};
  if ($("sysparam-oidc-enabled")) $("sysparam-oidc-enabled").checked = Boolean(oc.enabled);
  if ($("sysparam-oidc-issuer")) $("sysparam-oidc-issuer").value = oc.issuer_url || "";
  if ($("sysparam-oidc-redirect-uri")) {
    $("sysparam-oidc-redirect-uri").value =
      oc.redirect_uri || `${window.location.origin}/api/v1/auth/oidc/callback`;
  }
  if ($("sysparam-oidc-client-id")) $("sysparam-oidc-client-id").value = oc.client_id || "";
  if ($("sysparam-oidc-client-secret")) {
    $("sysparam-oidc-client-secret").value = "";
    $("sysparam-oidc-client-secret").placeholder = oc.has_client_secret
      ? "已保存密钥（留空保持不变，输入新值即更新）"
      : "公共 PKCE 客户端可留空";
  }
  if ($("sysparam-oidc-secret-label")) {
    $("sysparam-oidc-secret-label").textContent = oc.has_client_secret
      ? "Client Secret（已配置）"
      : "Client Secret（机密客户端可选）";
  }
  if ($("sysparam-oidc-clear-secret")) $("sysparam-oidc-clear-secret").checked = false;
  $("sysparam-oidc-clear-secret-wrap")?.classList.toggle("hidden", !oc.has_client_secret);
  if ($("sysparam-oidc-scopes")) {
    $("sysparam-oidc-scopes").value =
      oc.scopes || "openid profile email roles org catalog:read catalog:write";
  }
  if ($("sysparam-oidc-admin-role")) $("sysparam-oidc-admin-role").value = oc.admin_role ?? "admin";
  if ($("sysparam-oidc-default-role")) {
    $("sysparam-oidc-default-role").value = oc.default_role === "admin" ? "admin" : "user";
  }
  if ($("sysparam-oidc-sync-role")) {
    $("sysparam-oidc-sync-role").checked = oc.sync_role_on_login !== false;
  }
  if ($("sysparam-oidc-auto-redirect")) {
    $("sysparam-oidc-auto-redirect").checked = Boolean(oc.auto_redirect);
  }
}

function collectSystemParamsPayload() {
  return {
    base_data: {
      base_data_dir: ($("sysparam-base-data-dir")?.value || "").trim(),
      default_dem: ($("sysparam-default-dem")?.value || "").trim(),
      default_ref_raster: ($("sysparam-default-ref")?.value || "").trim(),
    },
    tile_cache: {
      remote_enabled: Boolean($("sysparam-tile-remote-enabled")?.checked),
      base_url: ($("sysparam-tile-url")?.value || "").trim(),
      database: ($("sysparam-tile-db")?.value || "").trim() || "catalog",
      auth_token: ($("sysparam-tile-token")?.value || "").trim(),
      clear_auth_token: Boolean($("sysparam-tile-clear-token")?.checked),
      earth_disk_cache_enabled: Boolean($("sysparam-earth-cache-enabled")?.checked),
    },
    oidc: {
      enabled: Boolean($("sysparam-oidc-enabled")?.checked),
      issuer_url: ($("sysparam-oidc-issuer")?.value || "").trim(),
      client_id: ($("sysparam-oidc-client-id")?.value || "").trim(),
      client_secret: ($("sysparam-oidc-client-secret")?.value || "").trim(),
      clear_client_secret: Boolean($("sysparam-oidc-clear-secret")?.checked),
      scopes: ($("sysparam-oidc-scopes")?.value || "").trim(),
      admin_role: ($("sysparam-oidc-admin-role")?.value || "").trim(),
      default_role: $("sysparam-oidc-default-role")?.value === "admin" ? "admin" : "user",
      sync_role_on_login: Boolean($("sysparam-oidc-sync-role")?.checked),
      auto_redirect: Boolean($("sysparam-oidc-auto-redirect")?.checked),
    },
  };
}

async function openSystemParamsModal(initialTab = "base-data") {
  if (!isAdminUser()) {
    showToast("仅管理员可配置系统参数");
    return;
  }
  setSystemParamsFeedback("sysparams-flash", "", true);
  setSystemParamsFeedback("sysparam-tile-test-result", "", true);
  setSystemParamsFeedback("sysparam-oidc-test-result", "", true);
  switchSystemParamsTab(initialTab);
  openModal("modal-system-params");
  try {
    const resp = await fetch("/api/v1/settings/system-params");
    const data = await resp.json();
    if (!resp.ok) {
      setSystemParamsFeedback(
        "sysparams-flash",
        data.error || `读取系统参数失败 (HTTP ${resp.status})`,
        false
      );
      return;
    }
    populateSystemParamsForm(data);
  } catch (err) {
    setSystemParamsFeedback("sysparams-flash", `读取系统参数异常: ${err}`, false);
  }
}

async function handleProbeBaseDataDir() {
  const btn = $("btn-sysparam-probe-basedata");
  const payload = collectSystemParamsPayload().base_data;
  if (btn) {
    btn.disabled = true;
    btn.textContent = "检测中...";
  }
  setSystemParamsFeedback("sysparams-flash", "", true);
  try {
    const resp = await fetch("/api/v1/settings/system-params/probe-base-data", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const inv = await resp.json();
    if (!resp.ok) {
      setSystemParamsFeedback(
        "sysparams-flash",
        inv.error || `目录检测失败 (HTTP ${resp.status})`,
        false
      );
      return;
    }
    renderBaseDataInventory(inv);
  } catch (err) {
    setSystemParamsFeedback("sysparams-flash", `目录检测异常: ${err}`, false);
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = "检测目录";
    }
  }
}

async function handleTestTileCacheService() {
  const btn = $("btn-sysparam-test-tile");
  const tc = collectSystemParamsPayload().tile_cache;
  if (!tc.base_url) {
    setSystemParamsFeedback("sysparam-tile-test-result", "请先填写 cangling-tile 服务地址", false);
    $("sysparam-tile-url")?.focus();
    return;
  }
  if (btn) {
    btn.disabled = true;
    btn.textContent = "测试中...";
  }
  setSystemParamsFeedback("sysparam-tile-test-result", "", true);
  try {
    const resp = await fetch("/api/v1/settings/system-params/test-tile-cache", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(tc),
    });
    const data = await resp.json();
    if (!resp.ok) {
      setSystemParamsFeedback(
        "sysparam-tile-test-result",
        data.error || `连接 cangling-tile 失败 (HTTP ${resp.status})`,
        false
      );
      return;
    }
    setSystemParamsFeedback(
      "sysparam-tile-test-result",
      data.message || "cangling-tile 服务连接测试成功",
      true
    );
  } catch (err) {
    setSystemParamsFeedback("sysparam-tile-test-result", `测试连接异常: ${err}`, false);
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = "测试连接";
    }
  }
}

async function handleClearEarthCache() {
  const confirmed = await showConfirmDialog({
    title: "清理三维地球本地瓦片缓存",
    message: "确定清理服务端本地缓存的三维地球底图与高程瓦片吗？清理后浏览区域时将自动重新拉取。",
    confirmLabel: "确认清理",
    cancelLabel: "取消",
    danger: true,
  });
  if (!confirmed) return;

  const btn = $("btn-sysparam-clear-earth-cache");
  if (btn) btn.disabled = true;
  try {
    const resp = await fetch("/api/v1/settings/system-params/clear-earth-cache", {
      method: "POST",
    });
    const data = await resp.json();
    if (!resp.ok) {
      setSystemParamsFeedback(
        "sysparams-flash",
        data.error || `清理缓存失败 (HTTP ${resp.status})`,
        false
      );
      return;
    }
    if ($("sysparam-earth-cache-stats")) {
      $("sysparam-earth-cache-stats").textContent = "本地已缓存 0 个瓦片 · 占用 0 B";
    }
    showToast(
      `已清理 ${Number(data.removed_files) || 0} 个本地缓存瓦片（释放 ${formatBytes(
        Number(data.removed_bytes) || 0
      )}）`
    );
  } catch (err) {
    setSystemParamsFeedback("sysparams-flash", `清理缓存异常: ${err}`, false);
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function handleTestOidcService() {
  const btn = $("btn-sysparam-test-oidc");
  const issuerUrl = ($("sysparam-oidc-issuer")?.value || "").trim();
  if (!issuerUrl) {
    setSystemParamsFeedback(
      "sysparam-oidc-test-result",
      "请先填写 OIDC Issuer 认证中心地址（如 https://auth.cangling.cn）",
      false
    );
    $("sysparam-oidc-issuer")?.focus();
    return;
  }
  if (btn) {
    btn.disabled = true;
    btn.textContent = "测试中...";
  }
  setSystemParamsFeedback("sysparam-oidc-test-result", "", true);
  try {
    const resp = await fetch("/api/v1/settings/system-params/test-oidc", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ issuer_url: issuerUrl }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      setSystemParamsFeedback(
        "sysparam-oidc-test-result",
        data.error || `连接 OIDC 认证中心失败 (HTTP ${resp.status})`,
        false
      );
      return;
    }
    setSystemParamsFeedback(
      "sysparam-oidc-test-result",
      data.message || "OIDC Discovery 与 JWKS 公钥集探测正常",
      true
    );
  } catch (err) {
    setSystemParamsFeedback("sysparam-oidc-test-result", `测试连接异常: ${err}`, false);
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = "测试连接";
    }
  }
}

async function handleSaveSystemParams(evt) {
  evt.preventDefault();
  const saveBtn = $("btn-sysparams-save");
  const payload = collectSystemParamsPayload();
  if (payload.tile_cache.remote_enabled && !payload.tile_cache.base_url) {
    switchSystemParamsTab("tile-cache");
    setSystemParamsFeedback(
      "sysparams-flash",
      "启用 cangling-tile 远程瓦片缓存时，请填写服务地址",
      false
    );
    $("sysparam-tile-url")?.focus();
    return;
  }
  if (payload.oidc.enabled) {
    if (!payload.oidc.issuer_url) {
      switchSystemParamsTab("oidc");
      setSystemParamsFeedback(
        "sysparams-flash",
        "启用 OIDC 统一身份认证时，请填写 Issuer 认证中心地址",
        false
      );
      $("sysparam-oidc-issuer")?.focus();
      return;
    }
    if (!payload.oidc.client_id) {
      switchSystemParamsTab("oidc");
      setSystemParamsFeedback(
        "sysparams-flash",
        "启用 OIDC 统一身份认证时，请填写 Client ID",
        false
      );
      $("sysparam-oidc-client-id")?.focus();
      return;
    }
  }
  if (saveBtn) saveBtn.disabled = true;
  setSystemParamsFeedback("sysparams-flash", "", true);
  try {
    const resp = await fetch("/api/v1/settings/system-params", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const data = await resp.json();
    if (!resp.ok) {
      setSystemParamsFeedback(
        "sysparams-flash",
        data.error || `保存系统参数失败 (HTTP ${resp.status})`,
        false
      );
      return;
    }
    populateSystemParamsForm(data);
    closeModal("modal-system-params");
    await refreshHealthAndAuth();
    showToast("系统参数已保存并实时生效");
  } catch (err) {
    setSystemParamsFeedback("sysparams-flash", `保存系统参数异常: ${err}`, false);
  } finally {
    if (saveBtn) saveBtn.disabled = false;
  }
}

async function loadConsoleUsers() {
  const wrap = $("users-table-wrap");
  if (!wrap) return;
  try {
    const resp = await fetch("/api/v1/users");
    const list = await resp.json();
    if (!resp.ok) {
      wrap.innerHTML = `<div class="empty-hint">${escapeHtml(list.error || "读取用户列表失败")}</div>`;
      return;
    }
    const users = Array.isArray(list) ? list : [];
    const rows = users
      .map((u) => {
        const isBuiltInAdmin = u.username === "admin";
        const isSelf = u.username === state.username;
        const isOidcUser = u.auth_source === "oidc";
        const sourceBadge = isOidcUser
          ? `<span class="user-source-tag" title="苍灵统一身份认证 (OIDC) 同步账号">OIDC</span>`
          : "";
        const roleTag =
          u.role === "admin"
            ? `<span class="tag tag-archive">管理员</span>`
            : `<span class="tag tag-remote">普通用户</span>`;
        const statusTag = u.is_disabled
          ? `<span class="tag tag-review">已停用</span>`
          : `<span class="tag tag-archive">正常</span>`;
        const pwdBtn = isOidcUser
          ? `<span class="muted-text" style="font-size:11px" title="密码由统一身份中心托管">统一认证托管</span>`
          : `<button type="button" class="btn btn-xs btn-user-reset-pwd" data-username="${escapeHtml(
              u.username
            )}">重置密码</button>`;
        const toggleBtn =
          isBuiltInAdmin || isSelf
            ? `<span class="muted-text" style="font-size:11px">${isBuiltInAdmin ? "系统内置" : "当前账号"}</span>`
            : `<button type="button" class="btn btn-xs ${
                u.is_disabled ? "primary" : "danger-outline"
              } btn-user-toggle-disabled" data-username="${escapeHtml(u.username)}" data-disabled="${
                u.is_disabled ? "1" : "0"
              }">${u.is_disabled ? "启用" : "停用"}</button>`;

        return `
          <tr>
            <td><strong>${escapeHtml(u.username)}</strong>${sourceBadge}</td>
            <td>${escapeHtml(u.display_name || u.email || "-")}</td>
            <td>${roleTag}</td>
            <td>${statusTag}</td>
            <td class="mono-text" style="font-size:11.5px">${escapeHtml(formatDsDate(u.created_at) || "-")}</td>
            <td>
              <div class="btn-row">
                ${pwdBtn}
                ${toggleBtn}
              </div>
            </td>
          </tr>
        `;
      })
      .join("");

    wrap.innerHTML = `
      <table class="data-table">
        <thead>
          <tr><th>用户名</th><th>显示姓名</th><th>角色权限</th><th>状态</th><th>创建时间</th><th>操作</th></tr>
        </thead>
        <tbody>${rows}</tbody>
      </table>
    `;

    wrap.querySelectorAll(".btn-user-reset-pwd").forEach((btn) => {
      btn.addEventListener("click", () => {
        const uname = btn.dataset.username;
        state.resetPasswordTargetUser = uname;
        const box = $("user-reset-pwd-box");
        const lbl = $("user-reset-pwd-label");
        const inp = $("user-reset-pwd-input");
        if (box && lbl && inp) {
          lbl.textContent = `重置账号「${uname}」密码：`;
          inp.value = "";
          box.classList.remove("hidden");
          inp.focus();
        }
      });
    });

    wrap.querySelectorAll(".btn-user-toggle-disabled").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const uname = btn.dataset.username;
        const curDisabled = btn.dataset.disabled === "1";
        await toggleConsoleUserDisabled(uname, !curDisabled);
      });
    });
  } catch (err) {
    wrap.innerHTML = `<div class="empty-hint">加载用户列表异常: ${escapeHtml(err)}</div>`;
  }
}

async function handleCreateUserSubmit(evt) {
  evt.preventDefault();
  const errEl = $("user-create-error");
  errEl.classList.add("hidden");

  const username = $("u-new-username").value.trim();
  const display_name = $("u-new-display").value.trim() || null;
  const role = $("u-new-role").value || "user";
  const password = $("u-new-password").value;

  try {
    const resp = await fetch("/api/v1/users", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username, display_name, role, password }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      errEl.textContent = data.error || "创建账号失败";
      errEl.classList.remove("hidden");
      return;
    }
    $("u-new-username").value = "";
    $("u-new-display").value = "";
    $("u-new-password").value = "";
    $("u-new-role").value = "user";
    showToast(`已创建账号 ${data.username}（${data.role === "admin" ? "管理员" : "普通用户"}）`);
    await loadConsoleUsers();
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  }
}

async function handleSaveUserPasswordReset() {
  const uname = state.resetPasswordTargetUser;
  const inp = $("user-reset-pwd-input");
  if (!uname || !inp) return;
  const new_password = inp.value;
  if (new_password.length < 8) {
    showToast("新密码长度不得少于 8 位字符");
    return;
  }
  try {
    const resp = await fetch(`/api/v1/users/${encodeURIComponent(uname)}/password`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ new_password }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "重置密码失败");
      return;
    }
    inp.value = "";
    $("user-reset-pwd-box")?.classList.add("hidden");
    state.resetPasswordTargetUser = null;
    showToast(`已重置账号 ${uname} 的密码`);
    if (uname === state.username) {
      await refreshHealthAndAuth();
    }
  } catch (err) {
    showToast(`重置密码异常: ${err}`);
  }
}

async function toggleConsoleUserDisabled(username, disabled) {
  try {
    const resp = await fetch(`/api/v1/users/${encodeURIComponent(username)}/disabled`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ disabled }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "更新账号状态失败");
      return;
    }
    showToast(disabled ? `账号 ${username} 已停用并强制下线` : `账号 ${username} 已恢复启用`);
    await loadConsoleUsers();
  } catch (err) {
    showToast(`更新账号状态异常: ${err}`);
  }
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
      closeZhDateTimePicker();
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
  state.activeItemGsd = null;
  state.activeItemRev = "";
  state.activeItemBbox = null;
  state.activeItemFootprintFc = null;
  syncEarthVectorScene();
  const card = $("inspector-card");
  if (card) card.classList.add("hidden");
}

function getCurrentMapViewportSpatialScope() {
  const earth = getEarth();
  if (!earth || !earth.isReady()) {
    return { bbox: null, intersects: null, onlineEligible: false, label: "" };
  }
  const cam = earth.getView();
  const camHeight = Number(cam?.height) || 8_800_000;

  // 高轨全球全景视角时直接检索全库，避免跨度超过 360°
  if (camHeight >= 12_500_000) {
    return { bbox: null, intersects: null, onlineEligible: false, label: "当前全景范围" };
  }

  // 在视口范围内采样 5×5 射线求交；若倾角较大出现地平线天空，则结合相机高度球面视场角平滑兜底
  const lons = [];
  const lats = [];
  const xs = [0.06, 0.28, 0.5, 0.72, 0.94];
  const ys = [0.08, 0.29, 0.5, 0.71, 0.92];
  for (const nx of xs) {
    for (const ny of ys) {
      const hit = earth.pickNormalized(nx, ny);
      if (hit && Number.isFinite(hit.longitude) && Number.isFinite(hit.latitude)) {
        lons.push(hit.longitude);
        lats.push(hit.latitude);
      }
    }
  }

  let w0;
  let s0;
  let e0;
  let n0;
  if (lons.length >= 9) {
    w0 = Math.min(...lons);
    e0 = Math.max(...lons);
    s0 = Math.min(...lats);
    n0 = Math.max(...lats);
  } else {
    const cLon = Number(cam.longitude) || 105.0;
    const cLat = Number(cam.latitude) || 33.5;
    const halfLatDeg = Math.min(72, Math.max(0.015, (camHeight * 0.82) / 111_320));
    const cosLat = Math.max(0.22, Math.cos((cLat * Math.PI) / 180));
    const halfLonDeg = Math.min(165, halfLatDeg / cosLat);
    w0 = cLon - halfLonDeg;
    e0 = cLon + halfLonDeg;
    s0 = cLat - halfLatDeg;
    n0 = cLat + halfLatDeg;
  }

  const lonSpan = e0 - w0;
  const s = Math.max(-90, Math.min(90, s0));
  const n = Math.max(-90, Math.min(90, n0));
  if (lonSpan <= 0 || n - s <= 0) {
    return { bbox: null, intersects: null, onlineEligible: false, label: "" };
  }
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

async function runSearch(opts = {}) {
  const isInitialLoad = Boolean(opts && opts.isInitialLoad === true);
  const reqSeq = ++state.searchSeq;
  state.earthSearchVectorsVisible = true;
  const summary = $("search-summary");
  summary.textContent = "检索中...";
  closeRegionSuggestPopover();

  if (state.activeMosaicDatasetCode) {
    state.activeMosaicDatasetCode = null;
    state.activeMosaicDatasetName = null;
    state.activeMosaicDatasetBbox = null;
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
    const localCount = state.searchHits.length;
    summary.textContent = `共 ${localCount} 景${regionSuffix}`;
    renderSearchResults();

    // 只要系统全局允许联网查询且用户勾选“联网查询”（未勾选“只看本地有原图”），无论本地是否已有命中结果，均执行联网查询并合并
    const systemAllowsOnline = state.health
      ? Boolean(state.health.online_search_enabled)
      : true;
    const userWantsOnline =
      !isInitialLoad &&
      systemAllowsOnline &&
      !$("f-local-only").checked &&
      Boolean($("f-auto-online")?.checked);

    if (userWantsOnline) {
      if (!onlineScopeEligible || (!payload.intersects && !payload.bbox)) {
        return;
      }

      const targetName = state.selectedRegion ? state.selectedRegion.name : "当前视野";
      if (localCount > 0) {
        summary.textContent = `本地 ${localCount} 景 · 正在联网查询…`;
      } else {
        summary.textContent = `正在联网查询 ${targetName}…`;
        $("results-list").innerHTML =
          `<div class="empty-hint">正在联网查询 ${escapeHtml(targetName)} 公开卫星目录…</div>`;
      }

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
        if (
          !state.searchHits.length ||
          (state.activeItemId && !state.matchedHitIds.has(state.activeItemId))
        ) {
          clearActiveSceneInspection();
        }
        const syncedCount = Number(discData.synced_count) || 0;
        if (syncedCount > 0) {
          refreshMvtTiles();
        }
        if (state.searchHits.length > 0) {
          summary.textContent = `共 ${state.searchHits.length} 景 · 已联网${regionSuffix}`;
        } else {
          summary.textContent = `未命中影像${regionSuffix}`;
        }
        renderSearchResults();
      } else if (localCount > 0) {
        summary.textContent = `共 ${localCount} 景 · 联网暂不可用${regionSuffix}`;
      } else {
        summary.textContent = `共 0 景${regionSuffix}`;
        $("results-list").innerHTML = `<div class="empty-hint">联网查询暂不可用（${escapeHtml(discData.error || `HTTP ${discResp.status}`)}）。</div>`;
      }
    }
  } catch (err) {
    summary.textContent = `检索异常: ${err}`;
  }
}

function formatCompactGsd(gsd) {
  if (gsd == null || !Number.isFinite(Number(gsd))) return null;
  const n = Number(gsd);
  if (n < 1) return `${parseFloat(n.toFixed(2))} m`;
  return `${parseFloat(n.toFixed(1))} m`;
}

function formatCompactPct(val) {
  if (val == null || !Number.isFinite(Number(val))) return null;
  const n = Number(val);
  if (n > 0 && n < 1) return n.toFixed(1);
  return String(parseFloat(n.toFixed(1)));
}

function formatCompactAreaKm2(area) {
  if (area == null || !Number.isFinite(Number(area))) return null;
  const n = Number(area);
  if (n >= 100) return `${Math.round(n).toLocaleString("en-US")} km²`;
  return `${parseFloat(n.toFixed(1))} km²`;
}

function renderSearchResults() {
  const wrap = $("results-list");
  if (!state.searchHits.length) {
    wrap.innerHTML = `<div class="empty-hint">当前过滤条件下未命中影像。</div>`;
    updateSelectionToolbar();
    applyActiveRasterLayers();
    syncEarthVectorScene();
    return;
  }

  wrap.innerHTML = state.searchHits
    .map((hit) => {
      const it = hit.item;
      const isLocal = it.availability_status === "LOCAL_ARCHIVE";
      const isActive = it.id === state.activeItemId;
      const isChecked = state.selectedIds.has(it.id);
      const acqFull = (it.acquisition_time || "").replace("T", " ").slice(0, 19);
      const acqShort = acqFull.slice(0, 16);

      const metricParts = [];
      if (it.satellite_id) metricParts.push(escapeHtml(it.satellite_id));
      const gsdStr = formatCompactGsd(it.gsd);
      if (gsdStr) metricParts.push(escapeHtml(gsdStr));
      if (it.cloud_cover != null) {
        const cp = formatCompactPct(it.cloud_cover);
        if (cp != null) metricParts.push(`云 ${escapeHtml(cp)}%`);
      } else if (String(it.sensor_type || "").toUpperCase() === "SAR") {
        metricParts.push("SAR");
      }
      const areaStr = formatCompactAreaKm2(it.area_km2);
      if (areaStr) metricParts.push(escapeHtml(areaStr));

      const metricsHtml = metricParts
        .map((p) => `<span>${p}</span>`)
        .join('<span class="scene-sep" aria-hidden="true">·</span>');

      const covPctStr =
        hit.aoi_coverage_pct != null ? formatCompactPct(hit.aoi_coverage_pct) : null;
      const covHtml =
        covPctStr != null
          ? `<span class="scene-sep" aria-hidden="true">·</span><span class="scene-cov-text">覆盖 ${escapeHtml(covPctStr)}%</span>`
          : "";

      const originTip = isLocal
        ? "本地已归档高清 COG 原图，支持切片渲染、波段组合与组建数据集"
        : "外部卫星编目记录（含时空范围与快视图，原图未入库）";
      const sensorShort = escapeHtml(labelSensor(it.sensor_type));
      const thumbHtml = it.has_quicklook
        ? `<img src="/api/v1/items/${encodeURIComponent(it.id)}/quicklook.webp" alt="" width="52" height="52" loading="lazy" data-fallback="${sensorShort}" />`
        : `<span class="scene-thumb-fallback">${sensorShort}</span>`;

      return `
        <article class="scene-card ${isActive ? "selected" : ""}" data-item-id="${escapeHtml(it.id)}">
          <div class="scene-thumb">${thumbHtml}</div>
          <div class="scene-body">
            <div class="scene-top">
              <div class="scene-title-group">
                <i class="insp-dot ${isLocal ? "is-local" : "is-remote"}" title="${originTip}" aria-hidden="true"></i>
                <span class="scene-title" translate="no" title="${escapeHtml(it.stac_id)}">${escapeHtml(it.stac_id)}</span>
              </div>
              <span class="scene-origin-text ${isLocal ? "is-local" : ""}" title="${originTip}">${isLocal ? "原图" : "目录"}</span>
            </div>
            <div class="scene-metrics">${metricsHtml}</div>
            <div class="scene-actions">
              <span class="scene-time-line" title="采集时间 ${escapeHtml(acqFull)} UTC">
                <span class="scene-time-mono" translate="no">${escapeHtml(acqShort)}</span>${covHtml}
              </span>
              <div class="scene-tools">
                <label class="scene-check-wrap" title="勾选加入数据集">
                  <input type="checkbox" class="chk-select-scene" data-id="${escapeHtml(it.id)}" ${isChecked ? "checked" : ""} aria-label="勾选影像 ${escapeHtml(it.stac_id)}" />
                </label>
              </div>
            </div>
          </div>
        </article>
      `;
    })
    .join("");

  wrap.querySelectorAll(".scene-card").forEach((card) => {
    card.addEventListener("click", (e) => {
      if (e.target.closest(".scene-tools")) return;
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

  wrap.querySelectorAll(".scene-thumb img").forEach((img) => {
    img.addEventListener("error", () => {
      const sensorLabel = img.dataset.fallback || "无预览";
      img.parentElement.innerHTML = `<span class="scene-thumb-fallback">${escapeHtml(sensorLabel)}</span>`;
    });
  });

  updateSelectionToolbar();
  applyActiveRasterLayers();
  syncEarthVectorScene();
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

/**
 * 根据影像物理空间分辨率 (GSD, m) 推导 EPSG:3857 Web Mercator 瓦片最大请求层级，
 * 保证约 2~3 倍丝滑超采样清晰度的同时避免在低分辨率卫星上无意义过度放大产生海量碎片请求。
 */
function maxZoomForGsd(gsdMeters) {
  const g = Number(gsdMeters);
  if (!Number.isFinite(g) || g <= 0) return 19;
  if (g <= 0.35) return 20;
  if (g <= 1.0) return 19;
  if (g <= 2.5) return 18;
  if (g <= 6.0) return 17;
  if (g <= 15.0) return 16;
  return 15;
}

function unionSceneBounds(scenes = [], fallbackBbox = null) {
  let west = Infinity;
  let south = Infinity;
  let east = -Infinity;
  let north = -Infinity;
  for (const sc of scenes) {
    const b = sc?.bbox;
    if (!Array.isArray(b) || b.length !== 4) continue;
    const [w, s, e, n] = b.map(Number);
    if ([w, s, e, n].some((v) => !Number.isFinite(v)) || e <= w || n <= s || e - w > 180) continue;
    if (w < west) west = w;
    if (s < south) south = s;
    if (e > east) east = e;
    if (n > north) north = n;
  }
  if (west < east && south < north) {
    return [west, south, east, north];
  }
  if (
    Array.isArray(fallbackBbox) &&
    fallbackBbox.length === 4 &&
    fallbackBbox[2] > fallbackBbox[0] &&
    fallbackBbox[3] > fallbackBbox[1] &&
    fallbackBbox[2] - fallbackBbox[0] <= 180
  ) {
    return fallbackBbox.map(Number);
  }
  return null;
}

function shortDatasetRevision(scenes = []) {
  let h = 2166136261;
  for (const sc of scenes) {
    const token = `${sc?.id || ""}:${sc?.file_size_bytes || 0}|`;
    for (let i = 0; i < token.length; i += 1) {
      h ^= token.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
  }
  return `${scenes.length}_${(h >>> 0).toString(16)}`;
}

function applyActiveRasterLayers() {
  const earth = getEarth();
  if (!earth) return;

  const qs = getCurrentRasterStyleQuery();
  const ampStyle = qs ? `&${qs.slice(1)}` : "";
  const showCog = $("chk-layer-cog") ? $("chk-layer-cog").checked : true;
  const showQuicklook = $("chk-layer-quicklook") ? $("chk-layer-quicklook").checked : true;
  // 标准 EPSG:3857 256x256 XYZ 四叉树透明瓦片叠加层（后端直通 cangling-tile Read-Through/Write-Back 持久化缓存）
  const tileOverlays = [];
  // 单张贴图仅保留给尚未拉取本地 COG 原图的外部检索快视图 (quicklook.webp)
  const imageOverlays = [];

  if (state.activeMosaicDatasetCode) {
    const localScenes = (state.activeMosaicScenes || []).filter(
      (s) =>
        s &&
        s.has_local_cog &&
        Array.isArray(s.bbox) &&
        s.bbox.length === 4 &&
        s.bbox[2] - s.bbox[0] <= 180
    );
    const qlOnlyScenes = (state.activeMosaicScenes || []).filter(
      (s) =>
        s &&
        !s.has_local_cog &&
        s.has_quicklook &&
        Array.isArray(s.bbox) &&
        s.bbox.length === 4 &&
        s.bbox[2] - s.bbox[0] <= 180
    );
    const dsCogBounds = unionSceneBounds(localScenes, state.activeMosaicDatasetBbox);
    const dsMinGsd = localScenes.reduce((acc, sc) => {
      const g = Number(sc?.gsd);
      return Number.isFinite(g) && g > 0 ? Math.min(acc, g) : acc;
    }, Infinity);

    if (showCog && localScenes.length > 0 && dsCogBounds) {
      const dsRev = shortDatasetRevision(localScenes);
      tileOverlays.push({
        id: `ds-${state.activeMosaicDatasetCode}`,
        visible: true,
        bounds: dsCogBounds,
        maxLevel: maxZoomForGsd(Number.isFinite(dsMinGsd) ? dsMinGsd : null),
        url: `/tiles/dataset/${encodeURIComponent(state.activeMosaicDatasetCode)}/{z}/{x}/{y}.webp?rev=${encodeURIComponent(dsRev)}${ampStyle}`,
      });
    } else if (localScenes.length === 0 && showQuicklook && qlOnlyScenes.length > 0) {
      for (const sc of qlOnlyScenes.slice(0, 8)) {
        imageOverlays.push({
          id: `dsql-${sc.id.slice(0, 20)}`,
          visible: true,
          polygon: bboxToEarthQuad(sc.bbox),
          url: `/api/v1/items/${encodeURIComponent(sc.id)}/quicklook.webp`,
        });
      }
    }

    if (
      state.activeItemId &&
      Array.isArray(state.activeItemBbox) &&
      state.activeItemBbox.length === 4 &&
      state.activeItemBbox[2] - state.activeItemBbox[0] <= 180
    ) {
      const alreadyInDatasetMosaic =
        showCog && localScenes.some((sc) => sc.id === state.activeItemId);
      if (!alreadyInDatasetMosaic) {
        if (state.activeItemHasLocalCog && showCog) {
          const revParam = state.activeItemRev
            ? `?rev=${encodeURIComponent(state.activeItemRev)}${ampStyle}`
            : qs;
          tileOverlays.push({
            id: `cog-${state.activeItemId}`,
            visible: true,
            bounds: state.activeItemBbox,
            maxLevel: maxZoomForGsd(state.activeItemGsd),
            url: `/tiles/raster/${encodeURIComponent(state.activeItemId)}/{z}/{x}/{y}.webp${revParam}`,
          });
        } else if (state.activeItemHasQuicklook && showQuicklook) {
          imageOverlays.push({
            id: `ql-act-${state.activeItemId}`,
            visible: true,
            polygon: bboxToEarthQuad(state.activeItemBbox),
            url: `/api/v1/items/${encodeURIComponent(state.activeItemId)}/quicklook.webp`,
          });
        }
      }
    }

    earth.setOverlayTileLayers?.(tileOverlays);
    earth.setImageOverlays(imageOverlays);
    if (state.overlaySwipeEnabled) {
      syncOverlaySwipeState();
    }
    return;
  }

  const bbox = state.activeItemBbox;
  const crossesAntimeridian = bbox && bbox[2] - bbox[0] > 180;
  if (state.activeItemId && Array.isArray(bbox) && bbox.length === 4 && !crossesAntimeridian) {
    if (state.activeItemHasLocalCog && showCog) {
      const revParam = state.activeItemRev
        ? `?rev=${encodeURIComponent(state.activeItemRev)}${ampStyle}`
        : qs;
      tileOverlays.push({
        id: `cog-${state.activeItemId}`,
        visible: true,
        bounds: bbox,
        maxLevel: maxZoomForGsd(state.activeItemGsd),
        url: `/tiles/raster/${encodeURIComponent(state.activeItemId)}/{z}/{x}/{y}.webp${revParam}`,
      });
    } else if (state.activeItemHasQuicklook && showQuicklook) {
      imageOverlays.push({
        id: `ql-act-${state.activeItemId}`,
        visible: true,
        polygon: bboxToEarthQuad(bbox),
        url: `/api/v1/items/${encodeURIComponent(state.activeItemId)}/quicklook.webp`,
      });
    }
  }

  earth.setOverlayTileLayers?.(tileOverlays);
  earth.setImageOverlays(imageOverlays);
  if (state.overlaySwipeEnabled) {
    syncOverlaySwipeState();
  }
}

let activeDatasetPullPollTimer = null;

function clearActiveDatasetPullPoll() {
  if (activeDatasetPullPollTimer) {
    clearTimeout(activeDatasetPullPollTimer);
    activeDatasetPullPollTimer = null;
  }
}

function scheduleActiveDatasetPullPoll(code, hasPulling) {
  clearActiveDatasetPullPoll();
  if (!hasPulling || !code) return;
  activeDatasetPullPollTimer = setTimeout(async () => {
    activeDatasetPullPollTimer = null;
    if (state.activeMosaicDatasetCode !== code || document.hidden) return;
    await activateDatasetMosaic(code, { preserveCamera: true, silent: true });
    loadIngestStats({ silent: true });
  }, 4000);
}

function formatDatasetAutoPullToastSuffix(ds) {
  const queued = Number(ds?.auto_pull_queued) || 0;
  const active = Number(ds?.auto_pull_active) || 0;
  if (queued > 0 && active > 0) {
    return ` · 已自动派发 ${queued} 景整景原图后台下载（另有 ${active} 景正在下载中）`;
  }
  if (queued > 0) {
    return ` · 已自动派发 ${queued} 景整景原图后台下载`;
  }
  if (active > 0) {
    return ` · ${active} 景原图正在后台下载队列中`;
  }
  return "";
}

async function activateDatasetMosaic(
  code,
  { toggleIfSame = false, preserveCamera = false, silent = false } = {}
) {
  if (toggleIfSame && state.activeMosaicDatasetCode === code) {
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
    const isSwitchingDataset = state.activeMosaicDatasetCode !== info.code;
    const keepInspectedSceneOnSilentPoll =
      silent &&
      !isSwitchingDataset &&
      Boolean(state.activeItemId) &&
      !$("inspector-card")?.classList.contains("hidden");
    if (!keepInspectedSceneOnSilentPoll) {
      state.activeItemId = null;
      state.activeItemHasLocalCog = false;
      state.activeItemHasQuicklook = false;
      state.activeItemBbox = null;
      state.activeItemFootprintFc = null;
      $("inspector-card").classList.add("hidden");
      document.querySelectorAll(".scene-card").forEach((el) => el.classList.remove("selected"));
    }

    // 确保“高清原图”图层勾选开启，避免用户之前手动取消勾选导致看不见原图
    if ($("chk-layer-cog") && !$("chk-layer-cog").checked) {
      $("chk-layer-cog").checked = true;
    }

    const scenes = Array.isArray(info.scenes) ? info.scenes : [];
    const localScenes = scenes.filter((s) => s && s.has_local_cog);
    const localCount = Number(info.localCogCount ?? localScenes.length) || 0;
    const remoteOnlyCount = Number(info.remoteOnlyCount) || 0;
    const pullingCount =
      Number(
        info.pullingCount ??
          scenes.filter((s) => s && !s.has_local_cog && Boolean(s.pull_job_status)).length
      ) || 0;
    const prevLocalCount = (state.activeMosaicScenes || []).filter(
      (s) => s && s.has_local_cog
    ).length;

    // 若历史记录仅保存了区划编码/名称而未写入 aoiGeojson，按区划编码或名称兜底拉取一次边界几何
    if (!info.aoiGeojson && (info.regionCode || info.regionName)) {
      try {
        const kw = info.regionCode || String(info.regionName).split("·").pop().trim();
        const sResp = await fetch(
          `/api/v1/admin/regions/search?q=${encodeURIComponent(kw)}&limit=6`
        );
        if (sResp.ok) {
          const sData = await sResp.json();
          const candidates = Array.isArray(sData.regions) ? sData.regions : [];
          const matched =
            candidates.find(
              (r) =>
                r.has_boundary &&
                ((info.regionCode && String(r.adcode) === String(info.regionCode)) ||
                  (info.regionName && r.display_name === info.regionName))
            ) || candidates.find((r) => r.has_boundary);
          if (matched) {
            const revQs = matched.revision
              ? `?revision=${encodeURIComponent(matched.revision)}`
              : "";
            const bResp = await fetch(`/api/v1/admin/regions/${matched.id}/boundary${revQs}`);
            if (bResp.ok) {
              const bData = await bResp.json();
              if (bData?.geometry) {
                info.aoiGeojson = bData.geometry;
              }
            }
          }
        }
      } catch {
        // ignore fallback region lookup error
      }
    }

    const regionBbox = computeGeojsonBbox(info.aoiGeojson);
    info.regionBbox = regionBbox;

    state.activeMosaicDatasetCode = info.code;
    state.activeMosaicDatasetName = info.name;
    state.activeMosaicDatasetBbox = Array.isArray(info.bbox) ? info.bbox : null;
    state.activeMosaicInfo = info;
    state.activeMosaicScenes = scenes;
    if (isSwitchingDataset) {
      state.mosaicInspectorTab = "scenes";
      state.mosaicScenesPage = 1;
      state.mosaicHistoryPage = 1;
      state.dsAddLocalOpen = false;
      state.dsAddLocalLoading = false;
      state.dsAddLocalCandidates = [];
      state.dsAddLocalQuery = "";
      state.dsAddLocalCheckedIds.clear();
      state.dsAddLocalScopeLabel = "";
      if ($("ds-add-local-query")) $("ds-add-local-query").value = "";
    }

    if (!keepInspectedSceneOnSilentPoll) {
      renderDatasetMosaicInspector(info);
    }

    // 先切换相机视角再执行 syncEarthVectorScene，避免近地视口裁剪框（clipBox）仍停留在旧区域而裁掉新数据集的区划轮廓
    if (!preserveCamera) {
      if (Array.isArray(regionBbox)) {
        flyEarthToBbox(regionBbox, { padFactor: 1.75 });
      } else if (localScenes.length >= 2 && Array.isArray(info.bbox)) {
        const unionLonSpan = Math.abs(info.bbox[2] - info.bbox[0]);
        const firstLonSpan = Math.max(
          1e-4,
          Math.abs(localScenes[0].bbox[2] - localScenes[0].bbox[0])
        );
        if (unionLonSpan > firstLonSpan * 3.2) {
          flyEarthToBbox(localScenes[0].bbox, { padFactor: 1.65 });
        } else {
          flyEarthToBbox(info.bbox, { padFactor: 1.35 });
        }
      } else if (info.bbox) {
        flyEarthToBbox(info.bbox, { padFactor: 1.55 });
      }
    }

    if (!silent || isSwitchingDataset || localCount !== prevLocalCount) {
      applyActiveRasterLayers();
      syncEarthVectorScene();
      loadModelDatasets({ preservePage: true });
    }
    scheduleActiveDatasetPullPoll(info.code, pullingCount > 0);
  } catch (err) {
    if (!silent) {
      showToast(`加载数据集镶嵌失败: ${err}`);
    }
  }
}

const INSP_CROSSHAIR_ICON =
  '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="8" cy="8" r="4.8"/><circle cx="8" cy="8" r="1.2" fill="currentColor" stroke="none"/><path d="M8 1.5v1.8M8 12.7v1.8M1.5 8h1.8M12.7 8h1.8"/></svg>';
const INSP_COPY_ICON =
  '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5.4" y="5.4" width="8.1" height="8.1" rx="1.2"/><path d="M3.6 10.6H3a1.2 1.2 0 0 1-1.2-1.2V3A1.2 1.2 0 0 1 3 1.8h6.4A1.2 1.2 0 0 1 10.6 3v.6"/></svg>';
const INSP_DOWNLOAD_ICON =
  '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.4v7.6M5.2 7.5 8 10.3l2.8-2.8M2.8 13.2h10.4"/></svg>';
const DS_EDIT_ICON =
  '<svg viewBox="0 0 16 16" width="13.5" height="13.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.9 2.6a1.4 1.4 0 0 1 2 2l-7.2 7.2-2.7.7.7-2.7 7.2-7.2Z"/><path d="M9.7 3.8l2 2"/></svg>';

function switchDatasetInspectorTab(tabName) {
  const validTab =
    tabName === "scenes" || tabName === "history" ? tabName : "info";
  state.mosaicInspectorTab = validTab;
  document.querySelectorAll("[data-ds-insp-tab]").forEach((btn) => {
    const active = btn.dataset.dsInspTab === validTab;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  const paneInfo = $("ds-insp-pane-info");
  const paneScenes = $("ds-insp-pane-scenes");
  const paneHist = $("ds-insp-pane-history");
  if (paneInfo) paneInfo.hidden = validTab !== "info";
  if (paneScenes) paneScenes.hidden = validTab !== "scenes";
  if (paneHist) paneHist.hidden = validTab !== "history";
}

function renderDatasetMosaicInspector(info) {
  const card = $("dataset-inspector-card");
  if (!card || !info) return;
  card.classList.remove("hidden");

  const scenes = Array.isArray(info.scenes) ? info.scenes : [];
  const activityLogs = Array.isArray(info.activityLogs) ? info.activityLogs : [];
  const localScenes = scenes.filter((s) => s && s.has_local_cog);
  const localCount = Number(info.localCogCount ?? localScenes.length) || 0;
  const remoteOnlyCount = Number(info.remoteOnlyCount) || 0;
  const pullingCount =
    Number(
      info.pullingCount ??
        scenes.filter((s) => s && !s.has_local_cog && Boolean(s.pull_job_status)).length
    ) || 0;

  const lockIconEl = $("ds-insp-lock-icon");
  if (lockIconEl) {
    lockIconEl.innerHTML = info.isFrozen ? LOCKED_VERSION_ICON : UNLOCKED_VERSION_ICON;
    lockIconEl.className = `insp-lead-icon ${info.isFrozen ? "is-locked" : "is-draft"}`;
    lockIconEl.title = info.isFrozen ? "已锁定版本" : "草稿未锁定";
  }
  const titleEl = $("ds-insp-title");
  if (titleEl) {
    titleEl.textContent = info.name || info.code;
    titleEl.title = info.name || info.code;
  }

  if ($("ds-insp-tab-scenes-count")) {
    $("ds-insp-tab-scenes-count").textContent = scenes.length > 0 ? String(scenes.length) : "0";
  }
  if ($("ds-insp-tab-history-count")) {
    $("ds-insp-tab-history-count").textContent =
      activityLogs.length > 0 ? String(activityLogs.length) : "";
  }
  switchDatasetInspectorTab(state.mosaicInspectorTab || "scenes");

  const ps = info.patchSpec || {};
  const tileSize = ps.tile_size || 512;
  const overlap = ps.overlap ?? 64;
  const fitTargetBbox =
    Array.isArray(info.regionBbox) && info.regionBbox.length === 4
      ? info.regionBbox
      : Array.isArray(info.bbox) && info.bbox.length === 4
        ? info.bbox
        : null;
  const bboxHtml =
    Array.isArray(info.bbox) && info.bbox.length === 4
      ? `<span class="insp-mono-num" translate="no">${escapeHtml(
          `${Number(info.bbox[0]).toFixed(4)}, ${Number(info.bbox[1]).toFixed(4)} → ${Number(
            info.bbox[2]
          ).toFixed(4)}, ${Number(info.bbox[3]).toFixed(4)}`
        )}</span>`
      : Array.isArray(info.regionBbox) && info.regionBbox.length === 4
        ? `<span class="insp-mono-num" translate="no">${escapeHtml(
            `${Number(info.regionBbox[0]).toFixed(4)}, ${Number(info.regionBbox[1]).toFixed(4)} → ${Number(
              info.regionBbox[2]
            ).toFixed(4)}, ${Number(info.regionBbox[3]).toFixed(4)}`
          )}</span> <span class="insp-dim">（区划范围）</span>`
        : `<span class="insp-dim">暂无空间范围</span>`;

  const canEditDataset =
    isAdminUser() ||
    info.myPermission === "owner" ||
    info.myPermission === "write" ||
    (state.authenticated && info.createdBy === state.username);
  const canDeleteDataset =
    isAdminUser() ||
    info.myPermission === "owner" ||
    Boolean(info.canManageSecurity) ||
    (state.authenticated && info.createdBy === state.username);

  const creatorText = info.createdBy || "admin";
  const createdAtText = formatDsDate(info.createdAt) || "";
  const visBadgeHtml = info.isPublic
    ? ` <span class="ds-open-mark">· 开放共享</span>`
    : ` <span class="insp-dim">· 私有</span>`;
  const createdMainHtml = createdAtText
    ? `${escapeHtml(creatorText)}${visBadgeHtml} <span class="insp-dim insp-mono-num">${escapeHtml(createdAtText)}</span>`
    : `${escapeHtml(creatorText)}${visBadgeHtml}`;
  const togglePublicBtnHtml = canEditDataset
    ? `<button type="button" id="btn-ds-quick-toggle-public" class="insp-row-toggle-btn" title="${
        info.isPublic ? "切换为私有数据集" : "切换为开放共享数据集"
      }">${info.isPublic ? "设为私有" : "设为共享"}</button>`
    : "";

  const shaCopyHtml = info.manifestSha256
    ? ` <button type="button" id="btn-ds-copy-sha" class="insp-inline-copy" translate="no" title="点击复制完整版本校验码 (${escapeHtml(
        info.manifestSha256
      )})">${escapeHtml(info.manifestSha256.slice(0, 10))}… ${INSP_COPY_ICON}</button>`
    : "";
  const lockStatusMainHtml = info.isFrozen
    ? `${escapeHtml(info.lockedBy ? `已锁定 · ${info.lockedBy}` : "已锁定版本")}${shaCopyHtml}`
    : `<span class="insp-dim">草稿未锁定</span>`;
  const toggleLockBtnHtml = canEditDataset
    ? `<button type="button" id="btn-ds-quick-toggle-lock" class="insp-row-toggle-btn" title="${
        info.isFrozen ? "解锁为草稿以便编辑或增删影像" : "锁定当前版本并生成确定性校验码"
      }">${info.isFrozen ? "解锁" : "锁定"}</button>`
    : "";

  const descRowHtml = info.description
    ? `<dt>备注</dt><dd>${escapeHtml(info.description)}</dd>`
    : "";

  const regionAreaStr =
    info.regionAreaKm2 != null ? formatCompactAreaKm2(info.regionAreaKm2) : null;
  const regionHtml =
    info.regionName || info.aoiGeojson
      ? `${escapeHtml(info.regionName || "已绑定空间范围")}${
          regionAreaStr
            ? ` <span class="insp-dim insp-mono-num">（${escapeHtml(regionAreaStr)}）</span>`
            : ""
        }`
      : `<span class="insp-dim">未绑定（可在“编辑”中关联行政区划）</span>`;

  const covHtml =
    info.coveragePct != null
      ? `覆盖度 <strong class="insp-mono-num">${escapeHtml(
          Number(info.coveragePct).toFixed(2)
        )}%</strong>`
      : `覆盖度 <span class="insp-dim">--</span>`;
  const ovlVal = info.overlapPct != null ? Number(info.overlapPct).toFixed(2) : "0.00";
  const ovlHtml = `重叠度 <strong class="insp-mono-num">${escapeHtml(ovlVal)}%</strong>`;

  const totalBytes = Number(info.totalSizeBytes) || 0;
  const totalSizeHtml =
    totalBytes > 0
      ? `<strong class="insp-mono-num">${escapeHtml(formatBytes(totalBytes))}${
          pullingCount > 0 ? `（另有 ${pullingCount} 景整景下载中…）` : ""
        }</strong>`
      : pullingCount > 0
        ? `<span class="insp-dim">正在后台自动拉取 ${pullingCount} 景整景原图…</span>`
        : Number(info.itemCount) > 0
          ? `<span class="insp-dim">0 B（外部目录未拉取原图）</span>`
          : `<span class="insp-dim">0 B</span>`;

  const codeCopyHtml = `<button type="button" id="btn-ds-copy-code" class="insp-inline-copy" translate="no" title="点击复制数据集编码 (${escapeHtml(
    info.code
  )})">${escapeHtml(info.code)} ${INSP_COPY_ICON}</button>`;

  $("ds-insp-meta-grid").innerHTML = `
    <dt>编码</dt>
    <dd>${codeCopyHtml}</dd>
    <dt>分类</dt>
    <dd>${escapeHtml(labelTaskType(info.taskType))}</dd>
    <dt>行政区划</dt>
    <dd>${regionHtml}</dd>
    <dt>覆盖 / 重叠</dt>
    <dd>${covHtml} <span class="insp-sep" aria-hidden="true">·</span> ${ovlHtml}</dd>
    <dt>总大小</dt>
    <dd>${totalSizeHtml}</dd>
    <dt>切片规格</dt>
    <dd>${escapeHtml(`${tileSize} × ${tileSize} px`)} <span class="insp-dim">（重叠 ${escapeHtml(String(overlap))} px）</span></dd>
    <dt>创建信息</dt>
    <dd class="insp-dd-row"><span class="insp-dd-row-main">${createdMainHtml}</span>${togglePublicBtnHtml}</dd>
    <dt>版本状态</dt>
    <dd class="insp-dd-row"><span class="insp-dd-row-main">${lockStatusMainHtml}</span>${toggleLockBtnHtml}</dd>
    <dt>空间四至</dt>
    <dd>${bboxHtml}</dd>
    ${descRowHtml}
  `;

  $("btn-ds-copy-code")?.addEventListener("click", async () => {
    await navigator.clipboard.writeText(info.code);
    showToast("已复制数据集编码");
  });

  if (info.manifestSha256) {
    $("btn-ds-copy-sha")?.addEventListener("click", async () => {
      await navigator.clipboard.writeText(info.manifestSha256);
      showToast("已复制数据集 SHA-256 版本校验码");
    });
  }

  $("btn-ds-quick-toggle-public")?.addEventListener("click", async (e) => {
    const btn = e.currentTarget;
    if (btn) btn.disabled = true;
    await quickToggleDatasetVisibility(info.code, !info.isPublic, btn);
  });

  $("btn-ds-quick-toggle-lock")?.addEventListener("click", async (e) => {
    const btn = e.currentTarget;
    if (btn) btn.disabled = true;
    await quickToggleDatasetLock(info.code, !info.isFrozen, btn);
  });

  const origin = window.location.origin;
  const qs = getCurrentRasterStyleQuery();
  const mosaicTileUrl = `${origin}/tiles/dataset/${info.code}/{z}/{x}/{y}.webp${qs}`;

  $("ds-insp-links").innerHTML = `
    ${
      fitTargetBbox
        ? `<button type="button" class="insp-icon-btn" id="btn-ds-insp-fit" aria-label="缩放视角至区划或全景范围" title="${
            Array.isArray(info.regionBbox) ? "定位至关联行政区划范围" : "缩放视角至拼接全景范围"
          }">${INSP_CROSSHAIR_ICON}</button>`
        : ""
    }
    <button type="button" class="insp-icon-btn" id="btn-ds-insp-copy-tile" aria-label="复制动态拼接切片地址" title="复制动态拼接 XYZ 瓦片地址">${INSP_COPY_ICON}</button>
    ${
      canEditDataset
        ? `<button type="button" class="insp-icon-btn" id="btn-ds-insp-edit" aria-label="编辑数据集" title="修改数据集参数、协作者与 AccessToken">${DS_EDIT_ICON}</button>`
        : ""
    }
    ${
      canDeleteDataset
        ? `<button type="button" class="insp-icon-btn is-danger" id="btn-ds-insp-delete" aria-label="删除数据集" title="删除数据集">${DS_TRASH_ICON}</button>`
        : ""
    }
  `;

  $("btn-ds-insp-fit")?.addEventListener("click", () => {
    if (Array.isArray(info.regionBbox) && info.regionBbox.length === 4) {
      flyEarthToBbox(info.regionBbox, { padFactor: 1.75 });
      syncEarthVectorScene();
    } else if (Array.isArray(info.bbox)) {
      flyEarthToBbox(info.bbox, { padFactor: 1.3 });
      syncEarthVectorScene();
    }
  });
  $("btn-ds-insp-copy-tile")?.addEventListener("click", async () => {
    await navigator.clipboard.writeText(mosaicTileUrl);
    showToast("已复制数据集动态拼接瓦片地址");
  });
  $("btn-ds-insp-edit")?.addEventListener("click", () => {
    openEditDatasetModal(info.code);
  });
  $("btn-ds-insp-delete")?.addEventListener("click", () => {
    openDeleteDatasetModal({
      code: info.code,
      name: info.name,
      is_frozen: Boolean(info.isFrozen),
      item_count: info.itemCount,
      created_by: info.createdBy || "admin",
    });
  });

  if ($("ds-insp-scenes-summary")) {
    if (pullingCount > 0) {
      const restUnpulled = Math.max(0, remoteOnlyCount - pullingCount);
      const restPart = restUnpulled > 0 ? ` · ${restUnpulled} 未下载` : "";
      $("ds-insp-scenes-summary").textContent = `共 ${scenes.length} 景（${localCount} 原图 · ${pullingCount} 整景下载中${restPart}）`;
    } else {
      $("ds-insp-scenes-summary").textContent =
        remoteOnlyCount > 0
          ? `共 ${scenes.length} 景（${localCount} 原图 · ${remoteOnlyCount} 未下载）`
          : `共 ${scenes.length} 景本地高清原图`;
    }
  }
  syncDatasetScenesAddPanelUi(canEditDataset, scenes.length);
  renderDatasetInspectorScenesPage(scenes);
  renderDatasetInspectorHistoryPage(activityLogs);
}

function formatSceneAcqDateTitle(iso, fallbackId = "") {
  if (!iso) return fallbackId || "未知获取日期";
  const raw = String(iso).trim();
  const m = raw.match(/^(\d{4}-\d{2}-\d{2})(?:[T ](\d{2}:\d{2})(?::(\d{2}))?)?/);
  if (!m) return raw.slice(0, 16) || fallbackId || "未知获取日期";
  const datePart = m[1];
  const hmPart = m[2] || "";
  const secPart = m[3] || "00";
  if (!hmPart || (hmPart === "00:00" && secPart === "00")) {
    return datePart;
  }
  return `${datePart} ${hmPart}`;
}

function getLocalCandSortButtonLabel(mode) {
  if (mode === "date_asc") return "日期 ↑";
  if (mode === "area_desc") return "面积 ↓";
  return "日期 ↓";
}

function syncDatasetScenesAddPanelUi(canManageScenes, memberCount = 0) {
  const plusBtn = $("btn-ds-scenes-add-toggle");
  const autoSortBtn = $("btn-ds-auto-sort");
  const panel = $("ds-scenes-add-panel");
  const memberHead = $("ds-insp-scenes-member-head");
  const listEl = $("ds-insp-scenes-list");
  const isFrozen = Boolean(state.activeMosaicInfo?.isFrozen);
  const canEditUnlocked = Boolean(canManageScenes && !isFrozen);
  if (plusBtn) {
    plusBtn.classList.toggle("hidden", !canEditUnlocked);
    const open = Boolean(state.dsAddLocalOpen && canEditUnlocked);
    plusBtn.classList.toggle("is-active", open);
    plusBtn.setAttribute("aria-expanded", open ? "true" : "false");
    plusBtn.title = open
      ? "收起本地影像检索面板"
      : "按关联行政区划检索并添加本地影像";
  }
  if (autoSortBtn) {
    autoSortBtn.classList.toggle("hidden", !(canEditUnlocked && memberCount > 1));
    autoSortBtn.disabled = Boolean(state.mosaicReorderBusy);
  }
  const showPanel = Boolean(state.dsAddLocalOpen && canEditUnlocked);
  panel?.classList.toggle("hidden", !showPanel);
  memberHead?.classList.toggle("hidden", !(showPanel && memberCount > 0));
  if (listEl) {
    listEl.classList.toggle("hidden", showPanel && memberCount === 0);
  }
  if (showPanel) {
    renderDatasetLocalCandidatesList();
  }
}

async function toggleDatasetLocalScenesAddPanel() {
  const info = state.activeMosaicInfo;
  if (!info) return;
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  state.dsAddLocalOpen = !state.dsAddLocalOpen;
  if (!state.dsAddLocalOpen) {
    if (
      state.activeItemId &&
      !(state.activeMosaicScenes || []).some((s) => String(s.id) === String(state.activeItemId))
    ) {
      restoreActiveDatasetInspector();
    }
    syncDatasetScenesAddPanelUi(true, (state.activeMosaicScenes || []).length);
    syncEarthVectorScene();
    return;
  }
  syncDatasetScenesAddPanelUi(true, (state.activeMosaicScenes || []).length);
  await searchLocalScenesForActiveDataset();
}

async function searchLocalScenesForActiveDataset() {
  const info = state.activeMosaicInfo;
  if (!info) return;
  state.dsAddLocalLoading = true;
  const shortRegion = info.regionName
    ? String(info.regionName).split("·").pop().trim()
    : "";
  const payload = {
    availability_status: "LOCAL_ARCHIVE",
    limit: 100,
  };
  if (info.aoiGeojson && info.aoiGeojson.type) {
    payload.intersects = info.aoiGeojson;
    state.dsAddLocalScopeLabel = shortRegion || "关联空间范围";
  } else if (Array.isArray(info.regionBbox) && info.regionBbox.length === 4) {
    payload.bbox = info.regionBbox;
    state.dsAddLocalScopeLabel = shortRegion || "关联区划范围";
  } else {
    const vp = getCurrentMapViewportSpatialScope();
    if (vp.intersects) {
      payload.intersects = vp.intersects;
      state.dsAddLocalScopeLabel = "当前地图视野（未绑定区划）";
    } else if (vp.bbox) {
      payload.bbox = vp.bbox;
      state.dsAddLocalScopeLabel = "当前地图视野（未绑定区划）";
    } else {
      state.dsAddLocalScopeLabel = "全库本地原图（未绑定区划）";
    }
  }
  renderDatasetLocalCandidatesList();

  try {
    const resp = await fetch("/api/v1/items/search", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const hits = await resp.json();
    if (!resp.ok || !Array.isArray(hits)) {
      state.dsAddLocalCandidates = [];
      state.dsAddLocalLoading = false;
      renderDatasetLocalCandidatesList(hits?.error || "检索本地影像失败");
      return;
    }
    const sorted = hits
      .filter((h) => h && h.item)
      .sort((a, b) => {
        const oa = Number(a.overlap_area_km2) || 0;
        const ob = Number(b.overlap_area_km2) || 0;
        if (Math.abs(ob - oa) > 0.01) return ob - oa;
        return (
          (Date.parse(b.item.acquisition_time || "") || 0) -
          (Date.parse(a.item.acquisition_time || "") || 0)
        );
      });
    state.dsAddLocalCandidates = sorted;
    const validIds = new Set(sorted.map((h) => String(h.item.id)));
    for (const cid of Array.from(state.dsAddLocalCheckedIds)) {
      if (!validIds.has(String(cid))) {
        state.dsAddLocalCheckedIds.delete(cid);
      }
    }
  } catch (err) {
    state.dsAddLocalCandidates = [];
    state.dsAddLocalLoading = false;
    renderDatasetLocalCandidatesList(`检索异常: ${err}`);
    return;
  }
  state.dsAddLocalLoading = false;
  renderDatasetLocalCandidatesList();
  syncEarthVectorScene();
}

function renderDatasetLocalCandidatesList(errorMsg = "") {
  const scopeEl = $("ds-add-local-scope");
  const batchBtn = $("btn-ds-add-local-batch");
  const sortBtn = $("btn-ds-add-local-sort");
  const listEl = $("ds-add-local-list");
  if (!listEl) return;

  if (sortBtn) {
    sortBtn.textContent = getLocalCandSortButtonLabel(state.dsAddLocalSort);
  }

  const existingIds = new Set((state.activeMosaicScenes || []).map((s) => String(s.id)));
  for (const cid of Array.from(state.dsAddLocalCheckedIds)) {
    if (existingIds.has(String(cid))) {
      state.dsAddLocalCheckedIds.delete(cid);
    }
  }

  if (state.dsAddLocalLoading) {
    if (scopeEl) {
      scopeEl.textContent = `${state.dsAddLocalScopeLabel || "关联区划"} · 正在检索本地影像…`;
    }
    batchBtn?.classList.add("hidden");
    listEl.innerHTML = `<div class="insp-empty-row">正在检索区划覆盖的本地高清影像…</div>`;
    return;
  }

  if (errorMsg) {
    if (scopeEl) scopeEl.textContent = state.dsAddLocalScopeLabel || "本地影像检索";
    batchBtn?.classList.add("hidden");
    listEl.innerHTML = `<div class="insp-empty-row">${escapeHtml(errorMsg)}</div>`;
    return;
  }

  const kw = (state.dsAddLocalQuery || "").trim().toLowerCase();
  const filtered = (state.dsAddLocalCandidates || []).filter((h) => {
    if (!kw) return true;
    const it = h.item;
    const acqStr = String(it.acquisition_time || "").toLowerCase();
    return (
      acqStr.includes(kw) ||
      String(it.stac_id || "").toLowerCase().includes(kw) ||
      String(it.satellite_id || "").toLowerCase().includes(kw) ||
      String(it.constellation || "").toLowerCase().includes(kw)
    );
  });

  const sortMode = state.dsAddLocalSort || "date_desc";
  const ordered = filtered.slice().sort((a, b) => {
    const aAdded = existingIds.has(String(a.item.id)) ? 1 : 0;
    const bAdded = existingIds.has(String(b.item.id)) ? 1 : 0;
    if (aAdded !== bAdded) return aAdded - bAdded;

    const ta = Date.parse(a.item.acquisition_time || "") || 0;
    const tb = Date.parse(b.item.acquisition_time || "") || 0;
    const oa = Number(a.overlap_area_km2) || 0;
    const ob = Number(b.overlap_area_km2) || 0;

    if (sortMode === "date_asc") {
      if (ta !== tb) return ta - tb;
      return ob - oa;
    }
    if (sortMode === "area_desc") {
      if (Math.abs(ob - oa) > 0.01) return ob - oa;
      return tb - ta;
    }
    if (ta !== tb) return tb - ta;
    return ob - oa;
  });

  const unaddedTotal = (state.dsAddLocalCandidates || []).filter(
    (h) => !existingIds.has(String(h.item.id))
  ).length;
  if (scopeEl) {
    const baseLabel = state.dsAddLocalScopeLabel || "本地原图";
    scopeEl.textContent = `${baseLabel} · 本地 ${state.dsAddLocalCandidates.length} 景（可添加 ${unaddedTotal}）`;
    scopeEl.title = scopeEl.textContent;
  }

  const checkedCount = state.dsAddLocalCheckedIds.size;
  if (batchBtn) {
    batchBtn.classList.toggle("hidden", checkedCount === 0);
    batchBtn.textContent = `添加所选 (${checkedCount})`;
  }

  if (!ordered.length) {
    listEl.innerHTML = `<div class="insp-empty-row">${
      kw
        ? `未找到匹配“${escapeHtml(state.dsAddLocalQuery.trim())}”的本地影像`
        : "当前区域暂无本地已入库高清影像"
    }</div>`;
    return;
  }

  listEl.innerHTML = ordered
    .map((h) => {
      const it = h.item;
      const idStr = String(it.id);
      const isAdded = existingIds.has(idStr);
      const isPreviewing = String(state.activeItemId || "") === idStr;
      const isChecked = state.dsAddLocalCheckedIds.has(idStr);
      const dateTitle = formatSceneAcqDateTitle(it.acquisition_time, it.stac_id);
      const satStr = it.satellite_id || it.constellation || "SAT";
      const gsdStr = it.gsd != null ? `${Number(it.gsd).toFixed(2)} m` : "-";
      const ovlKm2 =
        h.overlap_area_km2 != null && Number(h.overlap_area_km2) > 0
          ? ` · 覆盖 ${Number(h.overlap_area_km2).toFixed(1)} km²`
          : "";
      const subText = `${satStr} · ${gsdStr}${ovlKm2}`;
      const rowHoverTitle = `${
        isPreviewing ? "点击取消地图预览" : "点击在地图上预览该景影像"
      }（景号: ${it.stac_id}）`;
      const thumbHtml = it.has_quicklook
        ? `<img src="/api/v1/items/${encodeURIComponent(idStr)}/quicklook.webp" alt="" loading="lazy" data-sat-fb="${escapeHtml(
            satStr
          )}" />`
        : `<span class="ds-cand-thumb-fb">${escapeHtml(satStr.slice(0, 4))}</span>`;
      const statusHtml =
        isPreviewing || isAdded
          ? `<div class="ds-cand-status">${
              isPreviewing
                ? `<span class="ds-preview-ind"><i class="ds-preview-ind-dot" aria-hidden="true"></i>预览中</span>`
                : ""
            }${isAdded ? `<span class="ds-cand-added-tag">已添加</span>` : ""}</div>`
          : "";
      return `
        <div class="ds-local-cand-row${isPreviewing ? " is-previewing" : ""}${
          isAdded ? " is-added" : ""
        }" data-cand-preview="${escapeHtml(idStr)}" title="${escapeHtml(rowHoverTitle)}">
          <input type="checkbox" class="ds-cand-chk" data-cand-chk="${escapeHtml(idStr)}" ${
            isChecked || isAdded ? "checked" : ""
          } ${isAdded ? "disabled" : ""} aria-label="勾选 ${escapeHtml(dateTitle)}" />
          <div class="ds-cand-thumb">
            ${thumbHtml}
          </div>
          <div class="ds-cand-body">
            <span class="ds-cand-title is-mono" translate="no">${escapeHtml(dateTitle)}</span>
            <span class="ds-cand-sub" translate="no">${escapeHtml(subText)}</span>
          </div>
          ${statusHtml}
        </div>
      `;
    })
    .join("");

  listEl.querySelectorAll(".ds-cand-thumb img").forEach((img) => {
    img.addEventListener("error", () => {
      const fb = img.dataset.satFb || "IMG";
      if (img.parentElement) {
        img.parentElement.innerHTML = `<span class="ds-cand-thumb-fb">${escapeHtml(
          fb.slice(0, 4)
        )}</span>`;
      }
    });
  });

  listEl.querySelectorAll("[data-cand-chk]").forEach((chk) => {
    chk.addEventListener("click", (e) => {
      e.stopPropagation();
    });
    chk.addEventListener("change", (e) => {
      e.stopPropagation();
      const id = chk.dataset.candChk;
      if (chk.checked) state.dsAddLocalCheckedIds.add(id);
      else state.dsAddLocalCheckedIds.delete(id);
      const count = state.dsAddLocalCheckedIds.size;
      if (batchBtn) {
        batchBtn.classList.toggle("hidden", count === 0);
        batchBtn.textContent = `添加所选 (${count})`;
      }
    });
  });

  listEl.querySelectorAll(".ds-local-cand-row[data-cand-preview]").forEach((row) => {
    row.addEventListener("click", async (e) => {
      if (e.target.closest("[data-cand-chk]")) return;
      const id = row.dataset.candPreview;
      if (!id) return;
      if (String(state.activeItemId || "") === String(id)) {
        restoreActiveDatasetInspector();
        const rb = state.activeMosaicInfo?.regionBbox;
        if (Array.isArray(rb) && rb.length === 4) {
          flyEarthToBbox(rb, { padFactor: 1.75 });
          syncEarthVectorScene();
        }
        renderDatasetLocalCandidatesList();
        return;
      }
      await selectAndInspectScene(id, { flyTo: true, preserveDatasetMosaic: true });
      renderDatasetLocalCandidatesList();
    });
  });
}

async function addLocalScenesToActiveDataset(itemIds) {
  const info = state.activeMosaicInfo;
  if (!info || !Array.isArray(itemIds) || !itemIds.length) return;
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  const payload = { add_item_ids: itemIds };
  if (info.isFrozen) {
    const ok = await showConfirmDialog({
      title: "解锁数据集并添加影像",
      targetHtml: `<div>数据集：<strong>${escapeHtml(info.name || info.code)}</strong></div><div class="muted-text">待添加本地影像：${itemIds.length} 景</div>`,
      message:
        "该数据集当前处于“已锁定版本”状态。确认将其转为草稿并添加所选本地影像吗？",
      confirmLabel: "转为草稿并添加",
      danger: false,
    });
    if (!ok) {
      renderDatasetLocalCandidatesList();
      return;
    }
    payload.is_frozen = false;
  }

  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(info.code)}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const updated = await resp.json();
    if (!resp.ok) {
      showToast(updated.error || "添加影像到数据集失败");
      renderDatasetLocalCandidatesList();
      return;
    }
    for (const id of itemIds) {
      state.dsAddLocalCheckedIds.delete(String(id));
    }
    const covToast =
      updated.coverage_pct != null
        ? ` · 区划覆盖度 ${Number(updated.coverage_pct).toFixed(1)}%`
        : "";
    showToast(
      `已添加 ${itemIds.length} 景影像至「${updated.name || updated.code}」（共 ${updated.item_count} 景${covToast}）`
    );
    await activateDatasetMosaic(info.code, { preserveCamera: true });
    renderDatasetLocalCandidatesList();
  } catch (err) {
    showToast(`添加影像异常: ${err}`);
    renderDatasetLocalCandidatesList();
  }
}

async function quickToggleDatasetVisibility(code, targetPublic, btn) {
  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ is_public: Boolean(targetPublic) }),
    });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      if (resp.status === 401) {
        openModal("modal-login");
      }
      showToast(data.error || "切换共享/私有状态失败");
      if (btn) btn.disabled = false;
      return;
    }
    showToast(targetPublic ? "已切换为开放共享数据集" : "已切换为私有数据集");
    await activateDatasetMosaic(code, { preserveCamera: true });
    await loadModelDatasets({ preservePage: true });
  } catch (err) {
    showToast(`切换共享状态异常: ${err}`);
    if (btn) btn.disabled = false;
  }
}

async function quickToggleDatasetLock(code, targetFrozen, btn) {
  const endpoint = targetFrozen ? "freeze" : "unfreeze";
  try {
    const resp = await fetch(
      `/api/v1/model/datasets/${encodeURIComponent(code)}/${endpoint}`,
      {
        method: "POST",
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      if (resp.status === 401) {
        openModal("modal-login");
      }
      showToast(data.error || (targetFrozen ? "锁定数据集失败" : "解锁数据集失败"));
      if (btn) btn.disabled = false;
      return;
    }
    showToast(targetFrozen ? "数据集已锁定版本" : "数据集已解锁为草稿");
    await activateDatasetMosaic(code, { preserveCamera: true });
    await loadModelDatasets({ preservePage: true });
  } catch (err) {
    showToast(`${targetFrozen ? "锁定" : "解锁"}数据集异常: ${err}`);
    if (btn) btn.disabled = false;
  }
}

function getDatasetHistoryActionIcon(actionType) {
  switch (actionType) {
    case "CREATE":
      return {
        cls: "is-create",
        svg: '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="8" cy="8" r="5.8"/><path d="M8 5.2v5.6M5.2 8h5.6"/></svg>',
      };
    case "ADD_ITEMS":
      return {
        cls: "is-add",
        svg: '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.2" y="2.8" width="11.6" height="10.4" rx="1.4"/><path d="M8 5.4v5.2M5.4 8h5.2"/></svg>',
      };
    case "REMOVE_ITEMS":
      return {
        cls: "is-remove",
        svg: '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.2" y="2.8" width="11.6" height="10.4" rx="1.4"/><path d="M5.4 8h5.2"/></svg>',
      };
    case "REORDER_ITEMS":
      return {
        cls: "is-meta",
        svg: '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 4.2h6.6M2.5 8h4.8M2.5 11.8h3"/><path d="M12.2 3.4v9.2M9.9 10.2l2.3 2.3 2.3-2.3"/></svg>',
      };
    case "LOCK":
      return {
        cls: "is-lock",
        svg: LOCKED_VERSION_ICON,
      };
    case "UNLOCK":
      return {
        cls: "is-unlock",
        svg: UNLOCKED_VERSION_ICON,
      };
    case "SET_PUBLIC":
      return {
        cls: "is-public",
        svg: '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="8" cy="8" r="5.8"/><path d="M2.4 8h11.2M8 2.2c1.7 1.6 2.5 3.6 2.5 5.8S9.7 12.2 8 13.8c-1.7-1.6-2.5-3.6-2.5-5.8S6.3 3.8 8 2.2Z"/></svg>',
      };
    case "SET_PRIVATE":
      return {
        cls: "is-private",
        svg: '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.2 3.2 4.2v3.6c0 3.2 2 5.4 4.8 6.2 2.8-.8 4.8-3 4.8-6.2V4.2L8 2.2Z"/></svg>',
      };
    default:
      return {
        cls: "is-meta",
        svg: DS_EDIT_ICON,
      };
  }
}

function formatHistoryCompactTime(iso) {
  if (!iso) return "";
  const full = formatDsDate(iso);
  // 简化为 MM-DD HH:mm（跨年保留 YYYY-MM-DD HH:mm）
  const curYear = String(new Date().getFullYear());
  return full.startsWith(`${curYear}-`) ? full.slice(5) : full;
}

function buildCompactPaginationHtml(currentPage, totalPages, dataAttr) {
  const cur = Math.max(1, Math.min(totalPages, Number(currentPage) || 1));
  const btns = [];
  const pushPage = (p) => {
    btns.push(
      `<button type="button" class="ds-page-btn${
        p === cur ? " active" : ""
      }" ${dataAttr}="${p}">${p}</button>`
    );
  };
  const pushEllipsis = (dir) => {
    const target =
      dir === "prev" ? Math.max(1, cur - 5) : Math.min(totalPages, cur + 5);
    const label = dir === "prev" ? "向前跳 5 页" : "向后跳 5 页";
    const arrow = dir === "prev" ? "«" : "»";
    btns.push(
      `<button type="button" class="ds-page-btn ds-page-ellipsis" ${dataAttr}="${target}" title="${label}（第 ${target} 页）" aria-label="${label}"><span class="pg-dots">…</span><span class="pg-jump-arrow">${arrow}</span></button>`
    );
  };

  btns.push(
    `<button type="button" class="ds-page-btn ds-page-nav" ${dataAttr}="${cur - 1}" ${
      cur <= 1 ? "disabled" : ""
    } title="上一页" aria-label="上一页">‹</button>`
  );

  if (totalPages <= 6) {
    for (let p = 1; p <= totalPages; p += 1) {
      pushPage(p);
    }
  } else {
    let winStart;
    let winEnd;
    if (cur <= 3) {
      winStart = 1;
      winEnd = 4;
    } else if (cur >= totalPages - 2) {
      winStart = totalPages - 3;
      winEnd = totalPages;
    } else {
      winStart = cur - 1;
      winEnd = cur + 1;
    }

    if (winStart > 1) {
      pushPage(1);
      if (winStart === 3) {
        pushPage(2);
      } else if (winStart > 3) {
        pushEllipsis("prev");
      }
    }

    for (let p = winStart; p <= winEnd; p += 1) {
      pushPage(p);
    }

    if (winEnd < totalPages) {
      if (winEnd === totalPages - 2) {
        pushPage(totalPages - 1);
      } else if (winEnd < totalPages - 2) {
        pushEllipsis("next");
      }
      pushPage(totalPages);
    }
  }

  btns.push(
    `<button type="button" class="ds-page-btn ds-page-nav" ${dataAttr}="${cur + 1}" ${
      cur >= totalPages ? "disabled" : ""
    } title="下一页" aria-label="下一页">›</button>`
  );
  return btns.join("");
}

function renderDatasetInspectorHistoryPage(logs) {
  const listEl = $("ds-insp-history-list");
  const sumEl = $("ds-insp-history-summary");
  const pagWrap = $("ds-insp-history-pagination");
  const pageInfoEl = $("ds-insp-history-page-info");
  const pageCtrlEl = $("ds-insp-history-page-controls");
  if (!listEl) return;

  if (sumEl) {
    sumEl.textContent = logs.length > 0 ? `共 ${logs.length} 条` : "";
  }

  if (!logs.length) {
    listEl.innerHTML = `<div class="insp-empty-row">暂无历史变更记录</div>`;
    pagWrap?.classList.add("hidden");
    return;
  }

  const pageSize = state.mosaicHistoryPageSize || 5;
  const totalPages = Math.max(1, Math.ceil(logs.length / pageSize));
  if (state.mosaicHistoryPage > totalPages) state.mosaicHistoryPage = totalPages;
  if (state.mosaicHistoryPage < 1) state.mosaicHistoryPage = 1;

  const startIdx = (state.mosaicHistoryPage - 1) * pageSize;
  const slice = logs.slice(startIdx, startIdx + pageSize);

  listEl.innerHTML = slice
    .map((item) => {
      const icon = getDatasetHistoryActionIcon(item.action_type);
      const actor = item.actor || "admin";
      const timeStr = formatHistoryCompactTime(item.created_at);
      const metaStr = timeStr ? `${actor} · ${timeStr}` : actor;
      return `
        <div class="ds-history-row">
          <span class="ds-history-icon ${icon.cls}" aria-hidden="true">${icon.svg}</span>
          <div class="ds-history-body">
            <span class="ds-history-summary">${escapeHtml(item.summary || "")}</span>
            <span class="ds-history-meta" translate="no">${escapeHtml(metaStr)}</span>
          </div>
        </div>
      `;
    })
    .join("");

  if (!pagWrap || !pageInfoEl || !pageCtrlEl) return;
  if (totalPages <= 1) {
    pagWrap.classList.add("hidden");
    return;
  }

  pagWrap.classList.remove("hidden");
  pageInfoEl.textContent = `第 ${state.mosaicHistoryPage}/${totalPages} 页`;
  pageCtrlEl.innerHTML = buildCompactPaginationHtml(
    state.mosaicHistoryPage,
    totalPages,
    "data-insp-hist-page"
  );
  pageCtrlEl.querySelectorAll(".ds-page-btn").forEach((b) => {
    b.addEventListener("click", () => {
      const nextP = Number(b.dataset.inspHistPage);
      if (
        Number.isFinite(nextP) &&
        nextP >= 1 &&
        nextP <= totalPages &&
        nextP !== state.mosaicHistoryPage
      ) {
        state.mosaicHistoryPage = nextP;
        renderDatasetInspectorHistoryPage(logs);
      }
    });
  });
}

const DS_MOVE_UP_ICON =
  '<svg viewBox="0 0 16 16" width="12.5" height="12.5" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 12.6V3.6M4.4 7.1 8 3.5l3.6 3.6"/></svg>';
const DS_MOVE_DOWN_ICON =
  '<svg viewBox="0 0 16 16" width="12.5" height="12.5" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3.4v9M4.4 8.9 8 12.5l3.6-3.6"/></svg>';
const DS_DRAG_GRIP_ICON =
  '<svg viewBox="0 0 10 16" width="9" height="14" fill="currentColor" aria-hidden="true"><circle cx="3" cy="3.5" r="1.05"/><circle cx="7" cy="3.5" r="1.05"/><circle cx="3" cy="8" r="1.05"/><circle cx="7" cy="8" r="1.05"/><circle cx="3" cy="12.5" r="1.05"/><circle cx="7" cy="12.5" r="1.05"/></svg>';

async function persistDatasetScenesOrder({ autoSort = false, orderedIds = null } = {}) {
  const code = state.activeMosaicDatasetCode;
  if (!code || state.mosaicReorderBusy) return;
  state.mosaicReorderBusy = true;
  const autoBtn = $("btn-ds-auto-sort");
  if (autoBtn) autoBtn.disabled = true;

  try {
    const body = autoSort
      ? { auto_sort: true }
      : { auto_sort: false, item_ids: Array.isArray(orderedIds) ? orderedIds : [] };
    const resp = await fetch(
      `/api/v1/model/datasets/${encodeURIComponent(code)}/items/reorder`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || `调整影像镶嵌顺序失败 (HTTP ${resp.status})`);
      return;
    }
    await activateDatasetMosaic(code, { preserveCamera: true, silent: true });
    renderDatasetMosaicInspector(state.activeMosaicInfo);
    applyActiveRasterLayers();
    if (autoSort) {
      showToast(
        Number(data.changedCount) > 0
          ? "已自动重排镶嵌顺序（后拍摄在上 · 云多在下）"
          : "当前镶嵌顺序已是最优（后拍摄在上 · 云多在下）"
      );
    } else if (Number(data.changedCount) > 0) {
      showToast("已更新数据集影像镶嵌叠加顺序");
    }
  } catch (err) {
    showToast(`调整影像镶嵌顺序异常: ${err}`);
  } finally {
    state.mosaicReorderBusy = false;
    if (autoBtn) autoBtn.disabled = false;
  }
}

async function moveDatasetSceneAtIndex(fromIdx, toIdx) {
  const scenes = Array.isArray(state.activeMosaicScenes) ? state.activeMosaicScenes.slice() : [];
  if (
    fromIdx < 0 ||
    fromIdx >= scenes.length ||
    toIdx < 0 ||
    toIdx >= scenes.length ||
    fromIdx === toIdx
  ) {
    return;
  }
  const [moved] = scenes.splice(fromIdx, 1);
  scenes.splice(toIdx, 0, moved);
  // Optimistically reflect new mosaic stacking order in UI & globe tile revision immediately
  state.activeMosaicScenes = scenes;
  if (state.activeMosaicInfo) {
    state.activeMosaicInfo.scenes = scenes;
  }
  const pageSize = state.mosaicScenesPageSize || 10;
  state.mosaicScenesPage = Math.floor(toIdx / pageSize) + 1;
  renderDatasetInspectorScenesPage(scenes);
  applyActiveRasterLayers();
  await persistDatasetScenesOrder({
    autoSort: false,
    orderedIds: scenes.map((s) => s.id),
  });
}

function renderDatasetInspectorScenesPage(scenes) {
  const listEl = $("ds-insp-scenes-list");
  const pagWrap = $("ds-insp-scenes-pagination");
  const pageInfoEl = $("ds-insp-page-info");
  const pageCtrlEl = $("ds-insp-page-controls");
  if (!listEl) return;

  if (!scenes.length) {
    listEl.innerHTML = `<div class="insp-empty-row">暂无关联影像条目</div>`;
    pagWrap?.classList.add("hidden");
    return;
  }

  // 直接按持久化镶嵌叠加顺序（sort_order 0..N-1，第 1 项在镶嵌最顶层）展示，不再由前端重排覆盖真实层级
  const orderedScenes = scenes;

  const pageSize = state.mosaicScenesPageSize || 10;
  const totalPages = Math.max(1, Math.ceil(orderedScenes.length / pageSize));
  if (state.mosaicScenesPage > totalPages) state.mosaicScenesPage = totalPages;
  if (state.mosaicScenesPage < 1) state.mosaicScenesPage = 1;

  const startIdx = (state.mosaicScenesPage - 1) * pageSize;
  const pageSlice = orderedScenes.slice(startIdx, startIdx + pageSize);

  const canManageScenes =
    isAdminUser() ||
    state.activeMosaicInfo?.myPermission === "owner" ||
    state.activeMosaicInfo?.myPermission === "write" ||
    (state.authenticated && (state.activeMosaicInfo?.createdBy || "admin") === state.username);
  const isFrozen = Boolean(state.activeMosaicInfo?.isFrozen);
  const canReorder = Boolean(canManageScenes && !isFrozen && orderedScenes.length > 1);
  const canRemove = Boolean(canManageScenes && !isFrozen);

  listEl.innerHTML = pageSlice
    .map((sc, relIdx) => {
      const globalIdx = startIdx + relIdx;
      const layerNum = globalIdx + 1;
      const isPreviewing = String(state.activeItemId || "") === String(sc.id || "");
      const titleText = formatSceneAcqDateTitle(sc.acquisition_time, sc.stac_id);
      const satPart = sc.satellite_id ? `${sc.satellite_id} · ` : "";
      const gsdStr = sc.gsd != null ? `${Number(sc.gsd).toFixed(2)} m` : "-";
      const cloudVal = sc.cloud_cover != null ? Number(sc.cloud_cover) : NaN;
      const cloudPart = Number.isFinite(cloudVal)
        ? ` · 云 ${cloudVal % 1 === 0 ? cloudVal.toFixed(0) : cloudVal.toFixed(1)}%`
        : "";
      const isPulling = !sc.has_local_cog && Boolean(sc.pull_job_status);
      const pullPctText =
        isPulling && Number.isFinite(Number(sc.pull_progress_pct))
          ? ` · 下载中 ${Math.max(1, Math.min(99, Number(sc.pull_progress_pct)))}%`
          : isPulling
            ? " · 整景下载中"
            : "";
      const sizePart =
        sc.file_size_bytes != null && sc.file_size_bytes > 0
          ? ` · ${formatCompactBytes(sc.file_size_bytes)}`
          : pullPctText;
      const rowSubStr = `${satPart}${gsdStr}${cloudPart}${sizePart}`;
      const statusTitle = sc.has_local_cog
        ? "本地高清原图"
        : isPulling
          ? "正在后台自动拉取整景高清原图（可在“数据入库 → 任务队列”查看详情）"
          : "外部目录（未下载原图）";
      const dotClass = sc.has_local_cog
        ? "is-local"
        : isPulling
          ? "is-pulling"
          : "is-remote";
      const previewIndHtml = isPreviewing
        ? `<span class="ds-preview-ind"><i class="ds-preview-ind-dot" aria-hidden="true"></i>预览中</span>`
        : "";
      const gripHtml = canReorder
        ? `<span class="ds-scene-grip" title="按住拖拽调整镶嵌叠加顺序" aria-hidden="true">${DS_DRAG_GRIP_ICON}</span>`
        : "";
      const layerTitle =
        layerNum === 1
          ? "镶嵌第 1 层（最上层优先覆盖显示）"
          : `镶嵌第 ${layerNum} 层（数值越小图层越靠上）`;
      const orderBadgeHtml = `<span class="ds-scene-order-badge${
        layerNum === 1 ? " is-top-layer" : ""
      }" title="${layerTitle}" translate="no">${layerNum}</span>`;

      const reorderBtnsHtml = canReorder
        ? `<button type="button" class="scene-icon-btn ds-scene-move-btn btn-ds-scene-move-up" data-idx="${globalIdx}" ${
            globalIdx === 0 ? "disabled" : ""
          } title="上移一层（提升镶嵌覆盖层级）" aria-label="上移 ${escapeHtml(
            titleText
          )}">${DS_MOVE_UP_ICON}</button><button type="button" class="scene-icon-btn ds-scene-move-btn btn-ds-scene-move-down" data-idx="${globalIdx}" ${
            globalIdx === orderedScenes.length - 1 ? "disabled" : ""
          } title="下移一层（降低镶嵌覆盖层级）" aria-label="下移 ${escapeHtml(
            titleText
          )}">${DS_MOVE_DOWN_ICON}</button>`
        : "";

      const removeBtnHtml = canRemove
        ? `<button type="button" class="scene-icon-btn ds-scene-remove-btn btn-ds-scene-remove" data-scene-id="${escapeHtml(
            sc.id
          )}" data-scene-stac="${escapeHtml(
            sc.stac_id
          )}" title="从数据集中移除该影像（仅解除关联，不删除库内原图）" aria-label="从数据集中移除 ${escapeHtml(
            titleText
          )}">${DS_TRASH_ICON}</button>`
        : "";
      const actionsWrapHtml =
        reorderBtnsHtml || removeBtnHtml
          ? `<div class="ds-scene-row-actions">${reorderBtnsHtml}${removeBtnHtml}</div>`
          : "";

      return `
        <div class="insp-flat-row ds-scene-row-wrap${isPreviewing ? " is-previewing" : ""}${
          canReorder ? " is-draggable" : ""
        }" data-idx="${globalIdx}" ${canReorder ? 'draggable="true"' : ""}>
          ${gripHtml}
          <button type="button" class="ds-scene-fly-hit btn-ds-scene-fly" data-idx="${globalIdx}" title="点击预览/定位（镶嵌第 ${layerNum} 层 · 景号: ${escapeHtml(
            sc.stac_id
          )} · ${statusTitle}）">
            ${orderBadgeHtml}
            <span class="insp-dot ${dotClass}" title="${statusTitle}"></span>
            <span class="insp-row-body">
              <span class="insp-row-top">
                <span class="insp-row-title is-mono" translate="no">${escapeHtml(titleText)}</span>
                ${previewIndHtml}
              </span>
              <span class="insp-row-sub is-mono" translate="no">${escapeHtml(rowSubStr)}</span>
            </span>
          </button>
          ${actionsWrapHtml}
        </div>
      `;
    })
    .join("");

  listEl.querySelectorAll(".btn-ds-scene-fly").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const sc = orderedScenes[Number(btn.dataset.idx)];
      if (!sc) return;
      if (sc.id && String(state.activeItemId || "") === String(sc.id)) {
        restoreActiveDatasetInspector();
        renderDatasetInspectorScenesPage(orderedScenes);
        return;
      }
      if (sc.id) {
        await selectAndInspectScene(sc.id, { flyTo: true, preserveDatasetMosaic: true });
        renderDatasetInspectorScenesPage(orderedScenes);
      } else if (Array.isArray(sc.bbox)) {
        flyEarthToBbox(sc.bbox, { padFactor: 1.55 });
      }
    });
  });

  if (canReorder) {
    listEl.querySelectorAll(".btn-ds-scene-move-up").forEach((btn) => {
      btn.addEventListener("click", async (e) => {
        e.stopPropagation();
        const idx = Number(btn.dataset.idx);
        if (Number.isFinite(idx) && idx > 0) {
          await moveDatasetSceneAtIndex(idx, idx - 1);
        }
      });
    });
    listEl.querySelectorAll(".btn-ds-scene-move-down").forEach((btn) => {
      btn.addEventListener("click", async (e) => {
        e.stopPropagation();
        const idx = Number(btn.dataset.idx);
        if (Number.isFinite(idx) && idx < orderedScenes.length - 1) {
          await moveDatasetSceneAtIndex(idx, idx + 1);
        }
      });
    });

    let dragFromIdx = null;
    const clearDropMarkers = () => {
      listEl.querySelectorAll(".ds-scene-row-wrap").forEach((el) => {
        el.classList.remove("is-drop-above", "is-drop-below", "is-dragging");
      });
    };
    listEl.querySelectorAll(".ds-scene-row-wrap.is-draggable").forEach((rowEl) => {
      rowEl.addEventListener("dragstart", (e) => {
        dragFromIdx = Number(rowEl.dataset.idx);
        rowEl.classList.add("is-dragging");
        if (e.dataTransfer) {
          e.dataTransfer.effectAllowed = "move";
          e.dataTransfer.setData("text/plain", String(dragFromIdx));
        }
      });
      rowEl.addEventListener("dragend", () => {
        dragFromIdx = null;
        clearDropMarkers();
      });
      rowEl.addEventListener("dragover", (e) => {
        if (dragFromIdx == null) return;
        e.preventDefault();
        if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
        const overIdx = Number(rowEl.dataset.idx);
        listEl.querySelectorAll(".ds-scene-row-wrap").forEach((el) => {
          el.classList.remove("is-drop-above", "is-drop-below");
        });
        if (!Number.isFinite(overIdx) || overIdx === dragFromIdx) return;
        const rect = rowEl.getBoundingClientRect();
        const isLowerHalf = e.clientY > rect.top + rect.height / 2;
        rowEl.classList.add(isLowerHalf ? "is-drop-below" : "is-drop-above");
      });
      rowEl.addEventListener("dragleave", () => {
        rowEl.classList.remove("is-drop-above", "is-drop-below");
      });
      rowEl.addEventListener("drop", async (e) => {
        e.preventDefault();
        const fromIdx =
          dragFromIdx != null
            ? dragFromIdx
            : Number(e.dataTransfer?.getData("text/plain"));
        const overIdx = Number(rowEl.dataset.idx);
        const rect = rowEl.getBoundingClientRect();
        const isLowerHalf = e.clientY > rect.top + rect.height / 2;
        clearDropMarkers();
        dragFromIdx = null;
        if (!Number.isFinite(fromIdx) || !Number.isFinite(overIdx) || fromIdx === overIdx) {
          return;
        }
        let targetIdx = isLowerHalf ? overIdx + 1 : overIdx;
        if (fromIdx < targetIdx) {
          targetIdx -= 1;
        }
        targetIdx = Math.max(0, Math.min(orderedScenes.length - 1, targetIdx));
        if (targetIdx !== fromIdx) {
          await moveDatasetSceneAtIndex(fromIdx, targetIdx);
        }
      });
    });
  }

  listEl.querySelectorAll(".btn-ds-scene-remove").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const info = state.activeMosaicInfo;
      if (!info) return;
      await removeSingleSceneFromDataset(info, btn.dataset.sceneId, btn.dataset.sceneStac);
    });
  });

  if (!pagWrap || !pageInfoEl || !pageCtrlEl) return;
  if (totalPages <= 1) {
    pagWrap.classList.add("hidden");
    return;
  }

  pagWrap.classList.remove("hidden");
  pageInfoEl.textContent = `第 ${state.mosaicScenesPage}/${totalPages} 页`;
  pageCtrlEl.innerHTML = buildCompactPaginationHtml(
    state.mosaicScenesPage,
    totalPages,
    "data-insp-scene-page"
  );

  pageCtrlEl.querySelectorAll(".ds-page-btn").forEach((b) => {
    b.addEventListener("click", () => {
      const nextP = Number(b.dataset.inspScenePage);
      if (
        Number.isFinite(nextP) &&
        nextP >= 1 &&
        nextP <= totalPages &&
        nextP !== state.mosaicScenesPage
      ) {
        state.mosaicScenesPage = nextP;
        renderDatasetInspectorScenesPage(scenes);
      }
    });
  });
}

function exitDatasetMosaic() {
  clearActiveDatasetPullPoll();
  state.activeMosaicDatasetCode = null;
  state.activeMosaicDatasetName = null;
  state.activeMosaicDatasetBbox = null;
  state.activeMosaicInfo = null;
  state.activeMosaicScenes = [];
  state.mosaicScenesPage = 1;
  state.dsAddLocalOpen = false;
  state.dsAddLocalLoading = false;
  state.dsAddLocalCandidates = [];
  state.dsAddLocalQuery = "";
  state.dsAddLocalCheckedIds.clear();
  state.dsAddLocalScopeLabel = "";
  state.activeItemId = null;
  state.activeItemBbox = null;
  state.activeItemFootprintFc = null;
  state.activeItemHasLocalCog = false;
  state.activeItemHasQuicklook = false;
  state.activeItemGsd = null;
  state.activeItemRev = "";
  $("dataset-inspector-card")?.classList.add("hidden");
  $("inspector-card")?.classList.add("hidden");
  applyActiveRasterLayers();
  syncEarthVectorScene();
  loadModelDatasets();
}

function updateSelectionToolbar() {
  const count = state.selectedIds.size;
  $("selected-count").textContent = String(count);
  $("btn-open-create-ds").disabled = count === 0;
  const hasHits = state.searchHits.length > 0;
  const allSelected =
    hasHits && state.searchHits.every((h) => state.selectedIds.has(h.item.id));
  const selectAllBtn = $("btn-select-all");
  if (selectAllBtn) {
    selectAllBtn.disabled = !hasHits || allSelected;
  }
  const unselectAllBtn = $("btn-unselect-all");
  if (unselectAllBtn) {
    unselectAllBtn.disabled = count === 0;
  }
}

async function selectAndInspectScene(
  itemId,
  { flyTo = true, preserveDatasetMosaic = false } = {}
) {
  if (state.activeMosaicDatasetCode && !preserveDatasetMosaic) {
    clearActiveDatasetPullPoll();
    state.activeMosaicDatasetCode = null;
    state.activeMosaicDatasetName = null;
    state.activeMosaicDatasetBbox = null;
    state.activeMosaicInfo = null;
    state.activeMosaicScenes = [];
    $("dataset-inspector-card")?.classList.add("hidden");
  }
  state.activeItemId = itemId;
  document.querySelectorAll(".scene-card").forEach((el) => {
    el.classList.toggle("selected", el.dataset.itemId === itemId);
  });

  try {
    const [detailResp, fpResp] = await Promise.all([
      fetch(`/api/v1/items/${encodeURIComponent(itemId)}`),
      fetch(`/api/v1/items/${encodeURIComponent(itemId)}/footprint.geojson`),
    ]);
    if (!detailResp.ok) return;
    const { item, assets, offerings } = await detailResp.json();

    state.activeItemFootprintFc = fpResp.ok ? await fpResp.json() : null;
    const bbox = item.bbox;
    if (flyTo && bbox) {
      flyEarthToBbox(bbox, { padFactor: 2.15 });
    }
    syncEarthVectorScene();

    const primaryCogAsset =
      assets.find(
        (a) =>
          (a.storage_backend === "POSIX_SHARED" || a.storage_backend === "S3_INTERNAL") &&
          a.asset_key === "visual_cog"
      ) ||
      assets.find(
        (a) =>
          (a.storage_backend === "POSIX_SHARED" || a.storage_backend === "S3_INTERNAL") &&
          ["analytic_cog", "raw_archive"].includes(a.asset_key)
      );
    const hasLocalCog = Boolean(primaryCogAsset);
    state.activeItemHasLocalCog = hasLocalCog;
    state.activeItemHasQuicklook = Boolean(item.has_quicklook);
    state.activeItemGsd = Number.isFinite(Number(item.gsd)) ? Number(item.gsd) : null;
    state.activeItemRev = primaryCogAsset?.checksum_sha256
      ? String(primaryCogAsset.checksum_sha256).slice(0, 8)
      : "";
    state.activeItemBbox = bbox || null;
    applyActiveRasterLayers();

    renderInspectorDrawer(item, assets, offerings || [], hasLocalCog);
  } catch (err) {
    showToast(`加载影像详情失败: ${err}`);
  }
}

function renderInspectorDrawer(item, assets, offerings, hasLocalCog) {
  const card = $("inspector-card");
  card.classList.remove("hidden");

  const isLocal = item.availability_status === "LOCAL_ARCHIVE";
  const dot = $("insp-status-dot");
  if (dot) {
    dot.className = `insp-dot ${isLocal ? "is-local" : "is-remote"}`;
    dot.title = isLocal ? "本地有原图" : "外部目录（未下载原图）";
  }

  const titleEl = $("insp-title");
  if (titleEl) {
    titleEl.textContent = item.stac_id;
    titleEl.title = item.stac_id;
  }

  const sublineEl = $("insp-subline");
  if (sublineEl) {
    sublineEl.innerHTML = `
      <span>${escapeHtml(isLocal ? "本地有原图" : "外部目录")}</span>
      <span class="insp-sep" aria-hidden="true">·</span>
      <span>${escapeHtml(labelSensor(item.sensor_type))}</span>
      <span class="insp-sep" aria-hidden="true">·</span>
      <span>${escapeHtml(labelProductLevel(item.product_level))}</span>
    `;
  }

  const gsdVal = item.gsd != null ? `${Number(item.gsd).toFixed(2)} m` : "-";
  const areaVal = item.area_km2 != null ? `${Number(item.area_km2).toFixed(1)} km²` : "-";
  const cloudVal = item.cloud_cover != null ? `${Number(item.cloud_cover).toFixed(1)}%` : "无";
  const nadirVal = item.off_nadir != null ? `${Number(item.off_nadir).toFixed(1)}°` : "-";

  $("insp-meta-grid").innerHTML = `
    <dt>卫星载荷</dt>
    <dd>${escapeHtml(labelConstellation(item.constellation))} <span class="insp-dim">/ ${escapeHtml(item.satellite_id)}</span></dd>
    <dt>拍摄时间</dt>
    <dd class="insp-mono-num">${escapeHtml((item.acquisition_time || "").slice(0, 19).replace("T", " "))}</dd>
    <dt>空间指标</dt>
    <dd>${escapeHtml(gsdVal)} <span class="insp-dim">· 面积 ${escapeHtml(areaVal)}</span></dd>
    <dt>云量侧摆</dt>
    <dd>云量 ${escapeHtml(cloudVal)} <span class="insp-dim">· 侧视 ${escapeHtml(nadirVal)}</span></dd>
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
    ${
      canPullRemote
        ? `<button type="button" class="insp-tool-btn is-accent" id="btn-open-pull">${INSP_DOWNLOAD_ICON}<span>拉取原图入库</span></button>`
        : ""
    }
    ${
      Array.isArray(item.bbox)
        ? `<button type="button" class="insp-tool-btn is-primary" id="btn-insp-scene-fit" title="定位到该影像范围">${INSP_CROSSHAIR_ICON}<span>定位</span></button>`
        : ""
    }
    ${
      hasLocalCog
        ? `<button type="button" class="insp-tool-btn" id="btn-copy-xyz" title="复制高清 XYZ 切片地址">${INSP_COPY_ICON}<span>复制切片</span></button>`
        : ""
    }
    ${
      hasLocalCog
        ? `<button type="button" class="insp-tool-btn" id="btn-view-rs" title="查看推理服务原图直读参数"><span>直读参数</span></button>`
        : ""
    }
    <span class="insp-tool-end">
      ${
        isAdminUser()
          ? `<button type="button" class="insp-icon-btn is-danger" id="btn-insp-delete-item" title="管理员删除该景影像及受管文件" aria-label="删除影像" style="color:#f85149;"><svg viewBox="0 0 16 16" width="14" height="14" fill="currentColor" aria-hidden="true"><path d="M11 1.75V3h2.25a.75.75 0 0 1 0 1.5H2.75a.75.75 0 0 1 0-1.5H5V1.75C5 .784 5.784 0 6.75 0h2.5C10.216 0 11 .784 11 1.75ZM4.496 6.675l.66 6.6a.25.25 0 0 0 .249.225h5.19a.25.25 0 0 0 .249-.225l.66-6.6a.75.75 0 0 1 1.492.149l-.66 6.6A1.748 1.748 0 0 1 10.595 15h-5.19a1.75 1.75 0 0 1-1.741-1.575l-.66-6.6a.75.75 0 1 1 1.492-.15ZM6.5 1.75V3h3V1.75a.25.25 0 0 0-.25-.25h-2.5a.25.25 0 0 0-.25.25Z"/></svg></button>`
          : ""
      }
      <button type="button" class="insp-icon-btn" id="btn-insp-stac" title="查看原始 STAC 元数据" aria-label="查看原始元数据">${METADATA_SVG_ICON}</button>
    </span>
  `;

  if (canPullRemote) {
    $("btn-open-pull").onclick = () => openRemotePullModal(item, assets);
  }
  if ($("btn-insp-scene-fit")) {
    $("btn-insp-scene-fit").onclick = () => {
      if (Array.isArray(item.bbox)) {
        flyEarthToBbox(item.bbox, { padFactor: 2.0 });
      }
    };
  }
  if ($("btn-insp-delete-item")) {
    $("btn-insp-delete-item").onclick = async () => {
      const ok = await showConfirmDialog({
        title: "永久删除编目影像",
        targetHtml: `<strong translate="no">${escapeHtml(item.stac_id)}</strong>`,
        bodyHtml:
          `此操作不可撤销，将执行以下步骤：<br/>` +
          `1. 删除编目数据库中的影像与全部资产记录（删除后可重新导入同一压缩包）；<br/>` +
          `2. 清理受管存储中的 COG / 快视图 / 精度报告等物理文件；<br/>` +
          `3. 自动从所有包含该景的模型数据集中移除关联并重算统计。`,
        confirmLabel: "永久删除",
        danger: true,
      });
      if (!ok) return;
      const btn = $("btn-insp-delete-item");
      btn.disabled = true;
      try {
        const resp = await fetch(`/api/v1/items/${encodeURIComponent(item.id)}`, {
          method: "DELETE",
          credentials: "same-origin",
        });
        const data = await resp.json().catch(() => ({}));
        if (!resp.ok) {
          throw new Error(data.error || `删除失败 (HTTP ${resp.status})`);
        }
        $("inspector-card")?.classList.add("hidden");
        if (state.activeItemId === item.id) {
          state.activeItemId = null;
          state.activeItemBbox = null;
          state.activeItemHasLocalCog = false;
          state.activeItemHasQuicklook = false;
          state.activeItemGsd = null;
          state.activeItemRev = "";
        }
        if (Array.isArray(state.items)) {
          state.items = state.items.filter((x) => x && x.id !== item.id);
        }
        if (state.selectedIds && typeof state.selectedIds.delete === "function") {
          state.selectedIds.delete(item.id);
        }
        applyActiveRasterLayers();
        if (typeof syncEarthVectorOverlays === "function") {
          syncEarthVectorOverlays();
        }
        await runSearch({ preserveCamera: true });
        if (state.activeMosaicDatasetCode) {
          await activateDatasetMosaic(state.activeMosaicDatasetCode, {
            preserveCamera: true,
            silent: true,
          });
        }
        await loadModelDatasets({ preservePage: true });
        const suffix =
          data.affectedDatasetsCount > 0
            ? `，已同步更新 ${data.affectedDatasetsCount} 个数据集`
            : "";
        showToast(
          `已删除影像 ${item.stac_id}（清理 ${data.removedFilesCount ?? 0} 个受管文件${suffix}）`
        );
      } catch (err) {
        showToast(err.message || "删除影像失败", true);
        btn.disabled = false;
      }
    };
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

function normalizeBandDataTypeLabel(rawType) {
  const s = String(rawType || "").trim();
  if (!s || s === "Unknown") return "";
  if (s === "Byte_RGBA" || s.toLowerCase() === "byte" || s.toLowerCase() === "uint8") {
    return "UInt8";
  }
  if (s.toLowerCase() === "uint16") return "UInt16";
  if (s.toLowerCase() === "int16") return "Int16";
  if (s.toLowerCase() === "uint32") return "UInt32";
  if (s.toLowerCase() === "int32") return "Int32";
  if (s.toLowerCase() === "float32") return "Float32";
  if (s.toLowerCase() === "float64") return "Float64";
  return s;
}

function bandSwatchClass(commonName = "", label = "") {
  const c = String(commonName || "").toLowerCase();
  const l = String(label || "");
  if (c === "blue" || l.includes("蓝")) return "is-blue";
  if (c === "green" || l.includes("绿")) return "is-green";
  if (c === "red" || c === "rededge" || l.includes("红")) return "is-red";
  if (c.startsWith("nir") || l.includes("近红外")) return "is-nir";
  if (c.startsWith("swir") || l.includes("短波红外")) return "is-swir";
  if (c === "alpha" || c === "mask" || c === "gray" || l.includes("透明") || l.includes("掩膜")) {
    return "is-alpha";
  }
  return "";
}

const REMOTE_SINGLE_BAND_KEY_HINTS = {
  red: { common_name: "red", label: "红光(B04)" },
  B04: { common_name: "red", label: "红光(B04)" },
  green: { common_name: "green", label: "绿光(B03)" },
  B03: { common_name: "green", label: "绿光(B03)" },
  blue: { common_name: "blue", label: "蓝光(B02)" },
  B02: { common_name: "blue", label: "蓝光(B02)" },
  nir: { common_name: "nir", label: "近红外(B08)" },
  B08: { common_name: "nir", label: "近红外(B08)" },
  vv: { common_name: "vv", label: "VV 极化" },
  vh: { common_name: "vh", label: "VH 极化" },
};

function buildAssetTiffBandSummary(asset) {
  if (!asset) return null;
  const mime = String(asset.mime_type || "").toLowerCase();
  const href = String(asset.href || "").toLowerCase().split("?")[0];
  const isTiff = mime.includes("tiff") || href.endsWith(".tif") || href.endsWith(".tiff");
  if (!isTiff && !asset.raster_meta) return null;

  const rm = asset.raster_meta && typeof asset.raster_meta === "object" ? asset.raster_meta : null;
  const extra =
    asset.extra_metadata && typeof asset.extra_metadata === "object" ? asset.extra_metadata : {};

  let bandItems = [];
  if (Array.isArray(extra.bands) && extra.bands.length > 0) {
    bandItems = extra.bands.map((b, i) => {
      const baseLabel = b.label || b.description || b.common_name || `波段${i + 1}`;
      const wlNm = Number(b.wavelength_nm) || (Number(b.center_wavelength_um) > 0 ? Math.round(Number(b.center_wavelength_um) * 1000) : 0);
      return {
        index: Number(b.index) || i + 1,
        name: b.name || `B${i + 1}`,
        common_name: b.common_name || "",
        label: baseLabel,
        wavelength_nm: wlNm > 0 ? wlNm : null,
        band_range_nm: b.band_range_nm || "",
        unit: b.unit || "",
        haze_floor_dn: b.haze_floor_dn ?? null,
        stretch_range_dn: b.stretch_range_dn || "",
        data_type: normalizeBandDataTypeLabel(b.data_type),
        description: b.description || "",
      };
    });
  } else if (Array.isArray(extra["eo:bands"]) && extra["eo:bands"].length > 0) {
    const rasBands = Array.isArray(extra["raster:bands"]) ? extra["raster:bands"] : [];
    bandItems = extra["eo:bands"].map((eb, i) => {
      const rb = rasBands[i] || {};
      const cn = String(eb.common_name || "").toLowerCase();
      const cnMap = {
        blue: "蓝光",
        green: "绿光",
        red: "红光",
        nir: "近红外",
        nir08: "窄近红外",
        swir16: "短波红外1.6",
        swir22: "短波红外2.2",
        pan: "全色",
      };
      const baseLbl = cnMap[cn] || eb.description || eb.name || `波段${i + 1}`;
      const suffix = eb.name && !String(baseLbl).includes(eb.name) ? `(${eb.name})` : "";
      return {
        index: i + 1,
        name: `B${i + 1}`,
        common_name: cn,
        label: `${baseLbl}${suffix}`,
        data_type: normalizeBandDataTypeLabel(rb.data_type),
        description: eb.description || "",
      };
    });
  } else if (REMOTE_SINGLE_BAND_KEY_HINTS[asset.asset_key]) {
    const hint = REMOTE_SINGLE_BAND_KEY_HINTS[asset.asset_key];
    const ras0 = Array.isArray(extra["raster:bands"]) ? extra["raster:bands"][0] : null;
    bandItems = [
      {
        index: 1,
        name: "B1",
        common_name: hint.common_name,
        label: hint.label,
        data_type: normalizeBandDataTypeLabel(ras0?.data_type),
        description: "",
      },
    ];
  }

  const bandCount = Number(rm?.bands) || bandItems.length || 0;
  const dtype =
    normalizeBandDataTypeLabel(extra.data_type) ||
    bandItems.find((b) => b.data_type)?.data_type ||
    "";
  if (!bandCount && !dtype && bandItems.length === 0) {
    return null;
  }

  const dimsText =
    rm && Number(rm.width) > 0 && Number(rm.height) > 0 ? `${rm.width}×${rm.height}` : "";
  const crsText =
    rm && typeof rm.crs === "string" && rm.crs.length <= 24 ? rm.crs : "";
  const compressText = extra.compress ? String(extra.compress).toUpperCase() : "";

  const headParts = [];
  if (bandCount > 0) headParts.push(`${bandCount} 波段`);
  if (dtype) headParts.push(dtype);
  const headBadge = headParts.join(" · ");

  const cg = extra.cangling && typeof extra.cangling === "object" ? extra.cangling : null;
  let canglingBadge = "";
  if (cg) {
    if (cg.coreg_applied && Number.isFinite(Number(cg.coreg_rmse_m))) {
      canglingBadge = `TAG · RMSE ${Number(cg.coreg_rmse_m).toFixed(2)}m`;
    } else if (cg.schema) {
      canglingBadge = `CANGLING TAG v${cg.schema}`;
    }
  }

  const tooltipLines = [];
  if (headBadge) tooltipLines.push(`波段规格: ${headBadge}`);
  if (dimsText) tooltipLines.push(`像素尺寸: ${dimsText}`);
  if (crsText) tooltipLines.push(`空间参考: ${crsText}`);
  if (compressText) tooltipLines.push(`压缩编码: ${compressText}`);
  if (bandItems.length > 0) {
    tooltipLines.push(
      `通道顺序: ${bandItems
        .map((b) => {
          const wlPart = b.band_range_nm
            ? ` [${b.band_range_nm}nm]`
            : b.wavelength_nm
              ? ` [${b.wavelength_nm}nm]`
              : "";
          return `${b.name}=${b.label}${wlPart}${b.data_type ? ` (${b.data_type})` : ""}`;
        })
        .join(" | ")}`
    );
  }
  if (cg) {
    tooltipLines.push("── GeoTIFF 内嵌 CANGLING 扩展 TAG ──");
    if (cg.processor) {
      tooltipLines.push(
        `处理引擎: ${cg.processor}${cg.compute_backend ? ` (${cg.compute_backend})` : ""}`
      );
    }
    if (cg.dem_source) {
      tooltipLines.push(
        `高程模型: ${cg.dem_source}${cg.elev_min_max_mean_m ? ` (高程 ${cg.elev_min_max_mean_m} m)` : ""}`
      );
    }
    if (cg.coreg_applied && Number.isFinite(Number(cg.coreg_rmse_m))) {
      const beforePart = Number.isFinite(Number(cg.coreg_rmse_before_m))
        ? `${Number(cg.coreg_rmse_before_m).toFixed(2)}m → `
        : "";
      const inlierPart = cg.coreg_inliers ? ` · 内点 ${cg.coreg_inliers}` : "";
      const refPart = cg.coreg_ref ? ` · 基准 ${cg.coreg_ref}` : "";
      tooltipLines.push(
        `几何精配准: RMSE ${beforePart}${Number(cg.coreg_rmse_m).toFixed(2)}m${inlierPart}${refPart}`
      );
    }
    if (cg.pan_sharpen || cg.radiometric) {
      tooltipLines.push(
        `融合/辐射: ${[cg.pan_sharpen, cg.radiometric].filter(Boolean).join(" · ")}`
      );
    }
  }

  return {
    headBadge,
    canglingBadge,
    dimsText,
    crsText,
    compressText,
    bandItems,
    tooltip: tooltipLines.join("\n"),
  };
}

  if ($("insp-assets-count")) {
    $("insp-assets-count").textContent = `${assets.length} 项`;
  }
  const assetsList = $("insp-assets-list");
  if (!assets.length) {
    assetsList.innerHTML = `<div class="insp-empty-row">本地暂无实体文件（仅同步外部目录索引）</div>`;
  } else {
    assetsList.innerHTML = assets
      .map((a) => {
        const isManaged =
          a.storage_backend === "POSIX_SHARED" || a.storage_backend === "S3_INTERNAL";
        const storageLabel =
          a.storage_backend === "S3_INTERNAL"
            ? "S3 对象存储"
            : a.storage_backend === "POSIX_SHARED"
              ? "本地目录"
              : "外部链接";
        const dlHref = isManaged
          ? `/api/v1/items/${encodeURIComponent(item.id)}/assets/${encodeURIComponent(a.asset_key)}`
          : a.href;
        const bandSummary = buildAssetTiffBandSummary(a);
        const subMetaParts = [labelAssetRole(a.asset_role)];
        if (bandSummary?.dimsText) subMetaParts.push(bandSummary.dimsText);
        if (bandSummary?.crsText) subMetaParts.push(bandSummary.crsText);
        if (bandSummary?.compressText) subMetaParts.push(bandSummary.compressText);
        subMetaParts.push(storageLabel);

        let bandStripHtml = "";
        if (bandSummary) {
          const maxVisibleChips = 6;
          const visibleBands = bandSummary.bandItems.slice(0, maxVisibleChips);
          const hiddenCount = Math.max(0, bandSummary.bandItems.length - visibleBands.length);
          const chipsHtml = visibleBands
            .map((b) => {
              const sw = bandSwatchClass(b.common_name, b.label);
              const swHtml = sw ? `<span class="insp-band-swatch ${sw}"></span>` : "";
              const wlHtml = b.wavelength_nm ? ` ${b.wavelength_nm}nm` : "";
              return `<span class="insp-band-chip">${swHtml}<span class="insp-band-chip-idx">${escapeHtml(b.name)}</span><span>${escapeHtml(`${b.label}${wlHtml}`)}</span></span>`;
            })
            .join("");
          const moreHtml =
            hiddenCount > 0
              ? `<span class="insp-band-chip"><span class="insp-band-chip-idx">+${hiddenCount}</span></span>`
              : "";
          bandStripHtml = `
            <span class="insp-band-strip">
              ${bandSummary.headBadge ? `<span class="insp-band-head">${escapeHtml(bandSummary.headBadge)}</span>` : ""}
              ${bandSummary.canglingBadge ? `<span class="insp-cangling-tag">${escapeHtml(bandSummary.canglingBadge)}</span>` : ""}
              ${chipsHtml}${moreHtml}
            </span>
          `;
        }

        return `
          <a class="insp-flat-row" href="${escapeHtml(dlHref)}" target="_blank" rel="noopener"${
            bandSummary?.tooltip ? ` title="${escapeHtml(bandSummary.tooltip)}"` : ""
          }>
            <span class="insp-dot ${isManaged ? "is-local" : "is-remote"}"></span>
            <span class="insp-row-body">
              <span class="insp-row-top">
                <span class="insp-row-title">${escapeHtml(labelAssetKey(a.asset_key))}</span>
                <span class="insp-row-metric">${escapeHtml(formatBytes(a.file_size_bytes))}</span>
              </span>
              <span class="insp-row-sub">${escapeHtml(subMetaParts.join(" · "))}</span>
              ${bandStripHtml}
            </span>
            <span class="insp-row-action" aria-hidden="true">${INSP_DOWNLOAD_ICON}</span>
          </a>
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
      .map((o) => {
        const priceText =
          o.unit_price_per_km2 === 0
            ? "开源免费"
            : o.unit_price_per_km2 != null
              ? `${o.unit_price_per_km2} ${o.currency}/km²`
              : "商业询价";
        return `
          <div class="insp-flat-row is-static">
            <span class="insp-row-body">
              <span class="insp-row-top">
                <span class="insp-row-title">${escapeHtml(o.vendor_code)}</span>
                <span class="insp-row-metric">${escapeHtml(priceText)}</span>
              </span>
              <span class="insp-row-sub is-mono" translate="no">${escapeHtml(o.vendor_scene_id)}</span>
            </span>
          </div>
        `;
      })
      .join("");
  }
}

// ---------------- 入库与目录扫描 ----------------

async function triggerDirectoryScan() {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  if (!isAdminUser()) {
    showToast("仅管理员可执行共享目录扫描入库");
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

  state.manualScanInFlight = true;
  syncIngestPollingMode();
  setTimeout(() => refreshIngestDashboard({ silent: true }), 450);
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
      const reviewExtra =
        data.needs_review_count > 0 ? `，转待人工审核 ${data.needs_review_count} 景` : "";
      showToast(
        `扫描完成：新增入库 ${data.ingested_count} 景${reviewExtra}，幂等跳过 ${data.deduplicated_count} 景`
      );
      refreshMvtTiles();
      refreshIngestDashboard();
      runSearch();
    }
  } catch (err) {
    box.textContent = `扫描请求异常: ${err}`;
  } finally {
    state.manualScanInFlight = false;
    syncIngestPollingMode();
  }
}

async function triggerStacSync() {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  if (!isAdminUser()) {
    showToast("仅管理员可执行外部卫星目录同步");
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
  if (!isAdminUser()) {
    showToast("仅管理员可拉取外部卫星原图入库");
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

function computeJobProgressTelemetry(job) {
  const st = String(job.status || "").toUpperCase();
  const running = isJobRunningStatus(st);
  const ctx = job.review_context || {};
  const rx = Math.max(0, Number(job.received_bytes) || 0);
  const exp = Number(job.expected_bytes) > 0 ? Number(job.expected_bytes) : null;
  const isRemotePull = String(job.source_kind || "").toUpperCase() === "REMOTE_PULL";
  const isTranscoding = st === "NORMALIZING" || st === "PROCESSING";

  let pct = null;
  if (Number.isFinite(Number(ctx.progress_pct))) {
    pct = Math.max(0, Math.min(100, Math.round(Number(ctx.progress_pct))));
  } else if (st === "COMPLETED") {
    pct = 100;
  } else if (exp && exp > 0) {
    if (st === "UPLOADING" || st === "PENDING") {
      pct = Math.min(86, Math.max(1, Math.round((rx / exp) * 86)));
    } else if (st === "VERIFYING") {
      pct = 89;
    } else if (isTranscoding) {
      pct = 94;
    }
  } else if (st === "VERIFYING") {
    pct = 88;
  } else if (isTranscoding) {
    pct = 92;
  }

  let stageText = typeof ctx.progress_stage === "string" ? ctx.progress_stage.trim() : "";
  if (!stageText) {
    if (isTranscoding) {
      stageText = "正在转码标准 COG 金字塔与透明快视图";
    } else if (st === "VERIFYING") {
      stageText = "正在校验空间坐标与文件完整性";
    } else if (st === "UPLOADING" || st === "PENDING") {
      stageText = isRemotePull ? "正在下载远端卫星原图波段" : "正在接收分片数据";
    }
  }

  let speedText = "";
  if (running && (st === "UPLOADING" || st === "PENDING") && rx >= 32768) {
    const t0 = Date.parse(job.created_at || "");
    const t1 = Date.parse(job.updated_at || "") || Date.now();
    const elapsedSec = (t1 - t0) / 1000;
    if (Number.isFinite(elapsedSec) && elapsedSec >= 0.5 && elapsedSec < 36000) {
      const bps = Math.round(rx / elapsedSec);
      if (bps > 1024) {
        speedText = `${formatBytes(bps)}/s`;
      }
    }
  }

  let sizeText = formatBytes(rx);
  if (running) {
    if (exp && exp > 0 && !isTranscoding) {
      const approxPrefix = isRemotePull && Boolean(ctx.is_cropped) ? "约 " : "";
      sizeText = `已下载 ${formatBytes(rx)} / ${approxPrefix}${formatBytes(exp)}`;
    } else if (rx > 0) {
      sizeText = isTranscoding ? `原图 ${formatBytes(rx)}` : `已下载 ${formatBytes(rx)}`;
    } else {
      sizeText = "等待数据流…";
    }
  }
  if (speedText) {
    sizeText += ` · ${speedText}`;
  }

  return { running, pct, stageText, sizeText, isTranscoding };
}

function buildJobProgressBarHtml(prog) {
  if (!prog || !prog.running) return "";
  const pctLabel = prog.pct != null ? `${prog.pct}%` : "连接中";
  const widthPct = prog.pct != null ? Math.max(3, prog.pct) : 30;
  const fillCls = [
    "job-progress-fill",
    prog.isTranscoding ? "is-transcoding" : "",
    prog.pct == null ? "is-indeterminate" : "",
  ]
    .filter(Boolean)
    .join(" ");

  return `
    <div class="job-progress-box">
      <div class="job-prog-head">
        <span class="job-prog-stage" title="${escapeHtml(prog.stageText)}">${escapeHtml(prog.stageText)}</span>
        <span class="job-prog-pct${prog.isTranscoding ? " is-transcoding" : ""}" translate="no">${escapeHtml(pctLabel)}</span>
      </div>
      <div class="job-progress-track" role="progressbar" aria-valuemin="0" aria-valuemax="100" ${
        prog.pct != null ? `aria-valuenow="${prog.pct}"` : ""
      }>
        <div class="${fillCls}" style="width:${widthPct}%"></div>
      </div>
    </div>
  `;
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
  const prog = computeJobProgressTelemetry(job);
  const errHtml =
    job.status === "FAILED" && job.error_message
      ? `<div class="job-err-msg">${escapeHtml(job.error_message)}</div>`
      : "";

  box.innerHTML = `
    <div class="scene-top">
      <span><span class="dot ${running ? "pending" : job.status === "FAILED" ? "offline" : "online"}"></span> <strong>${escapeHtml(statusLabel)}</strong> · <span class="muted-text" style="font-size:11.5px">${escapeHtml(prog.sizeText)}</span></span>
      <button type="button" class="btn btn-xs" id="btn-jump-pull-jobs">任务队列</button>
    </div>
    ${buildJobProgressBarHtml(prog)}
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
    showToast("已提交后台原图拉取任务，可在“数据入库 → 入库与审核任务队列”查看实时进度");
    await refreshIngestDashboard();
    ensureJobsPolling();
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  } finally {
    submitBtn.disabled = false;
  }
}

function updateNavActiveJobsBadge(activeCount, reviewCount = 0) {
  const badge = $("nav-active-jobs-badge");
  if (!badge) return;
  badge.classList.toggle("has-review", activeCount === 0 && reviewCount > 0);
  if (activeCount > 0 && reviewCount > 0) {
    badge.textContent = `${activeCount}进行中·${reviewCount}待审`;
    badge.classList.remove("hidden");
  } else if (activeCount > 0) {
    badge.textContent = `${activeCount}进行中`;
    badge.classList.remove("hidden");
  } else if (reviewCount > 0) {
    badge.textContent = `${reviewCount}待审核`;
    badge.classList.remove("hidden");
  } else {
    badge.classList.add("hidden");
  }
}

function isIngestTabActive() {
  return document.querySelector(".tab.active")?.dataset.tab === "ingest";
}

function hasActiveIngestWork() {
  if (state.manualScanInFlight || state.activePullJobs.size > 0) return true;
  if ((state.ingestJobsCache || []).some((j) => isJobRunningStatus(j?.status))) {
    return true;
  }
  const st = state.ingestStats;
  if (st) {
    const sum = st.summary || {};
    if ((Number(sum.pending_count) || 0) + (Number(sum.processing_count) || 0) > 0) {
      return true;
    }
    if (st.auto_watch?.running_sweep) return true;
    if ((Number(st.gf_workers?.busy_count) || 0) > 0 || st.gf_workers?.local_fallback_running) {
      return true;
    }
  }
  return false;
}

function syncIngestPollingMode() {
  let targetMs = 0;
  if (hasActiveIngestWork()) {
    targetMs = 1000;
  } else if (isIngestTabActive()) {
    // 停留在“数据入库”页且当前无活动任务时保持 3 秒轻量盯盘心跳，后台目录新进任务后自动发现并无缝切入 1 秒高频进度刷新
    targetMs = 3000;
  }

  if (state.ingestPollIntervalMs === targetMs && Boolean(state.jobsPollTimer) === (targetMs > 0)) {
    return;
  }
  if (state.jobsPollTimer) {
    clearInterval(state.jobsPollTimer);
    state.jobsPollTimer = null;
  }
  state.ingestPollIntervalMs = targetMs;
  if (targetMs > 0) {
    state.jobsPollTimer = setInterval(() => {
      refreshIngestDashboard({ silent: true });
    }, targetMs);
  }
}

function ensureJobsPolling() {
  if (state.ingestPollIntervalMs === 1000 && state.jobsPollTimer) return;
  if (state.jobsPollTimer) {
    clearInterval(state.jobsPollTimer);
  }
  state.ingestPollIntervalMs = 1000;
  state.jobsPollTimer = setInterval(() => {
    refreshIngestDashboard({ silent: true });
  }, 1000);
}

function stopJobsPolling() {
  if (state.jobsPollTimer) {
    clearInterval(state.jobsPollTimer);
    state.jobsPollTimer = null;
  }
  state.ingestPollIntervalMs = 0;
}

async function refreshIngestDashboard({ silent = false } = {}) {
  await Promise.all([loadIngestStats({ silent }), loadIngestJobs({ silent })]);
}

function setJobFilterAndReload(filterVal) {
  state.ingestJobFilter = filterVal || "";
  state.ingestJobsPage = 1;
  switchIngestSubtab("queue");
  document.querySelectorAll(".job-filter-pill").forEach((b) => {
    const bf = b.dataset.jobFilter || "";
    const isActive =
      bf === state.ingestJobFilter ||
      (bf === "ACTIVE" &&
        (state.ingestJobFilter === "PENDING" || state.ingestJobFilter === "NORMALIZING"));
    b.classList.toggle("active", isActive);
    b.setAttribute("aria-selected", isActive ? "true" : "false");
  });
  document.querySelectorAll(".ingest-kpi-card").forEach((card) => {
    card.classList.toggle(
      "active-filter",
      Boolean(state.ingestJobFilter) && card.dataset.jobFilter === state.ingestJobFilter
    );
  });
  loadIngestJobs();
}

function switchIngestSubtab(subtabName) {
  const target = subtabName || "queue";
  document.querySelectorAll(".ingest-subtab").forEach((btn) => {
    const active = btn.dataset.ingestSubtab === target;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  document.querySelectorAll(".ingest-subpane").forEach((pane) => {
    pane.classList.toggle("active", pane.id === `ingest-subpane-${target}`);
  });
}

async function loadIngestStats({ silent = false } = {}) {
  try {
    const resp = await fetch(`/api/v1/ingest/stats?days=${state.ingestStatsDays}`);
    if (!resp.ok) return;
    const data = await resp.json();
    state.ingestStats = data;
    const sum = data.summary || {};
    const pending = Number(sum.pending_count) || 0;
    const processing = Number(sum.processing_count) || 0;
    const review = Number(sum.needs_review_count) || 0;
    const completed = Number(sum.completed_count) || 0;
    const failed = (Number(sum.failed_count) || 0) + (Number(sum.rejected_count) || 0);
    const todayCompleted = Number(sum.today_completed) || 0;
    const todayReview = Number(sum.today_needs_review) || 0;

    if ($("kpi-pending-count")) $("kpi-pending-count").textContent = String(pending);
    if ($("kpi-processing-count")) $("kpi-processing-count").textContent = String(processing);
    if ($("kpi-review-count")) $("kpi-review-count").textContent = String(review);
    if ($("kpi-completed-count")) $("kpi-completed-count").textContent = String(completed);

    if ($("kpi-review-sub")) {
      $("kpi-review-sub").textContent =
        review > 0
          ? todayReview > 0
            ? `今日待审 +${todayReview} · 点击补全`
            : "缺空间信息 · 点击补全"
          : "当前无积压待审";
    }
    if ($("kpi-completed-sub")) {
      $("kpi-completed-sub").textContent =
        failed > 0 ? `今日 +${todayCompleted} · 异常/驳回 ${failed}` : `今日新增 +${todayCompleted}`;
    }

    document
      .querySelector('.ingest-kpi-card.kpi-warn')
      ?.classList.toggle("has-items", review > 0);
    $("kpi-running-mascot")?.classList.toggle("kpi-working", processing > 0);

    const subtabPill = $("subtab-review-pill");
    if (subtabPill) {
      subtabPill.textContent = String(review);
      subtabPill.classList.toggle("hidden", review <= 0);
    }

    const aw = data.auto_watch || {};
    renderAutoWatchControlBar(aw);
    const gfw = data.gf_workers || {};
    renderLiveIngestPipelineTopology(data);
    renderDailyIngestChart(Array.isArray(data.daily) ? data.daily : []);

    const activeTotal =
      pending + processing + (aw.running_sweep ? 1 : 0) + (Number(gfw.busy_count) || 0);
    updateNavActiveJobsBadge(pending + processing, review);
    syncIngestPollingMode();
  } catch (err) {
    if (!silent) {
      console.warn("读取入库统计失败:", err);
    }
  }
}

function renderGfWorkersBar(gfw) {
  const countEl = $("gf-worker-count");
  const summaryEl = $("gf-worker-summary");
  const stripEl = $("gf-worker-squares");
  if (!countEl || !summaryEl || !stripEl) return;

  const nodes = Array.isArray(gfw?.nodes) ? gfw.nodes : [];
  const onlineCount = Number(gfw?.online_count) || 0;
  const externalOnline = Number(gfw?.external_online_count) || 0;
  const busyCount = Number(gfw?.busy_count) || 0;
  const idleCount = Number(gfw?.idle_count) || 0;
  const offlineCount = Number(gfw?.offline_count) || 0;
  const localBinReady = gfw?.local_binary_available !== false;
  const localRunning = Boolean(gfw?.local_fallback_running);

  countEl.textContent = String(onlineCount);
  stripEl.innerHTML = "";

  if (nodes.length === 0 || (onlineCount === 0 && offlineCount === 0)) {
    summaryEl.textContent = localBinReady
      ? "无常驻节点 · 按需启动本机进程"
      : "无在线节点";
    const sq = document.createElement("span");
    sq.className = "worker-sq is-standby";
    sq.title = localBinReady
      ? "当前无外部常驻 Worker；入库任务到达时将自动启动本机预处理进程"
      : "当前无可用 Worker 节点且未检测到本机 cangling-data 可执行文件";
    stripEl.appendChild(sq);
    return;
  }

  if (externalOnline === 0 && localRunning) {
    summaryEl.textContent = "本机临时进程处理中";
  } else if (onlineCount === 0) {
    summaryEl.textContent = localBinReady
      ? `${offlineCount} 离线 · 按需启动本机进程`
      : `${offlineCount} 离线`;
  } else {
    const parts = [];
    if (busyCount > 0) parts.push(`${busyCount} 处理中`);
    if (idleCount > 0) parts.push(`${idleCount} 空闲`);
    if (offlineCount > 0) parts.push(`${offlineCount} 离线`);
    summaryEl.textContent = parts.join(" · ") || "在线待命";
  }

  for (const node of nodes) {
    const sq = document.createElement("span");
    const st = String(node.status || "OFFLINE").toUpperCase();
    const cls = ["worker-sq"];
    if (st === "BUSY") cls.push("is-busy");
    else if (st === "IDLE") cls.push("is-idle");
    else cls.push("is-offline");
    if (node.is_local_fallback) cls.push("is-local");
    sq.className = cls.join(" ");

    const statusCn =
      st === "BUSY" ? "处理中" : st === "IDLE" ? "空闲待命" : "已离线";
    const gpus =
      Array.isArray(node.gpu_adapters) && node.gpu_adapters.length > 0
        ? node.gpu_adapters.join(", ")
        : "CPU";
    const tipLines = [
      `节点: ${node.worker_id}${node.is_local_fallback ? " (无常驻节点自动拉起)" : ""}`,
      `主机: ${node.hostname || "-"} · 状态: ${statusCn}`,
      `算力: ${gpus}`,
    ];
    if (st === "BUSY" && node.active_file_name) {
      const pct = node.progress_pct != null ? ` (${node.progress_pct}%)` : "";
      tipLines.push(`任务: ${node.active_file_name}${pct}`);
      if (node.progress_stage) tipLines.push(`阶段: ${node.progress_stage}`);
    }
    tipLines.push(
      `累计完成: ${Number(node.completed_jobs) || 0} · 失败: ${Number(node.failed_jobs) || 0}`
    );
    sq.title = tipLines.join("\n");
    stripEl.appendChild(sq);
  }

  if (onlineCount === 0 && localBinReady) {
    const sq = document.createElement("span");
    sq.className = "worker-sq is-standby";
    sq.title = "本机按需兜底进程待命：新任务入队且无在线 Worker 时将自动启动进程处理";
    stripEl.appendChild(sq);
  }
}

function resolvePipelineStageIndex(isBusy, pct, stageText) {
  if (!isBusy) return -1;
  const s = String(stageText || "");
  if (/COG|金字塔|切片|快视图|入库|归档|封装/i.test(s) || pct >= 72) return 2;
  if (/配准|正射|RPC|融合|高程|DEM|精校|重采样|几何/i.test(s) || pct >= 26) return 1;
  return 0;
}

function truncateTopoText(str, maxChars) {
  const s = String(str || "").trim();
  if (s.length <= maxChars) return s;
  return `${s.slice(0, Math.max(1, maxChars - 1))}…`;
}

function formatWorkerTopoTitle(str, maxChars = 10) {
  const s = String(str || "").trim();
  if (s.length <= maxChars) return s;
  const tailLen = Math.min(4, Math.floor((maxChars - 1) / 2));
  const headLen = Math.max(2, maxChars - 1 - tailLen);
  return `${s.slice(0, headLen)}…${s.slice(-tailLen)}`;
}

function formatRepoStorageScale(bytes) {
  const b = Math.max(0, Number(bytes) || 0);
  const MB = 1024 ** 2;
  const GB = 1024 ** 3;
  const TB = 1024 ** 4;
  const PB = 1024 ** 5;
  const EB = 1024 ** 6;
  if (b <= 0) return "0.0 GB";
  if (b >= EB) return `${(b / EB).toFixed(2)} EB`;
  if (b >= PB) return `${(b / PB).toFixed(b >= 100 * PB ? 1 : 2)} PB`;
  if (b >= TB) return `${(b / TB).toFixed(b >= 100 * TB ? 1 : 2)} TB`;
  if (b >= 0.1 * GB) return `${(b / GB).toFixed(b >= 100 * GB ? 1 : 2)} GB`;
  return `${(b / MB).toFixed(1)} MB`;
}

function cubicEdgePath(x1, y1, x2, y2) {
  const dx = Math.max(14, (x2 - x1) * 0.52);
  return `M ${x1.toFixed(1)} ${y1.toFixed(1)} C ${(x1 + dx).toFixed(1)} ${y1.toFixed(1)}, ${(x2 - dx).toFixed(1)} ${y2.toFixed(1)}, ${x2.toFixed(1)} ${y2.toFixed(1)}`;
}

function renderTopoAnimatedEdge(
  id,
  d,
  x1,
  y1,
  x2,
  y2,
  { isActive = false, isReady = false, isComplete = false, dur = "1.45s" } = {}
) {
  const trackCls = isReady || isActive ? "pipe-edge-track is-ready" : "pipe-edge-track";
  const pinCls = isActive
    ? "pipe-wire-end is-active"
    : isReady
      ? "pipe-wire-end is-ready"
      : "pipe-wire-end";
  let out = `<path id="${id}" class="${trackCls}" d="${d}" />`;
  if (isActive) {
    const flowCls = isComplete ? "pipe-edge-flow is-complete" : "pipe-edge-flow";
    const pktCls = isComplete ? "pipe-packet is-complete" : "pipe-packet";
    out += `<path class="${flowCls}" d="${d}" />`;
    out += `<circle class="${pktCls}" r="2.1"><animateMotion dur="${dur}" repeatCount="indefinite" path="${d}" /></circle>`;
  }
  out += `<circle class="${pinCls}" cx="${x1.toFixed(1)}" cy="${y1.toFixed(1)}" r="1.7" />`;
  out += `<circle class="${pinCls}" cx="${x2.toFixed(1)}" cy="${y2.toFixed(1)}" r="1.7" />`;
  return out;
}

function renderAnatSlabRect(x, y, w, h) {
  return `<rect class="pipe-node-box" x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${w.toFixed(1)}" height="${h.toFixed(1)}" />`;
}

function renderLiveIngestPipelineTopology(data) {
  const container = $("ingest-live-pipeline");
  if (!container) return;

  const hasData = Boolean(data);
  const sum = data?.summary || {};
  const aw = data?.auto_watch || {};
  const gfw = data?.gf_workers || {};
  const clients = data?.clients || {};
  const pl = data?.pipeline_live || {};

  const pending = Number(sum.pending_count) || 0;
  const processing = Number(sum.processing_count) || 0;
  const review = Number(sum.needs_review_count) || 0;
  const completed = Number(sum.completed_count) || 0;
  const failed = (Number(sum.failed_count) || 0) + (Number(sum.rejected_count) || 0);
  const todayCompleted = Number(sum.today_completed) || 0;

  const queueCount =
    pl.queue_jobs_count != null ? Number(pl.queue_jobs_count) || 0 : pending + processing;
  const totalJobs =
    pl.total_jobs_count != null
      ? Number(pl.total_jobs_count) || 0
      : pending + processing + review + completed + failed;

  const onlineClients = Number(clients.online_count) || 0;
  const uploadingClients = Number(clients.uploading_count) || 0;
  const activeWatchJobs = Number(pl.active_watch_jobs) || 0;
  const activeClientJobs = Number(pl.active_client_jobs) || 0;
  const activeRemoteJobs =
    (Number(pl.active_remote_pull_jobs) || 0) + (state.activePullJobs?.size || 0);

  const localItemsCount =
    pl.catalog_local_items_count != null ? Number(pl.catalog_local_items_count) || 0 : completed;
  const totalItemsCount =
    pl.catalog_total_items_count != null
      ? Number(pl.catalog_total_items_count) || 0
      : localItemsCount;
  const todayLocalItemsCount =
    pl.catalog_today_local_items_count != null
      ? Number(pl.catalog_today_local_items_count) || 0
      : 0;
  const catalogStorageBytes = Number(pl.catalog_storage_bytes) || 0;

  // 1) 三路接收服务状态判定
  const watchConfigured = hasData ? Boolean(aw.configured) : true;
  const watchEnabled = hasData ? Boolean(aw.enabled) : true;
  const watchSweeping = Boolean(aw.running_sweep) || activeWatchJobs > 0;
  const watchInterval = Number(aw.interval_secs) || 30;

  let watchSubText = "状态同步中";
  let watchSubCls = "";
  let watchDotCls = "";
  let watchNodeCls = "is-clickable";
  if (hasData) {
    if (!watchConfigured) {
      watchSubText = "未配置目录";
      watchSubCls = "is-warn";
      watchDotCls = "is-warn";
    } else if (watchSweeping) {
      watchSubText = activeWatchJobs > 0 ? `处理中 · ${activeWatchJobs} 项` : "正在巡检扫描";
      watchSubCls = "is-accent";
      watchDotCls = "is-busy";
      watchNodeCls += " is-active";
    } else if (watchEnabled) {
      watchSubText = `运行中 · ${watchInterval}s`;
      watchSubCls = "is-ok";
      watchDotCls = "is-ok";
      watchNodeCls += " is-ready";
    } else {
      watchSubText = "已暂停监控";
      watchSubCls = "is-warn";
      watchDotCls = "is-warn";
    }
  }

  const clientFlowActive = uploadingClients > 0 || activeClientJobs > 0;
  const clientReady = onlineClients > 0;
  const shownClients = clientFlowActive ? Math.max(onlineClients, 1) : onlineClients;
  const clientSubText = clientFlowActive
    ? `在线 ${shownClients} 台 · 推送中`
    : `在线 ${shownClients} 台`;
  const clientSubCls = clientFlowActive ? "is-accent" : clientReady ? "is-ok" : "";
  const clientDotCls = clientFlowActive ? "is-busy" : clientReady ? "is-ok" : "";
  const clientNodeCls = clientFlowActive ? "is-active" : clientReady ? "is-ready" : "";

  const remoteFlowActive = activeRemoteJobs > 0;
  const remoteNodeCls = remoteFlowActive ? "is-active" : "";

  // 2) 工作终端列表（实际连接外部终端 N 台；若无外部连接终端，则显示 1 台本地终端）
  const rawNodes = Array.isArray(gfw.nodes) ? gfw.nodes : [];
  const externalConnected = rawNodes.filter(
    (n) => !n.is_local_fallback && String(n.status || "").toUpperCase() !== "OFFLINE"
  );

  const terminals = [];
  if (externalConnected.length > 0) {
    const hostCounts = new Map();
    for (const n of externalConnected) {
      const h = String(n.hostname || "").trim();
      if (h) hostCounts.set(h, (hostCounts.get(h) || 0) + 1);
    }
    for (const n of externalConnected) {
      const isBusy = String(n.status || "").toUpperCase() === "BUSY";
      const pct = isBusy ? Math.max(2, Math.min(100, Number(n.progress_pct) || 8)) : 0;
      const stageText = isBusy ? String(n.progress_stage || "流水线处理中") : "";
      const hasGpu = Array.isArray(n.gpu_adapters) && n.gpu_adapters.length > 0;
      const host = String(n.hostname || "").trim();
      const wid = String(n.worker_id || "").trim();
      const preferId = !host || (hostCounts.get(host) || 0) > 1 || (wid && wid.length <= 14);
      const rawLabel = (preferId ? wid || host : host || wid) || "工作终端";
      terminals.push({
        key: String(wid || host || terminals.length),
        title: formatWorkerTopoTitle(rawLabel, 10),
        hwBadge: hasGpu ? "GPU" : "CPU",
        isLocal: false,
        isBusy,
        pct,
        stageText,
        stageIdx: resolvePipelineStageIndex(isBusy, pct, stageText),
        fileName: n.active_file_name || "",
        tooltip: `${wid || host}${host && wid && host !== wid ? ` @ ${host}` : ""}${hasGpu ? ` (${n.gpu_adapters.join(", ")})` : " (CPU)"}${isBusy && n.active_file_name ? ` · 正在处理: ${n.active_file_name}` : " · 空闲待命"}`,
      });
    }
  } else {
    const localBusyNode = rawNodes.find(
      (n) => n.is_local_fallback && String(n.status || "").toUpperCase() === "BUSY"
    );
    const activeLocalJob = pl.active_local_job || null;
    const isBusy =
      Boolean(localBusyNode) ||
      Boolean(gfw.local_fallback_running) ||
      (processing > 0 && Boolean(activeLocalJob));
    const rawPct =
      localBusyNode?.progress_pct ??
      activeLocalJob?.progress_pct ??
      (isBusy ? 18 : 0);
    const pct = isBusy ? Math.max(3, Math.min(100, Number(rawPct) || 12)) : 0;
    const stageText =
      localBusyNode?.progress_stage ||
      activeLocalJob?.progress_stage ||
      (isBusy ? "本机流水线处理中" : "");
    const fileName = localBusyNode?.active_file_name || activeLocalJob?.file_name || "";
    const hasGpu =
      Array.isArray(localBusyNode?.gpu_adapters) && localBusyNode.gpu_adapters.length > 0;
    const localReady = gfw.local_binary_available !== false;
    terminals.push({
      key: "local-terminal",
      title: "本地终端",
      hwBadge: hasGpu ? "GPU" : localReady ? "本机" : "内置",
      isLocal: true,
      isBusy,
      pct,
      stageText,
      stageIdx: resolvePipelineStageIndex(isBusy, pct, stageText),
      fileName,
      tooltip: isBusy
        ? `本地终端处理中${fileName ? `: ${fileName}` : ""} (${pct}%)`
        : "当前无外部连接终端，由本机终端按需自动执行入库流水线",
    });
  }

  const maxVisibleRows = 4;
  const visibleTerminals = terminals.slice(0, maxVisibleRows);
  const overflowCount = Math.max(0, terminals.length - maxVisibleRows);
  const rowCount = visibleTerminals.length;
  const anyTerminalBusy = terminals.some((t) => t.isBusy);
  const busyTerm = terminals.find((t) => t.isBusy) || null;
  const dbPrimaryCount = localItemsCount > 0 ? localItemsCount : totalItemsCount;
  const todayAddedCount = Math.max(todayCompleted, todayLocalItemsCount);
  const repoScaleLabel = formatRepoStorageScale(catalogStorageBytes);

  // 更新右下角 Anatomy 风格实时工况读数铭牌
  const readoutEl = $("pipeline-anatomy-readout");
  if (readoutEl) {
    const pad2 = (n) => String(Math.max(0, Number(n) || 0)).padStart(2, "0");
    if (busyTerm) {
      const stageShort = truncateTopoText(busyTerm.stageText || "流水线运行", 10);
      readoutEl.textContent = `${busyTerm.title} · ${stageShort} ${busyTerm.pct}% · 库藏 ${dbPrimaryCount} 景 (${repoScaleLabel})`;
    } else {
      const termTag =
        externalConnected.length > 0
          ? `${pad2(externalConnected.length)} 工作终端`
          : "01 本地终端";
      readoutEl.textContent = `${termTag} · 队列 ${queueCount}/${totalJobs} · 库藏 ${dbPrimaryCount} 景 (${repoScaleLabel})`;
    }
  }

  // 签名去重：状态未变化时不重建 SVG DOM，保证脉冲动画连续丝滑不跳帧
  const topoSig = JSON.stringify({
    hasData,
    watchConfigured,
    watchEnabled,
    watchSweeping,
    watchInterval,
    activeWatchJobs,
    shownClients,
    clientFlowActive,
    remoteFlowActive,
    queueCount,
    totalJobs,
    review,
    localItemsCount,
    totalItemsCount,
    todayAddedCount,
    repoScaleLabel,
    overflowCount,
    rows: visibleTerminals.map((t) => [t.key, t.title, t.hwBadge, t.isBusy, t.pct, t.stageIdx, t.stageText]),
  });
  if (container.dataset.topoSig === topoSig) {
    return;
  }
  container.dataset.topoSig = topoSig;

  // 3) 自适应几何布局计算（720 宽基准坐标系，顶部含刻度基准线）
  const svgW = 720;
  const rowH = rowCount === 1 ? 54 : rowCount === 2 ? 47 : rowCount === 3 ? 43 : 40;
  const rowGap = rowCount === 1 ? 0 : rowCount === 2 ? 12 : rowCount === 3 ? 8 : 7;
  const svgH = rowCount <= 2 ? 186 : rowCount === 3 ? 198 : 220;
  const topBandH = 26;
  const midY = topBandH + (svgH - topBandH - 6) / 2;

  // 左列 3 入口几何
  const ingX = 8;
  const ingW = 118;
  const ingH = 38;
  const ingGap = 9;
  const ingTotalH = ingH * 3 + ingGap * 2;
  const ingTopY = midY - ingTotalH / 2;
  const ingY1 = ingTopY;
  const ingY2 = ingTopY + ingH + ingGap;
  const ingY3 = ingTopY + (ingH + ingGap) * 2;
  const ingCy1 = ingY1 + ingH / 2;
  const ingCy2 = ingY2 + ingH / 2;
  const ingCy3 = ingY3 + ingH / 2;

  // 第 2 列 任务中心几何
  const hubX = 156;
  const hubW = 102;
  const hubH = 114;
  const hubY = midY - hubH / 2;

  // 第 3 列 工作终端 & 第 4 列 专属流水线 几何
  const termX = 278;
  const termW = 120;
  const pipeX = 412;
  const pipeW = 148;
  const rowsTotalH = rowCount * rowH + (rowCount - 1) * rowGap;
  const rowsTopY = midY - rowsTotalH / 2;

  // 第 5 列 影像数据库几何
  const dbX = 588;
  const dbW = 124;
  const dbH = 114;
  const dbY = midY - dbH / 2;

  // 4) 构建连线层（底层细线 + 端口焊盘）与节点层
  const edges = [];
  const nodes = [];

  // 三入口 -> 任务中心 汇流曲线
  edges.push(
    renderTopoAnimatedEdge(
      "pipe-e-in-1",
      cubicEdgePath(ingX + ingW, ingCy1, hubX, midY - 16),
      ingX + ingW,
      ingCy1,
      hubX,
      midY - 16,
      { isActive: watchSweeping, isReady: watchConfigured && watchEnabled, dur: "1.4s" }
    )
  );
  edges.push(
    renderTopoAnimatedEdge(
      "pipe-e-in-2",
      cubicEdgePath(ingX + ingW, ingCy2, hubX, midY),
      ingX + ingW,
      ingCy2,
      hubX,
      midY,
      { isActive: clientFlowActive, isReady: clientReady, dur: "1.3s" }
    )
  );
  edges.push(
    renderTopoAnimatedEdge(
      "pipe-e-in-3",
      cubicEdgePath(ingX + ingW, ingCy3, hubX, midY + 16),
      ingX + ingW,
      ingCy3,
      hubX,
      midY + 16,
      { isActive: remoteFlowActive, isReady: false, dur: "1.45s" }
    )
  );

  // 入口 1：自动盯盘
  nodes.push(`
    <g class="pipe-node ${watchNodeCls}" data-pipe-action="watch-config">
      <title>自动盯盘入口（点击打开监听目录与周期配置）</title>
      ${renderAnatSlabRect(ingX, ingY1, ingW, ingH)}
      <g transform="translate(${ingX + 10}, ${(ingY1 + 10.5).toFixed(1)})">
        <circle class="pipe-icon" cx="7" cy="7" r="5.8" />
        <path class="pipe-icon" d="M7 7 L10.8 4.2" />
        <circle cx="7" cy="7" r="1.2" fill="currentColor" style="color: var(--anat-mid)" />
      </g>
      <text class="pipe-node-title" x="${ingX + 29}" y="${(ingY1 + 15.5).toFixed(1)}">自动盯盘</text>
      <circle class="pipe-status-dot ${watchDotCls}" cx="${ingX + 32.5}" cy="${(ingY1 + 27.5).toFixed(1)}" r="2.1" />
      <text class="pipe-node-sub pipe-num ${watchSubCls}" x="${ingX + 39}" y="${(ingY1 + 31).toFixed(1)}">${escapeHtml(watchSubText)}</text>
    </g>
  `);

  // 入口 2：客户端推送
  nodes.push(`
    <g class="pipe-node ${clientNodeCls}">
      <title>cangling-client 桌面客户端实时连接数与推送通道</title>
      ${renderAnatSlabRect(ingX, ingY2, ingW, ingH)}
      <g transform="translate(${ingX + 10}, ${(ingY2 + 10.5).toFixed(1)})">
        <rect class="pipe-icon" x="1" y="2" width="12" height="8.5" rx="1" />
        <path class="pipe-icon" d="M4.5 13 H9.5 M7 10.5 V13 M7 4.2 V8.2 M5.2 6 L7 4.2 L8.8 6" />
      </g>
      <text class="pipe-node-title" x="${ingX + 29}" y="${(ingY2 + 15.5).toFixed(1)}">客户端推送</text>
      <circle class="pipe-status-dot ${clientDotCls}" cx="${ingX + 32.5}" cy="${(ingY2 + 27.5).toFixed(1)}" r="2.1" />
      <text class="pipe-node-sub pipe-num ${clientSubCls}" x="${ingX + 39}" y="${(ingY2 + 31).toFixed(1)}">${escapeHtml(clientSubText)}</text>
    </g>
  `);

  // 入口 3：外部目录拉取（自动按需通道，不显示冗余数字）
  nodes.push(`
    <g class="pipe-node ${remoteNodeCls}">
      <title>外部共享目录与远端编目按需自动拉取通道</title>
      ${renderAnatSlabRect(ingX, ingY3, ingW, ingH)}
      <g transform="translate(${ingX + 10}, ${(ingY3 + 12).toFixed(1)})">
        <path class="pipe-icon" d="M1.5 4.5 H5.5 L7 6 H12.5 V12 H1.5 Z" />
        <path class="pipe-icon" d="M7 2 V8.5 M4.8 6.5 L7 8.7 L9.2 6.5" />
      </g>
      <text class="pipe-node-title" x="${ingX + 29}" y="${(ingY3 + 23).toFixed(1)}">外部目录拉取</text>
    </g>
  `);

  // 第 2 列：任务中心
  const hubCls = queueCount > 0 ? "is-clickable is-active" : "is-clickable is-ready";
  const queueValCls = queueCount > 0 ? "pipe-metric-val pipe-num is-accent" : "pipe-metric-val pipe-num";
  const reviewPillSvg =
    review > 0
      ? `<g class="pipe-review-badge" data-pipe-action="filter-review">
           <title>有 ${review} 个任务待人工补充空间信息（点击筛选）</title>
           <rect x="${hubX + hubW - 44}" y="${(hubY + 5.5).toFixed(1)}" width="38" height="14.5" />
           <text class="pipe-num" x="${hubX + hubW - 25}" y="${(hubY + 15.8).toFixed(1)}" text-anchor="middle">待审 ${review}</text>
         </g>`
      : "";

  nodes.push(`
    <g class="pipe-node ${hubCls}" data-pipe-action="filter-queue">
      <title>任务中心：当前队列 ${queueCount} · 累计总任务 ${totalJobs}（点击查看任务队列）</title>
      ${renderAnatSlabRect(hubX, hubY, hubW, hubH)}
      <text class="pipe-node-title" x="${hubX + 9}" y="${(hubY + 17.5).toFixed(1)}">任务中心</text>
      ${reviewPillSvg}
      <rect class="pipe-metric-card" x="${hubX + 8}" y="${(hubY + 24.5).toFixed(1)}" width="${hubW - 16}" height="39" />
      <text class="pipe-metric-lbl" x="${hubX + 12.5}" y="${(hubY + 37).toFixed(1)}">当前队列</text>
      <text class="${queueValCls}" style="font-size:12.5px" x="${hubX + 12.5}" y="${(hubY + 56.5).toFixed(1)}">${queueCount}</text>
      <rect class="pipe-metric-card" x="${hubX + 8}" y="${(hubY + 68).toFixed(1)}" width="${hubW - 16}" height="39" />
      <text class="pipe-metric-lbl" x="${hubX + 12.5}" y="${(hubY + 80.5).toFixed(1)}">总任务数</text>
      <text class="pipe-metric-val pipe-num" style="font-size:12.5px" x="${hubX + 12.5}" y="${(hubY + 100).toFixed(1)}">${totalJobs}</text>
    </g>
  `);

  // 第 3 列（工作终端 1..K）+ 第 4 列（每台终端专属流水线）
  const stageNames = ["解包预检", "配准正射", "COG封装"];
  visibleTerminals.forEach((term, idx) => {
    const ry = rowsTopY + idx * (rowH + rowGap);
    const rcy = ry + rowH / 2;

    const fanOutOffset =
      rowCount === 1 ? 0 : ((idx / (rowCount - 1)) - 0.5) * Math.min(30, rowCount * 9);
    const hubOutY = midY + fanOutOffset;

    // 任务中心 -> 工作终端 #idx
    edges.push(
      renderTopoAnimatedEdge(
        `pipe-e-term-${idx}`,
        cubicEdgePath(hubX + hubW, hubOutY, termX, rcy),
        hubX + hubW,
        hubOutY,
        termX,
        rcy,
        { isActive: term.isBusy, isReady: true, dur: "1.25s" }
      )
    );

    // 工作终端 #idx -> 专属流水线 #idx 短直连轴
    const linkPath = `M ${termX + termW} ${rcy.toFixed(1)} L ${pipeX} ${rcy.toFixed(1)}`;
    edges.push(
      renderTopoAnimatedEdge(
        `pipe-e-mid-${idx}`,
        linkPath,
        termX + termW,
        rcy,
        pipeX,
        rcy,
        { isActive: term.isBusy, isReady: true, dur: "0.85s" }
      )
    );

    // 专属流水线 #idx -> 影像数据库 汇流曲线
    edges.push(
      renderTopoAnimatedEdge(
        `pipe-e-db-${idx}`,
        cubicEdgePath(pipeX + pipeW, rcy, dbX, hubOutY),
        pipeX + pipeW,
        rcy,
        dbX,
        hubOutY,
        { isActive: term.isBusy, isReady: true, isComplete: true, dur: "1.35s" }
      )
    );

    const termNodeCls = term.isBusy ? "is-active" : "is-ready";
    const termDotCls = term.isBusy ? "is-busy" : "is-ok";
    const termSubText = term.isBusy
      ? `处理中 ${term.pct}%`
      : term.isLocal
        ? "本地待命"
        : "空闲待命";
    const termSubCls = term.isBusy ? "is-accent" : "is-ok";

    nodes.push(`
      <g class="pipe-node ${termNodeCls}">
        <title>${escapeHtml(term.tooltip)}</title>
        ${renderAnatSlabRect(termX, ry, termW, rowH)}
        <g transform="translate(${termX + 8}, ${(ry + (rowH - 16) / 2).toFixed(1)})">
          <rect class="pipe-icon" x="1" y="2" width="13" height="10" rx="1" />
          <path class="pipe-icon" d="M4.5 14.5 H10.5 M7.5 12 V14.5" />
        </g>
        <text class="pipe-node-title" style="${term.title.length > 7 ? "font-size:10.3px" : ""}" x="${termX + 25}" y="${(ry + rowH * 0.42).toFixed(1)}">${escapeHtml(term.title)}</text>
        <rect class="pipe-metric-card" x="${termX + termW - 31}" y="${(ry + 5).toFixed(1)}" width="25" height="13" />
        <text class="pipe-metric-lbl" x="${termX + termW - 18.5}" y="${(ry + 14.2).toFixed(1)}" text-anchor="middle" style="font-size:8.4px">${escapeHtml(term.hwBadge)}</text>
        <circle class="pipe-status-dot ${termDotCls}" cx="${termX + 29.5}" cy="${(ry + rowH * 0.74 - 3).toFixed(1)}" r="2.1" />
        <text class="pipe-node-sub pipe-num ${termSubCls}" x="${termX + 36}" y="${(ry + rowH * 0.74).toFixed(1)}">${escapeHtml(termSubText)}</text>
      </g>
    `);

    // 专属流水线 #idx
    const pipeCls = term.isBusy ? "is-active" : "is-ready";
    const segGap = 4;
    const padX = 6;
    const segW = (pipeW - padX * 2 - segGap * 2) / 3;
    const segH = rowCount >= 3 ? 18.5 : 20.5;
    const segY = term.isBusy ? ry + 5 : ry + (rowH - segH) / 2;

    const segSvg = stageNames
      .map((sName, sIdx) => {
        const sx = pipeX + padX + sIdx * (segW + segGap);
        let boxCls = "pipe-stage-box";
        let txtCls = "pipe-stage-txt";
        if (term.isBusy) {
          if (sIdx < term.stageIdx) {
            boxCls += " is-done";
            txtCls += " is-done";
          } else if (sIdx === term.stageIdx) {
            boxCls += " is-current";
            txtCls += " is-current";
          }
        }
        return `
          <rect class="${boxCls}" x="${sx.toFixed(1)}" y="${segY.toFixed(1)}" width="${segW.toFixed(1)}" height="${segH}" />
          <text class="${txtCls}" x="${(sx + segW / 2).toFixed(1)}" y="${(segY + segH / 2 + 3.2).toFixed(1)}" text-anchor="middle">${sName}</text>
        `;
      })
      .join("");

    let pipeBottomSvg = "";
    if (term.isBusy) {
      const barX = pipeX + padX;
      const barW = pipeW - padX * 2;
      const barY = ry + rowH - 7.5;
      const fillW = Math.max(4, (barW * term.pct) / 100);
      const stageHint = truncateTopoText(term.stageText || "标准化处理中", 15);
      if (rowH >= 45) {
        pipeBottomSvg += `<text class="pipe-node-sub is-accent" style="font-size:9px" x="${barX}" y="${(barY - 3).toFixed(1)}">${escapeHtml(stageHint)}</text>`;
        pipeBottomSvg += `<text class="pipe-node-sub pipe-num is-accent" style="font-size:9px" x="${barX + barW}" y="${(barY - 3).toFixed(1)}" text-anchor="end">${term.pct}%</text>`;
      }
      pipeBottomSvg += `<rect class="pipe-prog-track" x="${barX}" y="${barY.toFixed(1)}" width="${barW}" height="2.8" rx="0.5" />`;
      pipeBottomSvg += `<rect class="pipe-prog-fill" x="${barX}" y="${barY.toFixed(1)}" width="${fillW.toFixed(1)}" height="2.8" rx="0.5" />`;
    }

    nodes.push(`
      <g class="pipe-node ${pipeCls}">
        <title>${escapeHtml(term.title)} 专属流水线：解包预检 ▸ 配准正射 ▸ COG封装${term.isBusy && term.stageText ? `（当前：${term.stageText} ${term.pct}%）` : ""}</title>
        ${renderAnatSlabRect(pipeX, ry, pipeW, rowH)}
        ${segSvg}
        ${pipeBottomSvg}
      </g>
    `);
  });

  if (overflowCount > 0) {
    nodes.push(
      `<text class="pipe-node-sub pipe-num is-ok" x="${termX + termW / 2}" y="${svgH - 2}" text-anchor="middle">+${overflowCount} 台在线终端并行运行中</text>`
    );
  }

  // 第 5 列：影像数据库（上下分行显示提示与数值，大数字永不冲突）
  const dbCls = anyTerminalBusy ? "is-clickable is-success" : "is-clickable is-ready";
  const todayAllVal = `${todayAddedCount > 0 ? `+${todayAddedCount}` : "0"} / ${dbPrimaryCount}`;

  nodes.push(`
    <g class="pipe-node ${dbCls}" data-pipe-action="open-search">
      <title>影像数据库：今日新增 ${todayAddedCount} 景 / 全部本地归档 ${dbPrimaryCount} 景（总编目 ${totalItemsCount} 景） · 仓库规模 ${repoScaleLabel}（点击跳转影像检索）</title>
      ${renderAnatSlabRect(dbX, dbY, dbW, dbH)}
      <g transform="translate(${dbX + 9}, ${(dbY + 6.5).toFixed(1)})">
        <ellipse class="pipe-icon is-ok" cx="6.5" cy="3" rx="5.3" ry="2.1" />
        <path class="pipe-icon is-ok" d="M1.2 3 V11.2 C1.2 12.4 3.6 13.3 6.5 13.3 C9.4 13.3 11.8 12.4 11.8 11.2 V3" />
        <path class="pipe-icon is-ok" d="M1.2 7.1 C1.2 8.3 3.6 9.2 6.5 9.2 C9.4 9.2 11.8 8.3 11.8 7.1" />
      </g>
      <text class="pipe-node-title" x="${dbX + 26}" y="${(dbY + 17.5).toFixed(1)}">影像数据库</text>
      <rect class="pipe-metric-card" x="${dbX + 8}" y="${(dbY + 24.5).toFixed(1)}" width="${dbW - 16}" height="39" />
      <text class="pipe-metric-lbl" x="${dbX + 12.5}" y="${(dbY + 37).toFixed(1)}">今日新增 / 全部</text>
      <text class="pipe-metric-val pipe-num is-ok" style="font-size:12.5px" x="${dbX + 12.5}" y="${(dbY + 56.5).toFixed(1)}">${escapeHtml(todayAllVal)}</text>
      <rect class="pipe-metric-card" x="${dbX + 8}" y="${(dbY + 68).toFixed(1)}" width="${dbW - 16}" height="39" />
      <text class="pipe-metric-lbl" x="${dbX + 12.5}" y="${(dbY + 80.5).toFixed(1)}">仓库规模</text>
      <text class="pipe-metric-val pipe-num" style="font-size:12.5px" x="${dbX + 12.5}" y="${(dbY + 100).toFixed(1)}">${escapeHtml(repoScaleLabel)}</text>
    </g>
  `);

  const termHeaderLabel =
    externalConnected.length > 0
      ? `03 · 工作终端 (${externalConnected.length})`
      : "03 · 工作终端 (本地)";

  const stationCenters = [
    ingX + ingW / 2,
    hubX + hubW / 2,
    termX + termW / 2,
    pipeX + pipeW / 2,
    dbX + dbW / 2,
  ];
  const minorTicks = [];
  for (let tx = 12; tx <= svgW - 12; tx += 18) {
    minorTicks.push(`<line class="anat-datum-rule" x1="${tx}" y1="18" x2="${tx}" y2="20.2" />`);
  }
  const majorTicks = stationCenters
    .map((cx) => `<line class="anat-datum-tick" x1="${cx.toFixed(1)}" y1="15.5" x2="${cx.toFixed(1)}" y2="21.5" />`)
    .join("");

  container.innerHTML = `
    <svg class="pipe-topo-svg" viewBox="0 0 ${svgW} ${svgH}" preserveAspectRatio="xMidYMid meet" aria-label="接收服务、任务中心、工作终端、专属流水线至影像数据库动态拓扑图">
      <g class="pipe-lane-headers">
        <text class="pipe-lane-label" x="${stationCenters[0]}" y="11" text-anchor="middle">01 · 接收服务</text>
        <text class="pipe-lane-label" x="${stationCenters[1]}" y="11" text-anchor="middle">02 · 任务中心</text>
        <text class="pipe-lane-label pipe-num" x="${stationCenters[2]}" y="11" text-anchor="middle">${escapeHtml(termHeaderLabel)}</text>
        <text class="pipe-lane-label" x="${stationCenters[3]}" y="11" text-anchor="middle">04 · 专属流水线</text>
        <text class="pipe-lane-label" x="${stationCenters[4]}" y="11" text-anchor="middle">05 · 影像数据库</text>
        <line class="anat-datum-rule" x1="8" y1="18" x2="${svgW - 8}" y2="18" />
        ${minorTicks.join("")}
        ${majorTicks}
      </g>
      <g class="pipe-edges-layer">${edges.join("")}</g>
      <g class="pipe-nodes-layer">${nodes.join("")}</g>
    </svg>
  `;
}

function formatLocalHms(iso) {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) {
    return String(iso).slice(11, 19);
  }
  const p = (n) => String(n).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

function renderAutoWatchControlBar(aw) {
  const dirEl = $("watch-dir-label");
  const subEl = $("watch-last-run-label");
  const toggleBtn = $("btn-watch-toggle");
  const runBtn = $("btn-watch-run-now");
  if (!dirEl || !subEl) return;

  const configured = Boolean(aw.configured);
  const enabled = Boolean(aw.enabled);
  const sweeping = Boolean(aw.running_sweep);

  dirEl.textContent = aw.watch_dir ? `盯盘: ${aw.watch_dir}` : "未配置盯盘目录";
  dirEl.title = aw.watch_dir ? `后台自动盯盘目录: ${aw.watch_dir}` : "未配置盯盘目录";

  if (!configured) {
    if (toggleBtn) {
      toggleBtn.disabled = true;
      toggleBtn.classList.remove("is-watching", "is-sweeping");
      toggleBtn.classList.add("is-paused");
      toggleBtn.title = "未配置后台盯盘目录（点击右侧“配置”按钮设置监听目录）";
    }
    if (runBtn) runBtn.disabled = true;
    subEl.textContent = "未配置后台自动盯盘目录 · 点击右上角“配置”按钮可设置监听目录与处理间隔";
    return;
  }

  if (toggleBtn) {
    toggleBtn.disabled = false;
    toggleBtn.classList.toggle("is-sweeping", sweeping);
    toggleBtn.classList.toggle("is-watching", !sweeping && enabled);
    toggleBtn.classList.toggle("is-paused", !sweeping && !enabled);
    toggleBtn.title = sweeping
      ? `正在巡检目录: ${aw.watch_dir}`
      : enabled
        ? `自动盯盘监控运行中（点击暂停） · 目录: ${aw.watch_dir}`
        : `自动盯盘监控已暂停（点击开启） · 目录: ${aw.watch_dir}`;
  }
  if (runBtn) {
    runBtn.disabled = sweeping;
    runBtn.textContent = sweeping ? "巡检中..." : "立即巡检";
  }

  const lr = aw.last_run || {};
  const interval = Number(aw.interval_secs) || 30;
  if (lr.last_scan_at) {
    const tStr = formatLocalHms(lr.last_scan_at);
    if (lr.last_error) {
      subEl.textContent = `上次巡检 ${tStr} 异常: ${lr.last_error}`;
    } else {
      const statePrefix = enabled ? `盯盘 ${interval}s` : "监控已暂停";
      const movedNote =
        Number(lr.moved_processed_count) > 0
          ? ` / 归档 ${lr.moved_processed_count}`
          : "";
      const transferringNote =
        Number(lr.skipped_transferring_count) > 0
          ? ` / 暂缓 ${lr.skipped_transferring_count}`
          : "";
      subEl.textContent = `${statePrefix} · 上次 ${tStr} · 扫描 ${lr.scanned_files || 0} / 入库 ${lr.ingested_count || 0}${movedNote}${transferringNote}`;
    }
  } else {
    subEl.textContent = enabled
      ? `每 ${interval} 秒自动监控盯盘目录新影像 · 完备自动入库，缺信息自动分流待审`
      : "当前已暂停后台定时监控，点击上方监控雷达图标可重新开启";
  }
}

function updateSelectedDaySummaryText(row, isToday) {
  const el = $("daily-selected-summary");
  if (!el || !row) return;
  const dayStr = row.date || row.day || "";
  const tag = isToday ? `${dayStr}（今日）` : dayStr;
  const active =
    (Number(row.pending) || 0) + (Number(row.processing) || 0) + (Number(row.active_count) || 0);
  const completed = Number(row.completed ?? row.completed_count) || 0;
  const review = Number(row.needs_review ?? row.needs_review_count) || 0;
  const failed = Number(row.failed ?? row.failed_count) || 0;
  const total = Number(row.total ?? row.total_count) || 0;
  const bytesPart =
    Number(row.total_bytes) > 0 ? ` · ${formatBytes(Number(row.total_bytes))}` : "";
  el.innerHTML =
    `<span class="daily-summary-head">` +
    `<strong>${escapeHtml(tag)}</strong>` +
    `<span class="insp-dim">共 <strong>${total}</strong> 个任务${escapeHtml(bytesPart)}</span>` +
    `</span>` +
    `<span class="daily-summary-metrics">` +
    `<span class="daily-lg-stat${completed === 0 ? " is-zero" : ""}" title="已入库: ${completed}" aria-label="已入库 ${completed}"><i class="lg-dot ok" aria-hidden="true"></i><b>${completed}</b></span>` +
    `<span class="daily-lg-stat${review === 0 ? " is-zero" : ""}" title="待人工审核: ${review}" aria-label="待人工审核 ${review}"><i class="lg-dot review" aria-hidden="true"></i><b>${review}</b></span>` +
    `<span class="daily-lg-stat${active === 0 ? " is-zero" : ""}" title="待处理/进行中: ${active}" aria-label="待处理或进行中 ${active}"><i class="lg-dot running" aria-hidden="true"></i><b>${active}</b></span>` +
    `<span class="daily-lg-stat${failed === 0 ? " is-zero" : ""}" title="失败/驳回: ${failed}" aria-label="失败或驳回 ${failed}"><i class="lg-dot err" aria-hidden="true"></i><b>${failed}</b></span>` +
    `</span>`;
}

function renderDailyIngestChart(daily) {
  const wrap = $("daily-stats-chart");
  if (!wrap) return;
  if (!daily.length) {
    wrap.innerHTML = `<div class="empty-hint">暂无按天统计数据</div>`;
    return;
  }

  const getDay = (d) => String(d.date || d.day || "");
  const getTotal = (d) => Number(d.total ?? d.total_count) || 0;
  const maxTotal = Math.max(1, ...daily.map(getTotal));
  const todayDay = getDay(daily[daily.length - 1]);
  const selectedDay =
    state.selectedStatsDay && daily.some((d) => getDay(d) === state.selectedStatsDay)
      ? state.selectedStatsDay
      : todayDay;
  state.selectedStatsDay = selectedDay;

  const showEveryNthLabel = daily.length > 16 ? 3 : daily.length > 10 ? 2 : 1;

  wrap.innerHTML = daily
    .map((d, idx) => {
      const dayKeyStr = getDay(d);
      const total = getTotal(d);
      const ok = Number(d.completed ?? d.completed_count) || 0;
      const rev = Number(d.needs_review ?? d.needs_review_count) || 0;
      const act =
        (Number(d.pending) || 0) + (Number(d.processing) || 0) + (Number(d.active_count) || 0);
      const err = Number(d.failed ?? d.failed_count) || 0;

      const pctOk = total > 0 ? (ok / maxTotal) * 100 : 0;
      const pctRev = total > 0 ? (rev / maxTotal) * 100 : 0;
      const pctAct = total > 0 ? (act / maxTotal) * 100 : 0;
      const pctErr = total > 0 ? (err / maxTotal) * 100 : 0;

      const shortDate = dayKeyStr.slice(5);
      const isToday = dayKeyStr === todayDay;
      const isSelected = dayKeyStr === selectedDay;
      const tooCloseToToday = showEveryNthLabel > 1 && idx === daily.length - 2;
      const showLabel = isToday || (!tooCloseToToday && (idx === 0 || idx % showEveryNthLabel === 0));

      return `
        <button
          type="button"
          class="daily-col${isToday ? " is-today" : ""}${isSelected ? " selected" : ""}"
          data-day="${escapeHtml(dayKeyStr)}"
          title="${escapeHtml(dayKeyStr)}: 共 ${total} (已入库 ${ok} / 待审核 ${rev} / 处理中 ${act} / 异常 ${err})"
        >
          <span class="daily-col-count">${total > 0 ? total : ""}</span>
          <span class="daily-bar-track">
            ${ok > 0 ? `<span class="bar-seg ok" style="height:${Math.max(5, pctOk)}%"></span>` : ""}
            ${rev > 0 ? `<span class="bar-seg review" style="height:${Math.max(5, pctRev)}%"></span>` : ""}
            ${act > 0 ? `<span class="bar-seg running" style="height:${Math.max(5, pctAct)}%"></span>` : ""}
            ${err > 0 ? `<span class="bar-seg err" style="height:${Math.max(5, pctErr)}%"></span>` : ""}
          </span>
          <span class="daily-col-date">${showLabel ? escapeHtml(shortDate) : "·"}</span>
        </button>
      `;
    })
    .join("");

  const activeRow = daily.find((d) => getDay(d) === selectedDay) || daily[daily.length - 1];
  updateSelectedDaySummaryText(activeRow, getDay(activeRow) === todayDay);

  wrap.querySelectorAll(".daily-col").forEach((col) => {
    const pick = () => {
      const day = col.dataset.day;
      state.selectedStatsDay = day;
      wrap.querySelectorAll(".daily-col").forEach((c) => {
        c.classList.toggle("selected", c.dataset.day === day);
      });
      const row = daily.find((r) => getDay(r) === day);
      if (row) updateSelectedDaySummaryText(row, getDay(row) === todayDay);
    };
    col.addEventListener("mouseenter", pick);
    col.addEventListener("click", pick);
  });
}

async function handleToggleAutoWatch() {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  if (!isAdminUser()) {
    showToast("仅管理员可切换后台自动盯盘入库");
    return;
  }
  const curEnabled = Boolean(state.ingestStats?.auto_watch?.enabled);
  try {
    const resp = await fetch("/api/v1/ingest/auto-watch", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ enabled: !curEnabled, run_now: false }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "切换自动盯盘状态失败");
      return;
    }
    showToast(!curEnabled ? "已开启后台自动盯盘入库" : "已暂停后台自动盯盘入库");
    await refreshIngestDashboard({ silent: true });
  } catch (err) {
    showToast(`操作异常: ${err}`);
  }
}

async function handleRunAutoWatchNow() {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  if (!isAdminUser()) {
    showToast("仅管理员可触发盯盘目录立即巡检");
    return;
  }
  const btn = $("btn-watch-run-now");
  if (btn) {
    btn.disabled = true;
    btn.textContent = "巡检中...";
  }
  state.manualScanInFlight = true;
  syncIngestPollingMode();
  setTimeout(() => refreshIngestDashboard({ silent: true }), 450);
  try {
    const resp = await fetch("/api/v1/ingest/auto-watch", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ run_now: true }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "执行盯盘巡检失败");
      return;
    }
    const rep = data.scan_report || {};
    const skippedInflight = Number(rep.skipped_transferring_count) || 0;
    if ((rep.ingested_count || 0) > 0 || (rep.needs_review_count || 0) > 0) {
      const skipTail = skippedInflight > 0 ? `，另有 ${skippedInflight} 个传输中文件已暂缓等待写完` : "";
      showToast(
        `自动盯盘巡检完成：入库 ${rep.ingested_count || 0} 景，转待人工审核 ${rep.needs_review_count || 0} 景${skipTail}`
      );
      refreshMvtTiles();
      runSearch();
    } else if (skippedInflight > 0) {
      showToast(
        `检测到 ${skippedInflight} 个文件正在拷贝写入中，已自动暂缓等待传输完成后下一轮入库`
      );
    } else {
      showToast(
        `盯盘目录巡检完成：扫描 ${rep.scanned_files || 0} 个文件，无新增待处理影像`
      );
    }
    await refreshIngestDashboard();
  } catch (err) {
    showToast(`巡检异常: ${err}`);
  } finally {
    state.manualScanInFlight = false;
    syncIngestPollingMode();
    if (btn) {
      btn.disabled = false;
      btn.textContent = "立即巡检";
    }
  }
}

function resolveReadonlyWorkerUrl(serverWorkerUrl) {
  const browserUrl = `${window.location.origin}/api/v1/ingest/gf-preproc`;
  if (!serverWorkerUrl) return browserUrl;
  try {
    const u = new URL(serverWorkerUrl);
    const isServerLoopback =
      u.hostname === "127.0.0.1" || u.hostname === "localhost" || u.hostname === "0.0.0.0";
    const browserHost = window.location.hostname;
    const isBrowserLoopback =
      browserHost === "127.0.0.1" || browserHost === "localhost";
    if (isServerLoopback && !isBrowserLoopback) {
      return browserUrl;
    }
    return serverWorkerUrl;
  } catch {
    return browserUrl;
  }
}

function switchPipelineConfigTab(tabName) {
  const target = tabName === "gf" ? "gf" : "watch";
  document.querySelectorAll("[data-pipeline-cfg-tab]").forEach((btn) => {
    const active = btn.dataset.pipelineCfgTab === target;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  const watchPane = $("pipeline-cfg-pane-watch");
  const gfPane = $("pipeline-cfg-pane-gf");
  if (watchPane) watchPane.hidden = target !== "watch";
  if (gfPane) gfPane.hidden = target !== "gf";
}

function updateGfVisualCogUi(emitVisual) {
  const lbl = $("chk-gf-emit-visual-cog-label");
  const hint = $("gf-visual-cog-hint");
  if (lbl) {
    lbl.textContent = emitVisual
      ? "允许输出 8-bit 真彩色视觉 COG（visual_cog.tif）"
      : "已禁止输出 8-bit 真彩色视觉 COG（仅输出 16-bit 多光谱分析 COG）";
  }
  if (hint) {
    hint.textContent = emitVisual
      ? "当前每景高分数据同时输出 16-bit 4 波段分析级 COG 与 8-bit 真彩色视觉 COG；取消勾选即可禁止输出 visual-cog。"
      : "已禁止输出 visual_cog.tif，每景仅保留 1 个 16-bit 4 波段分析级 COG（节省约 35% 存储空间与归档耗时，地图瓦片自动动态拉伸真彩色）。";
  }
}

async function openPipelineConfigModal(initialTab = "watch") {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  const errEl = $("pipeline-cfg-error");
  errEl?.classList.add("hidden");
  switchPipelineConfigTab(typeof initialTab === "string" ? initialTab : "watch");

  let aw = state.ingestStats?.auto_watch || {};
  try {
    const resp = await fetch("/api/v1/ingest/auto-watch");
    if (resp.ok) {
      aw = await resp.json();
    }
  } catch {
    // 降级使用当前内存缓存状态
  }

  const admin = isAdminUser();
  const dirInp = $("inp-watch-dir");
  const ivInp = $("inp-watch-interval");
  const chkEl = $("chk-watch-enabled");
  const chkLbl = $("chk-watch-enabled-label");
  const postSel = $("sel-watch-post-action");
  const procInp = $("inp-watch-processed-dir");
  const urlInp = $("inp-pipeline-worker-url");
  const hintEl = $("watch-allowed-roots-hint");
  const saveBtn = $("btn-save-pipeline-cfg");

  const rawDir = aw.watch_dir && !String(aw.watch_dir).startsWith(".../") ? aw.watch_dir : "";
  if (dirInp) {
    dirInp.value = rawDir;
    dirInp.disabled = !admin;
  }
  if (ivInp) {
    ivInp.value = String(Number(aw.interval_secs) || 30);
    ivInp.disabled = !admin;
  }
  if (chkEl) {
    chkEl.checked = Boolean(aw.enabled);
    chkEl.disabled = !admin;
  }
  if (chkLbl) {
    chkLbl.textContent = Boolean(aw.enabled)
      ? "开启后台定时监听处理"
      : "暂停后台定时监听处理";
  }
  const moveEnabled = aw.move_to_processed !== false;
  if (postSel) {
    postSel.value = moveEnabled ? "move_processed" : "keep";
    postSel.disabled = !admin;
  }
  if (procInp) {
    procInp.value = aw.processed_dir || "";
    procInp.placeholder = rawDir ? `默认: ${rawDir.replace(/\/+$/, "")}/processed` : "留空默认: <监听目录>/processed";
    procInp.disabled = !admin || !moveEnabled;
  }
  const gfEmitChk = $("chk-gf-emit-visual-cog");
  const gfCompSel = $("sel-gf-cog-compress");
  const gfPanSel = $("sel-gf-pan-sharpen");
  const gfCrsSel = $("sel-gf-target-crs");
  const gfCrsCustomInp = $("inp-gf-target-crs-custom");
  const emitVisual = aw.gf_emit_visual_cog !== false;
  if (gfEmitChk) {
    gfEmitChk.checked = emitVisual;
    gfEmitChk.disabled = !admin;
  }
  updateGfVisualCogUi(emitVisual);
  const presetCrsValues = [
    "EPSG:4490",
    "CGCS2000_GK3",
    "CGCS2000_GK6",
    "EPSG:4326",
    "WGS84_UTM",
    "EPSG:3857",
  ];
  const curTargetCrs = String(aw.gf_target_crs || "EPSG:4490").trim().toUpperCase();
  const isPresetCrs = presetCrsValues.includes(curTargetCrs);
  if (gfCrsSel) {
    gfCrsSel.value = isPresetCrs ? curTargetCrs : "custom";
    gfCrsSel.disabled = !admin;
  }
  if (gfCrsCustomInp) {
    gfCrsCustomInp.value = isPresetCrs ? "" : curTargetCrs;
    gfCrsCustomInp.disabled = !admin || isPresetCrs;
  }
  if (gfCompSel) {
    const comp = String(aw.gf_cog_compress || "zstd").toLowerCase();
    gfCompSel.value = ["zstd", "lzw", "deflate"].includes(comp) ? comp : "zstd";
    gfCompSel.disabled = !admin;
  }
  if (gfPanSel) {
    const ps = String(aw.gf_pan_sharpen || "gram-schmidt").toLowerCase();
    gfPanSel.value = ps === "none" ? "none" : "gram-schmidt";
    gfPanSel.disabled = !admin;
  }
  if (urlInp) {
    urlInp.value = resolveReadonlyWorkerUrl(aw.worker_url);
  }
  if (hintEl) {
    const roots = Array.isArray(aw.allowed_roots) ? aw.allowed_roots.filter(Boolean) : [];
    if (!admin) {
      hintEl.textContent = "当前账号为普通用户，仅管理员可修改监听目录与处理间隔。";
    } else if (roots.length > 0) {
      hintEl.textContent = `允许配置在以下根目录内（不存在的子目录将自动创建）：${roots.join(" , ")}`;
    } else {
      hintEl.textContent = "支持服务端绝对路径（或 ~/...），不存在的目录保存时自动创建；留空则停用后台目录监听。";
    }
  }
  if (saveBtn) {
    saveBtn.disabled = !admin;
  }

  openModal("modal-pipeline-config");
  if (admin) {
    setTimeout(() => dirInp?.focus(), 30);
  }
}

async function handleSavePipelineConfig(e) {
  e.preventDefault();
  const errEl = $("pipeline-cfg-error");
  errEl?.classList.add("hidden");

  if (!isAdminUser()) {
    if (errEl) {
      errEl.textContent = "仅管理员可修改自动流水线配置";
      errEl.classList.remove("hidden");
    }
    return;
  }

  const watchDir = ($("inp-watch-dir")?.value || "").trim();
  const intervalSecs = Number($("inp-watch-interval")?.value);
  let enabled = Boolean($("chk-watch-enabled")?.checked);
  const moveToProcessed = $("sel-watch-post-action")?.value !== "keep";
  const processedDir = ($("inp-watch-processed-dir")?.value || "").trim();
  const gfEmitVisualCog = $("chk-gf-emit-visual-cog")
    ? Boolean($("chk-gf-emit-visual-cog").checked)
    : true;
  const gfCogCompress = ($("sel-gf-cog-compress")?.value || "zstd").trim().toLowerCase();
  const gfPanSharpen = ($("sel-gf-pan-sharpen")?.value || "gram-schmidt").trim().toLowerCase();
  const gfCrsChoice = ($("sel-gf-target-crs")?.value || "EPSG:4490").trim();
  const gfTargetCrs =
    gfCrsChoice === "custom"
      ? ($("inp-gf-target-crs-custom")?.value || "").trim().toUpperCase()
      : gfCrsChoice;

  if (gfCrsChoice === "custom" && !gfTargetCrs) {
    switchPipelineConfigTab("gf");
    if (errEl) {
      errEl.textContent = "请填写自定义目标投影 EPSG 编码（如 EPSG:4544）";
      errEl.classList.remove("hidden");
    }
    return;
  }

  if (!Number.isFinite(intervalSecs) || intervalSecs < 5 || intervalSecs > 86400) {
    switchPipelineConfigTab("watch");
    if (errEl) {
      errEl.textContent = "监听处理的间隔需在 5 ~ 86400 秒之间";
      errEl.classList.remove("hidden");
    }
    return;
  }
  if (!watchDir) {
    enabled = false;
  }

  const saveBtn = $("btn-save-pipeline-cfg");
  if (saveBtn) saveBtn.disabled = true;
  try {
    const resp = await fetch("/api/v1/ingest/auto-watch", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        watch_dir: watchDir,
        move_to_processed: moveToProcessed,
        processed_dir: processedDir,
        interval_secs: Math.round(intervalSecs),
        enabled,
        gf_emit_visual_cog: gfEmitVisualCog,
        gf_cog_compress: gfCogCompress,
        gf_pan_sharpen: gfPanSharpen,
        gf_target_crs: gfTargetCrs,
        run_now: false,
      }),
    });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      if (errEl) {
        errEl.textContent = data.error || "保存自动流水线配置失败";
        errEl.classList.remove("hidden");
      }
      return;
    }
    closeModal("modal-pipeline-config");
    showToast("已保存自动流水线监听配置");
    await refreshIngestDashboard({ silent: true });
  } catch (err) {
    if (errEl) {
      errEl.textContent = `保存异常: ${err}`;
      errEl.classList.remove("hidden");
    }
  } finally {
    if (saveBtn) saveBtn.disabled = false;
  }
}


function buildJobStageTrailHtml(job) {
  const st = String(job.status || "").toUpperCase();
  if (st === "COMPLETED") {
    return (
      `<div class="job-stage-trail">` +
      `<span class="job-stage-chip done">① 自动接入</span>` +
      `<span>→</span><span class="job-stage-chip done">② 空间预检</span>` +
      `<span>→</span><span class="job-stage-chip done">③ COG+快视图</span>` +
      `<span>→</span><span class="job-stage-chip done">④ 已归档上架</span>` +
      `</div>`
    );
  }
  if (st === "NEEDS_REVIEW") {
    return (
      `<div class="job-stage-trail">` +
      `<span class="job-stage-chip done">① 自动接入</span>` +
      `<span>→</span><span class="job-stage-chip warn">② 缺空间信息暂停</span>` +
      `<span>→</span><span class="job-stage-chip warn">待人工补全后转码</span>` +
      `</div>`
    );
  }
  if (st === "NORMALIZING" || st === "PROCESSING") {
    return (
      `<div class="job-stage-trail">` +
      `<span class="job-stage-chip done">① 自动接入</span>` +
      `<span>→</span><span class="job-stage-chip done">② 空间预检</span>` +
      `<span>→</span><span class="job-stage-chip active">③ 正在转 COG 切片...</span>` +
      `</div>`
    );
  }
  if (st === "VERIFYING") {
    return (
      `<div class="job-stage-trail">` +
      `<span class="job-stage-chip done">① 自动接入</span>` +
      `<span>→</span><span class="job-stage-chip active">② 正在校验坐标与哈希...</span>` +
      `</div>`
    );
  }
  if (st === "UPLOADING" || st === "PENDING") {
    return (
      `<div class="job-stage-trail">` +
      `<span class="job-stage-chip active">① 正在传输接入...</span>` +
      `<span>→</span><span class="job-stage-chip">② 空间预检</span>` +
      `<span>→</span><span class="job-stage-chip">③ COG转码</span>` +
      `</div>`
    );
  }
  if (st === "REJECTED") {
    return (
      `<div class="job-stage-trail">` +
      `<span class="job-stage-chip done">① 自动接入</span>` +
      `<span>→</span><span class="job-stage-chip err">人工审核已驳回</span>` +
      `</div>`
    );
  }
  return (
    `<div class="job-stage-trail">` +
    `<span class="job-stage-chip err">自动化处理异常终止</span>` +
    `</div>`
  );
}

async function loadIngestJobs({ silent = false } = {}) {
  const wrap = $("jobs-list");
  const countLbl = $("jobs-queue-count-label");
  const pagWrap = $("jobs-pagination");
  if (!isAdminUser()) {
    state.ingestJobsCache = [];
    if (!silent && wrap) {
      wrap.innerHTML = state.authenticated
        ? `<div class="empty-hint">当前登录账号为普通用户，入库任务队列与人工审核仅对管理员开放（您可在“影像检索”与“数据集”中创建管理个人数据集）。</div>`
        : `<div class="empty-hint">请先登录管理员账号查看与审核入库任务明细（上方实时统计与按天趋势无需登录即可查看）。</div>`;
    }
    if (countLbl) countLbl.textContent = "";
    pagWrap?.classList.add("hidden");
    stopJobsPolling();
    return;
  }
  try {
    const filterParam = state.ingestJobFilter
      ? `&status=${encodeURIComponent(state.ingestJobFilter)}`
      : "";
    const resp = await fetch(`/api/v1/ingest/jobs?limit=100${filterParam}`);
    if (resp.status === 401 || resp.status === 403) {
      if (!silent) {
        wrap.innerHTML =
          resp.status === 403
            ? `<div class="empty-hint">当前登录账号为普通用户，入库任务队列与人工审核仅对管理员开放（您可在“影像检索”与“数据集”中创建管理个人数据集）。</div>`
            : `<div class="empty-hint">请先登录管理员账号查看与审核入库任务明细（上方实时统计与按天趋势无需登录即可查看）。</div>`;
      }
      if (countLbl) countLbl.textContent = "";
      pagWrap?.classList.add("hidden");
      stopJobsPolling();
      return;
    }
    const jobs = await resp.json();
    state.ingestJobsCache = Array.isArray(jobs) ? jobs : [];
    if (countLbl) {
      countLbl.textContent = state.ingestJobsCache.length
        ? `${state.ingestJobsCache.length} 条`
        : "";
    }

    // 当队列筛选为“进行中”等非全量视图时，若已跟踪的远程拉取任务从活动列表中消失，单查确认其最终完成/失败状态
    if (state.ingestJobFilter && state.activePullJobs.size > 0) {
      const seenIds = new Set(state.ingestJobsCache.map((j) => j.job_id));
      for (const [itemId, tracked] of Array.from(state.activePullJobs.entries())) {
        if (!seenIds.has(tracked.job_id)) {
          try {
            const jr = await fetch(`/api/v1/ingest/jobs/${encodeURIComponent(tracked.job_id)}`);
            if (jr.ok) {
              const fin = await jr.json();
              if (fin.status === "COMPLETED") {
                state.activePullJobs.delete(itemId);
                showToast("外部原图拉取与切片转码完成！已自动升级为“本地有原图”");
                refreshMvtTiles();
                runSearch();
                if (state.activeItemId === itemId) {
                  selectAndInspectScene(itemId, { flyTo: true });
                }
              } else if (fin.status === "FAILED") {
                state.activePullJobs.set(itemId, fin);
                if (state.activeItemId === itemId) {
                  renderInspectorPullProgress(itemId);
                }
                showToast(`远程拉取失败: ${fin.error_message || "请查看任务记录"}`);
                state.activePullJobs.delete(itemId);
              }
            }
          } catch {
            // ignore transient check error
          }
        }
      }
    }

    if (!state.ingestJobsCache.length) {
      wrap._lastJobsHtml = null;
      wrap.innerHTML = `<div class="empty-hint">${
        state.ingestJobFilter === "ACTIVE"
          ? "当前暂无进行中的入库任务。"
          : state.ingestJobFilter
            ? "当前筛选条件下暂无任务记录。"
            : "暂无入库任务记录。"
      }</div>`;
      pagWrap?.classList.add("hidden");
      syncIngestPollingMode();
      return;
    }

    let runningCount = 0;
    let reviewCount = 0;
    for (const j of state.ingestJobsCache) {
      if (isJobRunningStatus(j.status)) {
        runningCount += 1;
      }
      if (j.status === "NEEDS_REVIEW") {
        reviewCount += 1;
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
      } else if (
        j.source_kind === "REMOTE_PULL" &&
        isJobRunningStatus(j.status) &&
        j.target_item_id
      ) {
        state.activePullJobs.set(j.target_item_id, j);
        if (state.activeItemId === j.target_item_id) {
          renderInspectorPullProgress(j.target_item_id);
        }
      }
    }

    if (!state.ingestStats) {
      updateNavActiveJobsBadge(runningCount, reviewCount);
    }
    syncIngestPollingMode();

    renderIngestJobsListAndPagination();
  } catch (err) {
    if (!silent) {
      if (wrap) wrap._lastJobsHtml = null;
      wrap.innerHTML = `<div class="empty-hint">读取记录失败: ${escapeHtml(err)}</div>`;
      pagWrap?.classList.add("hidden");
    }
  }
}

function formatJobCompactTime(iso) {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) {
    const full = String(iso).slice(0, 19).replace("T", " ");
    const curYear = String(new Date().getFullYear());
    return full.startsWith(`${curYear}-`) ? full.slice(5, 16) : full.slice(0, 16);
  }
  const p = (n) => String(n).padStart(2, "0");
  const yr = d.getFullYear();
  const mdhm = `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
  return yr === new Date().getFullYear() ? mdhm : `${yr}-${mdhm}`;
}

function bindJobsListDelegationOnce(wrap) {
  if (!wrap || wrap._delegatedBound) return;
  wrap._delegatedBound = true;
  wrap.addEventListener("pointerdown", () => {
    wrap._pointerDownAt = Date.now();
  });
  window.addEventListener("pointerup", () => {
    wrap._pointerDownAt = 0;
  });

  wrap.addEventListener("click", async (e) => {
    const reimportBtn = e.target.closest(".btn-reimport-job");
    if (reimportBtn && wrap.contains(reimportBtn)) {
      e.preventDefault();
      e.stopPropagation();
      if (reimportBtn.disabled) return;
      const jobId = reimportBtn.dataset.jobId;
      const fileName = reimportBtn.dataset.fileName || jobId;
      const okConfirm = await showConfirmDialog({
        title: "强制重新导入影像",
        targetHtml: `<strong translate="no">${escapeHtml(fileName)}</strong>`,
        bodyHtml:
          `确认使用最新预处理引擎重新导入该数据包吗？<br/>` +
          `• 自动从 <code>processed</code> 已完成目录找回原包移回监听目录；<br/>` +
          `• <strong>原地复用既有编目记录</strong>（影像 ID、所属数据集样本关联及外部引用全部保持不变）；<br/>` +
          `• 新 COG、快视图与单页 HTML 精度报告生成后原子替换，并自动回收旧存储文件。`,
        confirmLabel: "强制重新导入",
        danger: false,
      });
      if (!okConfirm) return;
      reimportBtn.disabled = true;
      try {
        const resp = await fetch(`/api/v1/ingest/jobs/${encodeURIComponent(jobId)}/reimport`, {
          method: "POST",
          credentials: "same-origin",
        });
        const data = await resp.json().catch(() => ({}));
        if (!resp.ok) {
          throw new Error(data.error || `强制重新导入失败 (HTTP ${resp.status})`);
        }
        showToast(
          `已从 ${data.restoredFromProcessed ? "processed 目录恢复" : "监听目录定位"} ${fileName}，完成后将原地更新原编目记录`
        );
        await loadIngestStats({ silent: true });
        if (state.ingestJobFilter && state.ingestJobFilter !== "ACTIVE") {
          setJobFilterAndReload("ACTIVE");
        } else {
          state.ingestJobsPage = 1;
          await loadIngestJobs({ silent: true });
        }
        setTimeout(() => {
          refreshIngestDashboard({ silent: true });
        }, 800);
      } catch (err) {
        showToast(err.message || "强制重新导入失败", true);
        reimportBtn.disabled = false;
      }
      return;
    }

    const reviewBtn = e.target.closest(".btn-open-review");
    if (reviewBtn && wrap.contains(reviewBtn)) {
      e.stopPropagation();
      const target = (state.ingestJobsCache || []).find(
        (x) => x.job_id === reviewBtn.dataset.jobId
      );
      if (target) openReviewJobModal(target);
      return;
    }

    const rejectBtn = e.target.closest(".btn-quick-reject");
    if (rejectBtn && wrap.contains(rejectBtn)) {
      e.stopPropagation();
      quickRejectReviewJob(rejectBtn.dataset.jobId);
      return;
    }

    if (e.target.closest("button")) return;
    const jumpRow = e.target.closest(".job-row[data-jump-id]");
    if (jumpRow && wrap.contains(jumpRow)) {
      selectAndInspectScene(jumpRow.dataset.jumpId, { flyTo: true });
    }
  });
}

function renderIngestJobsListAndPagination() {
  const wrap = $("jobs-list");
  const pagWrap = $("jobs-pagination");
  const pageInfoEl = $("jobs-page-info");
  const pageCtrlEl = $("jobs-page-controls");
  if (!wrap) return;

  bindJobsListDelegationOnce(wrap);

  // 用户正在点击任务行按钮（pointerdown 与 pointerup 之间）时不后台重绘 DOM，杜绝浏览器合成 click 事件丢失
  if (wrap._pointerDownAt && Date.now() - wrap._pointerDownAt < 800) {
    return;
  }

  const jobs = state.ingestJobsCache || [];
  const pageSize = state.ingestJobsPageSize || 10;
  const totalPages = Math.max(1, Math.ceil(jobs.length / pageSize));
  if (state.ingestJobsPage > totalPages) state.ingestJobsPage = totalPages;
  if (state.ingestJobsPage < 1) state.ingestJobsPage = 1;

  const startIdx = (state.ingestJobsPage - 1) * pageSize;
  const pageJobs = jobs.slice(startIdx, startIdx + pageSize);

  const nextJobsHtml = pageJobs
    .map((j) => {
      const st = String(j.status || "").toUpperCase();
      const ok = st === "COMPLETED";
      const needsReview = st === "NEEDS_REVIEW";
      const failed = st === "FAILED" || st === "REJECTED";
      const running = isJobRunningStatus(st);
      const stateModifier = ok
        ? "is-ok"
        : needsReview
          ? "is-review"
          : failed
            ? "is-err"
            : running
              ? "is-running"
              : "";
      const prog = computeJobProgressTelemetry(j);
      const sizeLabel = prog.sizeText;
      const canLocate = Boolean(ok && j.target_item_id);
      const srcKindUpper = String(j.source_kind || "").toUpperCase();
      const canReimport =
        isAdminUser() &&
        (ok || failed) &&
        srcKindUpper !== "VENDOR_HARVEST" &&
        srcKindUpper !== "REMOTE_PULL";

      const ctx = j.review_context || {};
      const dimsText =
        ctx.detected_width && ctx.detected_height
          ? `${ctx.detected_width} × ${ctx.detected_height} px · ${ctx.detected_bands || "?"} 波段`
          : "";
      const timeStr = formatJobCompactTime(j.updated_at);

      return `
        <div class="job-row${canLocate ? " is-clickable" : ""}" ${
          canLocate
            ? `data-jump-id="${escapeHtml(j.target_item_id)}" title="点击在三维地球上定位查看"`
            : ""
        }>
          <div class="job-row-head">
            <div class="job-row-title-wrap">
              <span class="job-status-dot ${stateModifier}" aria-hidden="true"></span>
              <span class="job-row-name" translate="no" title="${escapeHtml(j.file_name)}">${escapeHtml(
                j.file_name
              )}</span>
            </div>
            <div class="job-row-right">
              <span class="job-status-text ${stateModifier}">${escapeHtml(
                labelJobStatus(st, j.source_kind)
              )}</span>
              ${
                canReimport
                  ? `<button type="button" class="job-locate-btn btn-reimport-job" data-job-id="${escapeHtml(
                      j.job_id
                    )}" data-file-name="${escapeHtml(
                      j.file_name
                    )}" title="强制重新导入（从 processed 目录找回原包并原地更新编目记录）" aria-label="强制重新导入"><svg viewBox="0 0 16 16" width="13" height="13" fill="currentColor" aria-hidden="true"><path d="M1.705 8.005a.75.75 0 0 1 .834.656 5.5 5.5 0 0 0 9.592 2.97l-1.204-1.204a.25.25 0 0 1 .177-.427h3.646a.25.25 0 0 1 .25.25v3.646a.25.25 0 0 1-.427.177l-1.38-1.38A7.002 7.002 0 0 1 1.05 8.84a.75.75 0 0 1 .656-.834ZM8 2.5a5.487 5.487 0 0 0-4.131 1.869l1.204 1.204A.25.25 0 0 1 4.896 6H1.25A.25.25 0 0 1 1 5.75V2.104a.25.25 0 0 1 .427-.177l1.38 1.38A7.002 7.002 0 0 1 14.95 7.16a.75.75 0 0 1-1.49.178A5.5 5.5 0 0 0 8 2.5Z"/></svg></button>`
                  : ""
              }
            </div>
          </div>
          <div class="job-row-meta">
            <span class="job-row-meta-left">${escapeHtml(labelJobSource(j.source_kind))} · ${escapeHtml(
              sizeLabel
            )}</span>
            <span class="job-row-time" translate="no">${escapeHtml(timeStr)}</span>
          </div>
          ${running ? `<div class="job-row-indent">${buildJobProgressBarHtml(prog)}</div>` : ""}
          ${
            needsReview
              ? `<div class="job-review-inline">
                   <div class="job-review-info">
                     <span class="job-review-reason">${escapeHtml(
                       j.error_message || "缺少空间坐标或四至范围，需人工补全"
                     )}</span>
                     ${dimsText ? `<span class="job-review-specs" translate="no">${escapeHtml(dimsText)}</span>` : ""}
                   </div>
                   <div class="job-review-actions">
                     <button type="button" class="job-inline-btn is-warn btn-open-review" data-job-id="${escapeHtml(
                       j.job_id
                     )}">审核补全</button>
                     <button type="button" class="job-inline-btn is-danger btn-quick-reject" data-job-id="${escapeHtml(
                       j.job_id
                     )}">驳回</button>
                   </div>
                 </div>`
              : ""
          }
          ${
            failed && j.error_message
              ? `<div class="job-err-inline">${escapeHtml(j.error_message)}</div>`
              : ""
          }
        </div>
      `;
    })
    .join("");

  // 仅当渲染 HTML 实际发生变化时才更新 DOM，避免 1s/3s 定时轮询反复销毁重建按钮导致点击无响应
  if (wrap._lastJobsHtml !== nextJobsHtml) {
    wrap._lastJobsHtml = nextJobsHtml;
    wrap.innerHTML = nextJobsHtml;
  }

  if (!pagWrap || !pageInfoEl || !pageCtrlEl) return;
  if (totalPages <= 1) {
    pagWrap.classList.add("hidden");
    pageCtrlEl._lastPagHtml = null;
    return;
  }

  pagWrap.classList.remove("hidden");
  pageInfoEl.textContent = `共 ${jobs.length} 条 · 第 ${state.ingestJobsPage}/${totalPages} 页`;

  const nextPagHtml = buildCompactPaginationHtml(
    state.ingestJobsPage,
    totalPages,
    "data-job-page"
  );
  if (pageCtrlEl._lastPagHtml !== nextPagHtml) {
    pageCtrlEl._lastPagHtml = nextPagHtml;
    pageCtrlEl.innerHTML = nextPagHtml;
    pageCtrlEl.querySelectorAll(".ds-page-btn").forEach((b) => {
      b.addEventListener("click", () => {
        const nextP = Number(b.dataset.jobPage);
        if (
          Number.isFinite(nextP) &&
          nextP >= 1 &&
          nextP <= totalPages &&
          nextP !== state.ingestJobsPage
        ) {
          state.ingestJobsPage = nextP;
          renderIngestJobsListAndPagination();
        }
      });
    });
  }
}

function openReviewJobModal(job) {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  if (!isAdminUser()) {
    showToast("仅管理员可执行待入库人工审核");
    return;
  }
  state.reviewTargetJob = job;
  $("review-job-error").classList.add("hidden");

  const ctx = job.review_context || {};
  const dims =
    ctx.detected_width && ctx.detected_height
      ? `${ctx.detected_width} × ${ctx.detected_height} 像素 · ${ctx.detected_bands || "?"} 波段`
      : "栅格像素可读";
  const crsDetected = ctx.detected_crs ? `原图自带 CRS: ${escapeHtml(ctx.detected_crs)}` : "原图未携带 CRS";

  $("review-job-summary").innerHTML =
    `<div><strong>待审核文件：</strong><code>${escapeHtml(job.file_name)}</code></div>` +
    `<div class="muted-text" style="margin-top:3px">来源: ${escapeHtml(labelJobSource(job.source_kind))} · 文件大小: ${formatBytes(job.received_bytes)} · ${escapeHtml(dims)} (${crsDetected})</div>`;

  $("review-job-reason").textContent =
    job.error_message || "缺少空间参考系或四至坐标范围，请人工核对补全后继续标准化入库。";

  $("rev-crs").value = "EPSG:4326";
  $("rev-crs-preset").value = "EPSG:4326";
  $("rev-bbox").value = "";
  $("rev-constellation").value = ctx.suggested_constellation || "";
  $("rev-satellite").value = ctx.suggested_satellite_id || "";
  $("rev-acq-time").value = "";

  openModal("modal-review-job");
}

function fillReviewBboxFromCurrentEarthView() {
  const vp = getCurrentMapViewportSpatialScope();
  if (vp && Array.isArray(vp.bbox) && vp.bbox.length === 4) {
    const [w, s, e, n] = vp.bbox;
    // 取当前视野中心 40% 适度景框，避免超大半球范围
    const cx = 0.5 * (w + e);
    const cy = 0.5 * (s + n);
    const hw = Math.min(2.0, Math.max(0.02, (e - w) * 0.22));
    const hh = Math.min(2.0, Math.max(0.02, (n - s) * 0.22));
    $("rev-crs").value = "EPSG:4326";
    $("rev-crs-preset").value = "EPSG:4326";
    $("rev-bbox").value = [cx - hw, cy - hh, cx + hw, cy + hh]
      .map((v) => v.toFixed(4))
      .join(",");
    return;
  }
  $("rev-crs").value = "EPSG:4326";
  $("rev-crs-preset").value = "EPSG:4326";
  $("rev-bbox").value = "113.6200,34.7200,113.7000,34.7800";
}

function fillReviewBboxFromSearchInput() {
  try {
    const box = parseBboxInput();
    if (box && box.length === 4) {
      $("rev-crs").value = "EPSG:4326";
      $("rev-crs-preset").value = "EPSG:4326";
      $("rev-bbox").value = box.map((v) => v.toFixed(4)).join(",");
      return;
    }
  } catch {
    // ignore
  }
  if (state.selectedRegion && Array.isArray(state.selectedRegion.bbox)) {
    $("rev-crs").value = "EPSG:4326";
    $("rev-crs-preset").value = "EPSG:4326";
    $("rev-bbox").value = state.selectedRegion.bbox.map((v) => Number(v).toFixed(4)).join(",");
    return;
  }
  fillReviewBboxFromCurrentEarthView();
}

async function handleReviewJobApproveSubmit(evt) {
  evt.preventDefault();
  const job = state.reviewTargetJob;
  if (!job) return;
  const errEl = $("review-job-error");
  errEl.classList.add("hidden");

  const override_crs = $("rev-crs").value.trim() || "EPSG:4326";
  const bboxRaw = $("rev-bbox").value.trim();
  let override_bbox = null;
  if (bboxRaw) {
    const parts = bboxRaw.split(",").map((s) => Number(s.trim()));
    if (
      parts.length !== 4 ||
      parts.some((n) => !Number.isFinite(n)) ||
      parts[0] >= parts[2] ||
      parts[1] >= parts[3]
    ) {
      errEl.textContent = "四至坐标范围须为 4 个合法数字：西,南,东,北（满足 西 < 东 且 南 < 北）";
      errEl.classList.remove("hidden");
      return;
    }
    override_bbox = parts;
  }

  let acquisition_time = null;
  const acqRaw = $("rev-acq-time").value.trim();
  if (acqRaw) {
    const normalized = acqRaw.includes("T") ? acqRaw : acqRaw.replace(" ", "T");
    const withTz = /Z|[+-]\d{2}:?\d{2}$/.test(normalized) ? normalized : `${normalized}:00Z`.replace(":00:00Z", ":00Z");
    const parsed = new Date(withTz);
    if (Number.isNaN(parsed.getTime())) {
      errEl.textContent = "拍摄时间格式无法解析，请使用如 2026-12-15 10:30 或 RFC3339 格式";
      errEl.classList.remove("hidden");
      return;
    }
    acquisition_time = parsed.toISOString();
  }

  const payload = {
    action: "approve",
    override_crs,
    override_bbox,
    constellation: $("rev-constellation").value.trim() || null,
    satellite_id: $("rev-satellite").value.trim() || null,
    acquisition_time,
  };

  const btn = $("btn-review-approve");
  btn.disabled = true;
  btn.textContent = "正在转码入库...";
  try {
    const resp = await fetch(
      `/api/v1/ingest/jobs/${encodeURIComponent(job.job_id)}/resolve-review`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      }
    );
    const data = await resp.json();
    if (!resp.ok) {
      errEl.textContent = data.error || `审核补全入库失败 (HTTP ${resp.status})`;
      errEl.classList.remove("hidden");
      return;
    }

    closeModal("modal-review-job");
    showToast(`人工审核补全成功！已生成标准 COG 与透明快视图并入库 (${data.stacId})`);
    refreshMvtTiles();
    await refreshIngestDashboard();
    await runSearch();
    if (data.itemId) {
      selectAndInspectScene(data.itemId, { flyTo: true });
    }
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  } finally {
    btn.disabled = false;
    btn.textContent = "补全并标准化入库";
  }
}

async function quickRejectReviewJob(jobId) {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  if (!isAdminUser()) {
    showToast("仅管理员可驳回待入库审核任务");
    return;
  }
  try {
    const resp = await fetch(`/api/v1/ingest/jobs/${encodeURIComponent(jobId)}/resolve-review`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        action: "reject",
        reject_reason: "缺少有效地理定位参数，管理员人工驳回",
      }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "驳回任务失败");
      return;
    }
    if (state.reviewTargetJob && state.reviewTargetJob.job_id === jobId) {
      closeModal("modal-review-job");
    }
    showToast("已将该缺信息任务标记为已驳回");
    await refreshIngestDashboard();
  } catch (err) {
    showToast(`驳回请求异常: ${err}`);
  }
}

// ---------------- 版本化模型数据集 ----------------

const LOCKED_VERSION_ICON =
  '<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="7" width="10" height="7" rx="1.5"/><path d="M5 7V4.8a3 3 0 0 1 6 0V7"/></svg>';
const UNLOCKED_VERSION_ICON =
  '<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="7" width="10" height="7" rx="1.5"/><path d="M5 7V4.8a3 3 0 0 1 5.6-1.4"/></svg>';
const DS_PURPOSE_ICON =
  '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 8.6V3.3a.8.8 0 0 1 .8-.8h5.3a.8.8 0 0 1 .57.24l4.3 4.3a.8.8 0 0 1 0 1.13l-5.2 5.2a.8.8 0 0 1-1.13 0l-4.4-4.24a.8.8 0 0 1-.24-.53Z"/><circle cx="5.6" cy="5.6" r="1" fill="currentColor" stroke="none"/></svg>';
const DS_IMAGERY_ICON =
  '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.2" y="2.5" width="11.6" height="11" rx="1.2"/><circle cx="5.6" cy="6" r="1.1"/><path d="m2.6 11.4 3.4-3.1 2.5 2.2 2.1-1.8 3 2.7"/></svg>';
const DS_USER_ICON =
  '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="8" cy="5.4" r="2.6"/><path d="M3.1 13.5c0-2.3 2.2-3.9 4.9-3.9s4.9 1.6 4.9 3.9"/></svg>';
const DS_TRASH_ICON =
  '<svg viewBox="0 0 16 16" width="13.5" height="13.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.8 4.4h10.4M6.1 4.4V3a.8.8 0 0 1 .8-.8h2.2a.8.8 0 0 1 .8.8v1.4M4.3 4.4l.6 8.3a1 1 0 0 0 1 .9h4.2a1 1 0 0 0 1-.9l.6-8.3"/><path d="M6.8 7.2v3.6M9.2 7.2v3.6"/></svg>';

async function freezeModelDatasetByCode(code) {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  try {
    const r = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}/freeze`, {
      method: "POST",
    });
    if (r.ok) {
      showToast(`数据集 ${code} 已锁定固化版本`);
      await loadModelDatasets({ preservePage: true });
      if (state.activeMosaicDatasetCode === code) {
        await activateDatasetMosaic(code);
      }
    } else {
      const e = await r.json();
      showToast(e.error || "锁定版本失败");
    }
  } catch (err) {
    showToast(`锁定版本异常: ${err}`);
  }
}

function openDeleteDatasetModal(ds) {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  state.deleteDatasetTarget = ds;
  const errEl = $("del-ds-error");
  errEl?.classList.add("hidden");

  const summaryEl = $("del-ds-summary");
  if (summaryEl) {
    const lockTag = ds.is_frozen
      ? `<span class="tag tag-archive">已锁定版本</span>`
      : `<span class="tag tag-cov">草稿未锁定</span>`;
    summaryEl.innerHTML = `
      <div style="display:flex;align-items:center;justify-content:space-between;gap:8px">
        <strong>${escapeHtml(ds.name || ds.code)}</strong>
        ${lockTag}
      </div>
      <div class="muted-text" style="font-size:12px;margin-top:4px">
        编码：<code class="mono-text">${escapeHtml(ds.code)}</code> · 创建用户：${escapeHtml(
          ds.created_by || "admin"
        )} · 包含 ${Number(ds.item_count) || 0} 景影像
      </div>
    `;
  }

  const frozenBox = $("del-ds-frozen-box");
  const expectedEl = $("del-ds-expected-code");
  const confirmInp = $("del-ds-confirm-input");
  const confirmBtn = $("btn-confirm-delete-ds");

  if (ds.is_frozen) {
    frozenBox?.classList.remove("hidden");
    if (expectedEl) expectedEl.textContent = ds.code;
    if (confirmInp) {
      confirmInp.value = "";
      confirmInp.placeholder = `请输入 ${ds.code}`;
    }
    if (confirmBtn) confirmBtn.disabled = true;
  } else {
    frozenBox?.classList.add("hidden");
    if (confirmInp) confirmInp.value = "";
    if (confirmBtn) confirmBtn.disabled = false;
  }

  openModal("modal-delete-dataset");
  if (ds.is_frozen && confirmInp) {
    setTimeout(() => confirmInp.focus(), 40);
  }
}

async function handleDeleteDatasetSubmit(evt) {
  evt.preventDefault();
  const target = state.deleteDatasetTarget;
  if (!target) return;
  const errEl = $("del-ds-error");
  errEl?.classList.add("hidden");

  const confirmInp = $("del-ds-confirm-input");
  const confirm_code = confirmInp ? confirmInp.value.trim() : "";
  if (target.is_frozen && confirm_code !== target.code) {
    if (errEl) {
      errEl.textContent = `输入的编码与「${target.code}」不一致`;
      errEl.classList.remove("hidden");
    }
    return;
  }

  const btn = $("btn-confirm-delete-ds");
  if (btn) btn.disabled = true;
  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(target.code)}`, {
      method: "DELETE",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(target.is_frozen ? { confirm_code } : {}),
    });
    const data = await resp.json();
    if (!resp.ok) {
      if (errEl) {
        errEl.textContent = data.error || "删除数据集失败";
        errEl.classList.remove("hidden");
      }
      if (btn) btn.disabled = false;
      return;
    }
    closeModal("modal-delete-dataset");
    state.deleteDatasetTarget = null;
    if (state.activeMosaicDatasetCode === target.code) {
      exitDatasetMosaic();
    }
    showToast(`数据集「${target.name || target.code}」已删除`);
    await loadModelDatasets({ preservePage: true });
  } catch (err) {
    if (errEl) {
      errEl.textContent = String(err);
      errEl.classList.remove("hidden");
    }
    if (btn) btn.disabled = false;
  }
}

async function loadModelDatasets({ preservePage = true } = {}) {
  const wrap = $("datasets-list");
  if (!state.authenticated) {
    state.datasetsAll = [];
    if (wrap) {
      wrap.innerHTML = `
        <div class="empty-hint" style="display:flex;flex-direction:column;align-items:center;gap:10px">
          <span>请先登录账号，即可查看、创建与管理您专属的数据集。</span>
          <button type="button" id="btn-ds-empty-login" class="btn btn-xs primary">账号登录</button>
        </div>
      `;
      $("btn-ds-empty-login")?.addEventListener("click", () => openModal("modal-login"));
    }
    $("datasets-pagination")?.classList.add("hidden");
    return;
  }
  try {
    const scopeQs = state.datasetsScope === "mine" ? "?scope=mine" : "";
    const resp = await fetch(`/api/v1/model/datasets${scopeQs}`);
    const list = await resp.json();
    if (!resp.ok) {
      wrap.innerHTML = `<div class="empty-hint">${escapeHtml(list.error || "加载失败")}</div>`;
      $("datasets-pagination")?.classList.add("hidden");
      return;
    }
    state.datasetsAll = Array.isArray(list) ? list : [];
    if (!preservePage) {
      state.datasetsPage = 1;
    }
    renderDatasetsListAndPagination();
  } catch (err) {
    wrap.innerHTML = `<div class="empty-hint">加载数据集异常: ${escapeHtml(err)}</div>`;
    $("datasets-pagination")?.classList.add("hidden");
  }
}

function formatDsDate(iso) {
  const d = new Date(iso || "");
  if (Number.isNaN(d.getTime())) return "";
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

function renderDatasetsListAndPagination() {
  const wrap = $("datasets-list");
  const pagWrap = $("datasets-pagination");
  const pageInfoEl = $("ds-page-info");
  const pageCtrlEl = $("ds-page-controls");
  if (!wrap) return;

  const all = (state.datasetsAll || []).slice().sort((a, b) => {
    const ta = Date.parse(a.created_at || "") || 0;
    const tb = Date.parse(b.created_at || "") || 0;
    return tb - ta;
  });
  if (!all.length) {
    wrap.innerHTML = `<div class="empty-hint">暂无数据集。可在“影像检索”中勾选影像后点击“加入数据集”。</div>`;
    pagWrap?.classList.add("hidden");
    return;
  }

  const q = (state.datasetsQuery || "").trim().toLowerCase();
  const filtered = q
    ? all.filter((ds) => {
        const name = String(ds.name || "").toLowerCase();
        const code = String(ds.code || "").toLowerCase();
        const taskRaw = String(ds.task_type || "").toLowerCase();
        const taskLabel = String(labelTaskType(ds.task_type) || "").toLowerCase();
        const owner = String(ds.created_by || "admin").toLowerCase();
        const desc = String(ds.description || "").toLowerCase();
        return (
          name.includes(q) ||
          code.includes(q) ||
          taskRaw.includes(q) ||
          taskLabel.includes(q) ||
          owner.includes(q) ||
          desc.includes(q)
        );
      })
    : all;

  if (!filtered.length) {
    wrap.innerHTML = `<div class="empty-hint">未找到匹配“${escapeHtml(state.datasetsQuery)}”的数据集。</div>`;
    if (pagWrap && pageInfoEl && pageCtrlEl) {
      pagWrap.classList.remove("hidden");
      pageInfoEl.textContent = `筛选 0 / ${all.length} 条`;
      pageCtrlEl.innerHTML = "";
    }
    return;
  }

  const pageSize = state.datasetsPageSize || 10;
  const totalPages = Math.max(1, Math.ceil(filtered.length / pageSize));
  if (state.datasetsPage > totalPages) state.datasetsPage = totalPages;
  if (state.datasetsPage < 1) state.datasetsPage = 1;

  const startIdx = (state.datasetsPage - 1) * pageSize;
  const pageSlice = filtered.slice(startIdx, startIdx + pageSize);

  wrap.innerHTML = pageSlice
    .map((ds) => {
      const isSelected = state.activeMosaicDatasetCode === ds.code;
      const creator = ds.created_by || "admin";
      const canDelete =
        isAdminUser() ||
        ds.my_permission === "owner" ||
        (state.authenticated && creator === state.username);
      const canEdit = canDelete || ds.my_permission === "write";
      const collabBadgeHtml =
        ds.my_permission === "write"
          ? `<span class="ds-collab-mark" title="您是该数据集的可写协作者">协作·可写</span>`
          : ds.my_permission === "read"
            ? `<span class="ds-collab-mark" title="您是该数据集的可读协作者">协作·可读</span>`
            : "";
      const lockHtml = ds.is_frozen
        ? `<span class="ds-lock-indicator locked" title="已锁定版本${
            ds.locked_by ? ` (锁定人: ${escapeHtml(ds.locked_by)})` : ""
          }">${LOCKED_VERSION_ICON}</span>`
        : canEdit
          ? `<button type="button" class="ds-lock-indicator unlocked btn-ds-freeze" data-code="${escapeHtml(ds.code)}" title="草稿未锁定（点击锁定版本）">${UNLOCKED_VERSION_ICON}</button>`
          : `<span class="ds-lock-indicator unlocked" title="草稿未锁定">${UNLOCKED_VERSION_ICON}</span>`;
      const editBtnHtml = canEdit
        ? `<button type="button" class="ds-edit-btn btn-ds-edit" data-code="${escapeHtml(
            ds.code
          )}" title="编辑数据集（参数、协作者与 AccessToken）" aria-label="编辑数据集">${DS_EDIT_ICON}</button>`
        : "";
      const deleteBtnHtml = canDelete
        ? `<button type="button" class="ds-delete-btn btn-ds-delete" data-code="${escapeHtml(
            ds.code
          )}" title="${ds.is_frozen ? "删除数据集（需输入编码二次确认）" : "删除数据集"}" aria-label="删除数据集">${DS_TRASH_ICON}</button>`
        : "";
      const purposeText = labelTaskType(ds.task_type);
      const shortRegion = ds.region_name
        ? String(ds.region_name).split("·").pop().trim()
        : "";
      const covMetaHtml =
        shortRegion && ds.coverage_pct != null
          ? `<span class="ds-meta-item ds-meta-cov" title="关联区划: ${escapeHtml(
              ds.region_name
            )} · 覆盖度 ${Number(ds.coverage_pct).toFixed(2)}% · 重叠度 ${Number(
              ds.overlap_pct ?? 0
            ).toFixed(2)}%">${escapeHtml(shortRegion)} ${Number(ds.coverage_pct).toFixed(
              1
            )}%</span>`
          : "";

      const totalBytes = Number(ds.total_size_bytes) || 0;
      const sizeInline = totalBytes > 0 ? ` · ${formatCompactBytes(totalBytes)}` : "";
      const sizeTitlePart = ` · 总大小 ${formatBytes(totalBytes)}`;

      return `
        <div class="ds-list-item${isSelected ? " selected" : ""}" data-code="${escapeHtml(ds.code)}" role="button" tabindex="0">
          <div class="ds-list-top">
            ${lockHtml}
            <span class="ds-list-title" title="${escapeHtml(ds.name)} (${escapeHtml(ds.code)})">${escapeHtml(ds.name || ds.code)}</span>
            ${editBtnHtml}
            ${deleteBtnHtml}
          </div>
          <div class="ds-list-meta">
            <span class="ds-meta-item" title="用途: ${escapeHtml(purposeText)}">
              <span class="ds-meta-icon">${DS_PURPOSE_ICON}</span>
              <span>${escapeHtml(purposeText)}</span>
            </span>
            <span class="ds-meta-item" title="包含影像: ${ds.item_count} 景${escapeHtml(sizeTitlePart)}${
              ds.overlap_pct != null ? ` · 多景重叠度 ${Number(ds.overlap_pct).toFixed(2)}%` : ""
            }">
              <span class="ds-meta-icon">${DS_IMAGERY_ICON}</span>
              <span>${ds.item_count} 景${escapeHtml(sizeInline)}</span>
            </span>
            ${covMetaHtml}
            <span class="ds-meta-item" title="创建用户: ${escapeHtml(creator)}${ds.is_public ? "（开放共享）" : "（私有）"}">
              <span class="ds-meta-icon">${DS_USER_ICON}</span>
              <span class="ds-meta-user-text">${escapeHtml(creator)}</span>${
                ds.is_public ? `<span class="ds-open-mark">开放</span>` : ""
              }${collabBadgeHtml}
            </span>
            <span class="ds-meta-date" title="创建时间: ${escapeHtml(formatDsDate(ds.created_at))}">${escapeHtml(formatDsDate(ds.created_at).slice(0, 10))}</span>
          </div>
        </div>
      `;
    })
    .join("");

  const byCode = new Map(pageSlice.map((d) => [d.code, d]));

  wrap.querySelectorAll(".ds-list-item").forEach((row) => {
    row.addEventListener("click", (e) => {
      if (
        e.target.closest(".btn-ds-freeze") ||
        e.target.closest(".btn-ds-edit") ||
        e.target.closest(".btn-ds-delete")
      ) {
        return;
      }
      closeModal("modal-dataset-picker");
      activateDatasetMosaic(row.dataset.code);
    });
    row.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        closeModal("modal-dataset-picker");
        activateDatasetMosaic(row.dataset.code);
      }
    });
  });

  wrap.querySelectorAll(".btn-ds-freeze").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      freezeModelDatasetByCode(btn.dataset.code);
    });
  });

  wrap.querySelectorAll(".btn-ds-edit").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      openEditDatasetModal(btn.dataset.code);
    });
  });

  wrap.querySelectorAll(".btn-ds-delete").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const targetDs = byCode.get(btn.dataset.code);
      if (targetDs) {
        openDeleteDatasetModal(targetDs);
      }
    });
  });

  if (pagWrap && pageInfoEl && pageCtrlEl) {
    pagWrap.classList.remove("hidden");
    pageInfoEl.textContent = q
      ? `匹配 ${filtered.length} 条 · 第 ${state.datasetsPage}/${totalPages} 页`
      : `共 ${filtered.length} 条 · 第 ${state.datasetsPage}/${totalPages} 页`;

    pageCtrlEl.innerHTML = buildCompactPaginationHtml(
      state.datasetsPage,
      totalPages,
      "data-ds-page"
    );

    pageCtrlEl.querySelectorAll(".ds-page-btn").forEach((b) => {
      b.addEventListener("click", () => {
        const nextP = Number(b.dataset.dsPage);
        if (Number.isFinite(nextP) && nextP >= 1 && nextP <= totalPages && nextP !== state.datasetsPage) {
          state.datasetsPage = nextP;
          renderDatasetsListAndPagination();
          wrap.scrollTop = 0;
        }
      });
    });
  }
}

function setDatasetAddModalMode(mode) {
  state.dsAddMode = mode === "append" ? "append" : "create";
  document.querySelectorAll("[data-ds-add-mode]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.dsAddMode === state.dsAddMode);
  });
  const isAppend = state.dsAddMode === "append";
  $("ds-mode-pane-create")?.classList.toggle("hidden", isAppend);
  $("ds-mode-pane-append")?.classList.toggle("hidden", !isAppend);
  const codeInp = $("ds-code");
  const nameInp = $("ds-name");
  const taskInp = $("ds-task");
  if (codeInp) codeInp.required = !isAppend;
  if (nameInp) nameInp.required = !isAppend;
  if (taskInp) taskInp.required = !isAppend;
  const submitBtn = $("btn-submit-ds");
  if (submitBtn) {
    submitBtn.textContent = isAppend ? "确认加入" : "确认创建";
  }
  syncAppendTargetNotice();
  if (isAppend) {
    setTimeout(() => $("ds-append-query")?.focus(), 30);
  }
}

function getFilteredAppendCandidates() {
  const raw = Array.isArray(state.appendCandidatesAll) ? state.appendCandidatesAll : [];
  const q = (state.appendQuery || "").trim().toLowerCase();
  const matched = q
    ? raw.filter((d) => {
        const name = String(d.name || "").toLowerCase();
        const code = String(d.code || "").toLowerCase();
        const taskRaw = String(d.task_type || "").toLowerCase();
        const taskLbl = String(labelTaskType(d.task_type) || "").toLowerCase();
        const owner = String(d.created_by || "admin").toLowerCase();
        const desc = String(d.description || "").toLowerCase();
        return (
          name.includes(q) ||
          code.includes(q) ||
          taskRaw.includes(q) ||
          taskLbl.includes(q) ||
          owner.includes(q) ||
          desc.includes(q)
        );
      })
    : raw.slice();

  // 排序优先级：① 本人草稿 -> ② 开放共享草稿 -> ③ 本人已锁定 -> ④ 他人已锁定开放集（置灰只读提示）
  return matched.sort((a, b) => {
    const aMine = (a.created_by || "admin") === state.username;
    const bMine = (b.created_by || "admin") === state.username;
    const aRank = !a.is_frozen && aMine ? 0 : !a.is_frozen ? 1 : aMine ? 2 : 3;
    const bRank = !b.is_frozen && bMine ? 0 : !b.is_frozen ? 1 : bMine ? 2 : 3;
    if (aRank !== bRank) return aRank - bRank;
    return (Date.parse(b.created_at || "") || 0) - (Date.parse(a.created_at || "") || 0);
  });
}

function renderAppendDatasetList() {
  const listEl = $("ds-append-list");
  const hintEl = $("ds-append-count-hint");
  const submitBtn = $("btn-submit-ds");
  if (!listEl) return;

  const filtered = getFilteredAppendCandidates();
  const selectable = filtered.filter(
    (d) => (d.created_by || "admin") === state.username || !d.is_frozen
  );

  if (
    !state.appendSelectedCode ||
    !selectable.some((d) => d.code === state.appendSelectedCode)
  ) {
    state.appendSelectedCode = selectable[0]?.code || null;
  }

  if (hintEl) {
    const q = (state.appendQuery || "").trim();
    hintEl.textContent = q
      ? `匹配 ${filtered.length} 个（我的 + 开放共享）`
      : `可选 ${selectable.length} 个（我的 + 开放共享）`;
  }

  if (!filtered.length) {
    listEl.innerHTML = `<div class="insp-empty-row">${
      state.appendQuery.trim()
        ? `未找到匹配“${escapeHtml(state.appendQuery.trim())}”的个人或开放共享数据集`
        : "暂无个人或开放共享数据集，请切换到上方“新建数据集”"
    }</div>`;
    if (state.dsAddMode === "append" && submitBtn) submitBtn.disabled = true;
    syncAppendTargetNotice();
    return;
  }

  if (state.dsAddMode === "append" && submitBtn) {
    submitBtn.disabled = !state.appendSelectedCode;
  }

  listEl.innerHTML = filtered
    .map((d) => {
      const creator = d.created_by || "admin";
      const isMine = creator === state.username;
      const canSelect = isMine || !d.is_frozen;
      const isSelected = canSelect && state.appendSelectedCode === d.code;
      const lockIcon = d.is_frozen ? LOCKED_VERSION_ICON : UNLOCKED_VERSION_ICON;
      const ownerBadge = isMine
        ? d.is_public
          ? `我的 · <span class="ds-open-mark">开放</span>`
          : "我的"
        : `<span class="ds-open-mark">开放</span> · ${escapeHtml(creator)}`;
      const lockNote = !canSelect ? " · 创建人已锁定" : d.is_frozen ? " · 已锁定" : "";

      return `
        <button type="button" role="option" aria-selected="${
          isSelected ? "true" : "false"
        }" class="ds-append-option${isSelected ? " selected" : ""}" data-append-code="${escapeHtml(
          d.code
        )}" ${canSelect ? "" : "disabled"}>
          <span class="insp-lead-icon ${d.is_frozen ? "is-locked" : "is-draft"}">${lockIcon}</span>
          <span class="ds-append-opt-main">
            <span class="ds-append-opt-name">${escapeHtml(d.name || d.code)}</span>
            <code class="ds-append-opt-code" translate="no">${escapeHtml(d.code)}</code>
          </span>
          <span class="ds-append-opt-meta">
            <span>${ownerBadge}${escapeHtml(lockNote)}</span>
            <span>· ${d.item_count} 景</span>
          </span>
        </button>
      `;
    })
    .join("");

  listEl.querySelectorAll(".ds-append-option:not(:disabled)").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.appendSelectedCode = btn.dataset.appendCode;
      renderAppendDatasetList();
    });
  });

  syncAppendTargetNotice();
}

function syncAppendTargetNotice() {
  const notice = $("ds-append-locked-notice");
  if (!notice) return;
  if (state.dsAddMode !== "append") {
    notice.classList.add("hidden");
    const submitBtn = $("btn-submit-ds");
    if (submitBtn) submitBtn.disabled = false;
    return;
  }
  const chosen = (state.appendCandidatesAll || []).find(
    (d) => d.code === state.appendSelectedCode
  );
  const isMineLocked =
    chosen && chosen.is_frozen && (chosen.created_by || "admin") === state.username;
  notice.classList.toggle("hidden", !isMineLocked);
  syncAppendRelockText();
}

/** 勾选框状态变化时同步说明文字：勾选 = 重新锁定为新版本；不勾选 = 转为草稿继续编辑 */
function syncAppendRelockText() {
  const chk = $("ds-append-relock");
  const txt = $("ds-append-relock-text");
  if (!chk || !txt) return;
  txt.textContent = chk.checked
    ? "追加后重新锁定为新版本，并生成新的版本校验码"
    : "追加后转为草稿，可继续添加或移除影像（暂不生成版本校验码）";
}

let appendSearchAbort = null;
async function fetchAppendableDatasetsFromServer(queryText = "") {
  try {
    if (appendSearchAbort) appendSearchAbort.abort();
    appendSearchAbort = new AbortController();
    const qParam = queryText.trim() ? `&q=${encodeURIComponent(queryText.trim())}` : "";
    const resp = await fetch(`/api/v1/model/datasets?scope=appendable${qParam}`, {
      signal: appendSearchAbort.signal,
    });
    if (!resp.ok) return;
    const list = await resp.json();
    if (!queryText.trim()) {
      state.appendCandidatesAll = Array.isArray(list) ? list : [];
    } else if (Array.isArray(list)) {
      // 合并服务端检索命中项，确保前端快速过滤与服务端模糊检索一致
      const byCode = new Map(state.appendCandidatesAll.map((d) => [d.code, d]));
      for (const d of list) byCode.set(d.code, d);
      state.appendCandidatesAll = Array.from(byCode.values());
    }
    renderAppendDatasetList();
  } catch (err) {
    if (err?.name !== "AbortError") {
      renderAppendDatasetList();
    }
  }
}

async function openAddToDatasetModal() {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  state.dsModalStandaloneCreate = false;
  if ($("modal-dataset-title")) $("modal-dataset-title").textContent = "加入数据集";
  $("ds-mode-seg")?.classList.remove("hidden");
  $("ds-create-error")?.classList.add("hidden");
  let remoteSelectedCount = 0;
  for (const sid of state.selectedIds) {
    const hit = (state.searchHits || []).find((h) => String(h.item?.id) === String(sid));
    if (hit && hit.item?.availability_status !== "LOCAL_ARCHIVE") {
      remoteSelectedCount += 1;
    }
  }
  $("ds-selected-preview").textContent =
    remoteSelectedCount > 0
      ? `已勾选 ${state.selectedIds.size} 景空间影像（含 ${remoteSelectedCount} 景外部目录影像，确认加入后将自动在后台拉取整景原图）`
      : `已勾选 ${state.selectedIds.size} 景空间影像`;
  if (!$("ds-code").value) {
    const baseCode = `dataset-${new Date().toISOString().slice(0, 10)}`;
    const existingCodes = new Set((state.datasetsAll || []).map((d) => d.code));
    let candidate = baseCode;
    let seq = 2;
    while (existingCodes.has(candidate)) {
      candidate = `${baseCode}-${seq}`;
      seq += 1;
    }
    $("ds-code").value = candidate;
  }
  if ($("ds-freeze")) $("ds-freeze").checked = true;

  // 每次打开都恢复缺省：不勾选“重新锁定”（追加后转为草稿）
  const relockChk = $("ds-append-relock");
  if (relockChk) relockChk.checked = false;
  syncAppendRelockText();

  // 若用户在影像检索页刚选中了行政区划，新建数据集时默认自动带入该行政区划（可一键清除或更换）
  if (state.selectedRegion && state.selectedRegion.geometry) {
    setCreateDatasetPickedRegion({
      id: state.selectedRegion.id ?? null,
      revision: state.selectedRegion.revision ?? null,
      region_code:
        state.selectedRegion.adcode ||
        (state.selectedRegion.id != null ? String(state.selectedRegion.id) : null),
      region_name: state.selectedRegion.display_name || state.selectedRegion.name,
      aoi_geojson: state.selectedRegion.geometry,
    });
  } else {
    setCreateDatasetPickedRegion(null);
  }

  state.appendQuery = "";
  const qInp = $("ds-append-query");
  if (qInp) qInp.value = "";
  $("btn-ds-append-clear")?.classList.add("hidden");

  await fetchAppendableDatasetsFromServer("");
  if (
    state.activeMosaicDatasetCode &&
    state.appendCandidatesAll.some(
      (d) =>
        d.code === state.activeMosaicDatasetCode &&
        ((d.created_by || "admin") === state.username || !d.is_frozen)
    )
  ) {
    state.appendSelectedCode = state.activeMosaicDatasetCode;
  }
  renderAppendDatasetList();
  setDatasetAddModalMode(state.dsAddMode);
  openModal("modal-dataset");
}

function openStandaloneCreateDatasetModal() {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  state.dsModalStandaloneCreate = true;
  if ($("modal-dataset-title")) $("modal-dataset-title").textContent = "新建数据集";
  $("ds-mode-seg")?.classList.add("hidden");
  $("ds-create-error")?.classList.add("hidden");
  if (!$("ds-code").value) {
    const baseCode = `dataset-${new Date().toISOString().slice(0, 10)}`;
    const existingCodes = new Set((state.datasetsAll || []).map((d) => d.code));
    let candidate = baseCode;
    let seq = 2;
    while (existingCodes.has(candidate)) {
      candidate = `${baseCode}-${seq}`;
      seq += 1;
    }
    $("ds-code").value = candidate;
  }
  if ($("ds-name")) $("ds-name").value = "";
  if ($("ds-desc")) $("ds-desc").value = "";
  if ($("ds-public")) $("ds-public").checked = false;
  // 空数据集默认保持为草稿状态，便于后续在检索页或编辑弹窗中继续添加样本
  if ($("ds-freeze")) $("ds-freeze").checked = false;
  setCreateDatasetPickedRegion(null);
  $("ds-selected-preview").textContent =
    "将创建一个新数据集（默认草稿状态），创建后可在「影像检索」或数据集编辑中随时添加影像。";
  setDatasetAddModalMode("create");
  openModal("modal-dataset");
  setTimeout(() => $("ds-name")?.focus(), 40);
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

  const item_ids = state.dsModalStandaloneCreate ? [] : Array.from(state.selectedIds);

  if (state.dsAddMode === "append") {
    const targetCode = state.appendSelectedCode;
    if (!targetCode) {
      errEl.textContent = "请先从列表中选择一个个人或开放共享数据集，或切换到“新建数据集”";
      errEl.classList.remove("hidden");
      return;
    }
    const chosen = (state.appendCandidatesAll || []).find((d) => d.code === targetCode);
    const isMine = chosen && (chosen.created_by || "admin") === state.username;
    const payload = { add_item_ids: item_ids };
    if (chosen && chosen.is_frozen && isMine) {
      payload.is_frozen = Boolean($("ds-append-relock")?.checked);
    }

    try {
      const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(targetCode)}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      const data = await resp.json();
      if (!resp.ok) {
        errEl.textContent = data.error || "追加影像失败";
        errEl.classList.remove("hidden");
        return;
      }
      closeModal("modal-dataset");
      const pullHint = formatDatasetAutoPullToastSuffix(data);
      showToast(
        `已将所选影像加入数据集「${data.name || data.code}」（当前共 ${data.item_count} 景${pullHint}）`
      );
      if (data.auto_pull_queued > 0) {
        loadIngestStats({ silent: true });
      }
      switchTab("datasets");
      await loadModelDatasets({ preservePage: true });
      await activateDatasetMosaic(data.code);
    } catch (err) {
      errEl.textContent = String(err);
      errEl.classList.remove("hidden");
    }
    return;
  }

  const descVal = $("ds-desc")?.value.trim() || null;
  const payload = {
    code: $("ds-code").value.trim(),
    name: $("ds-name").value.trim(),
    task_type: $("ds-task").value.trim() || "segmentation",
    description: descVal,
    is_public: Boolean($("ds-public")?.checked),
    item_ids,
    patch_spec: {
      tile_size: Number($("ds-tile-size").value) || 512,
      overlap: Number($("ds-overlap").value) || 64,
      format: "png",
    },
    freeze: $("ds-freeze").checked,
  };
  if (state.createDsRegion) {
    payload.region_code = state.createDsRegion.region_code || null;
    payload.region_name = state.createDsRegion.region_name || null;
    payload.region_id = state.createDsRegion.id ?? null;
    payload.region_revision = state.createDsRegion.revision || null;
    if (state.createDsRegion.aoi_geojson) {
      payload.aoi_geojson = state.createDsRegion.aoi_geojson;
    }
  }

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
    if ($("ds-code")) $("ds-code").value = "";
    if ($("ds-name")) $("ds-name").value = "";
    if ($("ds-desc")) $("ds-desc").value = "";
    if ($("ds-public")) $("ds-public").checked = false;
    state.dsModalStandaloneCreate = false;
    setCreateDatasetPickedRegion(null);
    closeModal("modal-dataset");
    const covToast =
      data.coverage_pct != null
        ? ` · 区域覆盖度 ${Number(data.coverage_pct).toFixed(1)}% · 重叠度 ${Number(
            data.overlap_pct ?? 0
          ).toFixed(1)}%`
        : "";
    const pullHint = formatDatasetAutoPullToastSuffix(data);
    showToast(`数据集 ${data.code} 创建成功（共 ${data.item_count} 景${covToast}${pullHint}）`);
    if (data.auto_pull_queued > 0) {
      loadIngestStats({ silent: true });
    }
    switchTab("datasets");
    await loadModelDatasets({ preservePage: false });
    await activateDatasetMosaic(data.code);
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  }
}

// ---------------- 数据集关联行政区划搜索选择器与单景直接移除 ----------------

async function removeSingleSceneFromDataset(info, sceneId, stacId) {
  if (!info || !sceneId) return;
  const label = stacId || sceneId;
  const payload = { remove_item_ids: [sceneId] };
  if (info.isFrozen) {
    const ok = await showConfirmDialog({
      title: "解锁数据集并移除样本",
      targetHtml: `<div>数据集：<strong>${escapeHtml(info.name || info.code)}</strong></div><div class="muted-text" translate="no">样本影像：${escapeHtml(label)}</div>`,
      message:
        "该数据集当前处于“已锁定版本”状态。确认将其转为草稿并从数据集中移除该景影像吗？\n（仅解除数据集关联，不会删除编目库中的影像与原图）",
      confirmLabel: "转为草稿并移除",
      danger: true,
    });
    if (!ok) return;
    payload.is_frozen = false;
  } else {
    const ok = await showConfirmDialog({
      title: "从数据集中移除样本",
      targetHtml: `<div>数据集：<strong>${escapeHtml(info.name || info.code)}</strong></div><div class="muted-text" translate="no">样本影像：${escapeHtml(label)}</div>`,
      message: "仅解除该景影像与数据集的样本关联，不会删除编目库中的影像条目或物理原图文件。",
      confirmLabel: "确认移除",
      danger: true,
    });
    if (!ok) return;
  }

  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(info.code)}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const updated = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(updated.error || "移除数据集影像失败");
      return;
    }
    const metricNote =
      updated.coverage_pct != null
        ? `（剩余 ${updated.item_count} 景 · 覆盖度 ${Number(updated.coverage_pct).toFixed(
            1
          )}% · 重叠度 ${Number(updated.overlap_pct ?? 0).toFixed(1)}%）`
        : `（剩余 ${updated.item_count} 景 · 重叠度 ${Number(updated.overlap_pct ?? 0).toFixed(
            1
          )}%）`;
    showToast(`已从数据集中移除影像${metricNote}`);
    await loadModelDatasets({ preservePage: true });
    await activateDatasetMosaic(info.code, { preserveCamera: true });
  } catch (err) {
    showToast(`移除影像异常: ${err}`);
  }
}

function setCreateDatasetPickedRegion(regionObj) {
  state.createDsRegion = regionObj || null;
  const inp = $("ds-region-input");
  const clearBtn = $("btn-ds-region-clear");
  const hint = $("ds-region-picked-hint");
  $("ds-region-suggest")?.classList.add("hidden");
  if (regionObj) {
    if (inp) inp.value = regionObj.region_name || "";
    clearBtn?.classList.remove("hidden");
    if (hint) {
      hint.textContent = regionObj.region_code
        ? `已选 ${regionObj.region_code}`
        : "已选行政区划";
    }
  } else {
    if (inp) inp.value = "";
    clearBtn?.classList.add("hidden");
    if (hint) hint.textContent = "";
  }
}

function setEditDatasetPickedRegion(regionObj, { markCleared = false } = {}) {
  const st = state.editDatasetState;
  if (st) {
    st.pickedRegion = regionObj || null;
    st.clearRegion = Boolean(markCleared && !regionObj);
  }
  const inp = $("edit-ds-region-input");
  const clearBtn = $("btn-edit-ds-region-clear");
  const hint = $("edit-ds-region-picked-hint");
  $("edit-ds-region-suggest")?.classList.add("hidden");
  if (regionObj) {
    if (inp) inp.value = regionObj.region_name || "";
    clearBtn?.classList.remove("hidden");
    if (hint) {
      hint.textContent = regionObj.region_code
        ? `已绑定 ${regionObj.region_code}`
        : "已绑定区划";
    }
  } else {
    if (inp) inp.value = "";
    clearBtn?.classList.add("hidden");
    if (hint) hint.textContent = markCleared ? "保存后将清除区划" : "";
  }
}

async function resolveRegionSummaryForDataset(summaryItem) {
  let geometry = null;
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
      }
    } catch {
      geometry = null;
    }
  }
  return {
    id: summaryItem.id,
    revision: summaryItem.revision || null,
    region_code: summaryItem.adcode || String(summaryItem.id),
    region_name: summaryItem.display_name || summaryItem.name,
    aoi_geojson: geometry,
  };
}

function bindDatasetRegionAutocomplete({
  inputId,
  clearBtnId,
  popoverId,
  onPick,
  onClear,
}) {
  const inp = $(inputId);
  const clearBtn = $(clearBtnId);
  const pop = $(popoverId);
  if (!inp || !pop) return;

  let seq = 0;
  let debounceTimer = null;

  const hidePop = () => {
    pop.classList.add("hidden");
  };

  inp.addEventListener("input", () => {
    const kw = inp.value.trim();
    clearBtn?.classList.toggle("hidden", !kw);
    if (debounceTimer) clearTimeout(debounceTimer);
    if (!kw) {
      onClear();
      hidePop();
      return;
    }
    debounceTimer = setTimeout(async () => {
      const mySeq = ++seq;
      try {
        const resp = await fetch(
          `/api/v1/admin/regions/search?q=${encodeURIComponent(kw)}&limit=10`
        );
        if (mySeq !== seq || !resp.ok) return;
        const data = await resp.json();
        if (mySeq !== seq) return;
        const list = Array.isArray(data.regions) ? data.regions : [];
        if (!list.length) {
          pop.innerHTML = `<div class="region-suggest-empty">未找到匹配“${escapeHtml(
            kw
          )}”的行政区划</div>`;
          pop.classList.remove("hidden");
          return;
        }
        pop.innerHTML = list
          .map((r, idx) => {
            const sub = r.parent_label || "";
            const codeHtml = r.adcode
              ? `<span class="region-code">${escapeHtml(r.adcode)}</span>`
              : "";
            return `
              <button type="button" class="region-suggest-item" data-ridx="${idx}">
                <div class="region-suggest-main">
                  <span class="region-suggest-name">${escapeHtml(r.name)}</span>
                  ${sub ? `<span class="region-suggest-sub">${escapeHtml(sub)}</span>` : ""}
                </div>
                <div class="region-suggest-meta">
                  ${codeHtml}
                  <span class="region-level-tag">${escapeHtml(r.level_label || "")}</span>
                </div>
              </button>
            `;
          })
          .join("");
        pop.querySelectorAll(".region-suggest-item").forEach((btn) => {
          btn.addEventListener("mousedown", async (e) => {
            e.preventDefault();
            e.stopPropagation();
            const picked = list[Number(btn.dataset.ridx)];
            if (!picked) return;
            hidePop();
            const resolved = await resolveRegionSummaryForDataset(picked);
            onPick(resolved);
          });
        });
        pop.classList.remove("hidden");
      } catch {
        if (mySeq === seq) hidePop();
      }
    }, 160);
  });

  inp.addEventListener("blur", () => {
    setTimeout(hidePop, 150);
  });

  clearBtn?.addEventListener("click", () => {
    onClear();
    inp.focus();
  });
}

// ---------------- 编辑数据集（参数、锁定状态切换与增删关联影像） ----------------

async function openEditDatasetModal(code, initialTab = "general") {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  $("edit-ds-error")?.classList.add("hidden");
  $("ds-new-token-reveal")?.classList.add("hidden");
  if ($("ds-tok-name")) $("ds-tok-name").value = "";

  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}`);
    const detail = await resp.json();
    if (!resp.ok) {
      showToast(detail.error || "加载数据集详情失败");
      return;
    }
    const ds = detail.dataset;
    const scenes = Array.isArray(detail.scenes) ? detail.scenes : [];
    const ps = ds.patch_spec || {};
    const canManageSecurity =
      Boolean(detail.canManageSecurity) ||
      isAdminUser() ||
      (state.authenticated && (ds.created_by || "admin") === state.username);

    state.editDatasetState = {
      code: ds.code,
      ownerUsername: ds.created_by || "admin",
      canManageSecurity,
      activeTab: initialTab,
      collaborators: [],
      tokens: [],
      lastGeneratedToken: null,
      initialFrozen: Boolean(ds.is_frozen),
      targetFrozen: Boolean(ds.is_frozen),
      targetPublic: Boolean(ds.is_public),
      unlockedInDialog: !ds.is_frozen,
      existingScenes: scenes.map((s) => ({
        id: String(s.id),
        stac_id: s.stac_id,
        gsd: s.gsd,
        has_local_cog: Boolean(s.has_local_cog),
      })),
      addedScenes: [],
      removedIds: new Set(),
      candidates: [],
      initialHadRegion: Boolean(ds.region_name || ds.aoi_geojson),
      pickedRegion: null,
      clearRegion: false,
    };

    if ($("edit-ds-code-label")) $("edit-ds-code-label").textContent = ds.code;
    $("edit-ds-name").value = ds.name || "";
    $("edit-ds-task").value = labelTaskType(ds.task_type) || ds.task_type || "地物分割";
    $("edit-ds-tile-size").value = ps.tile_size || 512;
    $("edit-ds-overlap").value = ps.overlap ?? 64;
    $("edit-ds-desc").value = ds.description || "";
    if (ds.region_name || ds.aoi_geojson) {
      setEditDatasetPickedRegion({
        id: null,
        revision: null,
        region_code: ds.region_code || null,
        region_name: ds.region_name || "已绑定空间范围",
        aoi_geojson: null,
      });
    } else {
      setEditDatasetPickedRegion(null);
    }

    const canWriteDataset =
      canManageSecurity ||
      detail.myPermission === "owner" ||
      detail.myPermission === "write";
    if ($("edit-vis-private")) $("edit-vis-private").disabled = !canWriteDataset;
    if ($("edit-vis-public")) $("edit-vis-public").disabled = !canWriteDataset;

    if ($("edit-ds-collab-badge")) $("edit-ds-collab-badge").textContent = "0";
    if ($("edit-ds-token-badge")) $("edit-ds-token-badge").textContent = "0";

    syncEditDatasetModalUi();
    switchEditDatasetTab(initialTab);
    openModal("modal-edit-dataset");

    // 并行加载协作者与 AccessToken 数量，实时刷新 TAB 数字角标
    loadEditDatasetCollaborators();
    if (canManageSecurity) {
      loadEditDatasetTokens();
    } else {
      $("edit-ds-tokens-readonly-note")?.classList.remove("hidden");
      if ($("edit-ds-tokens-owner-area")) $("edit-ds-tokens-owner-area").classList.add("hidden");
    }
  } catch (err) {
    showToast(`打开编辑对话框异常: ${err}`);
  }
}

function switchEditDatasetTab(tabName) {
  const validTab =
    tabName === "collaborators" || tabName === "tokens" ? tabName : "general";
  if (state.editDatasetState) {
    state.editDatasetState.activeTab = validTab;
  }
  document.querySelectorAll("[data-edit-ds-tab]").forEach((btn) => {
    const active = btn.dataset.editDsTab === validTab;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  const paneGen = $("edit-ds-pane-general");
  const paneCol = $("edit-ds-pane-collaborators");
  const paneTok = $("edit-ds-pane-tokens");
  if (paneGen) paneGen.hidden = validTab !== "general";
  if (paneCol) paneCol.hidden = validTab !== "collaborators";
  if (paneTok) paneTok.hidden = validTab !== "tokens";
}

async function loadEditDatasetCollaborators() {
  const st = state.editDatasetState;
  const listEl = $("edit-ds-collab-list");
  if (!st || !listEl) return;

  $("btn-ds-add-collab")?.classList.toggle("hidden", !st.canManageSecurity);
  $("edit-ds-collab-readonly-note")?.classList.toggle("hidden", Boolean(st.canManageSecurity));

  try {
    const resp = await fetch(
      `/api/v1/model/datasets/${encodeURIComponent(st.code)}/collaborators`
    );
    const data = await resp.json();
    if (!resp.ok) {
      listEl.innerHTML = `<div class="insp-empty-row">${escapeHtml(
        data.error || "加载协作者失败"
      )}</div>`;
      return;
    }
    const collabs = Array.isArray(data.collaborators) ? data.collaborators : [];
    st.collaborators = collabs;
    if ($("edit-ds-collab-badge")) {
      $("edit-ds-collab-badge").textContent = String(collabs.length);
    }

    const ownerName = data.owner || st.ownerUsername || "admin";
    const ownerRow = `
      <div class="ds-collab-row">
        <div class="ds-collab-info">
          <div class="ds-collab-primary">
            <strong>${escapeHtml(ownerName)}</strong>
            <span class="ds-perm-tag is-write">创建人 · 所有者</span>
          </div>
          <div class="ds-collab-sub">拥有数据集全部读写、协作者管理与 AccessToken 权限</div>
        </div>
      </div>
    `;

    const collabRows = collabs.length
      ? collabs
          .map((c) => {
            const disp = c.display_name ? `${c.display_name} (${c.username})` : c.username;
            const sourceTag =
              c.auth_source === "oidc" ? `<span class="user-source-tag">OIDC</span>` : "";
            const subParts = [];
            if (c.email) subParts.push(c.email);
            if (c.added_by) subParts.push(`由 ${c.added_by} 添加`);
            const actionsHtml = st.canManageSecurity
              ? `
                <div class="ds-collab-actions">
                  <select class="ds-collab-perm-select" data-collab-user="${escapeHtml(
                    c.username
                  )}" aria-label="${escapeHtml(c.username)} 的协作权限">
                    <option value="read" ${c.permission === "read" ? "selected" : ""}>可读</option>
                    <option value="write" ${c.permission === "write" ? "selected" : ""}>可写</option>
                  </select>
                  <button type="button" class="btn btn-xs danger-outline btn-remove-ds-collab" data-collab-user="${escapeHtml(
                    c.username
                  )}">移除</button>
                </div>
              `
              : `<span class="ds-perm-tag ${c.permission === "write" ? "is-write" : ""}">${
                  c.permission === "write" ? "可写" : "可读"
                }</span>`;
            return `
              <div class="ds-collab-row">
                <div class="ds-collab-info">
                  <div class="ds-collab-primary">
                    <strong>${escapeHtml(disp)}</strong>${sourceTag}
                  </div>
                  <div class="ds-collab-sub">${escapeHtml(subParts.join(" · ") || "协作成员")}</div>
                </div>
                ${actionsHtml}
              </div>
            `;
          })
          .join("")
      : `<div class="insp-empty-row">暂未添加其他协作者，点击右上角「+ 添加协作者」从用户目录中选择授权。</div>`;

    listEl.innerHTML = ownerRow + collabRows;

    listEl.querySelectorAll(".ds-collab-perm-select").forEach((sel) => {
      sel.addEventListener("change", async () => {
        const uname = sel.dataset.collabUser;
        const perm = sel.value === "write" ? "write" : "read";
        await upsertDatasetCollaborators([uname], perm);
      });
    });

    listEl.querySelectorAll(".btn-remove-ds-collab").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const uname = btn.dataset.collabUser;
        await removeDatasetCollaborator(uname);
      });
    });
  } catch (err) {
    listEl.innerHTML = `<div class="insp-empty-row">加载协作者异常: ${escapeHtml(err)}</div>`;
  }
}

async function upsertDatasetCollaborators(usernames, permission) {
  const st = state.editDatasetState;
  if (!st || !usernames.length) return;
  try {
    const resp = await fetch(
      `/api/v1/model/datasets/${encodeURIComponent(st.code)}/collaborators`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ usernames, permission }),
      }
    );
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "更新协作者失败");
      return;
    }
    showToast(
      `已更新协作者权限（${permission === "write" ? "可写" : "可读"}）：${usernames.join(", ")}`
    );
    await loadEditDatasetCollaborators();
  } catch (err) {
    showToast(`更新协作者异常: ${err}`);
  }
}

async function removeDatasetCollaborator(username) {
  const st = state.editDatasetState;
  if (!st || !username) return;
  try {
    const resp = await fetch(
      `/api/v1/model/datasets/${encodeURIComponent(st.code)}/collaborators/${encodeURIComponent(
        username
      )}`,
      { method: "DELETE" }
    );
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "移除协作者失败");
      return;
    }
    showToast(`已移除协作者 ${username}`);
    await loadEditDatasetCollaborators();
  } catch (err) {
    showToast(`移除协作者异常: ${err}`);
  }
}

async function loadEditDatasetTokens() {
  const st = state.editDatasetState;
  const listEl = $("edit-ds-tokens-list");
  if (!st || !listEl) return;

  $("edit-ds-tokens-readonly-note")?.classList.toggle("hidden", Boolean(st.canManageSecurity));
  $("edit-ds-tokens-owner-area")?.classList.toggle("hidden", !st.canManageSecurity);
  if (!st.canManageSecurity) return;

  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(st.code)}/tokens`);
    const data = await resp.json();
    if (!resp.ok) {
      listEl.innerHTML = `<div class="insp-empty-row">${escapeHtml(
        data.error || "读取 AccessToken 列表失败"
      )}</div>`;
      return;
    }
    const tokens = Array.isArray(data.tokens) ? data.tokens : [];
    st.tokens = tokens;
    if ($("edit-ds-token-badge")) {
      $("edit-ds-token-badge").textContent = String(tokens.length);
    }

    if (!tokens.length) {
      listEl.innerHTML = `<div class="insp-empty-row">当前数据集暂无 AccessToken，可在上方按可读 / 可写权限签发。</div>`;
      return;
    }

    listEl.innerHTML = tokens
      .map((t) => {
        const isWrite = t.permission === "write";
        const expText = t.expires_at ? `过期: ${formatDsDate(t.expires_at)}` : "永不过期";
        const usedText = t.last_used_at
          ? `最近使用: ${formatDsDate(t.last_used_at)}`
          : "尚未使用";
        return `
          <div class="ds-token-row">
            <div class="ds-token-info">
              <div class="ds-token-primary">
                <strong>${escapeHtml(t.name)}</strong>
                <span class="ds-perm-tag ${isWrite ? "is-write" : ""}">${
                  isWrite ? "可写" : "可读"
                }</span>
                <code class="insp-code-token" translate="no">${escapeHtml(t.token_prefix)}</code>
              </div>
              <div class="ds-token-sub">${escapeHtml(
                `创建人: ${t.created_by} · ${expText} · ${usedText}`
              )}</div>
            </div>
            <button type="button" class="btn btn-xs danger-outline btn-revoke-ds-token" data-token-id="${escapeHtml(
              t.token_id
            )}" data-token-name="${escapeHtml(t.name)}">吊销</button>
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll(".btn-revoke-ds-token").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const tid = btn.dataset.tokenId;
        const tname = btn.dataset.tokenName || tid;
        const ok = await showConfirmDialog({
          title: "吊销访问令牌",
          targetHtml: `<strong translate="no">${escapeHtml(tname)}</strong>`,
          message: "吊销后使用该令牌的外部调用将立即失效，且不可恢复。",
          confirmLabel: "立即吊销",
          danger: true,
        });
        if (!ok) {
          return;
        }
        await revokeDatasetToken(tid, tname);
      });
    });
  } catch (err) {
    listEl.innerHTML = `<div class="insp-empty-row">加载令牌异常: ${escapeHtml(err)}</div>`;
  }
}

async function handleCreateDatasetToken(evt) {
  evt.preventDefault();
  const st = state.editDatasetState;
  if (!st) return;
  const name = ($("ds-tok-name")?.value || "").trim();
  const permission = $("ds-tok-perm")?.value === "write" ? "write" : "read";
  const expDays = Number($("ds-tok-expiry")?.value || "0");
  if (!name) {
    showToast("请输入令牌名称");
    $("ds-tok-name")?.focus();
    return;
  }
  const btn = $("btn-create-ds-token");
  if (btn) btn.disabled = true;
  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(st.code)}/tokens`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        name,
        permission,
        expires_in_days: expDays > 0 ? expDays : null,
      }),
    });
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "生成 AccessToken 失败");
      return;
    }
    $("ds-tok-name").value = "";
    st.lastGeneratedToken = {
      plainToken: data.plainToken,
      manifestUrl: data.manifestUrl,
      mosaicTileUrlTemplate: data.mosaicTileUrlTemplate,
    };
    if ($("ds-new-token-plain")) {
      $("ds-new-token-plain").textContent = data.plainToken;
    }
    $("ds-new-token-reveal")?.classList.remove("hidden");
    showToast(`已生成${permission === "write" ? "可写" : "可读"} AccessToken`);
    await loadEditDatasetTokens();
  } catch (err) {
    showToast(`生成 AccessToken 异常: ${err}`);
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function revokeDatasetToken(tokenId, tokenName) {
  const st = state.editDatasetState;
  if (!st || !tokenId) return;
  try {
    const resp = await fetch(
      `/api/v1/model/datasets/${encodeURIComponent(st.code)}/tokens/${encodeURIComponent(tokenId)}`,
      { method: "DELETE" }
    );
    const data = await resp.json();
    if (!resp.ok) {
      showToast(data.error || "吊销令牌失败");
      return;
    }
    showToast(`已吊销令牌「${tokenName}」`);
    await loadEditDatasetTokens();
  } catch (err) {
    showToast(`吊销令牌异常: ${err}`);
  }
}

// ---------------- 共享通用用户选择对话框（openSharedUserPicker） ----------------

const sharedUserPickerState = {
  open: false,
  excludeSet: new Set(),
  selectedSet: new Set(),
  allUsers: [],
  multiSelect: true,
  confirmBaseLabel: "确认添加",
  onConfirm: null,
  searchTimer: null,
};

function closeSharedUserPicker() {
  sharedUserPickerState.open = false;
  sharedUserPickerState.onConfirm = null;
  if (sharedUserPickerState.searchTimer) {
    clearTimeout(sharedUserPickerState.searchTimer);
    sharedUserPickerState.searchTimer = null;
  }
  closeModal("modal-user-picker");
}

function updateSharedUserPickerConfirmBtn() {
  const btn = $("btn-user-picker-confirm");
  if (!btn) return;
  const n = sharedUserPickerState.selectedSet.size;
  btn.disabled = n === 0;
  btn.textContent =
    n > 0
      ? `${sharedUserPickerState.confirmBaseLabel} (${n})`
      : sharedUserPickerState.confirmBaseLabel;
}

function renderSharedUserPickerList() {
  const listEl = $("user-picker-list");
  if (!listEl) return;
  const candidates = sharedUserPickerState.allUsers.filter(
    (u) => !sharedUserPickerState.excludeSet.has(u.username)
  );
  if (!candidates.length) {
    listEl.innerHTML = `<div class="insp-empty-row">没有可添加的匹配用户（或所有用户均已在协作者列表中）</div>`;
    updateSharedUserPickerConfirmBtn();
    return;
  }

  listEl.innerHTML = candidates
    .map((u) => {
      const checked = sharedUserPickerState.selectedSet.has(u.username);
      const sourceBadge =
        u.auth_source === "oidc" ? `<span class="user-source-tag">OIDC</span>` : "";
      const primary = u.display_name ? `${u.display_name} (${u.username})` : u.username;
      const sub = u.email || `账号: ${u.username}`;
      return `
        <label class="user-picker-item${checked ? " is-selected" : ""}">
          <input type="checkbox" class="chk-user-picker" value="${escapeHtml(u.username)}" ${
            checked ? "checked" : ""
          } />
          <span class="user-picker-meta">
            <span class="user-picker-name">${escapeHtml(primary)}${sourceBadge}</span>
            <span class="user-picker-sub">${escapeHtml(sub)}</span>
          </span>
        </label>
      `;
    })
    .join("");

  listEl.querySelectorAll(".chk-user-picker").forEach((chk) => {
    chk.addEventListener("change", () => {
      const uname = chk.value;
      if (!sharedUserPickerState.multiSelect) {
        sharedUserPickerState.selectedSet.clear();
      }
      if (chk.checked) {
        sharedUserPickerState.selectedSet.add(uname);
      } else {
        sharedUserPickerState.selectedSet.delete(uname);
      }
      renderSharedUserPickerList();
    });
  });

  updateSharedUserPickerConfirmBtn();
}

async function fetchSharedUserPickerDirectory(query = "") {
  const listEl = $("user-picker-list");
  try {
    const url = query.trim()
      ? `/api/v1/users/directory?q=${encodeURIComponent(query.trim())}`
      : "/api/v1/users/directory";
    const resp = await fetch(url);
    const data = await resp.json();
    if (!resp.ok) {
      if (listEl) {
        listEl.innerHTML = `<div class="insp-empty-row">${escapeHtml(
          data.error || "加载用户目录失败"
        )}</div>`;
      }
      return;
    }
    sharedUserPickerState.allUsers = Array.isArray(data) ? data : [];
    renderSharedUserPickerList();
  } catch (err) {
    if (listEl) {
      listEl.innerHTML = `<div class="insp-empty-row">加载用户目录异常: ${escapeHtml(err)}</div>`;
    }
  }
}

async function openSharedUserPicker({
  title = "选择用户",
  excludeUsernames = [],
  showPermissionSelect = true,
  defaultPermission = "read",
  multiSelect = true,
  confirmLabel = "确认添加",
  onConfirm,
} = {}) {
  sharedUserPickerState.open = true;
  sharedUserPickerState.excludeSet = new Set(excludeUsernames.filter(Boolean));
  sharedUserPickerState.selectedSet = new Set();
  sharedUserPickerState.allUsers = [];
  sharedUserPickerState.multiSelect = multiSelect;
  sharedUserPickerState.confirmBaseLabel = confirmLabel;
  sharedUserPickerState.onConfirm = typeof onConfirm === "function" ? onConfirm : null;

  if ($("user-picker-title")) $("user-picker-title").textContent = title;
  if ($("user-picker-search")) $("user-picker-search").value = "";
  if ($("user-picker-perm-wrap")) {
    $("user-picker-perm-wrap").classList.toggle("hidden", !showPermissionSelect);
  }
  if ($("user-picker-perm")) {
    $("user-picker-perm").value = defaultPermission === "write" ? "write" : "read";
  }
  if ($("user-picker-list")) {
    $("user-picker-list").innerHTML = `<div class="insp-empty-row">加载活跃用户目录中…</div>`;
  }
  updateSharedUserPickerConfirmBtn();
  openModal("modal-user-picker");
  $("user-picker-search")?.focus();
  await fetchSharedUserPickerDirectory("");
}

function syncEditDatasetModalUi() {
  const st = state.editDatasetState;
  if (!st) return;

  const canModifySpec = !st.targetFrozen || st.unlockedInDialog;
  $("edit-status-draft")?.classList.toggle("active", !st.targetFrozen);
  $("edit-status-frozen")?.classList.toggle("active", st.targetFrozen);
  $("edit-vis-private")?.classList.toggle("active", !st.targetPublic);
  $("edit-vis-public")?.classList.toggle("active", Boolean(st.targetPublic));

  $("edit-ds-tile-size").disabled = !canModifySpec;
  $("edit-ds-overlap").disabled = !canModifySpec;

  const hintEl = $("edit-ds-status-hint");
  if (hintEl) {
    if (!st.targetFrozen) {
      hintEl.textContent = st.initialFrozen
        ? "已切换为“草稿可编辑”状态：现在可修改切片规格，并在「影像检索」页或详情面板增删影像。"
        : "当前为“草稿可编辑”状态：可自由调整参数，并在「影像检索」页或详情面板增删样本影像。";
    } else if (st.unlockedInDialog) {
      hintEl.textContent = "保存时将应用本次参数变更，并重新锁定生成新的 SHA-256 版本校验码。";
    } else {
      hintEl.textContent = "当前版本已锁定；如需修改切片规格或增删样本影像，请先切换为“草稿可编辑”。";
    }
  }
}

async function handleEditDatasetSubmit(evt) {
  evt.preventDefault();
  const st = state.editDatasetState;
  if (!st) return;
  const errEl = $("edit-ds-error");
  errEl?.classList.add("hidden");

  const payload = {
    name: $("edit-ds-name").value.trim(),
    task_type: $("edit-ds-task").value.trim() || "地物分割",
    description: $("edit-ds-desc").value.trim(),
    is_frozen: st.targetFrozen,
  };
  if (st.canManageSecurity) {
    payload.is_public = Boolean(st.targetPublic);
  }

  if (st.clearRegion) {
    payload.clear_region = true;
  } else if (st.pickedRegion && (st.pickedRegion.aoi_geojson || st.pickedRegion.id != null)) {
    payload.region_code = st.pickedRegion.region_code || null;
    payload.region_name = st.pickedRegion.region_name || null;
    payload.region_id = st.pickedRegion.id ?? null;
    payload.region_revision = st.pickedRegion.revision || null;
    if (st.pickedRegion.aoi_geojson) {
      payload.aoi_geojson = st.pickedRegion.aoi_geojson;
    }
  }

  if (!st.targetFrozen || st.unlockedInDialog) {
    payload.patch_spec = {
      tile_size: Number($("edit-ds-tile-size").value) || 512,
      overlap: Number($("edit-ds-overlap").value) || 64,
      format: "png",
    };
  }

  const saveBtn = $("btn-save-edit-ds");
  if (saveBtn) saveBtn.disabled = true;
  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(st.code)}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const updated = await resp.json();
    if (!resp.ok) {
      if (errEl) {
        errEl.textContent = updated.error || "保存数据集修改失败";
        errEl.classList.remove("hidden");
      }
      return;
    }
    closeModal("modal-edit-dataset");
    state.editDatasetState = null;
    const pullHint = formatDatasetAutoPullToastSuffix(updated);
    showToast(
      `数据集「${updated.name || updated.code}」已更新（${
        updated.is_frozen ? "已锁定版本" : "草稿未锁定"
      } · 共 ${updated.item_count} 景${pullHint}）`
    );
    if (updated.auto_pull_queued > 0) {
      loadIngestStats({ silent: true });
    }
    await loadModelDatasets({ preservePage: true });
    if (state.activeMosaicDatasetCode === updated.code) {
      await activateDatasetMosaic(updated.code);
    }
  } catch (err) {
    if (errEl) {
      errEl.textContent = String(err);
      errEl.classList.remove("hidden");
    }
  } finally {
    if (saveBtn) saveBtn.disabled = false;
  }
}


// ---------------- 公开卫星数据源配置与星座载荷字典 ----------------

async function loadPublicSourcesSettings() {
  const listWrap = $("public-sources-list");
  if (!listWrap) return;
  try {
    const resp = await fetch("/api/v1/settings/online-search");
    if (!resp.ok) return;
    const cfg = await resp.json();
    state.onlineSettings = cfg;
    renderPublicSourcesPanel();
    renderStacSyncSourcePresets();
  } catch {
    listWrap.innerHTML = `<div class="empty-hint" style="padding:12px 8px">读取公开数据源配置失败</div>`;
  }
}

function renderStacSyncSourcePresets() {
  const bar = $("stac-sync-source-presets");
  if (!bar) return;
  const sources = Array.isArray(state.onlineSettings?.sources) ? state.onlineSettings.sources : [];
  if (!sources.length) {
    bar.classList.add("hidden");
    bar.innerHTML = "";
    return;
  }
  bar.classList.remove("hidden");
  bar.innerHTML =
    `<span>快捷填入数据源：</span>` +
    sources
      .map(
        (s) =>
          `<button type="button" class="pub-preset-chip" data-preset-src-id="${escapeHtml(
            s.id
          )}" title="${escapeHtml(s.search_url)}">${escapeHtml(s.name)}</button>`
      )
      .join("");
  bar.querySelectorAll(".pub-preset-chip").forEach((btn) => {
    btn.addEventListener("click", () => {
      const src = sources.find((x) => x.id === btn.dataset.presetSrcId);
      if (!src) return;
      if ($("stac-sync-url")) $("stac-sync-url").value = src.search_url || "";
      if ($("stac-sync-vendor")) $("stac-sync-vendor").value = src.vendor_code || "";
      if ($("stac-sync-collections")) {
        $("stac-sync-collections").value = (src.collections || []).join(", ");
      }
      showToast(`已填入数据源「${src.name}」`);
    });
  });
}

function renderPublicSourcesPanel() {
  const listWrap = $("public-sources-list");
  const chkGlobal = $("chk-dict-global-online");
  const noteEl = $("pub-online-policy-note");
  const addBtn = $("btn-open-add-source");
  if (!listWrap) return;

  const cfg = state.onlineSettings;
  if (!cfg) return;

  const deployAllowed = cfg.deployment_allowed !== false;
  const runtimeEnabled = Boolean(cfg.runtime_enabled);
  const sources = Array.isArray(cfg.sources) ? cfg.sources : [];
  const activeCount = sources.filter((s) => s.enabled).length;
  const admin = isAdminUser();

  if (addBtn) {
    addBtn.classList.toggle("hidden", !admin);
  }
  if (chkGlobal) {
    chkGlobal.checked = deployAllowed && runtimeEnabled;
    chkGlobal.disabled = !deployAllowed || !admin;
    chkGlobal.title = !deployAllowed
      ? "当前部署已通过环境变量锁定为纯内网离线模式"
      : !admin
        ? "仅管理员可修改全局在线搜索开关"
        : "";
  }
  if (noteEl) {
    noteEl.classList.toggle("is-locked", !deployAllowed);
    if (!deployAllowed) {
      noteEl.textContent = "离线部署已锁定";
    } else if (!runtimeEnabled) {
      noteEl.textContent = "已全局关闭";
    } else if (activeCount === 0) {
      noteEl.textContent = "无启用源";
    } else {
      noteEl.textContent = `已启用 ${activeCount} / ${sources.length} 源`;
    }
  }

  if (!sources.length) {
    listWrap.innerHTML = `<div class="empty-hint" style="padding:14px 8px">尚未配置公开卫星数据源${
      admin ? "，点击右上角“+ 新增数据源”添加。" : "。"
    }</div>`;
    return;
  }

  listWrap.innerHTML = sources
    .map((s) => {
      const isLive = deployAllowed && runtimeEnabled && Boolean(s.enabled);
      const dotCls = isLive ? "is-local" : "is-remote";
      const colsText = Array.isArray(s.collections) ? s.collections.join(", ") : "";
      const rightHtml = admin
        ? `
          <div class="pub-src-controls">
            <label class="pub-src-toggle" title="启用或停用此公开数据源参与在线搜索">
              <input type="checkbox" class="chk-pub-src-enable" data-src-id="${escapeHtml(s.id)}" ${
                s.enabled ? "checked" : ""
              } />
              <span>${s.enabled ? "启用" : "停用"}</span>
            </label>
            <button type="button" class="scene-icon-btn btn-pub-src-edit" data-src-id="${escapeHtml(
              s.id
            )}" title="编辑数据源" aria-label="编辑数据源">${DS_EDIT_ICON}</button>
            <button type="button" class="scene-icon-btn btn-pub-src-del" data-src-id="${escapeHtml(
              s.id
            )}" title="删除数据源" aria-label="删除数据源">
              <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.8 4.2h10.4M6.2 4.2V2.9a.7.7 0 0 1 .7-.7h2.2a.7.7 0 0 1 .7.7v1.3M4.3 4.2l.6 8.6a1 1 0 0 0 1 .9h4.2a1 1 0 0 0 1-.9l.6-8.6"/></svg>
            </button>
          </div>
        `
        : `<span class="scene-origin-text ${s.enabled ? "is-local" : ""}">${
            s.enabled ? "已启用" : "已停用"
          }</span>`;

      return `
        <div class="pub-src-row${s.enabled ? "" : " is-disabled"}">
          <div class="pub-src-top">
            <div class="pub-src-title-wrap">
              <i class="insp-dot ${dotCls}" title="${
                isLive ? "在线搜索生效中" : s.enabled ? "数据源已启用（受全局开关控制）" : "数据源已停用"
              }" aria-hidden="true"></i>
              <span class="pub-src-name" title="${escapeHtml(s.name)}">${escapeHtml(s.name)}</span>
              <span class="pub-src-vendor" translate="no">${escapeHtml(s.vendor_code)}</span>
            </div>
            ${rightHtml}
          </div>
          <div class="pub-src-url" translate="no" title="${escapeHtml(s.search_url)}">${escapeHtml(
            s.search_url
          )}</div>
          <div class="pub-src-cols" translate="no" title="检索集合: ${escapeHtml(colsText)}">集合: ${escapeHtml(
            colsText || "-"
          )}</div>
        </div>
      `;
    })
    .join("");

  listWrap.querySelectorAll(".chk-pub-src-enable").forEach((chk) => {
    chk.addEventListener("change", async (e) => {
      const id = e.target.dataset.srcId;
      const src = sources.find((x) => x.id === id);
      if (!src) return;
      await savePublicSourceEntry({ ...src, enabled: Boolean(e.target.checked) }, { closeDialog: false });
    });
  });

  listWrap.querySelectorAll(".btn-pub-src-edit").forEach((btn) => {
    btn.addEventListener("click", () => {
      const src = sources.find((x) => x.id === btn.dataset.srcId);
      if (src) openPublicSourceModal(src);
    });
  });

  listWrap.querySelectorAll(".btn-pub-src-del").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const src = sources.find((x) => x.id === btn.dataset.srcId);
      if (!src) return;
      const ok = await showConfirmDialog({
        title: "删除公开数据源",
        targetHtml: `<strong>${escapeHtml(src.name)}</strong>`,
        message: "确定从外部公开数据源配置列表中删除该条目吗？",
        confirmLabel: "确认删除",
        danger: true,
      });
      if (!ok) return;
      await deletePublicSourceEntry(src.id, src.name);
    });
  });
}

function openPublicSourceModal(src = null) {
  if (!isAdminUser()) {
    openModal("modal-login");
    return;
  }
  state.editingPublicSourceId = src ? src.id : null;
  $("pub-src-modal-title").textContent = src ? "编辑公开卫星数据源" : "新增公开卫星数据源";
  $("pub-src-id").value = src ? src.id : "";
  $("pub-src-name").value = src ? src.name : "";
  $("pub-src-vendor").value = src ? src.vendor_code : "";
  $("pub-src-url").value = src ? src.search_url : "";
  $("pub-src-collections").value = src ? (src.collections || []).join(", ") : "sentinel-2-l2a";
  $("pub-src-enabled").checked = src ? Boolean(src.enabled) : true;
  $("pub-src-error")?.classList.add("hidden");
  openModal("modal-public-source");
  setTimeout(() => $("pub-src-name")?.focus(), 30);
}

async function savePublicSourceEntry(payload, { closeDialog = true } = {}) {
  const errEl = $("pub-src-error");
  errEl?.classList.add("hidden");
  try {
    const resp = await fetch("/api/v1/settings/public-sources", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      const msg = data.error || "保存公开数据源失败";
      if (closeDialog && errEl) {
        errEl.textContent = msg;
        errEl.classList.remove("hidden");
      } else {
        showToast(msg);
        await loadPublicSourcesSettings();
      }
      return false;
    }
    state.onlineSettings = data;
    if (closeDialog) {
      closeModal("modal-public-source");
      showToast(`已保存公开数据源「${payload.name}」`);
    }
    await refreshHealthAndAuth();
    return true;
  } catch (err) {
    const msg = `保存异常: ${err}`;
    if (closeDialog && errEl) {
      errEl.textContent = msg;
      errEl.classList.remove("hidden");
    } else {
      showToast(msg);
    }
    return false;
  }
}

async function deletePublicSourceEntry(id, name) {
  try {
    const resp = await fetch(`/api/v1/settings/public-sources/${encodeURIComponent(id)}`, {
      method: "DELETE",
    });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "删除公开数据源失败");
      return;
    }
    state.onlineSettings = data;
    showToast(`已删除公开数据源「${name}」`);
    await refreshHealthAndAuth();
  } catch (err) {
    showToast(`删除异常: ${err}`);
  }
}

async function loadDictionary() {
  loadPublicSourcesSettings();
  const wrap = $("sat-list");
  try {
    const [cResp, sResp] = await Promise.all([
      fetch("/api/v1/constellations"),
      fetch("/api/v1/satellites"),
    ]);
    if (!cResp.ok || !sResp.ok) {
      if (wrap) wrap.innerHTML = `<div class="empty-hint">未连接 PostGIS 数据库</div>`;
      return;
    }
    const constellations = await cResp.json();
    const satellites = await sResp.json();
    state.constellationNames = new Map(constellations.map((c) => [c.code, c.name]));
    state.constellationMeta = new Map(constellations.map((c) => [c.code, c]));
    state.satellites = Array.isArray(satellites) ? satellites : [];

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

    renderSatelliteList();
    if (state.searchHits.length) renderSearchResults();
  } catch (err) {
    if (wrap) wrap.innerHTML = `<div class="empty-hint">读取字典异常: ${escapeHtml(err)}</div>`;
  }
}

// ---------------- 卫星与接口：子标签、卫星名录与实时轨道 ----------------

function switchDictSubtab(name) {
  const target = name || "sats";
  document.querySelectorAll(".dict-subtab").forEach((btn) => {
    const active = btn.dataset.dictSubtab === target;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  document.querySelectorAll(".dict-subpane").forEach((pane) => {
    pane.classList.toggle("active", pane.id === `dict-subpane-${target}`);
  });
}

function renderSatelliteList() {
  const wrap = $("sat-list");
  if (!wrap) return;
  const q = (state.satQuery || "").trim().toLowerCase();
  const all = state.satellites || [];
  const list = q
    ? all.filter((s) => {
        const hay = [
          s.satellite_id,
          s.constellation,
          labelConstellation(s.constellation),
          s.norad_id != null ? String(s.norad_id) : "",
          labelSensor(s.sensor_type),
        ]
          .join(" ")
          .toLowerCase();
        return hay.includes(q);
      })
    : all;

  const countEl = $("sat-list-count");
  if (countEl) {
    const withOrbit = all.filter((s) => s.norad_id != null).length;
    countEl.textContent = q
      ? `匹配 ${list.length} / ${all.length} 颗`
      : `共 ${all.length} 颗 · 可预报 ${withOrbit} 颗`;
  }

  if (!list.length) {
    wrap.innerHTML = `<div class="empty-hint">${
      q ? `未找到匹配“${escapeHtml(state.satQuery)}”的卫星` : "暂无卫星名录"
    }</div>`;
    return;
  }

  const groups = new Map();
  for (const s of list) {
    if (!groups.has(s.constellation)) groups.set(s.constellation, []);
    groups.get(s.constellation).push(s);
  }

  const html = [];
  for (const [code, sats] of groups) {
    const meta = state.constellationMeta?.get(code);
    const tagText = meta ? (meta.is_commercial ? "商业" : "公开免费") : "";
    html.push(
      `<div class="sat-group-head" role="presentation"><span>${escapeHtml(
        labelConstellation(code)
      )}</span><span class="sat-group-meta">${escapeHtml(tagText)}${
        tagText ? " · " : ""
      }${sats.length} 颗</span></div>`
    );
    for (const s of sats) {
      const hasNorad = s.norad_id != null;
      const selected = state.orbitSatId === s.satellite_id;
      const dotCls = !hasNorad ? "is-none" : s.tle_epoch ? "is-local" : "is-remote";
      const dotTip = !hasNorad
        ? "未登记 NORAD 编号，无法预报轨道"
        : s.tle_epoch
          ? "已缓存轨道根数"
          : "首次查看时联网获取轨道根数";
      const gsd = s.native_gsd_m != null ? formatCompactGsd(s.native_gsd_m) : "";
      const subParts = [labelSensor(s.sensor_type)];
      if (s.swath_width_km != null) subParts.push(`幅宽 ${Math.round(Number(s.swath_width_km))} km`);
      subParts.push(hasNorad ? `NORAD ${s.norad_id}` : "无 NORAD 编号");
      if (s.status && s.status !== "ACTIVE") subParts.push(s.status === "DECAYED" ? "已再入" : s.status);
      html.push(`
        <button type="button" role="option" aria-selected="${selected ? "true" : "false"}"
          class="sat-row${selected ? " selected" : ""}${hasNorad ? "" : " no-orbit"}"
          data-sat-id="${escapeHtml(s.satellite_id)}" ${hasNorad ? "" : 'aria-disabled="true"'}
          title="${hasNorad ? "查看实时轨道" : "未登记 NORAD 编号，无法预报轨道"}">
          <span class="sat-row-top">
            <i class="insp-dot ${dotCls}" title="${dotTip}" aria-hidden="true"></i>
            <span class="sat-row-id" translate="no">${escapeHtml(s.satellite_id)}</span>
            <span class="sat-row-gsd">${escapeHtml(gsd)}</span>
          </span>
          <span class="sat-row-sub">${escapeHtml(subParts.join(" · "))}</span>
        </button>`);
    }
  }
  wrap.innerHTML = html.join("");
  wrap.querySelectorAll(".sat-row").forEach((row) => {
    row.addEventListener("click", () => {
      const sat = (state.satellites || []).find((x) => x.satellite_id === row.dataset.satId);
      if (!sat) return;
      if (sat.norad_id == null) {
        showToast(`${sat.satellite_id} 未登记 NORAD 编号，无法预报轨道`);
        return;
      }
      selectSatelliteOrbit(sat.satellite_id);
    });
  });
}

function normalizeLon(lon) {
  let v = ((lon + 180) % 360 + 360) % 360 - 180;
  if (v === -180 && lon > 0) v = 180;
  return v;
}

function splitLonLatTrack(points) {
  const segs = [];
  let cur = [];
  for (const pt of points) {
    if (cur.length) {
      const prev = cur[cur.length - 1];
      const dlon = pt[0] - prev[0];
      if (Math.abs(dlon) > 180) {
        const edgePrev = dlon < 0 ? 180 : -180;
        const shifted = dlon < 0 ? pt[0] + 360 : pt[0] - 360;
        const span = shifted - prev[0];
        const frac = Math.abs(span) < 1e-12 ? 0 : Math.min(1, Math.max(0, (edgePrev - prev[0]) / span));
        const latX = prev[1] + (pt[1] - prev[1]) * frac;
        const tail = pt.length > 2 && prev.length > 2 ? [prev[2] + (pt[2] - prev[2]) * frac] : [];
        cur.push([edgePrev, latX, ...tail]);
        if (cur.length >= 2) segs.push(cur);
        cur = [[-edgePrev, latX, ...tail]];
      }
    }
    cur.push(pt);
  }
  if (cur.length >= 2) segs.push(cur);
  return segs;
}

/** 按样本时间线性插值当前星下点（经度跨 ±180° 时取最短方向） */
function interpolateOrbitAt(orbit, tMs) {
  const sm = orbit?.samples;
  if (!Array.isArray(sm) || sm.length < 2) return null;
  if (tMs <= sm[0][0]) return { idx: 0, lon: sm[0][1], lat: sm[0][2], alt: sm[0][3] };
  const last = sm[sm.length - 1];
  if (tMs >= last[0]) return { idx: sm.length - 1, lon: last[1], lat: last[2], alt: last[3] };
  const stepMs = sm[1][0] - sm[0][0];
  let i = Math.min(sm.length - 2, Math.max(0, Math.floor((tMs - sm[0][0]) / stepMs)));
  while (i > 0 && sm[i][0] > tMs) i -= 1;
  while (i < sm.length - 2 && sm[i + 1][0] <= tMs) i += 1;
  const a = sm[i];
  const b = sm[i + 1];
  const f = (tMs - a[0]) / (b[0] - a[0]);
  let dlon = b[1] - a[1];
  if (dlon > 180) dlon -= 360;
  if (dlon < -180) dlon += 360;
  return {
    idx: i,
    lon: normalizeLon(a[1] + dlon * f),
    lat: a[2] + (b[2] - a[2]) * f,
    alt: a[3] + (b[3] - a[3]) * f,
  };
}

function destinationPoint(lon, lat, bearingDeg, distKm) {
  const R = 6371.0088;
  const d = distKm / R;
  const br = (bearingDeg * Math.PI) / 180;
  const p1 = (lat * Math.PI) / 180;
  const l1 = (lon * Math.PI) / 180;
  const p2 = Math.asin(Math.sin(p1) * Math.cos(d) + Math.cos(p1) * Math.sin(d) * Math.cos(br));
  const l2 =
    l1 + Math.atan2(Math.sin(br) * Math.sin(d) * Math.cos(p1), Math.cos(d) - Math.sin(p1) * Math.sin(p2));
  return [normalizeLon((l2 * 180) / Math.PI), (p2 * 180) / Math.PI];
}

function bearingBetween(a, b) {
  const p1 = (a[1] * Math.PI) / 180;
  const p2 = (b[1] * Math.PI) / 180;
  const dl = ((b[0] - a[0]) * Math.PI) / 180;
  const y = Math.sin(dl) * Math.cos(p2);
  const x = Math.cos(p1) * Math.sin(p2) - Math.sin(p1) * Math.cos(p2) * Math.cos(dl);
  return ((Math.atan2(y, x) * 180) / Math.PI + 360) % 360;
}

/** 构建轨道矢量图层：真实高度的空间轨道（已过/未来）、贴地星下点轨迹、成像幅宽带、卫星位置与垂线 */
function buildOrbitVectorLayers() {
  const orbit = state.orbit;
  const live = state.orbitLive;
  if (!orbit || !live || !$("tab-dict")?.classList.contains("active")) return [];
  const sm = orbit.samples || [];
  const altM = (km) => Math.round(Number(km) * 1000);
  const cur = [live.lon, live.lat];
  const cur3 = [live.lon, live.lat, altM(live.alt)];
  const past3 = sm.slice(0, live.idx + 1).map((p) => [p[1], p[2], altM(p[3])]);
  past3.push(cur3);
  const future3 = [cur3, ...sm.slice(live.idx + 1).map((p) => [p[1], p[2], altM(p[3])])];
  const future = future3.map((p) => [p[0], p[1]]);
  const layers = [];
  const lineLayer = (path, coords, color, opacity) => {
    const segs = splitLonLatTrack(coords);
    if (!segs.length) return;
    layers.push({
      path,
      visible: true,
      style: { strokeColor: color, strokeOpacity: opacity, fillColor: "#000000", fillOpacity: 0 },
      data: {
        type: "FeatureCollection",
        features: [{ type: "Feature", properties: { kind: path }, geometry: { type: "MultiLineString", coordinates: segs } }],
      },
    });
  };

  // 贴地星下点轨迹（未来）
  lineLayer("orbit-ground-track", future, "#f0b429", 0.4);
  // 真实高度空间轨道（地球引擎按地球椭球遮挡剔除，越过地平线的部分仍显示在太空背景上）
  lineLayer("orbit-past", past3, "#8c959f", 0.75);
  lineLayer("orbit-future", future3, "#f0b429", 0.95);

  // 成像幅宽带：沿未来约 8 分钟星下点轨迹左右各偏移幅宽一半（仅描边：地球引擎会把填充面细分为 2 km 三角形，
  // 数千公里长的带状面会超出其网格预算并导致整个矢量场景被拒绝）
  const swath = Number(orbit.swath_width_km);
  if (Number.isFinite(swath) && swath > 0) {
    const stepSec = Number(orbit.step_sec) || 30;
    const n = Math.max(2, Math.min(future.length, Math.round(480 / stepSec) + 1));
    const ahead = future.slice(0, n);
    const crosses = ahead.some((p, k) => k > 0 && Math.abs(p[0] - ahead[k - 1][0]) > 180);
    if (!crosses && ahead.length >= 2) {
      const half = swath / 2;
      const left = [];
      const right = [];
      for (let k = 0; k < ahead.length; k++) {
        const a = ahead[Math.max(0, k - 1)];
        const b = ahead[Math.min(ahead.length - 1, k + 1)];
        const br = bearingBetween(a, b);
        left.push(destinationPoint(ahead[k][0], ahead[k][1], br - 90, half));
        right.push(destinationPoint(ahead[k][0], ahead[k][1], br + 90, half));
      }
      const ring = [...left, ...right.reverse()];
      const ringCrosses = ring.some((p, k) => k > 0 && Math.abs(p[0] - ring[k - 1][0]) > 180);
      if (!ringCrosses) {
        ring.push(ring[0]);
        layers.push({
          path: "orbit-swath",
          visible: true,
          style: { strokeColor: "#f0b429", strokeOpacity: 0.6, fillColor: "#000000", fillOpacity: 0 },
          data: {
            type: "FeatureCollection",
            features: [{ type: "Feature", properties: { kind: "orbit-swath" }, geometry: { type: "Polygon", coordinates: [ring] } }],
          },
        });
      }
    }
  }

  // 星下点准星 + 卫星到星下点的垂线 + 空中卫星位置
  layers.push({
    path: "orbit-nadir",
    visible: true,
    style: { strokeColor: "#ff5f57", strokeOpacity: 0.9, fillColor: "#000000", fillOpacity: 0 },
    data: {
      type: "FeatureCollection",
      features: [
        ...buildGotoPinFeatures(cur).filter((f) => f.geometry.type !== "Point"),
        { type: "Feature", properties: { kind: "orbit-drop" }, geometry: { type: "LineString", coordinates: [cur3, [cur[0], cur[1], 0]] } },
      ],
    },
  });
  layers.push({
    path: "orbit-satellite",
    visible: true,
    style: { strokeColor: "#ff5f57", strokeOpacity: 1, fillColor: "#000000", fillOpacity: 0 },
    data: {
      type: "FeatureCollection",
      features: [{ type: "Feature", properties: { kind: "orbit-satellite", satelliteId: orbit.satellite_id }, geometry: { type: "Point", coordinates: cur3 } }],
    },
  });
  return layers;
}

function formatOrbitAge(hours) {
  const h = Number(hours);
  if (!Number.isFinite(h)) return "";
  if (h < 1) return `${Math.max(1, Math.round(h * 60))} 分钟前`;
  if (h < 48) return `${Math.round(h)} 小时前`;
  return `${Math.round(h / 24)} 天前`;
}

function formatUtcClock(ms) {
  const d = new Date(ms);
  const p = (n) => String(n).padStart(2, "0");
  return `${p(d.getUTCHours())}:${p(d.getUTCMinutes())}:${p(d.getUTCSeconds())} UTC`;
}

function formatLonLat(lon, lat) {
  const ew = lon >= 0 ? "E" : "W";
  const ns = lat >= 0 ? "N" : "S";
  return `${Math.abs(lon).toFixed(3)}°${ew}, ${Math.abs(lat).toFixed(3)}°${ns}`;
}

// 轨道视角：适度倾斜，使空间轨道与贴地星下点轨迹之间的高度差清晰可见
const ORBIT_VIEW_HEIGHT_M = 7_500_000;
const ORBIT_VIEW_TILT_DEG = 38;

const ORBIT_FOLLOW_ICON =
  '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true"><circle cx="8" cy="8" r="2.2"/><path d="M8 1.8v2.4M8 11.8v2.4M1.8 8h2.4M11.8 8h2.4"/></svg>';
const ORBIT_IMPORT_ICON =
  '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 2.4v7.6M5.2 7.5 8 10.3l2.8-2.8M2.8 13.2h10.4"/></svg>';

function renderOrbitToolbar() {
  const bar = $("orbit-toolbar");
  if (!bar) return;
  const hasOrbit = Boolean(state.orbit);
  bar.innerHTML = `
    ${
      hasOrbit
        ? `<button type="button" class="insp-tool-btn${state.orbitFollow ? " is-on" : ""}" id="btn-orbit-follow" aria-pressed="${
            state.orbitFollow ? "true" : "false"
          }" title="镜头跟随卫星星下点">${ORBIT_FOLLOW_ICON}<span>${state.orbitFollow ? "跟随中" : "跟随"}</span></button>
           <button type="button" class="insp-tool-btn" id="btn-orbit-locate" title="定位到卫星当前位置">${INSP_CROSSHAIR_ICON}<span>定位</span></button>`
        : ""
    }
    ${
      isAdminUser()
        ? `<button type="button" class="insp-tool-btn" id="btn-orbit-import" title="手工导入两行根数（离线部署）">${ORBIT_IMPORT_ICON}<span>导入 TLE</span></button>`
        : ""
    }
  `;
  $("btn-orbit-follow")?.addEventListener("click", () => {
    state.orbitFollow = !state.orbitFollow;
    renderOrbitToolbar();
    if (state.orbitFollow) orbitTick();
  });
  $("btn-orbit-locate")?.addEventListener("click", () => {
    const live = state.orbitLive;
    if (live) getEarth()?.setView({ longitude: live.lon, latitude: live.lat, height: ORBIT_VIEW_HEIGHT_M, tilt: ORBIT_VIEW_TILT_DEG });
  });
  $("btn-orbit-import")?.addEventListener("click", openTleImportModal);
}

function renderOrbitStatic() {
  const o = state.orbit;
  if (!o) return;
  $("orbit-title").textContent = o.satellite_id;
  const sub = [];
  if (o.tle?.name) sub.push(`<span translate="no">${escapeHtml(o.tle.name)}</span>`);
  if (o.norad_id != null) sub.push(`<span class="insp-mono-num" translate="no">NORAD ${escapeHtml(String(o.norad_id))}</span>`);
  $("orbit-subline").innerHTML = sub.join('<span class="insp-sep" aria-hidden="true">·</span>');

  const statusEl = $("orbit-status");
  if (o.tle?.stale && o.tle?.refresh_error) {
    statusEl.className = "orbit-status";
    statusEl.textContent = `轨道根数刷新失败，正在使用缓存根数预报（${o.tle.refresh_error}）`;
    statusEl.classList.remove("hidden");
  } else if (Number(o.tle?.epoch_age_hours) > 72) {
    statusEl.className = "orbit-status";
    statusEl.textContent = `轨道根数历元已超过 ${Math.round(Number(o.tle.epoch_age_hours) / 24)} 天，预报位置误差可能较大`;
    statusEl.classList.remove("hidden");
  } else {
    statusEl.classList.add("hidden");
  }
  $("orbit-legend")?.classList.remove("hidden");
  $("orbit-live-dot")?.classList.add("is-live");
  renderOrbitToolbar();
}

function renderOrbitLiveProps(nowMs) {
  const o = state.orbit;
  const live = state.orbitLive;
  const dl = $("orbit-props");
  if (!o || !live || !dl) return;
  const ob = o.orbit || {};
  const srcLabel =
    { CELESTRAK: "CelesTrak", TLE_API: "TLE API", MANUAL: "手工导入" }[o.tle?.source] || o.tle?.source || "-";
  const speed = Number(o.now?.speed_km_s);
  dl.innerHTML = `
    <dt>星下点</dt><dd class="insp-mono-num" translate="no">${escapeHtml(formatLonLat(live.lon, live.lat))}</dd>
    <dt>轨道高度</dt><dd class="insp-mono-num">${escapeHtml(live.alt.toFixed(1))} km</dd>
    <dt>运行速度</dt><dd class="insp-mono-num">${Number.isFinite(speed) ? `${speed.toFixed(2)} km/s` : "-"}</dd>
    <dt>轨道周期</dt><dd class="insp-mono-num">${escapeHtml(Number(ob.period_min).toFixed(1))} 分钟 <span class="insp-dim">· 每天 ${escapeHtml(
      Number(ob.mean_motion_rev_day).toFixed(2)
    )} 圈</span></dd>
    <dt>轨道倾角</dt><dd class="insp-mono-num">${escapeHtml(Number(ob.inclination_deg).toFixed(2))}°</dd>
    <dt>近/远地点</dt><dd class="insp-mono-num">${escapeHtml(String(ob.perigee_km))} / ${escapeHtml(String(ob.apogee_km))} km</dd>
    ${o.swath_width_km != null ? `<dt>成像幅宽</dt><dd class="insp-mono-num">${escapeHtml(String(Math.round(o.swath_width_km)))} km</dd>` : ""}
    <dt>根数历元</dt><dd><span class="insp-mono-num">${escapeHtml(formatDsDate(o.tle?.epoch))}</span> <span class="insp-dim">· ${escapeHtml(
      formatOrbitAge(o.tle?.epoch_age_hours)
    )} · ${escapeHtml(srcLabel)}</span></dd>
    <dt>预报时刻</dt><dd class="insp-mono-num">${escapeHtml(formatUtcClock(nowMs))}</dd>
  `;
}

function orbitTick() {
  if (!state.orbit) return;
  const now = Date.now();
  const live = interpolateOrbitAt(state.orbit, now);
  if (!live) return;
  state.orbitLive = live;
  renderOrbitLiveProps(now);
  syncEarthVectorScene();
  if (state.orbitFollow) {
    const earth = getEarth();
    const cam = earth?.getView();
    earth?.setView({ longitude: live.lon, latitude: live.lat, height: cam?.height || 9_000_000 });
  }
  const sm = state.orbit.samples || [];
  const lastT = sm.length ? sm[sm.length - 1][0] : 0;
  if (!state.orbitLoading && (now > lastT - 15 * 60_000 || now - state.orbitLastFetchMs > 5 * 60_000)) {
    fetchOrbit(state.orbitSatId, { silent: true });
  }
}

async function fetchOrbit(satId, { silent = false } = {}) {
  if (!satId) return null;
  state.orbitLoading = true;
  try {
    const resp = await fetch(`/api/v1/satellites/${encodeURIComponent(satId)}/orbit`);
    const data = await resp.json().catch(() => ({}));
    if (state.orbitSatId !== satId) return null;
    if (!resp.ok) {
      if (!silent) showOrbitError(data.error || `HTTP ${resp.status}`);
      return null;
    }
    state.orbit = data;
    state.orbitLastFetchMs = Date.now();
    const sat = (state.satellites || []).find((x) => x.satellite_id === satId);
    if (sat && data.tle?.epoch && !sat.tle_epoch) {
      sat.tle_epoch = data.tle.epoch;
      renderSatelliteList();
    }
    return data;
  } catch (err) {
    if (!silent) showOrbitError(String(err));
    return null;
  } finally {
    state.orbitLoading = false;
  }
}

function showOrbitError(msg) {
  state.orbit = null;
  state.orbitLive = null;
  const statusEl = $("orbit-status");
  statusEl.className = "orbit-status";
  statusEl.textContent = msg;
  statusEl.classList.remove("hidden");
  $("orbit-props").innerHTML = "";
  $("orbit-legend")?.classList.add("hidden");
  $("orbit-live-dot")?.classList.remove("is-live");
  renderOrbitToolbar();
  syncEarthVectorScene();
}

async function selectSatelliteOrbit(satId) {
  stopOrbitTracking({ keepCard: true });
  state.orbitSatId = satId;
  state.orbitFollow = false;
  renderSatelliteList();

  const sat = (state.satellites || []).find((x) => x.satellite_id === satId);
  const card = $("orbit-card");
  card?.classList.remove("hidden");
  $("orbit-title").textContent = satId;
  $("orbit-subline").innerHTML = sat
    ? `<span>${escapeHtml(labelConstellation(sat.constellation))}</span>${
        sat.norad_id != null
          ? `<span class="insp-sep" aria-hidden="true">·</span><span class="insp-mono-num" translate="no">NORAD ${escapeHtml(String(sat.norad_id))}</span>`
          : ""
      }`
    : "";
  const statusEl = $("orbit-status");
  statusEl.className = "orbit-status is-info";
  statusEl.textContent = sat?.tle_epoch ? "正在计算实时轨道…" : "正在获取轨道根数并计算实时轨道…";
  statusEl.classList.remove("hidden");
  $("orbit-props").innerHTML = "";
  $("orbit-legend")?.classList.add("hidden");
  $("orbit-live-dot")?.classList.remove("is-live");
  renderOrbitToolbar();

  const data = await fetchOrbit(satId);
  if (!data || state.orbitSatId !== satId) return;
  renderOrbitStatic();
  const now = Date.now();
  state.orbitLive = interpolateOrbitAt(data, now);
  // 选中卫星后地球缺省回到 Home 全局视角（等同按 H 键）；需要看卫星时点“定位”或“跟随”
  getEarth()?.flyHome?.();
  orbitTick();
  state.orbitTimer = setInterval(orbitTick, 1000);
}

function stopOrbitTracking({ keepCard = false } = {}) {
  if (state.orbitTimer) {
    clearInterval(state.orbitTimer);
    state.orbitTimer = null;
  }
  state.orbit = null;
  state.orbitLive = null;
  state.orbitFollow = false;
  if (!keepCard) {
    state.orbitSatId = null;
    $("orbit-card")?.classList.add("hidden");
    document.querySelectorAll(".sat-row.selected").forEach((el) => {
      el.classList.remove("selected");
      el.setAttribute("aria-selected", "false");
    });
  }
}

function openTleImportModal() {
  if (!isAdminUser()) {
    openModal("modal-login");
    return;
  }
  const satId = state.orbitSatId;
  if (!satId) return;
  const sat = (state.satellites || []).find((x) => x.satellite_id === satId);
  $("tle-modal-title").textContent = `导入轨道根数 · ${satId}`;
  $("tle-import-desc").textContent = `粘贴 ${satId}${
    sat?.norad_id != null ? `（NORAD ${sat.norad_id}）` : ""
  } 的两行根数，第 1 行以 "1 " 开头、第 2 行以 "2 " 开头，可在前面附加一行卫星名称。`;
  $("tle-import-text").value = state.orbit?.tle ? `${state.orbit.tle.name || ""}\n${state.orbit.tle.line1}\n${state.orbit.tle.line2}`.trim() : "";
  $("tle-import-error")?.classList.add("hidden");
  openModal("modal-tle-import");
  setTimeout(() => $("tle-import-text")?.focus(), 30);
}

async function handleTleImportSubmit(e) {
  e.preventDefault();
  const satId = state.orbitSatId;
  const errEl = $("tle-import-error");
  errEl?.classList.add("hidden");
  const lines = $("tle-import-text")
    .value.split(/\r?\n/)
    .map((l) => l.replace(/\s+$/, ""))
    .filter((l) => l.trim());
  const i1 = lines.findIndex((l) => l.startsWith("1 "));
  if (!satId || i1 < 0 || !lines[i1 + 1]?.startsWith("2 ")) {
    errEl.textContent = '未识别到有效的两行根数（第 1 行以 "1 " 开头，紧接第 2 行以 "2 " 开头）';
    errEl.classList.remove("hidden");
    return;
  }
  const btn = $("btn-save-tle");
  if (btn) btn.disabled = true;
  try {
    const resp = await fetch(`/api/v1/satellites/${encodeURIComponent(satId)}/tle`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ name: i1 > 0 ? lines[i1 - 1].trim() : null, line1: lines[i1], line2: lines[i1 + 1] }),
    });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      errEl.textContent = data.error || "导入轨道根数失败";
      errEl.classList.remove("hidden");
      return;
    }
    closeModal("modal-tle-import");
    showToast(`已导入 ${satId} 的轨道根数`);
    const sat = (state.satellites || []).find((x) => x.satellite_id === satId);
    if (sat) sat.tle_epoch = data.tle_epoch;
    selectSatelliteOrbit(satId);
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  } finally {
    if (btn) btn.disabled = false;
  }
}

// ---------------- UI 事件绑定 ----------------

function openJsonModal(title, obj) {
  $("json-modal-title").textContent = title;
  $("json-modal-content").textContent = JSON.stringify(obj, null, 2);
  openModal("modal-json");
}

function clearEarthAllOverlaysAndDrawers() {
  stopOrbitTracking();
  if (state.drawAoiActive) {
    setDrawAoiMode(false);
  }
  state.activeMosaicDatasetCode = null;
  state.activeMosaicDatasetName = null;
  state.activeMosaicDatasetBbox = null;
  state.activeMosaicInfo = null;
  state.activeMosaicScenes = [];
  state.mosaicScenesPage = 1;
  state.dsAddLocalOpen = false;
  state.dsAddLocalLoading = false;
  state.dsAddLocalCandidates = [];
  state.dsAddLocalQuery = "";
  state.dsAddLocalCheckedIds.clear();
  state.dsAddLocalScopeLabel = "";
  state.activeItemId = null;
  state.activeItemHasLocalCog = false;
  state.activeItemHasQuicklook = false;
  state.activeItemGsd = null;
  state.activeItemRev = "";
  state.activeItemBbox = null;
  state.activeItemFootprintFc = null;
  state.earthSearchVectorsVisible = false;

  if (state.gotoPinCoords) {
    state.gotoPinCoords = null;
    const gotoInp = $("inp-map-goto");
    if (gotoInp) gotoInp.value = "";
    $("btn-map-goto-clear")?.classList.add("hidden");
  }

  $("dataset-inspector-card")?.classList.add("hidden");
  $("inspector-card")?.classList.add("hidden");
  $("basemap-popover")?.classList.add("hidden");
  document.querySelectorAll(".scene-card.selected").forEach((el) => el.classList.remove("selected"));
  document
    .querySelectorAll(".ds-list-item.selected")
    .forEach((el) => el.classList.remove("selected"));

  applyActiveRasterLayers();
  syncEarthVectorScene();
}

function openDatasetPickerModal() {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  openModal("modal-dataset-picker");
  loadModelDatasets({ preservePage: true });
  setTimeout(() => $("ds-index-query")?.focus(), 40);
}

function syncDatasetsSidebarVisibility({ skipResize = false } = {}) {
  const activeTab = document.querySelector(".tab.active")?.dataset.tab;
  const inDatasetsTab = activeTab === "datasets";
  $("hud-datasets-actions")?.classList.toggle("hidden", !inDatasetsTab);
  $("hud-datasets-div")?.classList.toggle("hidden", !inDatasetsTab);
  // 数据集标签页全程保持全幅地球画布，数据集卡片浮动在地图左上角，打开/切换/关闭数据集均不触发地球 iframe 重排闪烁
  const hideSidebar = inDatasetsTab;
  const changed = state.datasetsSidebarCollapsed !== hideSidebar;
  state.datasetsSidebarCollapsed = hideSidebar;
  $("app-shell")?.classList.toggle("datasets-sidebar-collapsed", hideSidebar);
  if (!skipResize && changed) {
    requestAnimationFrame(() => {
      window.dispatchEvent(new Event("resize"));
      $("earth-frame")?.contentWindow?.dispatchEvent(new Event("resize"));
    });
  }
}

function switchTab(tabName) {
  const prevTab = document.querySelector(".tab.active")?.dataset.tab;
  if (prevTab === tabName) {
    return;
  }
  const prevCollapsed = state.datasetsSidebarCollapsed;
  const nextCollapsed = tabName === "datasets";
  const isIngest = tabName === "ingest";
  const prevWasIngest = prevTab === "ingest";
  const willResizeEarth = prevCollapsed !== nextCollapsed || prevWasIngest !== isIngest;

  if (willResizeEarth) {
    try {
      $("earth-frame")?.contentWindow?.catalogEarth?.freezeFrameForResize?.();
    } catch {
      // ignore if iframe is still initializing
    }
  }

  document.querySelectorAll(".tab").forEach((b) => {
    b.classList.toggle("active", b.dataset.tab === tabName);
  });
  document.querySelectorAll(".tab-pane").forEach((p) => {
    p.classList.toggle("active", p.id === `tab-${tabName}`);
  });
  $("app-shell")?.classList.toggle("mode-ingest", isIngest);
  $("ingest-top-band")?.classList.toggle("hidden", !isIngest);

  clearEarthAllOverlaysAndDrawers();
  syncDatasetsSidebarVisibility({ skipResize: true });

  if (willResizeEarth) {
    requestAnimationFrame(() => {
      window.dispatchEvent(new Event("resize"));
      $("earth-frame")?.contentWindow?.dispatchEvent(new Event("resize"));
    });
  }
  if (isIngest) refreshIngestDashboard();
  syncIngestPollingMode();
  if (tabName === "datasets") loadModelDatasets({ preservePage: false });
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

  $("header-user-pill")?.addEventListener("click", () => {
    setUserMenuOpen(false);
    openUserProfileModal("profile");
  });

  $("user-menu-who-box")?.addEventListener("click", () => {
    if (!state.authenticated) return;
    setUserMenuOpen(false);
    openUserProfileModal("profile");
  });

  $("btn-user-profile")?.addEventListener("click", () => {
    setUserMenuOpen(false);
    openUserProfileModal("profile");
  });

  $("btn-pass")?.addEventListener("click", () => {
    setUserMenuOpen(false);
    openUserProfileModal("password");
  });

  $("btn-my-tokens")?.addEventListener("click", () => {
    setUserMenuOpen(false);
    openUserProfileModal("tokens");
  });

  document.querySelectorAll("#modal-user-profile [data-profile-tab]").forEach((btn) => {
    btn.addEventListener("click", () => switchUserProfileTab(btn.dataset.profileTab));
  });
  $("form-user-profile")?.addEventListener("submit", handleSaveUserProfile);
  $("form-profile-password")?.addEventListener("submit", handleProfilePasswordSubmit);
  $("form-create-personal-token")?.addEventListener("submit", handleCreatePersonalToken);
  $("btn-copy-pat-plain")?.addEventListener("click", async () => {
    if (state.lastCreatedPersonalToken) {
      await navigator.clipboard.writeText(state.lastCreatedPersonalToken);
      showToast("已复制个人访问令牌明文");
    }
  });
  $("btn-copy-pat-header")?.addEventListener("click", async () => {
    if (state.lastCreatedPersonalToken) {
      await navigator.clipboard.writeText(`Authorization: Bearer ${state.lastCreatedPersonalToken}`);
      showToast("已复制 Authorization 请求头");
    }
  });

  $("btn-users-mgmt")?.addEventListener("click", () => {
    setUserMenuOpen(false);
    openUsersManagementModal();
  });
  $("btn-system-params")?.addEventListener("click", () => {
    setUserMenuOpen(false);
    openSystemParamsModal();
  });
  document.querySelectorAll("[data-sysparam-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      switchSystemParamsTab(btn.dataset.sysparamTab || "base-data");
    });
  });
  $("btn-sysparam-probe-basedata")?.addEventListener("click", handleProbeBaseDataDir);
  $("btn-sysparam-test-tile")?.addEventListener("click", handleTestTileCacheService);
  $("btn-sysparam-test-oidc")?.addEventListener("click", handleTestOidcService);
  $("btn-sysparam-copy-redirect")?.addEventListener("click", async () => {
    const val = $("sysparam-oidc-redirect-uri")?.value?.trim();
    if (!val) return;
    try {
      await navigator.clipboard.writeText(val);
      showToast("已复制 OIDC 回调地址 (Redirect URI)");
    } catch {
      $("sysparam-oidc-redirect-uri")?.select();
      showToast("已选中回调地址，请按 Ctrl+C 复制");
    }
  });
  $("btn-sysparam-clear-earth-cache")?.addEventListener("click", handleClearEarthCache);
  $("form-system-params")?.addEventListener("submit", handleSaveSystemParams);
  $("form-create-user")?.addEventListener("submit", handleCreateUserSubmit);
  $("btn-user-reset-save")?.addEventListener("click", handleSaveUserPasswordReset);
  $("btn-user-reset-cancel")?.addEventListener("click", () => {
    $("user-reset-pwd-box")?.classList.add("hidden");
    state.resetPasswordTargetUser = null;
  });

  $("form-delete-dataset")?.addEventListener("submit", handleDeleteDatasetSubmit);
  $("del-ds-confirm-input")?.addEventListener("input", (e) => {
    const target = state.deleteDatasetTarget;
    const btn = $("btn-confirm-delete-ds");
    if (target && target.is_frozen && btn) {
      btn.disabled = e.target.value.trim() !== target.code;
    }
  });

  $("btn-header-login").addEventListener("click", () =>
    triggerLoginPrompt({ allowAutoRedirect: true })
  );
  $("btn-auth-action").addEventListener("click", () => {
    setUserMenuOpen(false);
    if (state.authenticated) handleLogout();
    else triggerLoginPrompt({ allowAutoRedirect: false });
  });
  $("btn-ingest-login").addEventListener("click", () =>
    triggerLoginPrompt({ allowAutoRedirect: true })
  );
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
    const vp = getCurrentMapViewportSpatialScope();
    let box = vp.bbox;
    if (!box) {
      if (state.pullTargetItem && state.pullTargetItem.bbox) {
        $("pull-crop-bbox").value = computeCenterCropBbox(state.pullTargetItem.bbox, 0.045);
      }
      return;
    }
    if (state.pullTargetItem && state.pullTargetItem.bbox) {
      const inter = intersectBboxes(box, state.pullTargetItem.bbox);
      if (inter) box = inter;
      else {
        showToast("当前地球视野与该影像范围不重叠，已自动截取该景中心范围");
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
    const bmPop = $("basemap-popover");
    if (
      bmPop &&
      !bmPop.classList.contains("hidden") &&
      !bmPop.contains(e.target) &&
      !e.target.closest("#btn-basemap-cfg")
    ) {
      bmPop.classList.add("hidden");
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      if (sharedUserPickerState.open) {
        closeSharedUserPicker();
        return;
      }
      if (state.drawAoiActive) {
        setDrawAoiMode(false);
      }
      setUserMenuOpen(false);
      setMetaPanelOpen(false);
      closeZhDateTimePicker();
      closeRegionSuggestPopover();
      closeMapGotoHistoryPopover();
      $("basemap-popover")?.classList.add("hidden");
      const topModals = [
        "modal-login",
        "modal-password",
        "modal-dataset",
        "modal-edit-dataset",
        "modal-json",
        "modal-pull",
        "modal-review-job",
        "modal-delete-dataset",
        "modal-users",
        "modal-user-profile",
        "modal-system-params",
      ];
      const hadOpenTopModal = topModals.some((id) => !$(id)?.classList.contains("hidden"));
      topModals.forEach(closeModal);
      if (!hadOpenTopModal) {
        closeModal("modal-dataset-picker");
      }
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
    getEarth()?.setView({
      longitude: 105.0,
      latitude: 33.5,
      height: 11_500_000,
      tilt: 0,
      heading: 0,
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
      const hasPin = Boolean(state.gotoPinCoords);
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

  $("btn-select-all")?.addEventListener("click", () => {
    if (!state.searchHits.length) return;
    state.searchHits.forEach((h) => {
      state.selectedIds.add(h.item.id);
    });
    renderSearchResults();
  });

  $("btn-unselect-all")?.addEventListener("click", () => {
    if (!state.selectedIds.size) return;
    state.selectedIds.clear();
    renderSearchResults();
  });

  $("ds-append-relock")?.addEventListener("change", syncAppendRelockText);
  $("btn-open-create-ds").addEventListener("click", () => {
    openAddToDatasetModal();
  });
  document.querySelectorAll("[data-ds-add-mode]").forEach((btn) => {
    btn.addEventListener("click", () => {
      setDatasetAddModalMode(btn.dataset.dsAddMode);
    });
  });
  const appendQueryInp = $("ds-append-query");
  const appendQueryClear = $("btn-ds-append-clear");
  if (appendQueryInp) {
    appendQueryInp.addEventListener("input", () => {
      state.appendQuery = appendQueryInp.value;
      appendQueryClear?.classList.toggle("hidden", !appendQueryInp.value.trim());
      renderAppendDatasetList();
      fetchAppendableDatasetsFromServer(appendQueryInp.value);
    });
    appendQueryInp.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      const selectable = getFilteredAppendCandidates().filter(
        (d) => (d.created_by || "admin") === state.username || !d.is_frozen
      );
      if (!selectable.length) return;
      e.preventDefault();
      const curIdx = selectable.findIndex((d) => d.code === state.appendSelectedCode);
      const nextIdx =
        e.key === "ArrowDown"
          ? (curIdx + 1) % selectable.length
          : (curIdx - 1 + selectable.length) % selectable.length;
      state.appendSelectedCode = selectable[nextIdx].code;
      renderAppendDatasetList();
      document
        .querySelector(`.ds-append-option[data-append-code="${CSS.escape(state.appendSelectedCode)}"]`)
        ?.scrollIntoView({ block: "nearest" });
    });
  }
  appendQueryClear?.addEventListener("click", () => {
    if (appendQueryInp) appendQueryInp.value = "";
    // 若用户在影像检索页刚选中了行政区划，新建数据集时默认自动带入该行政区划（可一键清除或更换）
  if (state.selectedRegion && state.selectedRegion.geometry) {
    setCreateDatasetPickedRegion({
      id: state.selectedRegion.id ?? null,
      revision: state.selectedRegion.revision ?? null,
      region_code:
        state.selectedRegion.adcode ||
        (state.selectedRegion.id != null ? String(state.selectedRegion.id) : null),
      region_name: state.selectedRegion.display_name || state.selectedRegion.name,
      aoi_geojson: state.selectedRegion.geometry,
    });
  } else {
    setCreateDatasetPickedRegion(null);
  }

  state.appendQuery = "";
    appendQueryClear.classList.add("hidden");
    renderAppendDatasetList();
    appendQueryInp?.focus();
  });
  $("form-create-dataset").addEventListener("submit", handleCreateDatasetSubmit);
  bindDatasetRegionAutocomplete({
    inputId: "ds-region-input",
    clearBtnId: "btn-ds-region-clear",
    popoverId: "ds-region-suggest",
    onPick: (resolved) => setCreateDatasetPickedRegion(resolved),
    onClear: () => setCreateDatasetPickedRegion(null),
  });
  bindDatasetRegionAutocomplete({
    inputId: "edit-ds-region-input",
    clearBtnId: "btn-edit-ds-region-clear",
    popoverId: "edit-ds-region-suggest",
    onPick: (resolved) => setEditDatasetPickedRegion(resolved, { markCleared: false }),
    onClear: () =>
      setEditDatasetPickedRegion(null, {
        markCleared: Boolean(state.editDatasetState?.initialHadRegion),
      }),
  });

  $("form-edit-dataset")?.addEventListener("submit", handleEditDatasetSubmit);
  document.querySelectorAll("[data-edit-ds-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      switchEditDatasetTab(btn.dataset.editDsTab || "general");
    });
  });
  $("btn-ds-add-collab")?.addEventListener("click", () => {
    const st = state.editDatasetState;
    if (!st) return;
    const excluded = [
      st.ownerUsername,
      ...(st.collaborators || []).map((c) => c.username),
    ].filter(Boolean);
    openSharedUserPicker({
      title: "添加数据集协作者",
      excludeUsernames: excluded,
      showPermissionSelect: true,
      defaultPermission: "read",
      multiSelect: true,
      confirmLabel: "确认添加",
      onConfirm: async ({ usernames, permission }) => {
        await upsertDatasetCollaborators(usernames, permission);
      },
    });
  });
  $("form-create-ds-token")?.addEventListener("submit", handleCreateDatasetToken);
  $("btn-copy-ds-token-plain")?.addEventListener("click", async () => {
    const tok = state.editDatasetState?.lastGeneratedToken?.plainToken;
    if (tok) {
      await navigator.clipboard.writeText(tok);
      showToast("已复制 AccessToken 明文");
    }
  });
  $("btn-copy-ds-token-manifest")?.addEventListener("click", async () => {
    const u = state.editDatasetState?.lastGeneratedToken?.manifestUrl;
    if (u) {
      await navigator.clipboard.writeText(u);
      showToast("已复制带 AccessToken 的 Manifest 地址");
    }
  });
  $("btn-copy-ds-token-tiles")?.addEventListener("click", async () => {
    const u = state.editDatasetState?.lastGeneratedToken?.mosaicTileUrlTemplate;
    if (u) {
      await navigator.clipboard.writeText(u);
      showToast("已复制带 AccessToken 的 XYZ 拼接瓦片模板地址");
    }
  });

  $("btn-user-picker-close")?.addEventListener("click", closeSharedUserPicker);
  $("btn-user-picker-cancel")?.addEventListener("click", closeSharedUserPicker);
  $("user-picker-search")?.addEventListener("input", (e) => {
    if (sharedUserPickerState.searchTimer) {
      clearTimeout(sharedUserPickerState.searchTimer);
    }
    const val = e.target.value;
    sharedUserPickerState.searchTimer = setTimeout(() => {
      fetchSharedUserPickerDirectory(val);
    }, 150);
  });
  $("btn-user-picker-confirm")?.addEventListener("click", async () => {
    const usernames = Array.from(sharedUserPickerState.selectedSet);
    const permission = $("user-picker-perm")?.value === "write" ? "write" : "read";
    const cb = sharedUserPickerState.onConfirm;
    closeSharedUserPicker();
    if (cb && usernames.length > 0) {
      await cb({ usernames, permission });
    }
  });
  $("edit-status-draft")?.addEventListener("click", () => {
    if (!state.editDatasetState) return;
    state.editDatasetState.targetFrozen = false;
    state.editDatasetState.unlockedInDialog = true;
    syncEditDatasetModalUi();
  });
  $("edit-status-frozen")?.addEventListener("click", () => {
    if (!state.editDatasetState) return;
    state.editDatasetState.targetFrozen = true;
    syncEditDatasetModalUi();
  });
  $("edit-vis-private")?.addEventListener("click", () => {
    if (!state.editDatasetState) return;
    state.editDatasetState.targetPublic = false;
    syncEditDatasetModalUi();
  });
  $("edit-vis-public")?.addEventListener("click", () => {
    if (!state.editDatasetState) return;
    state.editDatasetState.targetPublic = true;
    syncEditDatasetModalUi();
  });

  $("btn-trigger-scan").addEventListener("click", triggerDirectoryScan);
  $("btn-trigger-stac-sync").addEventListener("click", triggerStacSync);
  $("btn-refresh-jobs").addEventListener("click", () => refreshIngestDashboard());
  $("btn-watch-toggle")?.addEventListener("click", handleToggleAutoWatch);
  $("btn-watch-config")?.addEventListener("click", () => openPipelineConfigModal("watch"));
  $("btn-watch-run-now")?.addEventListener("click", handleRunAutoWatchNow);
  $("form-pipeline-config")?.addEventListener("submit", handleSavePipelineConfig);
  document.querySelectorAll("[data-pipeline-cfg-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      switchPipelineConfigTab(btn.dataset.pipelineCfgTab || "watch");
    });
  });
  $("chk-gf-emit-visual-cog")?.addEventListener("change", (e) => {
    updateGfVisualCogUi(Boolean(e.target.checked));
  });
  $("sel-gf-target-crs")?.addEventListener("change", (e) => {
    const customInp = $("inp-gf-target-crs-custom");
    if (customInp) {
      const isCustom = e.target.value === "custom";
      customInp.disabled = !isAdminUser() || !isCustom;
      if (isCustom) customInp.focus();
    }
  });
  $("chk-watch-enabled")?.addEventListener("change", (e) => {
    const lbl = $("chk-watch-enabled-label");
    if (lbl) {
      lbl.textContent = e.target.checked ? "开启后台定时监听处理" : "暂停后台定时监听处理";
    }
  });
  $("sel-watch-post-action")?.addEventListener("change", (e) => {
    const procInp = $("inp-watch-processed-dir");
    if (procInp) {
      procInp.disabled = !isAdminUser() || e.target.value === "keep";
    }
  });
  $("inp-watch-dir")?.addEventListener("input", (e) => {
    const procInp = $("inp-watch-processed-dir");
    if (procInp) {
      const v = (e.target.value || "").trim().replace(/\/+$/, "");
      procInp.placeholder = v ? `默认: ${v}/processed` : "留空默认: <监听目录>/processed";
    }
  });
  $("btn-copy-worker-url")?.addEventListener("click", async () => {
    const val = $("inp-pipeline-worker-url")?.value?.trim();
    if (!val) return;
    try {
      await navigator.clipboard.writeText(val);
      showToast("已复制数据处理 Worker URL");
    } catch {
      $("inp-pipeline-worker-url")?.select();
      showToast("已选中 Worker URL，请按 Ctrl+C 复制");
    }
  });

  document.querySelectorAll(".day-range-btn[data-stats-days]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const days = Number(btn.dataset.statsDays) || 14;
      state.ingestStatsDays = days;
      document.querySelectorAll(".day-range-btn[data-stats-days]").forEach((b) => {
        b.classList.toggle("active", Number(b.dataset.statsDays) === days);
      });
      loadIngestStats();
    });
  });

  document.querySelectorAll(".ingest-subtab").forEach((btn) => {
    btn.addEventListener("click", () => {
      switchIngestSubtab(btn.dataset.ingestSubtab || "queue");
    });
  });

  document.querySelectorAll(".job-filter-pill").forEach((pill) => {
    pill.addEventListener("click", () => {
      setJobFilterAndReload(pill.dataset.jobFilter || "");
    });
  });

  document.querySelectorAll(".ingest-kpi-card").forEach((card) => {
    card.addEventListener("click", () => {
      const targetFilter = card.dataset.jobFilter || "";
      const next = state.ingestJobFilter === targetFilter ? "" : targetFilter;
      setJobFilterAndReload(next);
    });
  });

  $("rev-crs-preset")?.addEventListener("change", (e) => {
    $("rev-crs").value = e.target.value;
  });
  $("btn-rev-use-view")?.addEventListener("click", fillReviewBboxFromCurrentEarthView);
  $("btn-rev-use-search-bbox")?.addEventListener("click", fillReviewBboxFromSearchInput);
  $("form-review-job")?.addEventListener("submit", handleReviewJobApproveSubmit);
  $("btn-review-reject")?.addEventListener("click", () => {
    if (state.reviewTargetJob) {
      quickRejectReviewJob(state.reviewTargetJob.job_id);
    }
  });

  $("btn-open-dataset-picker")?.addEventListener("click", openDatasetPickerModal);
  $("btn-ds-create-new")?.addEventListener("click", () => {
    closeModal("modal-dataset-picker");
    openStandaloneCreateDatasetModal();
  });
  $("btn-close-dataset-sidebar")?.addEventListener("click", exitDatasetMosaic);
  $("modal-dataset-picker")?.addEventListener("click", (e) => {
    if (e.target === $("modal-dataset-picker")) {
      closeModal("modal-dataset-picker");
    }
  });
  document.querySelectorAll(".ds-scope-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const nextScope = btn.dataset.dsScope === "mine" ? "mine" : "all";
      if (state.datasetsScope === nextScope) return;
      state.datasetsScope = nextScope;
      document.querySelectorAll(".ds-scope-btn").forEach((b) => {
        b.classList.toggle("active", b.dataset.dsScope === nextScope);
      });
      loadModelDatasets({ preservePage: false });
    });
  });
  const dsQueryInp = $("ds-index-query");
  const dsQueryClear = $("btn-ds-query-clear");
  if (dsQueryInp) {
    dsQueryInp.addEventListener("input", () => {
      state.datasetsQuery = dsQueryInp.value;
      state.datasetsPage = 1;
      dsQueryClear?.classList.toggle("hidden", !dsQueryInp.value.trim());
      renderDatasetsListAndPagination();
    });
  }
  dsQueryClear?.addEventListener("click", () => {
    if (dsQueryInp) dsQueryInp.value = "";
    state.datasetsQuery = "";
    state.datasetsPage = 1;
    dsQueryClear.classList.add("hidden");
    renderDatasetsListAndPagination();
    dsQueryInp?.focus();
  });
  $("btn-refresh-dict").addEventListener("click", loadDictionary);
  document.querySelectorAll(".dict-subtab").forEach((btn) => {
    btn.addEventListener("click", () => switchDictSubtab(btn.dataset.dictSubtab));
  });
  $("sat-query")?.addEventListener("input", (e) => {
    state.satQuery = e.target.value;
    renderSatelliteList();
  });
  $("btn-close-orbit")?.addEventListener("click", () => {
    stopOrbitTracking();
    syncEarthVectorScene();
  });
  $("form-tle-import")?.addEventListener("submit", handleTleImportSubmit);
  $("chk-dict-global-online")?.addEventListener("change", async (e) => {
    await toggleGlobalOnlineSearch(Boolean(e.target.checked));
  });
  $("btn-open-add-source")?.addEventListener("click", () => openPublicSourceModal(null));
  $("form-public-source")?.addEventListener("submit", async (e) => {
    e.preventDefault();
    const collections = $("pub-src-collections")
      .value.split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    const btn = $("btn-save-pub-src");
    if (btn) btn.disabled = true;
    try {
      await savePublicSourceEntry(
        {
          id: $("pub-src-id").value.trim() || null,
          name: $("pub-src-name").value.trim(),
          vendor_code: $("pub-src-vendor").value.trim(),
          search_url: $("pub-src-url").value.trim(),
          collections,
          enabled: Boolean($("pub-src-enabled").checked),
        },
        { closeDialog: true }
      );
    } finally {
      if (btn) btn.disabled = false;
    }
  });

  $("chk-layer-mvt").addEventListener("change", () => syncEarthVectorScene());
  $("chk-layer-quicklook").addEventListener("change", () => applyActiveRasterLayers());
  $("chk-layer-cog").addEventListener("change", () => applyActiveRasterLayers());
  $("btn-layer-boundaries")?.addEventListener("click", () => {
    setHudIconTogglePressed("btn-layer-boundaries", !isHudIconTogglePressed("btn-layer-boundaries"));
    syncEarthBaseLayers();
  });
  $("btn-layer-graticule")?.addEventListener("click", () => {
    setHudIconTogglePressed("btn-layer-graticule", !isHudIconTogglePressed("btn-layer-graticule"));
    syncEarthBaseLayers();
  });
  initOverlaySwipeDragController();
  $("btn-layer-swipe")?.addEventListener("click", () => {
    toggleOverlaySwipeAxis("x");
  });
  $("btn-layer-swipe-y")?.addEventListener("click", () => {
    toggleOverlaySwipeAxis("y");
  });
  $("btn-swipe-swap")?.addEventListener("pointerdown", (e) => {
    e.stopPropagation();
  });
  $("btn-swipe-swap")?.addEventListener("click", (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (state.overlaySwipeAxis === "y") {
      state.overlaySwipeFlippedY = !state.overlaySwipeFlippedY;
    } else {
      state.overlaySwipeFlippedX = !state.overlaySwipeFlippedX;
    }
    syncOverlaySwipeState();
  });

  $("sel-band-preset").addEventListener("change", (e) => {
    const isCustom = e.target.value === "custom";
    $("inp-custom-bands").classList.toggle("hidden", !isCustom);
    if (!isCustom) applyActiveRasterLayers();
  });
  $("inp-custom-bands").addEventListener("change", () => applyActiveRasterLayers());
  $("sel-stretch-preset").addEventListener("change", () => applyActiveRasterLayers());

  $("btn-basemap-cfg").addEventListener("click", (e) => {
    e.stopPropagation();
    const pop = $("basemap-popover");
    const willShow = pop.classList.contains("hidden");
    pop.classList.toggle("hidden", !willShow);
    if (willShow) {
      updateCustomBasemapPopoverUi();
    }
  });

  const applyCustomBasemapFromInputs = () => {
    const rawUrl = ($("inp-custom-basemap-url")?.value || "").trim();
    const rawName = ($("inp-custom-basemap-name")?.value || "").trim() || "自定义地图";
    const maxLevel = Math.min(
      22,
      Math.max(2, Number($("inp-custom-basemap-maxz")?.value) || 19)
    );
    if (!rawUrl) {
      updateCustomBasemapPopoverUi("请先填写瓦片 URL 模板", { syncInputs: false });
      $("inp-custom-basemap-url")?.focus();
      return;
    }
    if (
      !(
        rawUrl.startsWith("https://") ||
        rawUrl.startsWith("http://") ||
        rawUrl.startsWith("/")
      )
    ) {
      updateCustomBasemapPopoverUi("URL 需以 https://、http:// 或 / 开头", {
        syncInputs: false,
      });
      $("inp-custom-basemap-url")?.focus();
      return;
    }
    state.earthCustomBasemap = { url: rawUrl, name: rawName, maxLevel };
    state.earthBasemapSource = 2;
    localStorage.setItem(
      EARTH_CUSTOM_BASEMAP_STORAGE_KEY,
      JSON.stringify(state.earthCustomBasemap)
    );
    localStorage.setItem(EARTH_SOURCE_STORAGE_KEY, "2");
    syncEarthBaseLayers();
    $("basemap-popover").classList.add("hidden");
    showToast(`已应用自定义底图：${rawName}`);
  };

  $("btn-apply-custom-basemap")?.addEventListener("click", applyCustomBasemapFromInputs);
  $("btn-close-basemap-popover")?.addEventListener("click", () => {
    $("basemap-popover")?.classList.add("hidden");
  });
  $("inp-custom-basemap-url")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      applyCustomBasemapFromInputs();
    }
  });

  document.querySelectorAll(".link-preset-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      if ($("inp-custom-basemap-name")) {
        $("inp-custom-basemap-name").value = btn.dataset.presetName || "自定义地图";
      }
      if ($("inp-custom-basemap-maxz")) {
        $("inp-custom-basemap-maxz").value = btn.dataset.presetMaxz || "19";
      }
      if ($("inp-custom-basemap-url")) {
        $("inp-custom-basemap-url").value = btn.dataset.presetUrl || "";
      }
      updateCustomBasemapPopoverUi("", { syncInputs: false });
    });
  });

  document.querySelectorAll(".earth-basemap-opt").forEach((btn) => {
    btn.addEventListener("click", () => {
      const src = Number(btn.dataset.earthSource);
      if (src === 2) {
        if (!state.earthCustomBasemap?.url) {
          updateCustomBasemapPopoverUi("请在下方填写并保存自定义瓦片 URL", {
            syncInputs: false,
          });
          $("inp-custom-basemap-url")?.focus();
          return;
        }
        state.earthBasemapSource = 2;
        localStorage.setItem(EARTH_SOURCE_STORAGE_KEY, "2");
        syncEarthBaseLayers();
        $("basemap-popover").classList.add("hidden");
        showToast(`已切换至自定义底图：${state.earthCustomBasemap.name || "自定义地图"}`);
        return;
      }
      const nextSrc = src === 1 ? 1 : 0;
      state.earthBasemapSource = nextSrc;
      localStorage.setItem(EARTH_SOURCE_STORAGE_KEY, String(nextSrc));
      syncEarthBaseLayers();
      $("basemap-popover").classList.add("hidden");
      showToast(
        nextSrc === 0 ? "已切换至苍灵全球卫星影像" : "已切换至 OpenStreetMap 街道底图"
      );
    });
  });

  $("btn-close-inspector").addEventListener("click", () => {
    if (restoreActiveDatasetInspector()) {
      return;
    }
    $("inspector-card").classList.add("hidden");
  });
  document.querySelectorAll("[data-ds-insp-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      switchDatasetInspectorTab(btn.dataset.dsInspTab);
    });
  });
  $("btn-ds-scenes-add-toggle")?.addEventListener("click", toggleDatasetLocalScenesAddPanel);
  $("btn-ds-auto-sort")?.addEventListener("click", async () => {
    await persistDatasetScenesOrder({ autoSort: true });
  });
  $("btn-ds-add-local-sort")?.addEventListener("click", () => {
    const cur = state.dsAddLocalSort || "date_desc";
    state.dsAddLocalSort =
      cur === "date_desc" ? "date_asc" : cur === "date_asc" ? "area_desc" : "date_desc";
    renderDatasetLocalCandidatesList();
  });
  $("btn-ds-add-local-refresh")?.addEventListener("click", () => {
    searchLocalScenesForActiveDataset();
  });
  $("btn-ds-add-local-batch")?.addEventListener("click", async () => {
    const ids = Array.from(state.dsAddLocalCheckedIds);
    if (!ids.length) return;
    await addLocalScenesToActiveDataset(ids);
  });
  $("ds-add-local-query")?.addEventListener("input", (e) => {
    state.dsAddLocalQuery = e.target.value;
    renderDatasetLocalCandidatesList();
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

  $("ingest-live-pipeline")?.addEventListener("click", (e) => {
    const actionEl = e.target.closest?.("[data-pipe-action]");
    if (!actionEl) return;
    e.stopPropagation();
    const act = actionEl.getAttribute("data-pipe-action");
    if (act === "watch-config") {
      $("btn-watch-config")?.click();
    } else if (act === "filter-review") {
      setJobFilterAndReload("NEEDS_REVIEW");
    } else if (act === "filter-queue") {
      setJobFilterAndReload("");
    } else if (act === "open-search") {
      document.querySelector('.tab[data-tab="search"]')?.click();
    }
  });
}

// ---------------- 启动入口 ----------------

initMap();
bindEvents();
consumeOidcCallbackQueryNotice();
renderLiveIngestPipelineTopology(null);
refreshHealthAndAuth();
loadDictionary();
syncIngestPollingMode();
runSearch({ isInitialLoad: true });
