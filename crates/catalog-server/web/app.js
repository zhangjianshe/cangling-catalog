const EARTH_SOURCE_STORAGE_KEY = "cangling_catalog_earth_source_v1";
const EARTH_CUSTOM_BASEMAP_STORAGE_KEY = "cangling_catalog_earth_custom_basemap_v1";
const EARTH_TIANDITU_TK_STORAGE_KEY = "cangling_catalog_tianditu_tk_v1";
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
  stacSyncRegion: null,
  drawAoiReturnToStacSync: false,
  constellationNames: new Map(),
  activePullJobs: new Map(),
  pullTargetItem: null,
  jobsPollTimer: null,
  ingestPollIntervalMs: 0,
  manualScanInFlight: false,
  ingestStatsDays: 14,
  ingestJobFilter: "NORMALIZING",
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
  ingestSelectedIds: new Set(),
  dsModalSource: "search",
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
  hiddenMosaicSceneIds: new Set(),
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
  tiandituTk: "",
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
  // 数据集交互样本、多任务样本工程 (M:N) 与多版本解译成果状态
  workspaceCardMode: null, // "dataset" | "sample-project" | null
  spInspectorTab: "work", // "work" | "sources" | "members" | "info"
  spMembers: [],
  spMembersOwner: "admin",
  spCanManageMembers: false,
  spMyGridPermission: null,
  sampleProjectsAll: [],
  sampleProjectsQuery: "",
  sampleProjectsTaskFilter: "all",
  sampleProjectsPage: 1,
  sampleProjectsPageSize: 8,
  dsSampleProjects: [],
  activeSampleProject: null,
  activeSampleSourceId: null,
  pendingSampleProjectId: null,
  dsDetectionDifficult: false,
  dsClsMultiLabel: false,
  cdBlinkShowT1Only: false,
  cdAutoEnabledSwipe: false,
  cdMosaicInfoCache: new Map(), // dataset_code -> { bbox, minGsd, name }
  cdStyleTarget: "both", // "both" | "t2" | "t1"
  cdStyleT1: { bandPreset: "", customBands: "", stretch: "" },
  cdStyleT2: { bandPreset: "", customBands: "", stretch: "" },
  cdAutoAppliedS2: false,
  spPickGridSize: "",
  spPickGridScopeKey: "",
  datasetPickerSelectMode: null,
  spModalState: null,
  dsLabelClasses: [],
  dsActiveClassId: 1,
  dsActiveSplit: "train",
  dsSamples: [],
  dsSelectedSampleId: null,
  dsSelectedSampleIds: [], // Shift+点击多选有序 ID 列表（最后一个为末选切割对象 cutter）
  dsSampleTool: "none", // "none" | "box-select" | "polygon" | "rot-rect" | "obb-rect" | "rect" | "road-line" | "lasso" | "magic-wand" | "cls-paint" | "cls-box" | "cls-erase" | "modify" | "split" | "erase" | "clone" | "pick-grid"
  dsSampleDraftCoords: [],
  dsSampleDraftHover: null,
  dsRoadWidthM: 6.0,
  dsMagicWandTolerance: 22,
  dsMagicWandPreviewGeom: null,
  dsMagicWandRasterCache: null,
  dsSnapEnabled: true,
  dsAvoidOverlap: false,
  dsSnapHit: null, // { lon, lat, kind: "vertex" | "edge" }
  dsSampleUndoStack: [], // 最多保留 30 步样本几何操作历史供 Ctrl+Z 回退
  dsGridSpec: null,
  dsGridSummary: null,
  dsGridCells: [],
  dsGridAssignableUsers: [],
  dsGridCanManageAll: false,
  dsGridFilter: "all", // "all" | "mine" | "pending" | "done"
  dsGridViewMode: "list", // "list" | "grid"
  dsFocusedGridCellId: null,
  dsSourceTotalSampleCount: 0,
  dsLoadingCellSamples: false,
  dsCellFetchSeq: 0,
  dsAiExtracting: false,
  aiExtractPrefs: {
    model: "auto",
    sensitivity: 0.5,
    replaceExisting: false,
  },
  dsAssets: [],
  dsVisibleAssetIds: new Set(),
  dsLoadedVectorAssets: new Map(), // asset_id -> FeatureCollection
  dsPickedInferFeature: null, // { assetId, assetTitle, modelName, featureIndex, className, color, confidence, areaM2 }
};

function isAdminUser() {
  return Boolean(state.authenticated && state.role === "admin");
}

// 数据集 2 位 0/1 权限位字符串（"10" 只读 / "01" 影像编辑）：
// 每一位依次对应：[0]只读、[1]影像编辑（样本相关权限已解耦至独立样本工程作业人员）
const DATASET_PERM_POINTS = [
  { idx: 0, key: "read", label: "只读", tip: "第 1 位：只读浏览（10），可查看镶嵌瓦片、影像清单、Manifest 与解译成果图层" },
  { idx: 1, key: "imagery_edit", label: "影像编辑", tip: "第 2 位：编辑数据集信息/区划、增删影像、调整镶嵌顺序、锁定版本及管理解译成果（01）" },
];

function parseDatasetPermString(raw) {
  const s = String(raw || "10").trim().toLowerCase();
  if (s === "owner") {
    return {
      isOwner: true,
      read: false,
      imagery_edit: true,
    };
  }
  if (s === "write" || s === "all" || s === "imagery_edit") {
    return {
      isOwner: false,
      read: false,
      imagery_edit: true,
    };
  }
  if (/^[01]{2}$/.test(s) || /^[01]{5}$/.test(s)) {
    const b1 = s[1] === "1";
    return {
      isOwner: false,
      read: !b1,
      imagery_edit: b1,
    };
  }
  if (s === "read" || s === "") {
    return {
      isOwner: false,
      read: true,
      imagery_edit: false,
    };
  }
  const tokens = new Set(
    s
      .split(",")
      .map((p) => p.trim())
      .filter(Boolean)
  );
  const b1 = tokens.has("imagery_edit") || tokens.has("write") || tokens.has("all");
  return {
    isOwner: false,
    read: !b1,
    imagery_edit: b1,
  };
}

function serializeDatasetPermSet(pset) {
  return pset && pset.imagery_edit ? "01" : "10";
}

function toggleDatasetPermPoint(currentRaw, clickedKey) {
  if (clickedKey === "read") {
    return "10";
  }
  const pset = parseDatasetPermString(currentRaw);
  if (clickedKey === "imagery_edit") {
    pset.imagery_edit = !pset.imagery_edit;
  }
  pset.read = !pset.imagery_edit;
  return serializeDatasetPermSet(pset);
}

function formatDatasetPermSummary(raw) {
  const pset = parseDatasetPermString(raw);
  if (pset.isOwner) return "所有者";
  return pset.imagery_edit ? "影像编辑" : "只读";
}

function renderDatasetPermPillsHtml(raw, { interactive = true, dataAttrs = "" } = {}) {
  const pset = parseDatasetPermString(raw);
  const hasExtra = Boolean(pset.imagery_edit);
  return DATASET_PERM_POINTS.map((pt) => {
    const on = pt.key === "read" ? Boolean(pset.read || !hasExtra) : Boolean(pset[pt.key]);
    let cls = "ds-perm-pill";
    if (!interactive) cls += " is-static";
    if (pt.key === "read") {
      if (on) cls += " is-readonly-only";
    } else if (on) {
      cls += " is-active";
    }
    const checkMark = on ? "✓ " : "";
    if (!interactive) {
      if (!on) return "";
      return `<span class="${cls}" title="${escapeHtml(pt.tip)}">${checkMark}${escapeHtml(
        pt.label
      )}</span>`;
    }
    return `<button type="button" class="${cls}" data-perm-point="${pt.key}" ${dataAttrs} title="${escapeHtml(
      pt.tip
    )}">${checkMark}${escapeHtml(pt.label)}</button>`;
  }).join("");
}

function mountInteractivePermPillInput(pillsContainerId, hiddenInputId, initialPerm = "10") {
  const box = $(pillsContainerId);
  const inp = $(hiddenInputId);
  if (!box || !inp) return;
  const normalized = serializeDatasetPermSet(parseDatasetPermString(initialPerm));
  inp.value = normalized;
  box.innerHTML =
    renderDatasetPermPillsHtml(normalized, { interactive: true }) +
    `<span class="ds-perm-code-hint" translate="no" title="2 位 0/1 权限码">${escapeHtml(
      normalized
    )}</span>`;
  box.querySelectorAll("[data-perm-point]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const nextPerm = toggleDatasetPermPoint(inp.value, btn.dataset.permPoint);
      mountInteractivePermPillInput(pillsContainerId, hiddenInputId, nextPerm);
    });
  });
}

// 样本工程作业人员 3 位 0/1 权限字符串（如 "100"、"110"、"111"）：
// 每一位依次对应：[0]编辑、[1]审核、[2]导出（被加入样本工程即自动具备工程只读浏览与挂载底图瓦片只读权限）
const SAMPLE_PROJECT_PERM_POINTS = [
  { idx: 0, key: "edit", label: "编辑", tip: "第 1 位：标绘/导入/修改样本图斑、点选加格、打卡完成本人责任格" },
  { idx: 1, key: "review", label: "审核", tip: "第 2 位：批量添加与分配责任格、质检审核通过/退回责任格、维护类别与跨人修图" },
  { idx: 2, key: "export", label: "导出", tip: "第 3 位：导出样本矢量 GeoJSON 与深度学习标准训练包 ZIP" },
];

function parseSampleProjectPermString(raw) {
  const s = String(raw ?? "100").trim().toLowerCase();
  if (s === "owner") {
    return { isOwner: true, edit: true, review: true, export: true };
  }
  if (s === "all" || s === "write") {
    return { isOwner: false, edit: true, review: true, export: true };
  }
  if (/^[01]{3}$/.test(s)) {
    return {
      isOwner: false,
      edit: s[0] === "1",
      review: s[1] === "1",
      export: s[2] === "1",
    };
  }
  if (/^[01]{5}$/.test(s)) {
    return {
      isOwner: false,
      edit: s[2] === "1",
      review: s[3] === "1",
      export: s[4] === "1",
    };
  }
  if (s === "read" || s === "none" || s === "") {
    return { isOwner: false, edit: false, review: false, export: false };
  }
  const tokens = new Set(
    s
      .split(",")
      .map((p) => p.trim())
      .filter(Boolean)
  );
  return {
    isOwner: false,
    edit: tokens.has("edit") || tokens.has("sample_edit"),
    review: tokens.has("review") || tokens.has("sample_review"),
    export: tokens.has("export") || tokens.has("sample_export"),
  };
}

function serializeSampleProjectPermSet(pset) {
  const b0 = pset.edit ? "1" : "0";
  const b1 = pset.review ? "1" : "0";
  const b2 = pset.export ? "1" : "0";
  return `${b0}${b1}${b2}`;
}

function toggleSampleProjectPermPoint(currentRaw, clickedKey) {
  const pset = parseSampleProjectPermString(currentRaw);
  if (Object.prototype.hasOwnProperty.call(pset, clickedKey)) {
    pset[clickedKey] = !pset[clickedKey];
  }
  return serializeSampleProjectPermSet(pset);
}

function formatSampleProjectPermSummary(raw) {
  const pset = parseSampleProjectPermString(raw);
  if (pset.isOwner) return "创建人 · 全部权限";
  const labels = SAMPLE_PROJECT_PERM_POINTS.filter((p) => pset[p.key]).map((p) => p.label);
  if (labels.length === 0) return "仅浏览";
  if (labels.length === 3) return "编辑 · 审核 · 导出";
  return labels.join(" · ");
}

function renderSampleProjectPermPillsHtml(raw, { interactive = true, dataAttrs = "" } = {}) {
  const pset = parseSampleProjectPermString(raw);
  const anyOn = pset.edit || pset.review || pset.export;
  if (!interactive && !anyOn) {
    return `<span class="ds-perm-pill is-static is-readonly-only" title="仅浏览样本工程与底图">仅浏览</span>`;
  }
  return SAMPLE_PROJECT_PERM_POINTS.map((pt) => {
    const on = Boolean(pset[pt.key]);
    let cls = "ds-perm-pill";
    if (!interactive) cls += " is-static";
    if (on) cls += " is-active";
    const checkMark = on ? "✓ " : "";
    if (!interactive) {
      if (!on) return "";
      return `<span class="${cls}" title="${escapeHtml(pt.tip)}">${checkMark}${escapeHtml(
        pt.label
      )}</span>`;
    }
    return `<button type="button" class="${cls}" data-sp-perm-point="${pt.key}" ${dataAttrs} title="${escapeHtml(
      pt.tip
    )}">${checkMark}${escapeHtml(pt.label)}</button>`;
  }).join("");
}

function mountInteractiveSampleProjectPermPillInput(
  pillsContainerId,
  hiddenInputId,
  initialPerm = "100"
) {
  const box = $(pillsContainerId);
  const inp = $(hiddenInputId);
  if (!box || !inp) return;
  const normalized = serializeSampleProjectPermSet(parseSampleProjectPermString(initialPerm));
  inp.value = normalized;
  box.innerHTML =
    renderSampleProjectPermPillsHtml(normalized, { interactive: true }) +
    `<span class="ds-perm-code-hint" translate="no" title="3 位 0/1 权限码（编辑/审核/导出）">${escapeHtml(
      normalized
    )}</span>`;
  box.querySelectorAll("[data-sp-perm-point]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const nextPerm = toggleSampleProjectPermPoint(inp.value, btn.dataset.spPermPoint);
      mountInteractiveSampleProjectPermPillInput(pillsContainerId, hiddenInputId, nextPerm);
    });
  });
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
  const el = $(id);
  if (el) {
    el.classList.add("hidden");
  }
  if (id === "modal-system-params") {
    closeZhDateTimePicker();
    closeStacRegionSuggestPopover();
  }
  if (id === "modal-dataset-picker") {
    const mode = state.datasetPickerSelectMode;
    state.datasetPickerSelectMode = null;
    if (el) el.style.zIndex = "48";
    if ($("modal-dataset-picker-title")) {
      $("modal-dataset-picker-title").textContent = "打开数据集";
    }
    if (mode && !mode.picked && typeof mode.onCancel === "function") {
      mode.onCancel();
    }
  }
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
  cloud_mask: "软羽化云与云影掩膜",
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
  NORMALIZING: "正在流水线处理",
  VERIFYING: "正在接收校验",
  PROCESSING: "正在流水线处理",
  UPLOADING: "正在接收传输",
  PENDING: "排队待调度",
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
  const sk = String(sourceKind || "").toUpperCase();
  if (up === "UPLOADING" && sk === "REMOTE_PULL") {
    return "正在下载原图";
  }
  if (up === "UPLOADING" && sk === "KEEPER_UPLOAD") {
    return "正在接收上传";
  }
  if (up === "FAILED" && sk === "REMOTE_PULL") {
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
  let dbDesc = "未连接数据库";
  if (dbOk) {
    const engineParts = [];
    if (h.postgres_version) {
      engineParts.push(`PostgreSQL ${h.postgres_version}`);
    }
    if (h.postgis_version) {
      engineParts.push(`PostGIS ${h.postgis_version}`);
    }
    const engineLabel = engineParts.join(" · ");
    if (h.database_name && engineLabel) {
      dbDesc = `${h.database_name} (${engineLabel})`;
    } else if (h.database_name) {
      dbDesc = h.database_name;
    } else if (engineLabel) {
      dbDesc = engineLabel;
    } else {
      dbDesc = "连接正常";
    }
  }
  const tileDesc = h.remote_tile_cache ? "实时出图 + 切片缓存服务" : "本地实时出图";
  const storageDesc =
    h.storage_backend === "S3_INTERNAL"
      ? `S3 对象存储 (${h.s3_bucket || "cangling-imagery"})`
      : "本地文件目录";
  const adminRegionDesc = h.admin_regions_available
    ? h.admin_regions_source === "postgis"
      ? "PostGIS 同库空间加速"
      : h.admin_regions_source === "cangling-map+local-sqlite"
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
    const statusText = onlineEnabled
      ? `允许联网查询 (${Number(h.online_search_active_sources) || 0} 源)`
      : "已全局禁止";
    const cfgBtn = isAdminUser()
      ? `<button type="button" id="btn-open-online-settings" class="btn btn-xs">去配置</button>`
      : "";
    onlineHtml = `<span class="meta-inline-action"><b class="${onlineEnabled ? "ok" : "bad"}">${escapeHtml(statusText)}</b>${cfgBtn}</span>`;
  }
  const roleDesc = state.authenticated
    ? `${state.displayName ? `${state.displayName} (${state.username})` : state.username} · ${
        isAdminUser() ? "管理员已登录" : "普通用户已登录"
      }`
    : "访客只读";

  metaEl.innerHTML =
    `<div class="meta-row"><span>服务版本</span><b>数据资产 v${escapeHtml(h.version)}</b></div>` +
    `<div class="meta-row"><span>空间数据库</span><b class="${dbOk ? "ok" : "bad"}">${escapeHtml(dbDesc)}</b></div>` +
    `<div class="meta-row"><span>存储引擎</span><b>${escapeHtml(storageDesc)}</b></div>` +
    `<div class="meta-row"><span>行政区划库</span><b>${escapeHtml(adminRegionDesc)}</b></div>` +
    `<div class="meta-row"><span>全局联网查询</span>${onlineHtml}</div>` +
    `<div class="meta-row"><span>地图出图</span><b>${escapeHtml(tileDesc)}</b></div>` +
    `<div class="meta-row"><span>当前身份</span><b>${escapeHtml(roleDesc)}</b></div>` +
    `<div class="meta-row"><span>元数据接口</span><b>${escapeHtml(origin)}/stac/v1</b></div>` +
    `<div class="meta-row"><span>智能体接口</span><span class="meta-inline-action"><b>${escapeHtml(origin)}/mcp</b>${
      isAdminUser()
        ? `<button type="button" id="btn-open-api-docs" class="btn btn-xs">接口文档</button>`
        : ""
    }</span></div>`;

  const openApiDocsBtn = $("btn-open-api-docs");
  if (openApiDocsBtn) {
    openApiDocsBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      setMetaPanelOpen(false);
      setUserMenuOpen(false);
      openSystemParamsModal("api-docs");
    });
  }

  const openOnlineCfgBtn = $("btn-open-online-settings");
  if (openOnlineCfgBtn) {
    openOnlineCfgBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      setMetaPanelOpen(false);
      setUserMenuOpen(false);
      openSystemParamsModal("catalog-sync");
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
  if (geom.type === "GeometryCollection" && Array.isArray(geom.geometries)) {
    return geom.geometries.some((sub) => pointInGeojsonGeometry(lon, lat, sub));
  }
  return false;
}

/**
 * 将任意 GeoJSON 几何（包含 PostGIS 或外部文件可能带入的 GeometryCollection）归一化为
 * cangling-desktop WebAssembly 地球矢量引擎原生支持的 6 种原子几何类型，避免整批 vector_scene 被拒收。
 */
function sanitizeEarthRenderableGeometry(geom) {
  if (!geom || typeof geom !== "object" || typeof geom.type !== "string") return null;
  const t = geom.type;
  if (
    (t === "Point" ||
      t === "MultiPoint" ||
      t === "LineString" ||
      t === "MultiLineString" ||
      t === "Polygon" ||
      t === "MultiPolygon") &&
    Array.isArray(geom.coordinates) &&
    geom.coordinates.length > 0
  ) {
    return geom;
  }
  if (t === "GeometryCollection" && Array.isArray(geom.geometries)) {
    const polys = [];
    const lines = [];
    const points = [];
    const collect = (node) => {
      if (!node || typeof node !== "object") return;
      if (node.type === "Polygon" && Array.isArray(node.coordinates) && node.coordinates.length > 0) {
        polys.push(node.coordinates);
      } else if (node.type === "MultiPolygon" && Array.isArray(node.coordinates)) {
        for (const p of node.coordinates) {
          if (Array.isArray(p) && p.length > 0) polys.push(p);
        }
      } else if (node.type === "LineString" && Array.isArray(node.coordinates) && node.coordinates.length > 1) {
        lines.push(node.coordinates);
      } else if (node.type === "MultiLineString" && Array.isArray(node.coordinates)) {
        for (const l of node.coordinates) {
          if (Array.isArray(l) && l.length > 1) lines.push(l);
        }
      } else if (node.type === "Point" && Array.isArray(node.coordinates) && node.coordinates.length >= 2) {
        points.push(node.coordinates);
      } else if (node.type === "GeometryCollection" && Array.isArray(node.geometries)) {
        for (const sub of node.geometries) collect(sub);
      }
    };
    collect(geom);
    if (polys.length === 1) return { type: "Polygon", coordinates: polys[0] };
    if (polys.length > 1) return { type: "MultiPolygon", coordinates: polys };
    if (lines.length === 1) return { type: "LineString", coordinates: lines[0] };
    if (lines.length > 1) return { type: "MultiLineString", coordinates: lines };
    if (points.length === 1) return { type: "Point", coordinates: points[0] };
    if (points.length > 1) return { type: "MultiPoint", coordinates: points };
  }
  return null;
}

function normalizeSampleRecordClient(sample) {
  if (!sample || typeof sample !== "object") return sample;
  if (sample.geometry && sample.geometry.type === "GeometryCollection") {
    const cleanGeom = sanitizeEarthRenderableGeometry(sample.geometry);
    if (cleanGeom) {
      return { ...sample, geometry: cleanGeom };
    }
  }
  return sample;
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
  const radiusLat = Math.min(2.2, Math.max(0.00004, (camHeight * 0.014) / 111_320));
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
  const radiusFactor = tilt > 15 ? 5.6 : 3.4;
  const radiusM = Math.max(2600, cam.height * radiusFactor);
  const dLat = radiusM / 111_320;
  const cosLat = Math.max(0.15, Math.cos((camLat * Math.PI) / 180));
  // 宽屏显示器水平视场角显著大于垂直视场角，横向额外乘 1.65 余量防止左侧卡片旁几何边框被视口框提前截断
  const dLon = (dLat / cosLat) * 1.65;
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
    const isSampleWorkMode = state.workspaceCardMode === "sample-project";
    const mosaicLocalFeats = [];
    const mosaicRemoteFeats = [];
    for (const sc of state.activeMosaicScenes) {
      if (
        !sc ||
        state.hiddenMosaicSceneIds.has(String(sc.id || "")) ||
        (!isSampleWorkMode && sc.id === state.activeItemId && state.activeItemFootprintFc)
      ) {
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
        properties: isSampleWorkMode
          ? { stacId: sc.stac_id, mosaicScene: true }
          : { itemId: sc.id, stacId: sc.stac_id, mosaicScene: true },
        geometry: geom,
      };
      if (sc.has_local_cog) mosaicLocalFeats.push(feat);
      else mosaicRemoteFeats.push(feat);
    }
    const sampleGrayStroke = isLight ? "#6e7781" : "#8b949e";
    if (mosaicRemoteFeats.length > 0) {
      layers.push({
        path: "dataset-mosaic-remote",
        visible: true,
        style: {
          strokeColor: isSampleWorkMode ? sampleGrayStroke : "#4493f8",
          strokeOpacity: isSampleWorkMode ? 0.52 : 0.55,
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
          strokeColor: isSampleWorkMode ? sampleGrayStroke : "#f0b429",
          strokeOpacity: isSampleWorkMode ? 0.68 : 1.0,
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
  layers.push(...buildDatasetInferenceAndSampleVectorLayers(clipBox));
  layers.push(...buildProbeAndTransectVectorLayers());

  try {
    earth.setVectorScene(layers);
  } catch (err) {
    console.warn("[syncEarthVectorScene]", err);
  }
}

function loadSavedCustomBasemap() {
  try {
    const savedTk = localStorage.getItem(EARTH_TIANDITU_TK_STORAGE_KEY);
    if (typeof savedTk === "string" && savedTk.trim()) {
      state.tiandituTk = savedTk.trim();
    }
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
      if (!state.tiandituTk && url.includes("tianditu.gov.cn")) {
        const m = /[?&]tk=([a-zA-Z0-9_-]{16,64})/.exec(url);
        if (m) state.tiandituTk = m[1];
      }
    }
  } catch {
    // ignore malformed localStorage
  }
}

function isTiandituBasemapUrl(url) {
  const s = String(url || "").trim();
  return s.includes("tianditu.gov.cn") || s.includes("{tk}");
}

function expandCustomBasemapUrlForEarth(rawUrl) {
  let url = String(rawUrl || "").trim();
  if (!url) return "";
  if (url.includes("{tk}")) {
    const tk = (state.tiandituTk || $("inp-tianditu-tk")?.value || "").trim();
    url = url.replace(/\{tk\}/g, encodeURIComponent(tk));
  }
  // Microsoft Bing VirtualEarth uses `{q}` / `{quadkey}`; bridge `{z}/{x}/{y}` so WASM expands tile coords
  // and `data-worker.js` converts `_qz/_qx/_qy` into the exact QuadKey before fetching.
  if (
    /(\{q\}|\{quadkey\})/i.test(url) &&
    !url.includes("{z}") &&
    !url.includes("{Z}") &&
    !url.includes("_qz=")
  ) {
    url += `${url.includes("?") ? "&" : "?"}_qz={z}&_qx={x}&_qy={y}`;
  }
  return url;
}

function normalizeBasemapComparisonUrl(url) {
  return String(url || "")
    .trim()
    .replace(/([?&]tk=)[^&]*/i, "$1{tk}")
    .replace(/[?&]_qz=\{z\}&_qx=\{x\}&_qy=\{y\}/, "");
}

function updateCustomBasemapPopoverUi(errorMsg = "", { syncInputs = true } = {}) {
  const nameInp = $("inp-custom-basemap-name");
  const maxzInp = $("inp-custom-basemap-maxz");
  const urlInp = $("inp-custom-basemap-url");
  const tkWrap = $("wrap-tianditu-tk");
  const tkInp = $("inp-tianditu-tk");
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
    if (tkInp && document.activeElement !== tkInp) {
      tkInp.value = state.tiandituTk || "";
    }
  }

  const curDraftUrl = (urlInp ? urlInp.value : custom.url) || "";
  if (tkWrap) {
    tkWrap.classList.toggle("hidden", !isTiandituBasemapUrl(curDraftUrl) && !isTiandituBasemapUrl(custom.url));
  }

  const normActiveUrl =
    state.earthBasemapSource === 2 ? normalizeBasemapComparisonUrl(custom.url) : "";
  document.querySelectorAll(".link-preset-btn").forEach((btn) => {
    const pUrl = normalizeBasemapComparisonUrl(btn.dataset.presetUrl || "");
    btn.classList.toggle("is-active", Boolean(normActiveUrl && pUrl === normActiveUrl));
  });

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
          : "地球底图 · ImageBot 全球卫星影像";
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
  const spCardEl = $("sample-project-inspector-card");
  const dsCardEl = $("dataset-inspector-card");
  const leftCardEl =
    spCardEl && !spCardEl.classList.contains("hidden")
      ? spCardEl
      : dsCardEl && !dsCardEl.classList.contains("hidden")
        ? dsCardEl
        : null;
  const areaWidth = areaEl ? areaEl.clientWidth : 0;
  if (areaWidth > 640 && leftCardEl) {
    const cardRight = leftCardEl.offsetLeft + leftCardEl.offsetWidth;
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

function normalizeSampleTaskTypeClient(raw) {
  const s = String(raw || "").trim().toLowerCase();
  if (s === "detection" || s === "obb" || s === "hbb" || s.includes("检测")) {
    return "detection";
  }
  if (s === "change_detection" || s === "change-detection" || s === "cd" || s.includes("变化")) {
    return "change_detection";
  }
  if (s === "classification" || s === "cls" || s.includes("分类")) {
    return "classification";
  }
  return "segmentation";
}

function getActiveSampleTaskType() {
  if (state.activeSampleProject?.task_type) {
    return normalizeSampleTaskTypeClient(state.activeSampleProject.task_type);
  }
  return normalizeSampleTaskTypeClient(state.activeMosaicInfo?.taskType || "segmentation");
}

function getActiveSampleProjectSource() {
  const proj = state.activeSampleProject;
  const sources = Array.isArray(proj?.sources) ? proj.sources : [];
  if (!sources.length) return null;
  if (state.activeSampleSourceId) {
    const byId = sources.find((s) => s.source_id === state.activeSampleSourceId);
    if (byId) return byId;
  }
  const curCode = state.activeMosaicDatasetCode;
  if (curCode) {
    const byT1 = sources.find((s) => s.dataset_code === curCode);
    if (byT1) return byT1;
    const byT2 = sources.find((s) => s.compare_dataset_code === curCode);
    if (byT2) return byT2;
  }
  return sources[0];
}

function getActiveChangeDetectionPair() {
  if (!state.activeMosaicDatasetCode) return null;
  if (state.workspaceCardMode !== "sample-project" || !state.activeSampleProject) return null;
  const spCard = $("sample-project-inspector-card");
  if (!spCard || spCard.classList.contains("hidden")) return null;
  if (getActiveSampleTaskType() !== "change_detection") return null;
  const src = getActiveSampleProjectSource();
  if (
    !src ||
    !src.dataset_code ||
    !src.compare_dataset_code ||
    src.dataset_code === src.compare_dataset_code
  ) {
    return null;
  }
  return {
    sourceId: src.source_id,
    t1Code: src.dataset_code,
    t1Name: src.dataset_name || src.dataset_code,
    t2Code: src.compare_dataset_code,
    t2Name: src.compare_dataset_name || src.compare_dataset_code,
  };
}

async function ensureCdDatasetMosaicBounds(dsCode) {
  if (!dsCode || state.cdMosaicInfoCache.has(dsCode)) return;
  state.cdMosaicInfoCache.set(dsCode, { loading: true, bbox: null, minGsd: null, name: dsCode });
  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(dsCode)}/mosaic-info`);
    if (!resp.ok) {
      state.cdMosaicInfoCache.delete(dsCode);
      return;
    }
    const info = await resp.json();
    const localScenes = (info.scenes || []).filter(
      (s) => s && s.has_local_cog && Array.isArray(s.bbox) && s.bbox.length === 4
    );
    const minGsd = localScenes.reduce((acc, sc) => {
      const g = Number(sc?.gsd);
      return Number.isFinite(g) && g > 0 ? Math.min(acc, g) : acc;
    }, Infinity);
    const bbox = unionSceneBounds(
      localScenes,
      Array.isArray(info.bbox) ? info.bbox : info.regionBbox || null
    );
    const hasSentinel2 = (info.scenes || []).some((sc) =>
      /^S2[ABC]?$/i.test(String(sc?.satellite_id || "").trim())
    );
    state.cdMosaicInfoCache.set(dsCode, {
      loading: false,
      bbox,
      minGsd: Number.isFinite(minGsd) ? minGsd : null,
      name: info.name || dsCode,
      hasSentinel2,
    });
    if (getActiveChangeDetectionPair()) {
      const curHud = readHudRasterStyleInputs();
      if (
        hasSentinel2 &&
        !curHud.stretch &&
        !state.cdStyleT1.stretch &&
        !state.cdStyleT2.stretch
      ) {
        const nextS2 = { ...curHud, stretch: "s2" };
        state.cdStyleT1 = { ...nextS2 };
        state.cdStyleT2 = { ...nextS2 };
        state.cdAutoAppliedS2 = true;
        writeHudRasterStyleInputs(nextS2);
        syncCdRasterTargetUi();
        syncEarthBaseLayers();
      }
      applyActiveRasterLayers();
    }
  } catch {
    state.cdMosaicInfoCache.delete(dsCode);
  }
}

function getCurrentBasemapShortLabel() {
  const cdPair = getActiveChangeDetectionPair();
  if (cdPair) {
    return `前期 T1 · ${cdPair.t1Name}`;
  }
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
  const cdPair = getActiveChangeDetectionPair();
  if (cdPair) {
    return state.cdBlinkShowT1Only
      ? `闪现仅看 T1 · ${cdPair.t1Name}`
      : `后期 T2 · ${cdPair.t2Name}`;
  }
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
    curtainEl.classList.toggle("is-near-bottom", Boolean(isAxisY && ratio > 0.85));
  }
  if (lineEl) {
    lineEl.style.setProperty("--swipe-pct", `${(ratio * 100).toFixed(2)}%`);
    if (isAxisY) {
      const centerX = computeExposedMapCenterRatioX();
      const safeCenterX = Math.min(0.76, Math.max(0.24, centerX));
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
  const firstLabel = isSwapped ? basemapLabel : overlayLabel;
  const secondLabel = isSwapped ? overlayLabel : basemapLabel;
  if (leftBadgeEl) {
    leftBadgeEl.textContent = isAxisY ? `▲ ${firstLabel}` : firstLabel;
    leftBadgeEl.style.opacity = !isAxisY && ratio < 0.08 ? "0" : "1";
  }
  if (rightBadgeEl) {
    rightBadgeEl.textContent = isAxisY ? `▼ ${secondLabel}` : secondLabel;
    rightBadgeEl.style.opacity = !isAxisY && ratio > 0.91 ? "0" : "1";
  }

  const earth = getEarth();
  if (earth && typeof earth.setOverlaySplit === "function") {
    earth.setOverlaySplit({ enabled, axis, ratio, flipped: isSwapped });
  }
  if (state.activeMosaicDatasetCode && state.dsVisibleAssetIds.size > 0) {
    syncEarthVectorScene();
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
  const cdPair = getActiveChangeDetectionPair();
  syncCdRasterTargetUi();
  if (cdPair) {
    const qs = getRasterStyleQueryForRole("cd_t1");
    const ampStyle = qs ? `&${qs.slice(1)}` : "";
    const decloudOn = $("chk-layer-decloud") ? $("chk-layer-decloud").checked : true;
    const decloudParam = decloudOn ? "&decloud=1" : "";
    const t1Url = `${window.location.origin}/tiles/dataset/${encodeURIComponent(
      cdPair.t1Code
    )}/{z}/{x}/{y}.webp?cd_role=t1${ampStyle}${decloudParam}`;
    try {
      earth.setLayers({
        boundaries,
        graticule,
        source: 2,
        customUrl: t1Url,
        customLabel: `前期 T1 · ${cdPair.t1Name}`,
        customMaxLevel: 20,
      });
    } catch (err) {
      console.warn("[syncEarthBaseLayers:cd_t1]", err);
    }
    if (state.overlaySwipeEnabled) {
      syncOverlaySwipeState();
    }
    return;
  }
  const custom = state.earthCustomBasemap || { url: "", name: "自定义地图", maxLevel: 19 };
  const effectiveSource =
    state.earthBasemapSource === 2 && !custom.url ? 0 : state.earthBasemapSource;
  const payload = {
    boundaries,
    graticule,
    source: effectiveSource,
  };
  if (custom.url) {
    payload.customUrl = expandCustomBasemapUrlForEarth(custom.url);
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
  if (state.workspaceCardMode === "sample-project" && state.activeSampleProject) {
    renderSampleProjectInspector();
  } else if (state.activeMosaicInfo) {
    renderDatasetMosaicInspector(state.activeMosaicInfo);
  } else {
    $("dataset-inspector-card")?.classList.remove("hidden");
    syncDatasetSampleFloatingDockVisibility();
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
  // 样本工程作业模式下，点击地图任何位置均不弹出单景影像详情面板
  if (state.workspaceCardMode === "sample-project") {
    if (state.activeItemId) {
      restoreActiveDatasetInspector();
    }
    return;
  }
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

  if (state.pixelProbeActive) {
    runMapPixelProbeAt(lon, lat, null);
    return;
  }
  if (state.transectActive) {
    handleMapTransectClickAt(lon, lat);
    return;
  }

  const showAnyScene =
    Boolean($("chk-layer-mvt")?.checked) ||
    Boolean($("chk-layer-quicklook")?.checked) ||
    Boolean($("chk-layer-cog")?.checked);

  if (state.activeMosaicDatasetCode) {
    if (
      tryPickDatasetSampleOrInferenceAtLonLat(lon, lat, {
        shiftKey: Boolean(pt.shiftKey),
      })
    ) {
      return;
    }
    // 样本工程作业模式下：点击样本与所有责任格外部时，优先取消当前选中样本；若无选中样本且点击在当前作业格缓冲框之外，则退出选格回到全局网格总览
    if (state.workspaceCardMode === "sample-project") {
      if (!pt.shiftKey) {
        if (state.dsSelectedSampleId || (state.dsSelectedSampleIds || []).length > 0) {
          setSelectedSampleIds([]);
          renderDatasetInspectorSamplesPane();
          syncEarthVectorScene();
        } else if (state.dsFocusedGridCellId) {
          const fc = getFocusedGridCell();
          const box =
            fc && Array.isArray(fc.patch_bbox) && fc.patch_bbox.length === 4
              ? fc.patch_bbox
              : fc?.core_bbox;
          const insidePatch =
            Array.isArray(box) &&
            box.length === 4 &&
            lon >= box[0] &&
            lon <= box[2] &&
            lat >= box[1] &&
            lat <= box[3];
          if (!insidePatch) {
            unfocusDatasetGridCell();
          }
        }
      }
      if (state.activeItemId) {
        restoreActiveDatasetInspector();
      }
      return;
    }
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

function closeHudLayersPopover() {
  const pop = $("hud-layers-popover");
  const btn = $("btn-hud-layers-toggle");
  if (pop) pop.classList.add("hidden");
  if (btn) btn.setAttribute("aria-expanded", "false");
}

function updateHudLayersSummary() {
  const items = [
    ["chk-layer-mvt", "拍摄范围框"],
    ["chk-layer-quicklook", "缩略预览图"],
    ["chk-layer-cog", "高清原图"],
    ["chk-layer-decloud", "去云融合"],
  ];
  const activeNames = [];
  for (const [id, label] of items) {
    if ($(id)?.checked) activeNames.push(label);
  }
  const badge = $("hud-layers-count");
  if (badge) {
    badge.textContent = `${activeNames.length}/${items.length}`;
    badge.classList.toggle("is-none", activeNames.length === 0);
  }
  const btn = $("btn-hud-layers-toggle");
  if (btn) {
    btn.title =
      activeNames.length > 0
        ? `当前已开启 (${activeNames.length}/${items.length})：${activeNames.join("、")}`
        : "地图叠加图层均已关闭（点击展开勾选开启）";
  }
}

function closeFloatingPopoversOnEarthClick() {
  setUserMenuOpen(false);
  setMetaPanelOpen(false);
  closeZhDateTimePicker();
  closeRegionSuggestPopover();
  closeMapGotoHistoryPopover();
  closeHudLayersPopover();
  $("basemap-popover")?.classList.add("hidden");
}

function beginGlassRightDragPan(glass, e) {
  const earth = getEarth();
  if (!earth || !earth.isReady()) return null;
  const bounds = glass.getBoundingClientRect();
  if (!bounds.width || !bounds.height) return null;
  const nx = (e.clientX - bounds.left) / bounds.width;
  const ny = (e.clientY - bounds.top) / bounds.height;
  const hit =
    nx >= 0 && nx <= 1 && ny >= 0 && ny <= 1 ? earth.pickNormalized(nx, ny) : null;
  glass.setPointerCapture?.(e.pointerId);
  return {
    pointerId: e.pointerId,
    startX: e.clientX,
    startY: e.clientY,
    lastX: e.clientX,
    lastY: e.clientY,
    pendingX: e.clientX,
    pendingY: e.clientY,
    moved: false,
    rafId: 0,
    anchorLon: hit && Number.isFinite(hit.longitude) ? hit.longitude : null,
    anchorLat: hit && Number.isFinite(hit.latitude) ? hit.latitude : null,
  };
}

function flushGlassRightDragPanStep(glass, panCtx) {
  if (!panCtx) return;
  const earth = getEarth();
  if (!earth || !earth.isReady()) return;
  const bounds = glass.getBoundingClientRect();
  if (!bounds.width || !bounds.height) return;

  const cx = panCtx.pendingX;
  const cy = panCtx.pendingY;
  const dxPx = cx - panCtx.lastX;
  const dyPx = cy - panCtx.lastY;
  panCtx.lastX = cx;
  panCtx.lastY = cy;
  if (dxPx === 0 && dyPx === 0) return;

  const curView = earth.getView();
  if (!curView) return;

  const nx = (cx - bounds.left) / bounds.width;
  const ny = (cy - bounds.top) / bounds.height;
  const inside = nx >= 0 && nx <= 1 && ny >= 0 && ny <= 1;

  let nextLon = null;
  let nextLat = null;
  if (inside && panCtx.anchorLon !== null && panCtx.anchorLat !== null) {
    const curHit = earth.pickNormalized(nx, ny);
    if (curHit && Number.isFinite(curHit.longitude) && Number.isFinite(curHit.latitude)) {
      const dLon =
        ((((panCtx.anchorLon - curHit.longitude) + 540) % 360) + 360) % 360 - 180;
      const dLat = panCtx.anchorLat - curHit.latitude;
      if (Math.abs(dLon) < 45 && Math.abs(dLat) < 45) {
        nextLon = ((((curView.longitude + dLon) + 540) % 360) + 360) % 360 - 180;
        nextLat = Math.max(-89.9, Math.min(89.9, curView.latitude + dLat));
      }
    }
  }

  if (nextLon === null || nextLat === null) {
    const metersPerPx = (Number(curView.height) || 5000) / Math.max(240, bounds.height);
    const headingRad = ((Number(curView.heading) || 0) * Math.PI) / 180;
    const screenRightM = -dxPx * metersPerPx;
    const screenUpM = dyPx * metersPerPx;
    const cosH = Math.cos(headingRad);
    const sinH = Math.sin(headingRad);
    const eastM = screenRightM * cosH + screenUpM * sinH;
    const northM = -screenRightM * sinH + screenUpM * cosH;
    const cosLat = Math.max(
      0.12,
      Math.cos(((Number(curView.latitude) || 0) * Math.PI) / 180)
    );
    const dLon = eastM / (111320 * cosLat);
    const dLat = northM / 110540;
    nextLon = ((((curView.longitude + dLon) + 540) % 360) + 360) % 360 - 180;
    nextLat = Math.max(-89.9, Math.min(89.9, curView.latitude + dLat));
    panCtx.anchorLon = null;
    panCtx.anchorLat = null;
  }

  earth.setView({
    ...curView,
    longitude: nextLon,
    latitude: nextLat,
  });

  if (inside && (panCtx.anchorLon === null || panCtx.anchorLat === null)) {
    const reHit = earth.pickNormalized(nx, ny);
    if (reHit && Number.isFinite(reHit.longitude) && Number.isFinite(reHit.latitude)) {
      panCtx.anchorLon = reHit.longitude;
      panCtx.anchorLat = reHit.latitude;
    }
  }
}

function scheduleGlassRightDragPanStep(glass, panCtx) {
  if (!panCtx || panCtx.rafId) return;
  panCtx.rafId = requestAnimationFrame(() => {
    panCtx.rafId = 0;
    flushGlassRightDragPanStep(glass, panCtx);
  });
}

function stopGlassRightDragPan(glass, panCtx, { flush = false } = {}) {
  if (!panCtx) return false;
  if (panCtx.rafId) {
    cancelAnimationFrame(panCtx.rafId);
    panCtx.rafId = 0;
  }
  if (flush && panCtx.moved) {
    flushGlassRightDragPanStep(glass, panCtx);
  }
  glass.classList.remove("is-right-panning");
  try {
    glass.releasePointerCapture?.(panCtx.pointerId);
  } catch {
    // ignore if capture already released
  }
  return Boolean(panCtx.moved);
}

function initEarthAoiDragGlass() {
  const glass = $("aoi-drag-glass");
  const rectEl = $("aoi-drag-rect");
  if (!glass || !rectEl) return;

  let dragStart = null;
  let rightPanCtx = null;

  glass.addEventListener("contextmenu", (e) => {
    e.preventDefault();
  });

  glass.addEventListener(
    "wheel",
    (e) => {
      const earth = getEarth();
      if (!earth || !earth.isReady()) return;
      e.preventDefault();
      earth.zoomByFactor(e.deltaY < 0 ? 0.84 : 1.19);
    },
    { passive: false }
  );

  glass.addEventListener("pointerdown", (e) => {
    if (e.button === 2 && !dragStart) {
      e.preventDefault();
      rightPanCtx = beginGlassRightDragPan(glass, e);
      return;
    }
    if (e.button !== 0 || rightPanCtx) return;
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
    if (rightPanCtx && e.pointerId === rightPanCtx.pointerId) {
      rightPanCtx.pendingX = e.clientX;
      rightPanCtx.pendingY = e.clientY;
      if (
        !rightPanCtx.moved &&
        Math.hypot(e.clientX - rightPanCtx.startX, e.clientY - rightPanCtx.startY) >= 3
      ) {
        rightPanCtx.moved = true;
        glass.classList.add("is-right-panning");
      }
      if (rightPanCtx.moved) {
        scheduleGlassRightDragPanStep(glass, rightPanCtx);
      }
      return;
    }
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
    if (rightPanCtx && e.pointerId === rightPanCtx.pointerId) {
      const ctx = rightPanCtx;
      rightPanCtx = null;
      stopGlassRightDragPan(glass, ctx, { flush: true });
      return;
    }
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
    if (state.drawAoiReturnToStacSync) {
      state.drawAoiReturnToStacSync = false;
      state.stacSyncRegion = null;
      closeStacRegionSuggestPopover();
      if ($("stac-sync-bbox")) $("stac-sync-bbox").value = bboxStr;
      updateStacAoiInputVisualState();
      recordBboxSearchHistory([w, s, east, n]);
      renderAoiBoxOnMap([w, s, east, n]);
      setDrawAoiMode(false);
      openModal("modal-system-params");
      switchSystemParamsTab("catalog-sync");
      showToast(`已填入框选范围 ${bboxStr}`);
      return;
    }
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
    if (rightPanCtx) {
      stopGlassRightDragPan(glass, rightPanCtx);
      rightPanCtx = null;
    }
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
    if ((state.pixelProbeActive || state.transectActive) && picked?.ground) {
      const gLon = Number(picked.ground.longitude);
      const gLat = Number(picked.ground.latitude);
      const pickedItemId = picked?.properties?.itemId || null;
      if (Number.isFinite(gLon) && Number.isFinite(gLat)) {
        closeFloatingPopoversOnEarthClick();
        if (state.pixelProbeActive) {
          runMapPixelProbeAt(gLon, gLat, pickedItemId);
        } else {
          handleMapTransectClickAt(gLon, gLat);
        }
        return;
      }
    }
    const rawId = String(picked?.properties?.id || "");
    if (rawId.startsWith("grid-deco:")) {
      if (picked?.ground) {
        handleEarthGroundClick({
          longitude: picked.ground.longitude,
          latitude: picked.ground.latitude,
          shiftKey: Boolean(picked.shiftKey),
        });
      }
      return;
    }
    if (
      rawId.startsWith("sample:") ||
      rawId.startsWith("infer:") ||
      rawId.startsWith("grid:")
    ) {
      handleDatasetFeatureVectorPick(picked.properties, {
        shiftKey: Boolean(picked?.shiftKey),
        ground: picked?.ground || null,
      });
      return;
    }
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
  initDatasetSampleDrawGlass();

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

function populateExternalApiDocsSnippets() {
  const origin = window.location.origin;
  const setTxt = (id, val) => {
    const el = $(id);
    if (el) el.textContent = val;
  };
  setTxt("stac-root-snippet", `${origin}/stac/v1`);
  setTxt("mcp-url-snippet", `${origin}/mcp`);
  setTxt(
    "mcp-snippet",
    JSON.stringify({
      mcpServers: { "cangling-catalog": { type: "http", url: `${origin}/mcp` } },
    })
  );
  setTxt(
    "tile-raster-snippet",
    `${origin}/tiles/raster/{item_id}/{z}/{x}/{y}.webp?bands=default&stretch=auto`
  );
  setTxt(
    "tile-dataset-snippet",
    `${origin}/tiles/dataset/{dataset_code}/{z}/{x}/{y}.webp?decloud=1`
  );
  setTxt("tile-mvt-snippet", `${origin}/tiles/footprints/{z}/{x}/{y}.pbf`);
  setTxt("daemon-snippet", `${origin}/api/v1/model/items/{item_id}/raster-source`);
  setTxt(
    "orbit-snippet",
    `${origin}/api/v1/satellites/{satellite_id}/orbit?before_min=50&after_min=150&step_sec=30`
  );
  setTxt(
    "patch-snippet",
    `${origin}/api/v1/model/items/{item_id}/patch?bbox=W,S,E,N&width=512&height=512&format=png`
  );
}

async function refreshHealthAndAuth() {
  populateExternalApiDocsSnippets();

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
    showToast("已通过 ImageBot 统一身份认证 (SSO) 登录");
  } else if (logoutOk) {
    showToast("已同步退出编目中心与 ImageBot 统一身份会话");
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
  const sysLogsBtn = $("btn-system-logs");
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
    if (sysLogsBtn) sysLogsBtn.hidden = !isAdminUser();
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
    if (sysLogsBtn) sysLogsBtn.hidden = true;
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
    txt.textContent = `当前为 ImageBot 统一身份认证 (OIDC) 账号${issHint}，登录口令由统一身份中心集中托管；您仍可在“我的 Token”页签签发个人访问令牌。`;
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
      $("prof-meta-source").textContent = isOidc ? "ImageBot 统一身份 (OIDC)" : "本地账号";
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
            const pset = parseDatasetPermString(t.permission);
            const hasWriteOrExport = Boolean(pset.imagery_edit);
            const permSummary = formatDatasetPermSummary(t.permission);
            const expText = t.expires_at ? `过期: ${formatDsDate(t.expires_at)}` : "永不过期";
            const usedText = t.last_used_at
              ? `最近使用: ${formatDsDate(t.last_used_at)}`
              : "尚未使用";
            return `
              <div class="ds-token-row">
                <div class="ds-token-info">
                  <div class="ds-token-primary">
                    <strong>${escapeHtml(t.name)}</strong>
                    <span class="ds-perm-tag ${hasWriteOrExport ? "is-write" : ""}" title="权限串: ${escapeHtml(
                      t.permission
                    )}">${escapeHtml(permSummary)}</span>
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
  const target = [
    "base-data",
    "catalog-sync",
    "tile-cache",
    "remote-pull",
    "oidc",
    "api-docs",
  ].includes(tabId)
    ? tabId
    : "base-data";
  document.querySelectorAll("[data-sysparam-tab]").forEach((btn) => {
    const active = btn.dataset.sysparamTab === target;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  document.querySelectorAll("[data-sysparam-pane]").forEach((pane) => {
    const active = pane.dataset.sysparamPane === target;
    pane.hidden = !active;
  });
  const isReadOnlyDocTab = target === "api-docs";
  $("btn-sysparams-save")?.classList.toggle("hidden", isReadOnlyDocTab);
  if ($("btn-sysparams-cancel")) {
    $("btn-sysparams-cancel").textContent = isReadOnlyDocTab ? "关闭" : "取消";
  }
  closeZhDateTimePicker();
  closeStacRegionSuggestPopover();
  setSystemParamsFeedback("sysparams-flash", "", true);
}

function renderBaseDataInventory(inv) {
  const badge = $("sysparam-basedata-badge");
  const demEl = $("sysparam-inv-dem");
  const geoidEl = $("sysparam-inv-geoid");
  const refEl = $("sysparam-inv-ref");
  const adminEl = $("sysparam-inv-admin");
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

  if (adminEl) {
    const adminParts = [];
    const dirAdminFiles = Array.isArray(inv.admin_files) ? inv.admin_files : [];
    if (dirAdminFiles.length > 0) {
      const fileDesc = dirAdminFiles
        .slice(0, 2)
        .map((f) => {
          const sz = Number(f.size_bytes) > 0 ? ` (${formatBytes(Number(f.size_bytes))})` : "";
          return `${f.rel_path || f.name}${sz}`;
        })
        .join(" · ");
      adminParts.push(
        dirAdminFiles.length > 2 ? `${fileDesc} 等 ${dirAdminFiles.length} 项` : fileDesc
      );
    }
    const pgCount = Number(inv.admin_postgis_count) || 0;
    if (pgCount > 0) {
      adminParts.push(`PostGIS 已入库 ${pgCount.toLocaleString("zh-CN")} 条`);
    }
    if (dirAdminFiles.length === 0 && inv.admin_mounted_sqlite_path) {
      const sz =
        Number(inv.admin_mounted_sqlite_bytes) > 0
          ? ` (${formatBytes(Number(inv.admin_mounted_sqlite_bytes))})`
          : "";
      adminParts.push(`外部挂载 admin.sqlite${sz}`);
    } else if (
      dirAdminFiles.length === 0 &&
      pgCount === 0 &&
      inv.admin_active_source === "cangling-map"
    ) {
      adminParts.push("远端 cangling-map 服务");
    }
    adminEl.textContent =
      adminParts.length > 0
        ? adminParts.join(" · ")
        : "未检测到 admin.sql / admin.sqlite";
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

  const rp = (data && data.remote_pull) || {};
  const rpLimit = Math.max(1, Math.min(32, Number(rp.max_concurrency) || 2));
  const rpResumes =
    rp.max_auto_resumes != null ? Math.max(0, Math.min(10, Number(rp.max_auto_resumes))) : 3;
  const rpActive = Math.max(0, Number(rp.active_running) || 0);
  const rpWaiting = Math.max(0, Number(rp.waiting_queued) || 0);
  if ($("sysparam-remote-pull-concurrency")) {
    $("sysparam-remote-pull-concurrency").value = String(rpLimit);
  }
  if ($("sysparam-remote-pull-resumes")) {
    $("sysparam-remote-pull-resumes").value = String(rpResumes);
  }
  if ($("sysparam-rp-limit")) {
    $("sysparam-rp-limit").textContent = `${rpLimit} 个并发槽位`;
  }
  if ($("sysparam-rp-active")) {
    $("sysparam-rp-active").textContent = `${rpActive} 个任务`;
  }
  if ($("sysparam-rp-waiting")) {
    $("sysparam-rp-waiting").textContent = `${rpWaiting} 个任务`;
  }
  const rpBadge = $("sysparam-remotepull-badge");
  if (rpBadge) {
    if (rpActive > 0 || rpWaiting > 0) {
      rpBadge.textContent = `运行中 ${rpActive}/${rpLimit}`;
      rpBadge.className = "sysparams-status-tag is-ok";
    } else {
      rpBadge.textContent = "空闲待命";
      rpBadge.className = "sysparams-status-tag is-ok";
    }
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
    remote_pull: {
      max_concurrency: Math.max(
        1,
        Math.min(32, Math.round(Number($("sysparam-remote-pull-concurrency")?.value) || 2))
      ),
      max_auto_resumes: Math.max(
        0,
        Math.min(10, Math.round(Number($("sysparam-remote-pull-resumes")?.value ?? 3)))
      ),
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
  populateExternalApiDocsSnippets();
  switchSystemParamsTab(initialTab);
  openModal("modal-system-params");
  loadPublicSourcesSettings();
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
          ? `<span class="user-source-tag" title="ImageBot 统一身份认证 (OIDC) 同步账号">OIDC</span>`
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

const DT_TARGETS = {
  search: {
    barId: "dt-range-bar",
    startId: "f-start",
    endId: "f-end",
    clearId: "dt-range-inline-clear",
  },
  stacSync: {
    barId: "stac-sync-dt-range-bar",
    startId: "stac-sync-start",
    endId: "stac-sync-end",
    clearId: "stac-sync-dt-inline-clear",
  },
};

const dtPicker = {
  targetKey: "search",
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

function activeDtTarget(targetKey = dtPicker.targetKey) {
  return DT_TARGETS[targetKey] || DT_TARGETS.search;
}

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
    const t = activeDtTarget();
    if ($(t.startId)) $(t.startId).value = dtPicker.backupStart;
    if ($(t.endId)) $(t.endId).value = dtPicker.backupEnd;
    updateInlineClearVisibility(dtPicker.targetKey);
    closeZhDateTimePicker();
  });

  $("dt-btn-ok").addEventListener("click", (e) => {
    e.stopPropagation();
    syncRangePickerToInputs();
    closeZhDateTimePicker();
  });

  const bindDtRangeTarget = (targetKey, triggerBtnId) => {
    const t = activeDtTarget(targetKey);
    const inlineClear = $(t.clearId);
    if (inlineClear) {
      inlineClear.addEventListener("click", (e) => {
        e.stopPropagation();
        clearDateRangeInputs(targetKey);
        if (dtPicker.targetKey === targetKey) {
          closeZhDateTimePicker();
        }
      });
    }

    [t.startId, t.endId].forEach((id) => {
      const inp = $(id);
      if (!inp) return;
      const role = inp.dataset.dtRole || "start";
      inp.addEventListener("focus", () => openZhDateTimePicker(role, targetKey));
      inp.addEventListener("click", (e) => {
        e.stopPropagation();
        openZhDateTimePicker(role, targetKey);
      });
      inp.addEventListener("input", () => {
        updateInlineClearVisibility(targetKey);
        if (dtPicker.targetKey === targetKey) {
          syncInputsIntoOpenRangePicker();
        }
      });
    });

    const triggerBtn = $(triggerBtnId);
    if (triggerBtn) {
      triggerBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        const pop = $("zh-dt-popover");
        if (pop && !pop.hidden && dtPicker.targetKey === targetKey) {
          closeZhDateTimePicker();
        } else {
          openZhDateTimePicker("start", targetKey);
        }
      });
    }
  };

  bindDtRangeTarget("search", "dt-range-trigger");
  bindDtRangeTarget("stacSync", "stac-sync-dt-trigger");

  const calWrap = document.querySelector(".dt-calendars");
  if (calWrap) {
    calWrap.addEventListener("mouseleave", () => {
      if (dtPicker.picking === "end" && dtPicker.hoverDate) {
        dtPicker.hoverDate = null;
        updateRangeHighlightClasses();
      }
    });
  }

  dtPicker.targetKey = "search";
  if (!$("f-start")?.value.trim() && !$("f-end")?.value.trim()) {
    applyDateRangePreset("7d");
  } else {
    updateInlineClearVisibility("search");
  }
  updateInlineClearVisibility("stacSync");
}

function updateInlineClearVisibility(targetKey = dtPicker.targetKey) {
  const t = activeDtTarget(targetKey);
  const clearBtn = $(t.clearId);
  if (!clearBtn) return;
  const hasVal = Boolean($(t.startId)?.value.trim() || $(t.endId)?.value.trim());
  clearBtn.classList.toggle("hidden", !hasVal);
}

function clearDateRangeInputs(targetKey = dtPicker.targetKey) {
  const t = activeDtTarget(targetKey);
  if ($(t.startId)) $(t.startId).value = "";
  if ($(t.endId)) $(t.endId).value = "";
  if (dtPicker.targetKey === targetKey) {
    dtPicker.startDate = null;
    dtPicker.endDate = null;
    dtPicker.hoverDate = null;
    dtPicker.picking = "start";
  }
  updateInlineClearVisibility(targetKey);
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
  const t = activeDtTarget();
  const sVal = $(t.startId)?.value || "";
  const eVal = $(t.endId)?.value || "";
  let sParsed = null;
  let eParsed = null;
  try {
    sParsed = parseFlexibleDateTimeParts(sVal, false);
  } catch {
    sParsed = null;
  }
  try {
    eParsed = parseFlexibleDateTimeParts(eVal, true);
  } catch {
    eParsed = null;
  }
  if (sParsed) {
    dtPicker.startDate = { y: sParsed.year, m0: sParsed.month0, d: sParsed.day };
    dtPicker.startHour = sParsed.hour;
    dtPicker.startMinute = sParsed.minute;
    $("dt-start-hour").value = String(dtPicker.startHour);
    $("dt-start-minute").value = String(dtPicker.startMinute);
  } else if (!sVal.trim()) {
    dtPicker.startDate = null;
  }
  if (eParsed) {
    dtPicker.endDate = { y: eParsed.year, m0: eParsed.month0, d: eParsed.day };
    dtPicker.endHour = eParsed.hour;
    dtPicker.endMinute = eParsed.minute;
    $("dt-end-hour").value = String(dtPicker.endHour);
    $("dt-end-minute").value = String(dtPicker.endMinute);
  } else if (!eVal.trim()) {
    dtPicker.endDate = null;
  }
  updateRangeHighlightClasses();
  updateRangeStatusLabel();
}

function openZhDateTimePicker(focusRole = "start", targetKey = "search") {
  const prevTargetKey = dtPicker.targetKey;
  dtPicker.targetKey = DT_TARGETS[targetKey] ? targetKey : "search";
  const t = activeDtTarget();
  const bar = $(t.barId);
  const pop = $("zh-dt-popover");
  if (!bar || !pop) return;

  if (prevTargetKey !== dtPicker.targetKey) {
    $(activeDtTarget(prevTargetKey).barId)?.classList.remove("active");
  }

  const wasHidden = pop.hidden || prevTargetKey !== dtPicker.targetKey;
  if (wasHidden) {
    const startRaw = $(t.startId)?.value || "";
    const endRaw = $(t.endId)?.value || "";
    dtPicker.backupStart = startRaw;
    dtPicker.backupEnd = endRaw;

    let sParsed = null;
    let eParsed = null;
    try {
      sParsed = parseFlexibleDateTimeParts(startRaw, false);
    } catch {
      sParsed = null;
    }
    try {
      eParsed = parseFlexibleDateTimeParts(endRaw, true);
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
  Object.values(DT_TARGETS).forEach((spec) => {
    $(spec.barId)?.classList.remove("active");
  });
  dtPicker.hoverDate = null;
  dtPicker.picking = "start";
}

function syncRangePickerToInputs() {
  const t = activeDtTarget();
  if (dtPicker.startDate && $(t.startId)) {
    $(t.startId).value = formatZhPickerValue(
      dtPicker.startDate.y,
      dtPicker.startDate.m0,
      dtPicker.startDate.d,
      dtPicker.startHour,
      dtPicker.startMinute
    );
  }
  if (dtPicker.endDate && $(t.endId)) {
    $(t.endId).value = formatZhPickerValue(
      dtPicker.endDate.y,
      dtPicker.endDate.m0,
      dtPicker.endDate.d,
      dtPicker.endHour,
      dtPicker.endMinute
    );
  }
  updateInlineClearVisibility(dtPicker.targetKey);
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
  const t = activeDtTarget();
  if (dtPicker.picking === "start" || !dtPicker.startDate) {
    dtPicker.startDate = clicked;
    dtPicker.endDate = null;
    dtPicker.hoverDate = null;
    dtPicker.picking = "end";
    if ($(t.startId)) {
      $(t.startId).value = formatZhPickerValue(
        clicked.y,
        clicked.m0,
        clicked.d,
        dtPicker.startHour,
        dtPicker.startMinute
      );
    }
    if ($(t.endId)) $(t.endId).value = "";
    updateInlineClearVisibility(dtPicker.targetKey);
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
    const list = Array.isArray(data.regions)
      ? data.regions.map((it) => ({ ...it, source: data.source || null }))
      : [];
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
  let resolvedSource = summaryItem.source || null;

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
        if (bData.source) resolvedSource = bData.source;
      }
    } catch {
      geometry = null;
    }
  }

  state.selectedRegion = {
    id: summaryItem.id,
    source: resolvedSource,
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
    if (state.selectedRegion.source === "postgis" && state.selectedRegion.id != null) {
      payload.admin_region_id = state.selectedRegion.id;
    } else if (state.selectedRegion.geometry) {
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
      const top = rData?.regions?.[0]
        ? { ...rData.regions[0], source: rData.source || null }
        : null;
      if (!top) {
        const msg = `未找到匹配的行政区划“${rawAoi}”，也可输入 西,南,东,北 经纬度`;
        showToast(msg);
        summary.textContent = msg;
        return;
      }
      await resolveAdminRegionSelection(top, { fitView: true });
      if (state.selectedRegion.source === "postgis" && state.selectedRegion.id != null) {
        payload.admin_region_id = state.selectedRegion.id;
      } else if (state.selectedRegion.geometry) {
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
      payload.admin_region_id != null ||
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
      if (
        !onlineScopeEligible ||
        (payload.admin_region_id == null && !payload.intersects && !payload.bbox)
      ) {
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

function readHudRasterStyleInputs() {
  return {
    bandPreset: $("sel-band-preset") ? $("sel-band-preset").value : "",
    customBands: $("inp-custom-bands") ? $("inp-custom-bands").value.trim() : "",
    stretch: $("sel-stretch-preset") ? $("sel-stretch-preset").value.trim() : "",
  };
}

function writeHudRasterStyleInputs(styleObj) {
  if (!styleObj) return;
  const bandSel = $("sel-band-preset");
  const customInp = $("inp-custom-bands");
  const stretchSel = $("sel-stretch-preset");
  const bp = styleObj.bandPreset ?? "";
  if (bandSel) {
    bandSel.value = Array.from(bandSel.options).some((o) => o.value === bp) ? bp : "";
  }
  if (customInp) {
    customInp.value = styleObj.customBands ?? "";
    customInp.classList.toggle("hidden", bp !== "custom");
  }
  const st = styleObj.stretch ?? "";
  if (stretchSel) {
    const customOpt = $("opt-stretch-custom");
    const hasStatic = Array.from(stretchSel.options).some(
      (o) => o.id !== "opt-stretch-custom" && o.value === st
    );
    if (hasStatic) {
      stretchSel.value = st;
    } else if (st && customOpt) {
      customOpt.value = st;
      customOpt.hidden = false;
      customOpt.textContent = st.startsWith("logminmax:")
        ? "直方图对数调光"
        : "直方图自定义调光";
      stretchSel.value = st;
    } else {
      stretchSel.value = "";
    }
  }
}

function buildRasterStyleQueryFromObj(styleObj) {
  const s = styleObj || readHudRasterStyleInputs();
  const bands =
    s.bandPreset === "custom" ? (s.customBands || "").trim() : (s.bandPreset || "").trim();
  const stretch = (s.stretch || "").trim();
  const params = new URLSearchParams();
  if (bands) params.set("bands", bands);
  if (stretch) params.set("stretch", stretch);
  const qs = params.toString();
  return qs ? `?${qs}` : "";
}

function getCurrentRasterStyleQuery() {
  return buildRasterStyleQueryFromObj(readHudRasterStyleInputs());
}

function getRasterStyleQueryForRole(role) {
  if (role === "cd_t1") {
    return buildRasterStyleQueryFromObj(state.cdStyleT1);
  }
  if (role === "cd_t2") {
    return buildRasterStyleQueryFromObj(state.cdStyleT2);
  }
  return getCurrentRasterStyleQuery();
}

function syncCdRasterTargetUi() {
  const grp = $("cd-raster-target-group");
  if (!grp) return;
  const cdPair = getActiveChangeDetectionPair();
  grp.classList.toggle("hidden", !cdPair);
  if (!cdPair) return;
  const hasDiff =
    buildRasterStyleQueryFromObj(state.cdStyleT1) !==
    buildRasterStyleQueryFromObj(state.cdStyleT2);
  grp.querySelectorAll("[data-cd-style-target]").forEach((btn) => {
    const tgt = btn.dataset.cdStyleTarget;
    btn.classList.toggle("active", tgt === state.cdStyleTarget);
    btn.classList.toggle("has-diff", Boolean(hasDiff && (tgt === "t1" || tgt === "t2")));
  });
}

function applyHudRasterStyleChange() {
  const cur = readHudRasterStyleInputs();
  state.cdAutoAppliedS2 = false;
  const cdPair = getActiveChangeDetectionPair();
  if (cdPair) {
    if (state.cdStyleTarget === "t1") {
      state.cdStyleT1 = { ...cur };
      syncCdRasterTargetUi();
      syncEarthBaseLayers();
      return;
    }
    if (state.cdStyleTarget === "t2") {
      state.cdStyleT2 = { ...cur };
      syncCdRasterTargetUi();
      applyActiveRasterLayers();
      return;
    }
    state.cdStyleT1 = { ...cur };
    state.cdStyleT2 = { ...cur };
    syncCdRasterTargetUi();
    syncEarthBaseLayers();
    applyActiveRasterLayers();
    return;
  }
  state.cdStyleT1 = { ...cur };
  state.cdStyleT2 = { ...cur };
  applyActiveRasterLayers();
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
    const hiddenIds = state.hiddenMosaicSceneIds || new Set();
    const localScenes = (state.activeMosaicScenes || []).filter(
      (s) =>
        s &&
        !hiddenIds.has(String(s.id || "")) &&
        s.has_local_cog &&
        Array.isArray(s.bbox) &&
        s.bbox.length === 4 &&
        s.bbox[2] - s.bbox[0] <= 180
    );
    const qlOnlyScenes = (state.activeMosaicScenes || []).filter(
      (s) =>
        s &&
        !hiddenIds.has(String(s.id || "")) &&
        !s.has_local_cog &&
        s.has_quicklook &&
        Array.isArray(s.bbox) &&
        s.bbox.length === 4 &&
        s.bbox[2] - s.bbox[0] <= 180
    );
    const dsCogBounds = unionSceneBounds(
      localScenes,
      hiddenIds.size === 0 ? state.activeMosaicDatasetBbox : null
    );
    const dsMinGsd = localScenes.reduce((acc, sc) => {
      const g = Number(sc?.gsd);
      return Number.isFinite(g) && g > 0 ? Math.min(acc, g) : acc;
    }, Infinity);

    const cdPair = getActiveChangeDetectionPair();
    if (cdPair) {
      ensureCdDatasetMosaicBounds(cdPair.t1Code);
      ensureCdDatasetMosaicBounds(cdPair.t2Code);
      const t1Meta = state.cdMosaicInfoCache.get(cdPair.t1Code);
      const t2Meta = state.cdMosaicInfoCache.get(cdPair.t2Code);
      const candidateBoxes = [
        dsCogBounds,
        t1Meta?.bbox,
        t2Meta?.bbox,
        state.activeMosaicDatasetBbox,
      ].filter((b) => Array.isArray(b) && b.length === 4);
      const cdBounds =
        candidateBoxes.length > 0
          ? [
              Math.min(...candidateBoxes.map((b) => Number(b[0]))),
              Math.min(...candidateBoxes.map((b) => Number(b[1]))),
              Math.max(...candidateBoxes.map((b) => Number(b[2]))),
              Math.max(...candidateBoxes.map((b) => Number(b[3]))),
            ]
          : [-180, -85, 180, 85];
      if (showCog) {
        const cdT2Qs = getRasterStyleQueryForRole("cd_t2");
        const cdT2AmpStyle = cdT2Qs ? `&${cdT2Qs.slice(1)}` : "";
        const decloudOn = $("chk-layer-decloud") ? $("chk-layer-decloud").checked : true;
        const decloudParam = decloudOn ? "&decloud=1" : "";
        const gsdCand = [
          Number.isFinite(dsMinGsd) ? dsMinGsd : Infinity,
          Number.isFinite(t2Meta?.minGsd) ? t2Meta.minGsd : Infinity,
        ];
        const minG = Math.min(...gsdCand);
        tileOverlays.push({
          id: `ds-cd-t2-${cdPair.t2Code}`,
          visible: !state.cdBlinkShowT1Only,
          bounds: cdBounds,
          maxLevel: maxZoomForGsd(Number.isFinite(minG) ? minG : 0.65),
          url: `/tiles/dataset/${encodeURIComponent(
            cdPair.t2Code
          )}/{z}/{x}/{y}.webp?cd_role=t2${cdT2AmpStyle}${decloudParam}`,
        });
      }
    } else if (showCog && localScenes.length > 0 && dsCogBounds) {
      const dsRev = shortDatasetRevision(localScenes);
      const decloudOn = $("chk-layer-decloud") ? $("chk-layer-decloud").checked : true;
      const decloudParam = decloudOn ? "&decloud=1" : "";
      const excludeParam =
        hiddenIds.size > 0
          ? `&exclude_items=${encodeURIComponent(Array.from(hiddenIds).join(","))}`
          : "";
      tileOverlays.push({
        id: `ds-${state.activeMosaicDatasetCode}`,
        visible: true,
        bounds: dsCogBounds,
        maxLevel: maxZoomForGsd(Number.isFinite(dsMinGsd) ? dsMinGsd : null),
        url: `/tiles/dataset/${encodeURIComponent(state.activeMosaicDatasetCode)}/{z}/{x}/{y}.webp?rev=${encodeURIComponent(dsRev)}${ampStyle}${decloudParam}${excludeParam}`,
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
      !hiddenIds.has(String(state.activeItemId)) &&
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

    // 叠加已开启图层预览的数据集栅格解译掩膜（RASTER_MASK），与镶嵌底图共享卷帘裁剪对比
    for (const asset of state.dsAssets || []) {
      if (
        !asset ||
        asset.data_format !== "RASTER_MASK" ||
        !state.dsVisibleAssetIds.has(asset.asset_id) ||
        tileOverlays.length >= 4
      ) {
        continue;
      }
      const maskBounds =
        Array.isArray(asset.bbox) && asset.bbox.length === 4 ? asset.bbox : dsCogBounds;
      if (!maskBounds) continue;
      const revTs = encodeURIComponent(asset.updated_at || asset.checksum_sha256 || "1");
      tileOverlays.push({
        id: `dsasset-${String(asset.asset_id).slice(0, 12)}`,
        visible: true,
        bounds: maskBounds,
        maxLevel: 20,
        url: `/tiles/dataset-asset/${encodeURIComponent(state.activeMosaicDatasetCode)}/${encodeURIComponent(asset.asset_id)}/{z}/{x}/{y}.png?rev=${revTs}`,
      });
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
  { toggleIfSame = false, preserveCamera = false, silent = false, forSampleProject = false } = {}
) {
  const isSampleProjectMode =
    forSampleProject || (silent && state.workspaceCardMode === "sample-project");
  if (toggleIfSame && !isSampleProjectMode && state.activeMosaicDatasetCode === code) {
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
      updateHudLayersSummary();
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
    if (!isSampleProjectMode && Array.isArray(info.labelClasses) && info.labelClasses.length > 0) {
      state.dsLabelClasses = info.labelClasses;
      if (!state.dsLabelClasses.some((c) => c.id === state.dsActiveClassId)) {
        const firstPos = state.dsLabelClasses.find((c) => c.id > 0) || state.dsLabelClasses[0];
        state.dsActiveClassId = firstPos ? firstPos.id : 1;
      }
    }
    const prevMode = state.workspaceCardMode;
    state.workspaceCardMode = isSampleProjectMode ? "sample-project" : "dataset";

    if (isSwitchingDataset || prevMode !== state.workspaceCardMode) {
      setDatasetSampleTool("none");
      hideInferPickBanner();
      state.hiddenMosaicSceneIds.clear();
      if (!isSampleProjectMode) {
        state.dsSampleProjects = [];
        state.activeSampleProject = null;
        state.activeSampleSourceId = null;
        state.pendingSampleProjectId = null;
      }
      state.cdBlinkShowT1Only = false;
      state.dsSampleUndoStack = [];
      state.dsSnapHit = null;
      state.dsSamples = [];
      state.dsSelectedSampleId = null;
      state.dsSelectedSampleIds = [];
      state.dsGridSpec = null;
      state.dsGridSummary = null;
      state.dsGridCells = [];
      state.dsFocusedGridCellId = null;
      state.dsAssets = [];
      state.dsVisibleAssetIds.clear();
      state.dsLoadedVectorAssets.clear();
      if (!isSampleProjectMode) {
        state.mosaicInspectorTab = "scenes";
      }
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

    if (isSampleProjectMode) {
      $("dataset-inspector-card")?.classList.add("hidden");
      if (!keepInspectedSceneOnSilentPoll) {
        renderSampleProjectInspector();
      }
      if (isSwitchingDataset || prevMode !== "sample-project" || !silent) {
        await loadActiveDatasetSamplesAndAssets(info.code, {
          autoShowLatestVector: false,
        });
      }
    } else {
      $("sample-project-inspector-card")?.classList.add("hidden");
      if (!keepInspectedSceneOnSilentPoll) {
        renderDatasetMosaicInspector(info);
      }
      if (isSwitchingDataset || prevMode !== "dataset" || !silent) {
        loadActiveDatasetSamplesAndAssets(info.code, {
          autoShowLatestVector: isSwitchingDataset,
        });
      }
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

function syncChangeDetectionDualCompareMode() {
  const cdPair = getActiveChangeDetectionPair();
  const prevCdActive = Boolean(state._lastCdDualPairKey);
  const nextKey = cdPair ? `${cdPair.t1Code}::${cdPair.t2Code}` : "";
  const keyChanged = state._lastCdDualPairKey !== nextKey;
  state._lastCdDualPairKey = nextKey;

  if (cdPair) {
    ensureCdDatasetMosaicBounds(cdPair.t1Code);
    ensureCdDatasetMosaicBounds(cdPair.t2Code);
    if (keyChanged) {
      // 跨时相 Sentinel-2 变化检测默认采用统一物理反射率色阶 (s2)，避免两期各自 2%~98% 分位数自适应导致色调漂移
      const hasSentinel2 = (state.activeMosaicScenes || []).some((sc) =>
        /^S2[ABC]?$/i.test(String(sc?.satellite_id || "").trim())
      );
      const curHud = readHudRasterStyleInputs();
      if (
        hasSentinel2 &&
        !curHud.stretch &&
        !state.cdStyleT1.stretch &&
        !state.cdStyleT2.stretch
      ) {
        const nextS2 = { ...curHud, stretch: "s2" };
        state.cdStyleT1 = { ...nextS2 };
        state.cdStyleT2 = { ...nextS2 };
        state.cdAutoAppliedS2 = true;
        writeHudRasterStyleInputs(nextS2);
      } else if (!prevCdActive) {
        state.cdStyleT1 = { ...curHud };
        state.cdStyleT2 = { ...curHud };
      }
    }
    if (!state.overlaySwipeEnabled && keyChanged) {
      state.cdAutoEnabledSwipe = true;
      setOverlaySwipeEnabled(true, { axis: "x", silent: true });
    }
    syncCdRasterTargetUi();
    if (keyChanged) {
      state.cdBlinkShowT1Only = false;
      syncEarthBaseLayers();
      applyActiveRasterLayers();
      syncOverlaySwipeState();
    }
  } else if (prevCdActive) {
    state.cdBlinkShowT1Only = false;
    state.cdStyleTarget = "both";
    if (state.cdAutoAppliedS2) {
      state.cdAutoAppliedS2 = false;
      const curHud = readHudRasterStyleInputs();
      if (curHud.stretch === "s2") {
        const restored = { ...curHud, stretch: "" };
        state.cdStyleT1 = { ...restored };
        state.cdStyleT2 = { ...restored };
        writeHudRasterStyleInputs(restored);
      }
    }
    syncCdRasterTargetUi();
    if (state.cdAutoEnabledSwipe && state.overlaySwipeEnabled) {
      state.cdAutoEnabledSwipe = false;
      setOverlaySwipeEnabled(false, { silent: true });
    }
    syncEarthBaseLayers();
    applyActiveRasterLayers();
    syncOverlaySwipeState();
  }
}

function syncDatasetSampleFloatingDockVisibility() {
  const dock = $("ds-sample-floating-dock");
  if (!dock) return;
  const spCard = $("sample-project-inspector-card");
  const isSpCardVisible = Boolean(
    state.workspaceCardMode === "sample-project" &&
      state.activeSampleProject &&
      state.activeMosaicDatasetCode &&
      spCard &&
      !spCard.classList.contains("hidden")
  );
  const showFloatingBars = isSpCardVisible && state.spInspectorTab === "work";
  dock.classList.toggle("hidden", !showFloatingBars);
  if (showFloatingBars && typeof syncSampleToolbarForActiveTask === "function") {
    syncSampleToolbarForActiveTask();
  }
  if (!showFloatingBars) {
    $("ds-class-add-form")?.classList.add("hidden");
    if (state.dsSampleTool !== "none") {
      setDatasetSampleTool("none");
    }
  }
  syncChangeDetectionDualCompareMode();
}

function switchDatasetInspectorTab(tabName) {
  const validTab =
    tabName === "scenes" ||
    tabName === "analytics" ||
    tabName === "inferences" ||
    tabName === "history"
      ? tabName
      : "info";
  state.mosaicInspectorTab = validTab;
  document.querySelectorAll("[data-ds-insp-tab]").forEach((btn) => {
    const active = btn.dataset.dsInspTab === validTab;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  const paneInfo = $("ds-insp-pane-info");
  const paneScenes = $("ds-insp-pane-scenes");
  const paneAnalytics = $("ds-insp-pane-analytics");
  const paneInferences = $("ds-insp-pane-inferences");
  const paneHist = $("ds-insp-pane-history");
  if (paneInfo) paneInfo.hidden = validTab !== "info";
  if (paneScenes) paneScenes.hidden = validTab !== "scenes";
  if (paneAnalytics) paneAnalytics.hidden = validTab !== "analytics";
  if (paneInferences) paneInferences.hidden = validTab !== "inferences";
  if (paneHist) paneHist.hidden = validTab !== "history";
  if (validTab === "analytics" && state.activeMosaicDatasetCode) {
    loadDatasetAnalyticsPanel(state.activeMosaicDatasetCode);
  }
  syncDatasetSampleFloatingDockVisibility();
}

function switchSampleProjectInspectorTab(tabName) {
  const validTab =
    tabName === "sources" || tabName === "members" || tabName === "info" ? tabName : "work";
  state.spInspectorTab = validTab;
  if (validTab === "work" && state.activeMosaicDatasetCode && state.activeItemId) {
    state.activeItemId = null;
    state.activeItemHasLocalCog = false;
    state.activeItemHasQuicklook = false;
    state.activeItemGsd = null;
    state.activeItemRev = "";
    state.activeItemBbox = null;
    state.activeItemFootprintFc = null;
    $("inspector-card")?.classList.add("hidden");
    applyActiveRasterLayers();
    syncEarthVectorScene();
  }
  if (validTab !== "work" && state.dsSampleTool !== "none") {
    setDatasetSampleTool("none");
  }
  document.querySelectorAll("[data-sp-insp-tab]").forEach((btn) => {
    const active = btn.dataset.spInspTab === validTab;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  const paneWork = $("sp-insp-pane-work");
  const paneSources = $("sp-insp-pane-sources");
  const paneMembers = $("sp-insp-pane-members");
  const paneInfo = $("sp-insp-pane-info");
  if (paneWork) paneWork.hidden = validTab !== "work";
  if (paneSources) paneSources.hidden = validTab !== "sources";
  if (paneMembers) paneMembers.hidden = validTab !== "members";
  if (paneInfo) paneInfo.hidden = validTab !== "info";
  if (validTab === "sources") renderSampleProjectSourcesPane();
  if (validTab === "members") {
    renderSampleProjectMembersPane();
    loadActiveSampleProjectMembers({ silent: true });
  }
  if (validTab === "info") renderSampleProjectInfoPane();
  syncDatasetSampleFloatingDockVisibility();
}

function renderDatasetMosaicInspector(info) {
  const card = $("dataset-inspector-card");
  if (!card || !info) return;
  $("sample-project-inspector-card")?.classList.add("hidden");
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
  const inferCnt =
    state.dsAssets.length > 0 ? state.dsAssets.length : Number(info.inferenceCount) || 0;
  if ($("ds-insp-tab-inferences-count")) {
    $("ds-insp-tab-inferences-count").textContent = inferCnt > 0 ? String(inferCnt) : "";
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

  const myPset = parseDatasetPermString(info.myPermission);
  const canEditDataset =
    isAdminUser() ||
    myPset.isOwner ||
    myPset.imagery_edit ||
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
  renderDatasetInspectorInferencesPane();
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

  const canManageScenes = canEditActiveDatasetImagery();
  const isFrozen = Boolean(state.activeMosaicInfo?.isFrozen);
  const canReorder = Boolean(canManageScenes && !isFrozen && orderedScenes.length > 1);
  const canRemove = Boolean(canManageScenes && !isFrozen);

  listEl.innerHTML = pageSlice
    .map((sc, relIdx) => {
      const globalIdx = startIdx + relIdx;
      const layerNum = globalIdx + 1;
      const sceneIdStr = String(sc.id || "");
      const isSceneHidden = Boolean(sceneIdStr && state.hiddenMosaicSceneIds.has(sceneIdStr));
      const isPreviewing = String(state.activeItemId || "") === sceneIdStr;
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
          isSceneHidden ? " is-scene-hidden" : ""
        }${canReorder ? " is-draggable" : ""}" data-idx="${globalIdx}" ${
          canReorder ? 'draggable="true"' : ""
        }>
          ${gripHtml}
          <div class="ds-scene-left-prefix">
            ${orderBadgeHtml}
            <input type="checkbox" class="ds-scene-vis-chk" data-scene-vis-id="${escapeHtml(
              sceneIdStr
            )}" ${!isSceneHidden ? "checked" : ""} title="${
              !isSceneHidden ? "取消勾选以在地图上隐藏该景影像" : "勾选以在地图上显示该景影像"
            }" aria-label="显示或隐藏 ${escapeHtml(titleText)}" />
          </div>
          <button type="button" class="ds-scene-fly-hit btn-ds-scene-fly" data-idx="${globalIdx}" title="点击预览/定位（镶嵌第 ${layerNum} 层 · 景号: ${escapeHtml(
            sc.stac_id
          )} · ${statusTitle}）">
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

  listEl.querySelectorAll(".ds-scene-vis-chk").forEach((chk) => {
    chk.addEventListener("click", (e) => {
      e.stopPropagation();
    });
    chk.addEventListener("change", () => {
      const sid = chk.dataset.sceneVisId;
      if (!sid) return;
      if (chk.checked) {
        state.hiddenMosaicSceneIds.delete(sid);
      } else {
        state.hiddenMosaicSceneIds.add(sid);
        if (String(state.activeItemId || "") === sid) {
          state.activeItemId = null;
          state.activeItemFootprintFc = null;
        }
      }
      renderDatasetInspectorScenesPage(orderedScenes);
      applyActiveRasterLayers();
      syncEarthVectorScene();
    });
  });

  listEl.querySelectorAll(".btn-ds-scene-fly").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const sc = orderedScenes[Number(btn.dataset.idx)];
      if (!sc) return;
      if (sc.id && state.hiddenMosaicSceneIds.has(String(sc.id))) {
        state.hiddenMosaicSceneIds.delete(String(sc.id));
      }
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
        if (e.target && e.target.closest?.(".ds-scene-vis-chk")) {
          e.preventDefault();
          return;
        }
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
  setDatasetSampleTool("none");
  hideInferPickBanner();
  state.workspaceCardMode = null;
  state.dsSampleProjects = [];
  state.activeSampleProject = null;
  state.activeSampleSourceId = null;
  state.pendingSampleProjectId = null;
  state.cdBlinkShowT1Only = false;
  state.dsSamples = [];
  state.dsSelectedSampleId = null;
  state.dsGridSpec = null;
  state.dsGridSummary = null;
  state.dsGridCells = [];
  state.dsFocusedGridCellId = null;
  state.dsAssets = [];
  state.dsVisibleAssetIds.clear();
  state.dsLoadedVectorAssets.clear();
  state.hiddenMosaicSceneIds.clear();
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
  $("sample-project-inspector-card")?.classList.add("hidden");
  $("inspector-card")?.classList.add("hidden");
  syncDatasetSampleFloatingDockVisibility();
  applyActiveRasterLayers();
  syncEarthVectorScene();
  loadModelDatasets();
  if (document.querySelector(".tab.active")?.dataset.tab === "sample-projects") {
    loadAllSampleProjects({ preservePage: true });
  }
}

function exitSampleProjectWorkspace() {
  exitDatasetMosaic();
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

function getSelectableIngestItemIds() {
  const ids = [];
  const seen = new Set();
  for (const j of state.ingestJobsCache || []) {
    const srcKind = String(j.source_kind || "").toUpperCase();
    if (
      String(j.status || "").toUpperCase() === "COMPLETED" &&
      j.target_item_id &&
      srcKind !== "VENDOR_HARVEST"
    ) {
      const idStr = String(j.target_item_id);
      if (!seen.has(idStr)) {
        seen.add(idStr);
        ids.push(idStr);
      }
    }
  }
  return ids;
}

function updateIngestSelectionToolbar() {
  const bar = $("ingest-batch-bar");
  if (!bar) return;
  const count = state.ingestSelectedIds.size;
  const showBar = state.ingestJobFilter === "COMPLETED" || count > 0;
  bar.classList.toggle("hidden", !showBar);

  const countEl = $("ingest-selected-count");
  if (countEl) countEl.textContent = String(count);

  const addBtn = $("btn-ingest-add-ds");
  if (addBtn) addBtn.disabled = count === 0;

  const selectableIds = getSelectableIngestItemIds();
  const hasSelectable = selectableIds.length > 0;
  const allSelected =
    hasSelectable && selectableIds.every((id) => state.ingestSelectedIds.has(id));

  const selAllBtn = $("btn-ingest-select-all");
  if (selAllBtn) selAllBtn.disabled = !hasSelectable || allSelected;

  const unselBtn = $("btn-ingest-unselect-all");
  if (unselBtn) unselBtn.disabled = count === 0;

  const sumEl = $("ingest-batch-summary");
  if (sumEl) {
    sumEl.textContent =
      count > 0
        ? `已勾选 ${count} 景影像`
        : hasSelectable
          ? `共 ${selectableIds.length} 景可选`
          : "勾选后可加入数据集";
  }
}

async function selectAndInspectScene(
  itemId,
  { flyTo = true, preserveDatasetMosaic = false } = {}
) {
  if (state.activeMosaicDatasetCode && !preserveDatasetMosaic) {
    clearActiveDatasetPullPoll();
    state.workspaceCardMode = null;
    state.activeSampleProject = null;
    state.activeSampleSourceId = null;
    state.activeMosaicDatasetCode = null;
    state.activeMosaicDatasetName = null;
    state.activeMosaicDatasetBbox = null;
    state.activeMosaicInfo = null;
    state.activeMosaicScenes = [];
    $("dataset-inspector-card")?.classList.add("hidden");
    $("sample-project-inspector-card")?.classList.add("hidden");
    syncDatasetSampleFloatingDockVisibility();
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

  renderObservationGeometryRose(item);
  if (hasLocalCog) {
    loadItemAnalyticsPanel(item);
  } else {
    const mount = $("insp-analytics-mount");
    if (mount) {
      mount.innerHTML = "";
      mount.classList.add("hidden");
    }
  }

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
        if (state.ingestSelectedIds && typeof state.ingestSelectedIds.delete === "function") {
          state.ingestSelectedIds.delete(String(item.id));
          updateIngestSelectionToolbar();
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

const stacRegionSuggest = {
  items: [],
  activeIndex: -1,
  seq: 0,
  timer: null,
};

function updateStacAoiInputVisualState() {
  const inp = $("stac-sync-bbox");
  const wrap = $("stac-aoi-input-wrap");
  const clearBtn = $("stac-aoi-inline-clear");
  if (!inp) return;
  const val = inp.value.trim();
  if (clearBtn) {
    clearBtn.classList.toggle("hidden", !val);
  }
  if (wrap) {
    const locked = Boolean(state.stacSyncRegion && val === state.stacSyncRegion.inputLabel);
    wrap.classList.toggle("region-locked", locked);
  }
}

function closeStacRegionSuggestPopover() {
  if (stacRegionSuggest.timer) {
    clearTimeout(stacRegionSuggest.timer);
    stacRegionSuggest.timer = null;
  }
  stacRegionSuggest.items = [];
  stacRegionSuggest.activeIndex = -1;
  const pop = $("stac-region-suggest-popover");
  if (pop) pop.hidden = true;
}

function clearStacAoiInput() {
  state.stacSyncRegion = null;
  closeStacRegionSuggestPopover();
  const inp = $("stac-sync-bbox");
  if (inp) inp.value = "";
  updateStacAoiInputVisualState();
}

function applyPickedStacRegion(region) {
  if (!region) return;
  const inputLabel = formatRegionInputLabel(region);
  state.stacSyncRegion = {
    ...region,
    inputLabel,
  };
  const inp = $("stac-sync-bbox");
  if (inp) inp.value = inputLabel;
  updateStacAoiInputVisualState();
  recordRegionSearchHistory(region);
  closeStacRegionSuggestPopover();
}

function renderStacAoiHistoryPopover() {
  const pop = $("stac-region-suggest-popover");
  if (!pop) return;
  const list = loadAoiSearchHistory();
  stacRegionSuggest.items = list;
  stacRegionSuggest.activeIndex = list.length > 0 ? 0 : -1;
  if (!list.length) {
    pop.hidden = true;
    return;
  }
  const rowsHtml = list
    .map((entry, idx) => {
      if (entry.kind === "bbox") {
        return `
          <button type="button" class="region-suggest-item${idx === 0 ? " active" : ""}" data-idx="${idx}">
            <div class="region-suggest-main">
              <span class="region-suggest-name">${escapeHtml(entry.label)}</span>
              <span class="region-suggest-sub">经纬度范围</span>
            </div>
            <div class="region-suggest-meta">
              <span class="region-level-tag">BBOX</span>
            </div>
          </button>
        `;
      }
      const sub = entry.parent_label || "";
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
          </div>
        </button>
      `;
    })
    .join("");
  pop.innerHTML =
    `<div class="region-suggest-head"><span>历史空间搜索</span></div>` + rowsHtml;
  pop.querySelectorAll(".region-suggest-item").forEach((btn) => {
    btn.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      const picked = stacRegionSuggest.items[Number(btn.dataset.idx)];
      if (!picked) return;
      if (picked.kind === "bbox" && Array.isArray(picked.bbox) && picked.bbox.length === 4) {
        state.stacSyncRegion = null;
        if ($("stac-sync-bbox")) $("stac-sync-bbox").value = picked.label;
        updateStacAoiInputVisualState();
        closeStacRegionSuggestPopover();
      } else {
        applyPickedStacRegion(picked);
      }
    });
  });
  pop.hidden = false;
}

async function queryStacRegionSuggestions(keyword) {
  const pop = $("stac-region-suggest-popover");
  if (!pop) return;
  const reqSeq = ++stacRegionSuggest.seq;
  try {
    const resp = await fetch(
      `/api/v1/admin/regions/search?q=${encodeURIComponent(keyword)}&limit=10`
    );
    if (reqSeq !== stacRegionSuggest.seq) return;
    if (!resp.ok) {
      closeStacRegionSuggestPopover();
      return;
    }
    const data = await resp.json();
    if (reqSeq !== stacRegionSuggest.seq) return;
    if (!data.available) {
      pop.innerHTML = `<div class="region-suggest-empty">未连接行政区划库，可直接输入 西,南,东,北 经纬度</div>`;
      stacRegionSuggest.items = [];
      stacRegionSuggest.activeIndex = -1;
      pop.hidden = false;
      return;
    }
    const list = Array.isArray(data.regions)
      ? data.regions.map((it) => ({ ...it, source: data.source || null }))
      : [];
    stacRegionSuggest.items = list;
    stacRegionSuggest.activeIndex = list.length > 0 ? 0 : -1;
    if (!list.length) {
      pop.innerHTML = `<div class="region-suggest-empty">未找到匹配的行政区划“${escapeHtml(
        keyword
      )}”</div>`;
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
        const picked = stacRegionSuggest.items[Number(btn.dataset.idx)];
        if (picked) applyPickedStacRegion(picked);
      });
    });
    pop.hidden = false;
  } catch {
    closeStacRegionSuggestPopover();
  }
}

function updateStacRegionSuggestActiveRow() {
  const pop = $("stac-region-suggest-popover");
  if (!pop) return;
  pop.querySelectorAll(".region-suggest-item").forEach((row, idx) => {
    const active = idx === stacRegionSuggest.activeIndex;
    row.classList.toggle("active", active);
    if (active) row.scrollIntoView({ block: "nearest" });
  });
}

function initStacSyncSpatialAutocomplete() {
  const inp = $("stac-sync-bbox");
  if (!inp) return;

  $("stac-aoi-inline-clear")?.addEventListener("click", (e) => {
    e.stopPropagation();
    clearStacAoiInput();
  });
  $("btn-stac-clear-aoi")?.addEventListener("click", () => {
    clearStacAoiInput();
  });
  $("btn-stac-use-view")?.addEventListener("click", () => {
    const vp = getCurrentMapViewportSpatialScope();
    if (!vp.bbox) {
      showToast("当前全球视野跨度过大，请先缩放三维地球到目标区域或输入区划名");
      return;
    }
    state.stacSyncRegion = null;
    closeStacRegionSuggestPopover();
    inp.value = vp.bbox.map((v) => Number(v).toFixed(4)).join(",");
    updateStacAoiInputVisualState();
    showToast("已填入当前三维地球视野范围");
  });
  $("btn-stac-draw-aoi")?.addEventListener("click", () => {
    closeModal("modal-system-params");
    state.drawAoiReturnToStacSync = true;
    setDrawAoiMode(true);
    showToast("请在三维地球上拖拽框选同步范围（按 Esc 取消并返回系统参数）");
  });

  inp.addEventListener("input", () => {
    const val = inp.value.trim();
    if (state.stacSyncRegion && val !== state.stacSyncRegion.inputLabel) {
      state.stacSyncRegion = null;
    }
    updateStacAoiInputVisualState();
    if (!val) {
      if (stacRegionSuggest.timer) clearTimeout(stacRegionSuggest.timer);
      renderStacAoiHistoryPopover();
      return;
    }
    if (isCoordinateBboxText(val)) {
      closeStacRegionSuggestPopover();
      return;
    }
    if (stacRegionSuggest.timer) clearTimeout(stacRegionSuggest.timer);
    stacRegionSuggest.timer = setTimeout(() => {
      queryStacRegionSuggestions(val);
    }, 160);
  });

  const openOnFocus = () => {
    const val = inp.value.trim();
    const isCommitted = Boolean(
      state.stacSyncRegion && val === state.stacSyncRegion.inputLabel
    );
    if (!val || isCommitted || isCoordinateBboxText(val)) {
      renderStacAoiHistoryPopover();
    } else {
      queryStacRegionSuggestions(val);
    }
  };

  inp.addEventListener("focus", openOnFocus);
  inp.addEventListener("click", (e) => {
    e.stopPropagation();
    const pop = $("stac-region-suggest-popover");
    if (pop && pop.hidden) openOnFocus();
  });

  inp.addEventListener("keydown", (e) => {
    const pop = $("stac-region-suggest-popover");
    const open = pop && !pop.hidden && stacRegionSuggest.items.length > 0;
    if (e.key === "ArrowDown" && open) {
      e.preventDefault();
      stacRegionSuggest.activeIndex =
        (stacRegionSuggest.activeIndex + 1) % stacRegionSuggest.items.length;
      updateStacRegionSuggestActiveRow();
    } else if (e.key === "ArrowUp" && open) {
      e.preventDefault();
      stacRegionSuggest.activeIndex =
        (stacRegionSuggest.activeIndex - 1 + stacRegionSuggest.items.length) %
        stacRegionSuggest.items.length;
      updateStacRegionSuggestActiveRow();
    } else if (e.key === "Enter" && open) {
      e.preventDefault();
      const idx = stacRegionSuggest.activeIndex >= 0 ? stacRegionSuggest.activeIndex : 0;
      const picked = stacRegionSuggest.items[idx];
      if (picked) {
        if (picked.kind === "bbox" && Array.isArray(picked.bbox) && picked.bbox.length === 4) {
          state.stacSyncRegion = null;
          inp.value = picked.label;
          updateStacAoiInputVisualState();
          closeStacRegionSuggestPopover();
        } else {
          applyPickedStacRegion(picked);
        }
      }
    }
  });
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
  const bboxRaw = ($("stac-sync-bbox")?.value || "").trim();
  if (bboxRaw) {
    if (
      state.stacSyncRegion &&
      bboxRaw === state.stacSyncRegion.inputLabel &&
      Array.isArray(state.stacSyncRegion.bbox) &&
      state.stacSyncRegion.bbox.length === 4
    ) {
      payload.bbox = state.stacSyncRegion.bbox.map(Number);
    } else if (isCoordinateBboxText(bboxRaw)) {
      try {
        const parsedBbox = parseBboxCoordinates(bboxRaw);
        recordBboxSearchHistory(parsedBbox);
        payload.bbox = parsedBbox;
      } catch (err) {
        box.textContent = err.message || String(err);
        showToast(err.message || String(err));
        return;
      }
    } else {
      try {
        const rResp = await fetch(
          `/api/v1/admin/regions/search?q=${encodeURIComponent(bboxRaw)}&limit=1`
        );
        const rData = rResp.ok ? await rResp.json() : null;
        const top = rData?.regions?.[0]
          ? { ...rData.regions[0], source: rData.source || null }
          : null;
        if (!top || !Array.isArray(top.bbox) || top.bbox.length !== 4) {
          const msg = `未找到匹配的行政区划“${bboxRaw}”，也可直接输入 西,南,东,北 经纬度`;
          box.textContent = msg;
          showToast(msg);
          return;
        }
        applyPickedStacRegion(top);
        payload.bbox = top.bbox.map(Number);
      } catch (err) {
        box.textContent = `解析行政区划范围失败: ${err}`;
        return;
      }
    }
  }

  const startRaw = ($("stac-sync-start")?.value || "").trim();
  const endRaw = ($("stac-sync-end")?.value || "").trim();
  let sParsed = null;
  let eParsed = null;
  try {
    if (startRaw) sParsed = parseFlexibleDateTimeParts(startRaw, false);
    if (endRaw) eParsed = parseFlexibleDateTimeParts(endRaw, true);
  } catch (err) {
    box.textContent = err.message || String(err);
    showToast(err.message || String(err));
    return;
  }
  if (sParsed && eParsed && sParsed.isoUtc > eParsed.isoUtc) {
    const msg = "开始拍摄时间不能晚于结束拍摄时间";
    box.textContent = msg;
    showToast(msg);
    return;
  }
  if (sParsed && eParsed) {
    payload.datetime = `${sParsed.isoUtc}/${eParsed.isoUtc}`;
  } else if (sParsed) {
    payload.datetime = `${sParsed.isoUtc}/..`;
  } else if (eParsed) {
    payload.datetime = `../${eParsed.isoUtc}`;
  }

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
    showToast("已提交后台原图拉取任务，可在“数据入库 → 任务队列 → 接收中”查看实时下载进度");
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
  state.ingestJobFilter = filterVal || "QUEUED";
  state.ingestJobsPage = 1;
  switchIngestSubtab("queue");
  document.querySelectorAll(".job-filter-pill").forEach((b) => {
    const bf = b.dataset.jobFilter || "";
    const isActive =
      bf === state.ingestJobFilter ||
      (bf === "QUEUED" && state.ingestJobFilter === "PENDING");
    b.classList.toggle("active", isActive);
    b.setAttribute("aria-selected", isActive ? "true" : "false");
  });
  document.querySelectorAll(".ingest-kpi-card").forEach((card) => {
    const cf = card.dataset.jobFilter || "";
    const kpiActive =
      cf === state.ingestJobFilter ||
      (cf === "PENDING" &&
        (state.ingestJobFilter === "QUEUED" || state.ingestJobFilter === "RECEIVING"));
    card.classList.toggle("active-filter", Boolean(state.ingestJobFilter) && kpiActive);
  });
  updateIngestSelectionToolbar();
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
    const receiving = Number(sum.receiving_count) || 0;
    const queued = Number(sum.queued_count) || 0;
    const processing = Number(sum.processing_count) || 0;
    const review = Number(sum.needs_review_count) || 0;
    const completed = Number(sum.completed_count) || 0;
    const failed = (Number(sum.failed_count) || 0) + (Number(sum.rejected_count) || 0);
    const todayCompleted = Number(sum.today_completed) || 0;
    const todayReview = Number(sum.today_needs_review) || 0;

    if ($("kpi-pending-count")) $("kpi-pending-count").textContent = String(pending);
    if ($("kpi-pending-sub")) {
      $("kpi-pending-sub").textContent =
        queued > 0 || receiving > 0
          ? `排队 ${queued} · 接收 ${receiving}`
          : "排队与接收传输";
    }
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
  if (/COG|写出|快视图|入库|归档|封装/i.test(s) || pct >= 89) return 3;
  if (/去云|退霾|去雾|云掩膜|MFC|HOT|Auto-DOS|金字塔/i.test(s) || pct >= 76) return 2;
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
  const storageBackend = String(
    data?.storage_backend || pl.storage_backend || state.health?.storage_backend || "POSIX_SHARED"
  ).toUpperCase();
  const isS3Storage = storageBackend === "S3_INTERNAL";
  const s3BucketName = String(
    data?.s3_bucket || pl.s3_bucket || state.health?.s3_bucket || ""
  ).trim();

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
    storageBackend,
    s3BucketName,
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
  const hubX = 144;
  const hubW = 98;
  const hubH = 114;
  const hubY = midY - hubH / 2;

  // 第 3 列 工作终端 & 第 4 列 专属流水线 几何
  const termX = 258;
  const termW = 114;
  const pipeX = 384;
  const pipeW = 192;
  const rowsTotalH = rowCount * rowH + (rowCount - 1) * rowGap;
  const rowsTopY = midY - rowsTotalH / 2;

  // 第 5 列 影像数据库几何
  const dbX = 592;
  const dbW = 120;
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

  // 入口 2：客户端推送（点击可直接筛选查看「接收中」队列）
  nodes.push(`
    <g class="pipe-node is-clickable ${clientNodeCls}" data-pipe-action="filter-receiving">
      <title>cangling-client 桌面客户端实时连接数与推送通道（点击查看接收中文件）</title>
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

  // 入口 3：外部目录拉取（自动按需通道，不显示冗余数字；管理员点击可直接配置并发参数）
  const remoteClickableCls = isAdminUser() ? `is-clickable ${remoteNodeCls}`.trim() : remoteNodeCls;
  nodes.push(`
    <g class="pipe-node ${remoteClickableCls}" data-pipe-action="remote-pull-config">
      <title>外部共享目录与远端编目按需自动拉取通道${isAdminUser() ? "（点击打开远程拉取并发参数配置）" : ""}</title>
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
  const stageNames = ["解包预检", "配准正射", "去云退霾", "COG封装"];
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
    const segGap = 3.5;
    const padX = 5.5;
    const segW = (pipeW - padX * 2 - segGap * (stageNames.length - 1)) / stageNames.length;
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
        <title>${escapeHtml(term.title)} 专属流水线：解包预检 ▸ 配准正射 ▸ 去云退霾 ▸ COG封装${term.isBusy && term.stageText ? `（当前：${term.stageText} ${term.pct}%）` : ""}</title>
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

  // 第 5 列：影像数据库（根据受管存储后端 S3 / 本地目录选用专属图标，上下分行显示提示与数值）
  const dbCls = anyTerminalBusy ? "is-clickable is-success" : "is-clickable is-ready";
  const todayAllVal = `${todayAddedCount > 0 ? `+${todayAddedCount}` : "0"} / ${dbPrimaryCount}`;
  const storageKindTip = isS3Storage
    ? `S3 对象存储${s3BucketName ? ` (${s3BucketName})` : ""}`
    : "本地文件目录";
  const dbStorageIconSvg = isS3Storage
    ? `<path class="pipe-icon is-ok" d="M3.2 11.4 H10.6 A2.3 2.3 0 0 0 10.9 7.0 A3.35 3.35 0 0 0 4.6 5.9 A2.9 2.9 0 0 0 3.2 11.4 Z" />
       <path class="pipe-icon is-ok" d="M7.0 6.9 L8.7 8.4 L7.0 9.9 L5.3 8.4 Z" />`
    : `<path class="pipe-icon is-ok" d="M1.1 3.2 H5.0 L6.4 4.8 H12.4 V11.8 H1.1 Z" />
       <path class="pipe-icon is-ok" d="M1.1 6.6 H12.4" />`;

  nodes.push(`
    <g class="pipe-node ${dbCls}" data-pipe-action="open-search">
      <title>影像数据库 [${escapeHtml(storageKindTip)}]：今日新增 ${todayAddedCount} 景 / 全部本地归档 ${dbPrimaryCount} 景（总编目 ${totalItemsCount} 景） · 仓库规模 ${repoScaleLabel}（点击跳转影像检索）</title>
      ${renderAnatSlabRect(dbX, dbY, dbW, dbH)}
      <g transform="translate(${dbX + 9}, ${(dbY + 6.5).toFixed(1)})">
        ${dbStorageIconSvg}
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
      `<span class="job-stage-chip done">① 接收完成</span>` +
      `<span>→</span><span class="job-stage-chip done">② 已调度终端</span>` +
      `<span>→</span><span class="job-stage-chip active">③ Worker 流水线处理中...</span>` +
      `</div>`
    );
  }
  if (st === "PENDING") {
    return (
      `<div class="job-stage-trail">` +
      `<span class="job-stage-chip done">① 接收/扫描完成</span>` +
      `<span>→</span><span class="job-stage-chip active">② 排队等待调度至 Worker...</span>` +
      `<span>→</span><span class="job-stage-chip">③ 流水线处理</span>` +
      `</div>`
    );
  }
  if (st === "VERIFYING") {
    return (
      `<div class="job-stage-trail">` +
      `<span class="job-stage-chip active">① 正在接收与校验完整性...</span>` +
      `<span>→</span><span class="job-stage-chip">② 排队调度</span>` +
      `<span>→</span><span class="job-stage-chip">③ 流水线处理</span>` +
      `</div>`
    );
  }
  if (st === "UPLOADING") {
    return (
      `<div class="job-stage-trail">` +
      `<span class="job-stage-chip active">① 正在下载或接收上传...</span>` +
      `<span>→</span><span class="job-stage-chip">② 排队调度</span>` +
      `<span>→</span><span class="job-stage-chip">③ 流水线处理</span>` +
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
    updateIngestSelectionToolbar();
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
              } else {
                state.activePullJobs.set(itemId, fin);
                if (state.activeItemId === itemId) {
                  renderInspectorPullProgress(itemId);
                }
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
      const emptyByFilter = {
        RECEIVING: "当前暂无正在下载或接收客户端上传的文件。",
        QUEUED: "当前暂无已接收完毕、排队等待调度到 Worker 的任务。",
        PENDING: "当前暂无排队或接收中的待处理任务。",
        NORMALIZING: "当前暂无工作终端正在处理的入库任务。",
        NEEDS_REVIEW: "当前暂无待人工审核补全空间信息的任务。",
        COMPLETED: "当前暂无已入库任务记录。",
        FAILED: "当前暂无失败或驳回的任务记录。",
      };
      wrap.innerHTML = `<div class="empty-hint">${
        emptyByFilter[state.ingestJobFilter] || "当前筛选条件下暂无任务记录。"
      }</div>`;
      pagWrap?.classList.add("hidden");
      updateIngestSelectionToolbar();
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
        if (state.ingestJobFilter !== "QUEUED" && state.ingestJobFilter !== "NORMALIZING") {
          setJobFilterAndReload("QUEUED");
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

    if (e.target.closest(".job-check-wrap") || e.target.closest(".chk-select-ingest-scene")) {
      e.stopPropagation();
      return;
    }

    if (e.target.closest("button")) return;
    const jumpRow = e.target.closest(".job-row[data-jump-id]");
    if (jumpRow && wrap.contains(jumpRow)) {
      selectAndInspectScene(jumpRow.dataset.jumpId, { flyTo: true });
    }
  });

  wrap.addEventListener("change", (e) => {
    const chk = e.target.closest(".chk-select-ingest-scene");
    if (!chk || !wrap.contains(chk)) return;
    const itemId = chk.dataset.itemId;
    if (!itemId) return;
    if (chk.checked) {
      state.ingestSelectedIds.add(itemId);
    } else {
      state.ingestSelectedIds.delete(itemId);
    }
    wrap.querySelectorAll(".chk-select-ingest-scene").forEach((el) => {
      if (el.dataset.itemId === itemId) {
        el.checked = chk.checked;
        el.closest(".job-row")?.classList.toggle("is-selected", chk.checked);
      }
    });
    wrap._lastJobsHtml = null;
    updateIngestSelectionToolbar();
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
      const srcKindUpper = String(j.source_kind || "").toUpperCase();
      const canLocate = Boolean(ok && j.target_item_id && srcKindUpper !== "VENDOR_HARVEST");
      const itemIdStr = canLocate ? String(j.target_item_id) : "";
      const isItemChecked = canLocate && state.ingestSelectedIds.has(itemIdStr);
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
        <div class="job-row${canLocate ? " is-clickable" : ""}${isItemChecked ? " is-selected" : ""}" ${
          canLocate
            ? `data-jump-id="${escapeHtml(itemIdStr)}" title="点击在三维地球上定位查看"`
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
              ${
                canLocate
                  ? `<label class="scene-check-wrap job-check-wrap" title="勾选加入数据集">
                       <input type="checkbox" class="chk-select-ingest-scene" data-item-id="${escapeHtml(
                         itemIdStr
                       )}" ${isItemChecked ? "checked" : ""} aria-label="勾选已入库影像 ${escapeHtml(
                         j.file_name
                       )}" />
                     </label>`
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
  updateIngestSelectionToolbar();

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

  const pickerMode = state.datasetPickerSelectMode;

  wrap.innerHTML = pageSlice
    .map((ds) => {
      const isSelected = pickerMode
        ? Boolean(
            pickerMode.selectedCode &&
              (ds.code === pickerMode.selectedCode || ds.dataset_id === pickerMode.selectedCode)
          )
        : state.activeMosaicDatasetCode === ds.code;
      const creator = ds.created_by || "admin";
      const canDelete =
        !pickerMode &&
        (isAdminUser() ||
          ds.my_permission === "owner" ||
          (state.authenticated && creator === state.username));
      const dsPset = parseDatasetPermString(ds.my_permission);
      const canEdit = !pickerMode && (canDelete || dsPset.imagery_edit);
      const collabSummary =
        ds.my_permission && ds.my_permission !== "owner"
          ? formatDatasetPermSummary(ds.my_permission)
          : "";
      const collabBadgeHtml = collabSummary
        ? `<span class="ds-collab-mark" title="协作权限: ${escapeHtml(
            ds.my_permission
          )}">协作·${escapeHtml(collabSummary)}</span>`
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
      const pickerChooseHtml = pickerMode
        ? `<span class="ds-picker-choose-tag">${isSelected ? "当前已选" : "选择"}</span>`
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
            ${pickerChooseHtml}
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

  const handlePickRow = (code) => {
    if (state.datasetPickerSelectMode) {
      const mode = state.datasetPickerSelectMode;
      mode.picked = true;
      const pickedDs =
        byCode.get(code) ||
        (state.datasetsAll || []).find((d) => d.code === code) || { code };
      closeModal("modal-dataset-picker");
      if (typeof mode.onSelect === "function") {
        mode.onSelect(pickedDs);
      }
      return;
    }
    closeModal("modal-dataset-picker");
    activateDatasetMosaic(code);
  };

  wrap.querySelectorAll(".ds-list-item").forEach((row) => {
    row.addEventListener("click", (e) => {
      if (
        e.target.closest(".btn-ds-freeze") ||
        e.target.closest(".btn-ds-edit") ||
        e.target.closest(".btn-ds-delete")
      ) {
        return;
      }
      handlePickRow(row.dataset.code);
    });
    row.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        handlePickRow(row.dataset.code);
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

async function openAddToDatasetModal({ source = "search" } = {}) {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  state.dsModalStandaloneCreate = false;
  state.dsModalSource = source === "ingest" ? "ingest" : "search";
  const activeSelectedSet =
    state.dsModalSource === "ingest" ? state.ingestSelectedIds : state.selectedIds;
  if ($("modal-dataset-title")) $("modal-dataset-title").textContent = "加入数据集";
  $("ds-mode-seg")?.classList.remove("hidden");
  $("ds-create-error")?.classList.add("hidden");
  let remoteSelectedCount = 0;
  if (state.dsModalSource === "search") {
    for (const sid of activeSelectedSet) {
      const hit = (state.searchHits || []).find((h) => String(h.item?.id) === String(sid));
      if (hit && hit.item?.availability_status !== "LOCAL_ARCHIVE") {
        remoteSelectedCount += 1;
      }
    }
  }
  $("ds-selected-preview").textContent =
    remoteSelectedCount > 0
      ? `已勾选 ${activeSelectedSet.size} 景空间影像（含 ${remoteSelectedCount} 景外部目录影像，确认加入后将自动在后台拉取整景原图）`
      : state.dsModalSource === "ingest"
        ? `已勾选 ${activeSelectedSet.size} 景已入库高清影像`
        : `已勾选 ${activeSelectedSet.size} 景空间影像`;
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

  const activeSelectedSet =
    state.dsModalSource === "ingest" ? state.ingestSelectedIds : state.selectedIds;
  const item_ids = state.dsModalStandaloneCreate ? [] : Array.from(activeSelectedSet);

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
      if (!state.dsModalStandaloneCreate && state.dsModalSource === "ingest") {
        state.ingestSelectedIds.clear();
        updateIngestSelectionToolbar();
      }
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
    if (state.dsModalSource === "ingest") {
      state.ingestSelectedIds.clear();
      updateIngestSelectionToolbar();
    }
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
        const list = Array.isArray(data.regions)
      ? data.regions.map((it) => ({ ...it, source: data.source || null }))
      : [];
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

    const detailPset = parseDatasetPermString(detail.myPermission);
    const canWriteDataset =
      canManageSecurity || detailPset.isOwner || detailPset.imagery_edit;
    if ($("edit-vis-private")) $("edit-vis-private").disabled = !canWriteDataset;
    if ($("edit-vis-public")) $("edit-vis-public").disabled = !canWriteDataset;
    mountInteractivePermPillInput("ds-tok-perm-pills", "ds-tok-perm", "10");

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
            const canonicalPerm = serializeDatasetPermSet(parseDatasetPermString(c.permission));
            const removeBtnHtml = st.canManageSecurity
              ? `<button type="button" class="btn btn-xs danger-outline btn-remove-ds-collab" data-collab-user="${escapeHtml(
                  c.username
                )}">移除</button>`
              : "";
            const pillsHtml = renderDatasetPermPillsHtml(canonicalPerm, {
              interactive: Boolean(st.canManageSecurity),
              dataAttrs: `data-collab-perm-user="${escapeHtml(
                c.username
              )}" data-collab-cur-perm="${escapeHtml(canonicalPerm)}"`,
            });
            return `
              <div class="ds-collab-row is-stacked-perm">
                <div class="ds-row-top">
                  <div class="ds-collab-info">
                    <div class="ds-collab-primary">
                      <strong>${escapeHtml(disp)}</strong>${sourceTag}
                    </div>
                    <div class="ds-collab-sub">${escapeHtml(subParts.join(" · ") || "协作成员")}</div>
                  </div>
                  ${removeBtnHtml}
                </div>
                <div class="ds-perm-pills">
                  ${pillsHtml}
                  <span class="ds-perm-code-hint" translate="no" title="规范化权限字符串">${escapeHtml(
                    canonicalPerm
                  )}</span>
                </div>
              </div>
            `;
          })
          .join("")
      : `<div class="insp-empty-row">暂未添加其他协作者，点击右上角「+ 添加协作者」从用户目录中选择并赋予细粒度权限点。</div>`;

    listEl.innerHTML = ownerRow + collabRows;

    listEl.querySelectorAll("[data-collab-perm-user]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const uname = btn.dataset.collabPermUser;
        const curPerm = btn.dataset.collabCurPerm || "10";
        const clickedKey = btn.dataset.permPoint;
        const nextPerm = toggleDatasetPermPoint(curPerm, clickedKey);
        if (nextPerm === curPerm) return;
        btn.disabled = true;
        await upsertDatasetCollaborators([uname], nextPerm);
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
      `已更新协作者权限（${formatDatasetPermSummary(permission)}）：${usernames.join(", ")}`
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
      listEl.innerHTML = `<div class="insp-empty-row">当前数据集暂无 AccessToken，可在上方选择权限点后签发。</div>`;
      return;
    }

    listEl.innerHTML = tokens
      .map((t) => {
        const canonicalPerm = serializeDatasetPermSet(parseDatasetPermString(t.permission));
        const expText = t.expires_at ? `过期: ${formatDsDate(t.expires_at)}` : "永不过期";
        const usedText = t.last_used_at
          ? `最近使用: ${formatDsDate(t.last_used_at)}`
          : "尚未使用";
        const pillsHtml = renderDatasetPermPillsHtml(canonicalPerm, {
          interactive: true,
          dataAttrs: `data-tok-perm-id="${escapeHtml(
            t.token_id
          )}" data-tok-perm-name="${escapeHtml(t.name)}" data-tok-cur-perm="${escapeHtml(
            canonicalPerm
          )}"`,
        });
        return `
          <div class="ds-token-row is-stacked-perm">
            <div class="ds-row-top">
              <div class="ds-token-info">
                <div class="ds-token-primary">
                  <strong>${escapeHtml(t.name)}</strong>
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
            <div class="ds-perm-pills">
              ${pillsHtml}
              <span class="ds-perm-code-hint" translate="no" title="规范化权限字符串">${escapeHtml(
                canonicalPerm
              )}</span>
            </div>
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll("[data-tok-perm-id]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const tid = btn.dataset.tokPermId;
        const tname = btn.dataset.tokPermName || tid;
        const curPerm = btn.dataset.tokCurPerm || "10";
        const nextPerm = toggleDatasetPermPoint(curPerm, btn.dataset.permPoint);
        if (nextPerm === curPerm) return;
        btn.disabled = true;
        await updateDatasetTokenPermission(tid, tname, nextPerm);
      });
    });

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

async function updateDatasetTokenPermission(tokenId, tokenName, permission) {
  const st = state.editDatasetState;
  if (!st || !tokenId) return;
  try {
    const resp = await fetch(
      `/api/v1/model/datasets/${encodeURIComponent(st.code)}/tokens/${encodeURIComponent(tokenId)}`,
      {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ permission }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "更新令牌权限失败");
      return;
    }
    showToast(`已更新令牌「${tokenName}」权限（${formatDatasetPermSummary(permission)}）`);
    await loadEditDatasetTokens();
  } catch (err) {
    showToast(`更新令牌权限异常: ${err}`);
  }
}

async function handleCreateDatasetToken(evt) {
  evt.preventDefault();
  const st = state.editDatasetState;
  if (!st) return;
  const name = ($("ds-tok-name")?.value || "").trim();
  const permission = serializeDatasetPermSet(
    parseDatasetPermString($("ds-tok-perm")?.value || "10")
  );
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
    showToast(`已生成 AccessToken（${formatDatasetPermSummary(permission)}）`);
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
  permMode = "dataset",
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
  sharedUserPickerState.permMode = permMode === "sample-project" ? "sample-project" : "dataset";
  sharedUserPickerState.confirmBaseLabel = confirmLabel;
  sharedUserPickerState.onConfirm = typeof onConfirm === "function" ? onConfirm : null;

  if ($("user-picker-title")) $("user-picker-title").textContent = title;
  if ($("user-picker-search")) $("user-picker-search").value = "";
  if ($("user-picker-perm-wrap")) {
    $("user-picker-perm-wrap").classList.toggle("hidden", !showPermissionSelect);
  }
  if (sharedUserPickerState.permMode === "sample-project") {
    mountInteractiveSampleProjectPermPillInput(
      "user-picker-perm-pills",
      "user-picker-perm",
      defaultPermission && defaultPermission !== "read" ? defaultPermission : "100"
    );
  } else {
    mountInteractivePermPillInput(
      "user-picker-perm-pills",
      "user-picker-perm",
      defaultPermission || "10"
    );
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
  const dynamicSources = Array.isArray(state.onlineSettings?.sources)
    ? state.onlineSettings.sources
    : [];
  const staticCatalogPresets = [
    {
      id: "capella-static-usecase",
      name: "Capella Open Data (亚米级正射 SAR · 港口/城市/基建专题)",
      vendor_code: "CAPELLA_OPEN_DATA",
      search_url:
        "https://capella-open-data.s3.us-west-2.amazonaws.com/stac/capella-open-data-by-use-case/catalog.json",
      collections: [
        "maritime",
        "urban-development",
        "public-infrastructure",
        "defense",
        "world-renowned",
        "oil-&-gas",
      ],
    },
    {
      id: "capella-static-capitals",
      name: "Capella Open Data (亚米级正射 SAR · 亚洲与全球城市)",
      vendor_code: "CAPELLA_OPEN_DATA",
      search_url:
        "https://capella-open-data.s3.us-west-2.amazonaws.com/stac/capella-open-data-by-capital/catalog.json",
      collections: ["taipei", "tokyo", "bangkok", "hanoi", "manila", "jakarta", "amsterdam", "oslo"],
    },
  ];
  const sources = [...dynamicSources, ...staticCatalogPresets];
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
    renderPublicSourcesPanel();
    renderStacSyncSourcePresets();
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
    renderPublicSourcesPanel();
    renderStacSyncSourcePresets();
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
  setDatasetSampleTool("none");
  hideInferPickBanner();
  if (state.drawAoiActive) {
    setDrawAoiMode(false);
  }
  state.workspaceCardMode = null;
  state.dsSampleProjects = [];
  state.activeSampleProject = null;
  state.activeSampleSourceId = null;
  state.pendingSampleProjectId = null;
  state.cdBlinkShowT1Only = false;
  state.dsSamples = [];
  state.dsSelectedSampleId = null;
  state.dsGridSpec = null;
  state.dsGridSummary = null;
  state.dsGridCells = [];
  state.dsFocusedGridCellId = null;
  state.dsAssets = [];
  state.dsVisibleAssetIds.clear();
  state.dsLoadedVectorAssets.clear();
  state.hiddenMosaicSceneIds.clear();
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
  $("sample-project-inspector-card")?.classList.add("hidden");
  $("inspector-card")?.classList.add("hidden");
  $("basemap-popover")?.classList.add("hidden");
  syncDatasetSampleFloatingDockVisibility();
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
  state.datasetPickerSelectMode = null;
  const modal = $("modal-dataset-picker");
  if (modal) modal.style.zIndex = "48";
  if ($("modal-dataset-picker-title")) {
    $("modal-dataset-picker-title").textContent = "打开数据集";
  }
  openModal("modal-dataset-picker");
  loadModelDatasets({ preservePage: true });
  setTimeout(() => $("ds-index-query")?.focus(), 40);
}

function openDatasetPickerForSelection({
  title = "选择数据集",
  selectedCode = "",
  onSelect = null,
  onCancel = null,
} = {}) {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  state.datasetPickerSelectMode = {
    title,
    selectedCode: selectedCode || "",
    onSelect,
    onCancel,
    picked: false,
  };
  const modal = $("modal-dataset-picker");
  if (modal) modal.style.zIndex = "76";
  if ($("modal-dataset-picker-title")) {
    $("modal-dataset-picker-title").textContent = title;
  }
  state.datasetsQuery = "";
  const qInp = $("ds-index-query");
  if (qInp) qInp.value = "";
  $("btn-ds-query-clear")?.classList.add("hidden");
  state.datasetsPage = 1;
  openModal("modal-dataset-picker");
  loadModelDatasets({ preservePage: true });
  setTimeout(() => $("ds-index-query")?.focus(), 40);
}

function openSampleProjectPickerModal() {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  openModal("modal-sample-project-picker");
  loadAllSampleProjects({ preservePage: true });
  setTimeout(() => $("sp-index-query")?.focus(), 40);
}

async function loadAllSampleProjects({ preservePage = false } = {}) {
  const wrap = $("sample-projects-list");
  if (!state.authenticated) {
    state.sampleProjectsAll = [];
    if (wrap) {
      wrap.innerHTML = `
        <div class="empty-hint" style="display:flex;flex-direction:column;align-items:center;gap:10px">
          <span>请先登录账号，即可浏览、创建与协同标注多任务样本工程。</span>
          <button type="button" id="btn-sp-empty-login" class="btn btn-xs primary">账号登录</button>
        </div>
      `;
      $("btn-sp-empty-login")?.addEventListener("click", () => openModal("modal-login"));
    }
    $("sample-projects-pagination")?.classList.add("hidden");
    return;
  }
  try {
    const resp = await fetch("/api/v1/model/sample-projects");
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      if (wrap) {
        wrap.innerHTML = `<div class="empty-hint">${escapeHtml(data.error || "加载样本工程失败")}</div>`;
      }
      $("sample-projects-pagination")?.classList.add("hidden");
      return;
    }
    const list = Array.isArray(data)
      ? data
      : Array.isArray(data.projects)
        ? data.projects
        : [];
    state.sampleProjectsAll = list;
    if (!preservePage) {
      state.sampleProjectsPage = 1;
    }
    renderSampleProjectsListAndPagination();
  } catch (err) {
    if (wrap) {
      wrap.innerHTML = `<div class="empty-hint">加载样本工程异常: ${escapeHtml(err)}</div>`;
    }
    $("sample-projects-pagination")?.classList.add("hidden");
  }
}

function buildSampleProjectSourcesSummary(p) {
  const sources = Array.isArray(p?.sources) ? p.sources : [];
  if (!sources.length) return "未挂载底图数据集";
  const taskType = normalizeSampleTaskTypeClient(p.task_type);
  if (taskType === "change_detection") {
    const pairs = sources.map((s) => {
      const t1 = s.dataset_name || s.dataset_code;
      const t2 = s.compare_dataset_name || s.compare_dataset_code || "待绑T2";
      return `T1 ${t1} ↔ T2 ${t2}`;
    });
    return pairs.length > 1
      ? `双时相 (${pairs.length}组): ${pairs.slice(0, 2).join("；")}${pairs.length > 2 ? "…" : ""}`
      : `双时相: ${pairs[0]}`;
  }
  const names = sources.map(
    (s) => s.source_name || s.label || s.dataset_name || s.dataset_code
  );
  if (names.length === 1) {
    return `底图采区: ${names[0]}`;
  }
  return `多源采区 (${names.length}): ${names.slice(0, 3).join("、")}${names.length > 3 ? "…" : ""}`;
}

async function activateSampleProjectWorkspace(
  proj,
  { sourceId = null, preserveCamera = false, initialTab = "work" } = {}
) {
  if (!proj) return;
  closeModal("modal-sample-project-picker");
  const sources = Array.isArray(proj.sources) ? proj.sources : [];
  const targetSrc =
    (sourceId && sources.find((s) => s.source_id === sourceId)) || sources[0] || null;
  if (!targetSrc || !targetSrc.dataset_code) {
    showToast("该样本工程尚未挂载影像底图采区，请先配置挂载底图");
    openSampleProjectModal("edit", proj);
    return;
  }

  // 若当前不在“样本工程”一级菜单，自动切换顶栏高亮与顶栏按钮至“样本工程”
  const curTopTab = document.querySelector(".tab.active")?.dataset.tab;
  if (curTopTab !== "sample-projects") {
    document.querySelectorAll(".tab").forEach((b) => {
      b.classList.toggle("active", b.dataset.tab === "sample-projects");
    });
    document.querySelectorAll(".tab-pane").forEach((p) => {
      p.classList.toggle("active", p.id === "tab-sample-projects");
    });
    $("app-shell")?.classList.remove("mode-ingest");
    $("ingest-top-band")?.classList.add("hidden");
    syncDatasetsSidebarVisibility({ skipResize: false });
    syncIngestPollingMode();
  }

  state.workspaceCardMode = "sample-project";
  state.activeSampleProject = proj;
  state.activeSampleSourceId = targetSrc.source_id;
  state.pendingSampleProjectId = proj.project_id;
  state.spInspectorTab = initialTab || "work";
  state.dsFocusedGridCellId = null;
  state.dsSamples = [];
  state.dsSelectedSampleId = null;
  state.dsSelectedSampleIds = [];
  state.dsSampleUndoStack = [];
  state.dsSourceTotalSampleCount = Number(targetSrc.sample_count ?? proj.total_sample_count) || 0;
  if (Array.isArray(proj.label_classes) && proj.label_classes.length > 0) {
    state.dsLabelClasses = proj.label_classes;
    const firstPos = state.dsLabelClasses.find((c) => c.id > 0) || state.dsLabelClasses[0];
    state.dsActiveClassId = firstPos ? firstPos.id : 1;
  }
  $("dataset-inspector-card")?.classList.add("hidden");
  await activateDatasetMosaic(targetSrc.dataset_code, {
    forSampleProject: true,
    preserveCamera,
  });
  switchSampleProjectInspectorTab(state.spInspectorTab);
}

async function activateSampleProjectFromPicker(proj) {
  await activateSampleProjectWorkspace(proj, { initialTab: "work" });
}

function renderSampleProjectsListAndPagination() {
  const wrap = $("sample-projects-list");
  const pagWrap = $("sample-projects-pagination");
  const pageInfoEl = $("sp-page-info");
  const pageCtrlEl = $("sp-page-controls");
  if (!wrap) return;

  const all = (state.sampleProjectsAll || []).slice().sort((a, b) => {
    const ta = Date.parse(a.updated_at || a.created_at || "") || 0;
    const tb = Date.parse(b.updated_at || b.created_at || "") || 0;
    return tb - ta;
  });

  if (!all.length) {
    wrap.innerHTML = `<div class="empty-hint">暂无样本工程。点击右上角「+ 新建工程」或地图顶栏「创建样本工程」，即可创建地物分割、目标检测、变化检测或场景分类工程。</div>`;
    pagWrap?.classList.add("hidden");
    return;
  }

  const taskFilter = state.sampleProjectsTaskFilter || "all";
  const q = (state.sampleProjectsQuery || "").trim().toLowerCase();
  const filtered = all.filter((p) => {
    const tType = normalizeSampleTaskTypeClient(p.task_type);
    if (taskFilter !== "all" && tType !== taskFilter) return false;
    if (!q) return true;
    const name = String(p.name || "").toLowerCase();
    const code = String(p.code || "").toLowerCase();
    const desc = String(p.description || "").toLowerCase();
    const owner = String(p.created_by || "admin").toLowerCase();
    const taskLbl = String(labelSampleTaskShort(tType) || "").toLowerCase();
    const srcText = (Array.isArray(p.sources) ? p.sources : [])
      .map(
        (s) =>
          `${s.source_name || ""} ${s.dataset_name || ""} ${s.dataset_code || ""} ${
            s.compare_dataset_name || ""
          } ${s.compare_dataset_code || ""}`
      )
      .join(" ")
      .toLowerCase();
    return (
      name.includes(q) ||
      code.includes(q) ||
      desc.includes(q) ||
      owner.includes(q) ||
      taskLbl.includes(q) ||
      srcText.includes(q)
    );
  });

  if (!filtered.length) {
    wrap.innerHTML = `<div class="empty-hint">未找到符合当前筛选条件的样本工程。</div>`;
    if (pagWrap && pageInfoEl && pageCtrlEl) {
      pagWrap.classList.remove("hidden");
      pageInfoEl.textContent = `筛选 0 / ${all.length} 个工程`;
      pageCtrlEl.innerHTML = "";
    }
    return;
  }

  const pageSize = state.sampleProjectsPageSize || 8;
  const totalPages = Math.max(1, Math.ceil(filtered.length / pageSize));
  if (state.sampleProjectsPage > totalPages) state.sampleProjectsPage = totalPages;
  if (state.sampleProjectsPage < 1) state.sampleProjectsPage = 1;

  const startIdx = (state.sampleProjectsPage - 1) * pageSize;
  const pageSlice = filtered.slice(startIdx, startIdx + pageSize);

  wrap.innerHTML = pageSlice
    .map((p) => {
      const taskType = normalizeSampleTaskTypeClient(p.task_type);
      const taskShort = labelSampleTaskShort(taskType);
      const isSelected = state.activeSampleProject?.project_id === p.project_id;
      const creator = p.created_by || "admin";
      const canManage =
        isAdminUser() || (state.authenticated && creator === state.username);
      const totalCells = Number(p.total_cell_count) || 0;
      const doneCells = Number(p.completed_cell_count) || 0;
      const sampleCnt = Number(p.total_sample_count) || 0;
      const patchSize = Number(p.default_patch_size) || 512;
      const overlap = Number(p.default_overlap ?? 64);
      const hasTargetGsd =
        Number.isFinite(Number(p.target_gsd_m)) && Number(p.target_gsd_m) > 0;
      const gsdExtra = hasTargetGsd
        ? ` · 统一 ${Number(p.target_gsd_m).toFixed(2)}m`
        : "";
      const sourcesLine = `${buildSampleProjectSourcesSummary(p)} · 默认 ${patchSize}px${
        taskType === "classification" ? "" : ` (重叠 ${overlap}px)`
      }${gsdExtra}`;

      const lockHtml = p.is_frozen
        ? `<span class="ds-lock-indicator locked" title="工程已锁定固化版本">${LOCKED_VERSION_ICON}</span>`
        : `<span class="ds-lock-indicator unlocked" title="标注进行中">${UNLOCKED_VERSION_ICON}</span>`;

      const canQuickExport = doneCells > 0;
      const exportBtnHtml = canQuickExport
        ? `<button type="button" class="ds-edit-btn btn-sp-row-export" data-project-id="${escapeHtml(
            p.project_id
          )}" title="一键下载 ${escapeHtml(taskShort)} 原生标准训练集 ZIP (${patchSize}×${patchSize})" aria-label="下载训练集 ZIP">${INSP_DOWNLOAD_ICON}</button>`
        : "";
      const editBtnHtml = canManage
        ? `<button type="button" class="ds-edit-btn btn-sp-row-edit" data-project-id="${escapeHtml(
            p.project_id
          )}" title="配置工程参数与多源底图采区" aria-label="配置样本工程">${DS_EDIT_ICON}</button>`
        : "";
      const delBtnHtml = canManage
        ? `<button type="button" class="ds-delete-btn btn-sp-row-del" data-project-id="${escapeHtml(
            p.project_id
          )}" title="删除样本工程（不影响底层影像数据集）" aria-label="删除样本工程">${DS_TRASH_ICON}</button>`
        : "";

      const progressText =
        taskType === "classification"
          ? `网格 ${doneCells}/${totalCells} 格`
          : `已完成 ${doneCells}/${totalCells} 格 · 样本 ${sampleCnt}`;

      return `
        <div class="ds-list-item sp-list-item${isSelected ? " selected" : ""}" data-project-id="${escapeHtml(
          p.project_id
        )}" role="button" tabindex="0">
          <div class="ds-list-top">
            ${lockHtml}
            <span class="ds-proj-task-badge is-${escapeHtml(taskType)}">${escapeHtml(taskShort)}</span>
            <span class="ds-list-title" title="${escapeHtml(p.name)} (${escapeHtml(p.code)})">${escapeHtml(
              p.name || p.code
            )}</span>
            ${exportBtnHtml}
            ${editBtnHtml}
            ${delBtnHtml}
          </div>
          <div class="sp-list-sources-line" title="${escapeHtml(sourcesLine)}">${escapeHtml(
            sourcesLine
          )}</div>
          <div class="ds-list-meta">
            <span class="ds-meta-item" title="标注进度: ${escapeHtml(progressText)}">
              <span class="ds-meta-icon">${DS_PURPOSE_ICON}</span>
              <span>${escapeHtml(progressText)}</span>
            </span>
            <span class="ds-meta-item" title="创建用户: ${escapeHtml(creator)}${
              p.is_public ? "（开放共享）" : "（私有）"
            }">
              <span class="ds-meta-icon">${DS_USER_ICON}</span>
              <span class="ds-meta-user-text">${escapeHtml(creator)}</span>${
                p.is_public ? `<span class="ds-open-mark">开放</span>` : ""
              }
            </span>
            <span class="ds-meta-date" title="更新时间: ${escapeHtml(
              formatDsDate(p.updated_at || p.created_at)
            )}">${escapeHtml(formatDsDate(p.updated_at || p.created_at).slice(0, 10))}</span>
          </div>
        </div>
      `;
    })
    .join("");

  const byId = new Map(pageSlice.map((p) => [p.project_id, p]));

  wrap.querySelectorAll(".sp-list-item").forEach((row) => {
    row.addEventListener("click", (e) => {
      if (
        e.target.closest(".btn-sp-row-export") ||
        e.target.closest(".btn-sp-row-edit") ||
        e.target.closest(".btn-sp-row-del")
      ) {
        return;
      }
      const proj = byId.get(row.dataset.projectId);
      if (proj) activateSampleProjectFromPicker(proj);
    });
    row.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        const proj = byId.get(row.dataset.projectId);
        if (proj) activateSampleProjectFromPicker(proj);
      }
    });
  });

  wrap.querySelectorAll(".btn-sp-row-export").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const proj = byId.get(btn.dataset.projectId);
      if (!proj) return;
      const ps = Number(proj.default_patch_size) || 512;
      const ov = Number(proj.default_overlap ?? 64);
      const decloudOn = $("chk-layer-decloud") ? $("chk-layer-decloud").checked : true;
      const qs = new URLSearchParams({
        patch_size: String(ps),
        overlap: String(ov),
        skip_empty: "false",
        decloud: decloudOn ? "true" : "false",
        include_boundary: "true",
      });
      const a = document.createElement("a");
      a.href = `/api/v1/model/sample-projects/${encodeURIComponent(proj.code)}/export.zip?${qs.toString()}`;
      a.download = `${proj.code}_${proj.task_type}_${ps}x${ps}_ov${ov}.zip`;
      a.click();
    });
  });

  wrap.querySelectorAll(".btn-sp-row-edit").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const proj = byId.get(btn.dataset.projectId);
      if (proj) {
        closeModal("modal-sample-project-picker");
        openSampleProjectModal("edit", proj);
      }
    });
  });

  wrap.querySelectorAll(".btn-sp-row-del").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const proj = byId.get(btn.dataset.projectId);
      if (!proj) return;
      const ok = await showConfirmDialog({
        title: "删除样本工程",
        targetHtml: `<strong>${escapeHtml(proj.name)}</strong> <code translate="no">${escapeHtml(
          proj.code
        )}</code>`,
        message:
          "仅删除该样本工程及其归属的样本图斑与网格状态，不会影响任何底层卫星影像数据集或其他独立样本工程。",
        confirmLabel: "确认删除",
        danger: true,
      });
      if (!ok) return;
      try {
        const resp = await fetch(
          `/api/v1/model/sample-projects/${encodeURIComponent(proj.project_id)}`,
          { method: "DELETE" }
        );
        const data = await resp.json().catch(() => ({}));
        if (!resp.ok) {
          showToast(data.error || "删除样本工程失败");
          return;
        }
        if (state.activeSampleProject?.project_id === proj.project_id) {
          state.activeSampleProject = null;
          state.activeSampleSourceId = null;
          if (state.activeMosaicDatasetCode) {
            await loadActiveDatasetSamplesAndAssets(state.activeMosaicDatasetCode);
          }
        }
        showToast(`已删除样本工程「${proj.name}」`);
        await loadAllSampleProjects({ preservePage: true });
      } catch (err) {
        showToast(`删除样本工程异常: ${err}`);
      }
    });
  });

  if (pagWrap && pageInfoEl && pageCtrlEl) {
    pagWrap.classList.remove("hidden");
    pageInfoEl.textContent =
      q || taskFilter !== "all"
        ? `匹配 ${filtered.length} 个 · 第 ${state.sampleProjectsPage}/${totalPages} 页`
        : `共 ${filtered.length} 个 · 第 ${state.sampleProjectsPage}/${totalPages} 页`;
    pageCtrlEl.innerHTML = buildCompactPaginationHtml(
      state.sampleProjectsPage,
      totalPages,
      "data-sp-page"
    );
    pageCtrlEl.querySelectorAll(".ds-page-btn").forEach((b) => {
      b.addEventListener("click", () => {
        const nextP = Number(b.dataset.spPage);
        if (
          Number.isFinite(nextP) &&
          nextP >= 1 &&
          nextP <= totalPages &&
          nextP !== state.sampleProjectsPage
        ) {
          state.sampleProjectsPage = nextP;
          renderSampleProjectsListAndPagination();
          wrap.scrollTop = 0;
        }
      });
    });
  }
}

function syncDatasetsSidebarVisibility({ skipResize = false } = {}) {
  const activeTab = document.querySelector(".tab.active")?.dataset.tab;
  const inDatasetsTab = activeTab === "datasets";
  const inSampleProjectsTab = activeTab === "sample-projects";
  const inFullEarthWorkspace = inDatasetsTab || inSampleProjectsTab;
  $("hud-datasets-actions")?.classList.toggle("hidden", !inDatasetsTab);
  $("hud-sample-projects-actions")?.classList.toggle("hidden", !inSampleProjectsTab);
  $("hud-datasets-div")?.classList.toggle("hidden", !inFullEarthWorkspace);
  // 数据集与样本工程标签页全程保持全幅地球画布，检查器卡片与标绘工具浮动在地图上方，切换不触发地球 iframe 重排闪烁
  const hideSidebar = inFullEarthWorkspace;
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
    if (tabName === "datasets" && !state.activeMosaicDatasetCode) {
      openDatasetPickerModal();
    } else if (tabName === "sample-projects" && !state.activeSampleProject) {
      openSampleProjectPickerModal();
    }
    return;
  }
  const prevCollapsed = state.datasetsSidebarCollapsed;
  const nextCollapsed = tabName === "datasets" || tabName === "sample-projects";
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
  if (tabName === "sample-projects") loadAllSampleProjects({ preservePage: false });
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

  $("modal-dataset-picker")?.addEventListener("click", (e) => {
    if (e.target === $("modal-dataset-picker") && state.datasetPickerSelectMode) {
      closeModal("modal-dataset-picker");
    }
  });
  document.addEventListener(
    "keydown",
    (e) => {
      if (e.key === "Escape") {
        const pickerModal = $("modal-dataset-picker");
        if (pickerModal && !pickerModal.classList.contains("hidden") && state.datasetPickerSelectMode) {
          e.preventDefault();
          e.stopPropagation();
          closeModal("modal-dataset-picker");
        }
      }
    },
    true
  );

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
  $("btn-system-logs")?.addEventListener("click", () => {
    setUserMenuOpen(false);
    openSystemLogsModal();
  });
  bindSystemLogsModalEvents();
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
    const stacRegPop = $("stac-region-suggest-popover");
    if (
      stacRegPop &&
      !stacRegPop.hidden &&
      !stacRegPop.contains(e.target) &&
      !e.target.closest("#stac-aoi-input-wrap")
    ) {
      closeStacRegionSuggestPopover();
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
    const layersWrap = $("hud-layers-dropdown");
    if (layersWrap && !layersWrap.contains(e.target)) {
      closeHudLayersPopover();
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      if (sharedUserPickerState.open) {
        closeSharedUserPicker();
        return;
      }
      if (state.dsSampleTool && state.dsSampleTool !== "none") {
        setDatasetSampleTool("none");
        return;
      }
      if (state.drawAoiActive) {
        const restoreStacModal = Boolean(state.drawAoiReturnToStacSync);
        state.drawAoiReturnToStacSync = false;
        setDrawAoiMode(false);
        if (restoreStacModal) {
          openModal("modal-system-params");
          switchSystemParamsTab("catalog-sync");
        }
        return;
      }
      if (!$("zh-dt-popover")?.hidden) {
        closeZhDateTimePicker();
        return;
      }
      if (!$("stac-region-suggest-popover")?.hidden) {
        closeStacRegionSuggestPopover();
        return;
      }
      if (state.pixelProbeActive) {
        setPixelProbeMode(false);
      }
      if (state.transectActive) {
        setSpatialTransectMode(false);
      }
      setUserMenuOpen(false);
      setMetaPanelOpen(false);
      closeZhDateTimePicker();
      closeRegionSuggestPopover();
      closeMapGotoHistoryPopover();
      closeHudLayersPopover();
      $("basemap-popover")?.classList.add("hidden");
      if (!$("modal-public-source")?.classList.contains("hidden")) {
        closeModal("modal-public-source");
        return;
      }
      if (!$("modal-sample-custom-class")?.classList.contains("hidden")) {
        closeModal("modal-sample-custom-class");
        return;
      }
      if (!$("modal-sample-label-classes")?.classList.contains("hidden")) {
        closeModal("modal-sample-label-classes");
        return;
      }
      const topModals = [
        "modal-login",
        "modal-password",
        "modal-dataset",
        "modal-edit-dataset",
        "modal-sample-project",
        "modal-export-sample-patches",
        "modal-sp-batch-add-grid",
        "modal-sp-assign-grid",
        "modal-json",
        "modal-pull",
        "modal-review-job",
        "modal-delete-dataset",
        "modal-users",
        "modal-user-profile",
        "modal-system-params",
        "modal-system-logs",
      ];
      const hadOpenTopModal = topModals.some((id) => !$(id)?.classList.contains("hidden"));
      topModals.forEach(closeModal);
      if (!hadOpenTopModal) {
        closeModal("modal-dataset-picker");
        closeModal("modal-sample-project-picker");
      }
    }
  });

  initAdminRegionAutocomplete();
  initStacSyncSpatialAutocomplete();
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
    openAddToDatasetModal({ source: "search" });
  });
  $("btn-ingest-select-all")?.addEventListener("click", () => {
    const ids = getSelectableIngestItemIds();
    if (!ids.length) return;
    ids.forEach((id) => state.ingestSelectedIds.add(id));
    if ($("jobs-list")) $("jobs-list")._lastJobsHtml = null;
    renderIngestJobsListAndPagination();
  });
  $("btn-ingest-unselect-all")?.addEventListener("click", () => {
    if (!state.ingestSelectedIds.size) return;
    state.ingestSelectedIds.clear();
    if ($("jobs-list")) $("jobs-list")._lastJobsHtml = null;
    renderIngestJobsListAndPagination();
  });
  $("btn-ingest-add-ds")?.addEventListener("click", () => {
    openAddToDatasetModal({ source: "ingest" });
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
      defaultPermission: "10",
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
    const rawPerm = $("user-picker-perm")?.value || "";
    const permission =
      sharedUserPickerState.permMode === "sample-project"
        ? serializeSampleProjectPermSet(parseSampleProjectPermString(rawPerm || "100"))
        : serializeDatasetPermSet(parseDatasetPermString(rawPerm || "10"));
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
      setJobFilterAndReload(pill.dataset.jobFilter || "QUEUED");
    });
  });

  document.querySelectorAll(".ingest-kpi-card").forEach((card) => {
    card.addEventListener("click", () => {
      const rawFilter = card.dataset.jobFilter || "QUEUED";
      let targetFilter = rawFilter;
      if (rawFilter === "PENDING") {
        const sum = state.ingestStats?.summary || {};
        const rcv = Number(sum.receiving_count) || 0;
        const qd = Number(sum.queued_count) || 0;
        targetFilter = rcv > 0 && qd === 0 ? "RECEIVING" : "QUEUED";
      }
      const alreadyOnCard =
        state.ingestJobFilter === targetFilter ||
        (rawFilter === "PENDING" &&
          (state.ingestJobFilter === "QUEUED" || state.ingestJobFilter === "RECEIVING"));
      setJobFilterAndReload(alreadyOnCard ? "NORMALIZING" : targetFilter);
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
  $("btn-open-sample-project-picker")?.addEventListener("click", openSampleProjectPickerModal);
  $("btn-sp-create-new")?.addEventListener("click", () => {
    closeModal("modal-sample-project-picker");
    openSampleProjectModal("create");
  });
  $("btn-sp-picker-new")?.addEventListener("click", () => {
    closeModal("modal-sample-project-picker");
    openSampleProjectModal("create");
  });
  $("modal-sample-project-picker")?.addEventListener("click", (e) => {
    if (e.target === $("modal-sample-project-picker")) {
      closeModal("modal-sample-project-picker");
    }
  });
  document.querySelectorAll(".sp-task-filter-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const nextFilter = btn.dataset.spFilter || "all";
      if (state.sampleProjectsTaskFilter === nextFilter) return;
      state.sampleProjectsTaskFilter = nextFilter;
      state.sampleProjectsPage = 1;
      document.querySelectorAll(".sp-task-filter-btn").forEach((b) => {
        b.classList.toggle("active", (b.dataset.spFilter || "all") === nextFilter);
      });
      renderSampleProjectsListAndPagination();
    });
  });
  const spQueryInp = $("sp-index-query");
  const spQueryClear = $("btn-sp-query-clear");
  if (spQueryInp) {
    spQueryInp.addEventListener("input", () => {
      state.sampleProjectsQuery = spQueryInp.value;
      state.sampleProjectsPage = 1;
      spQueryClear?.classList.toggle("hidden", !spQueryInp.value.trim());
      renderSampleProjectsListAndPagination();
    });
  }
  spQueryClear?.addEventListener("click", () => {
    if (spQueryInp) spQueryInp.value = "";
    state.sampleProjectsQuery = "";
    state.sampleProjectsPage = 1;
    spQueryClear.classList.add("hidden");
    renderSampleProjectsListAndPagination();
    spQueryInp?.focus();
  });
  $("btn-close-dataset-sidebar")?.addEventListener("click", exitDatasetMosaic);
  $("btn-close-sample-project-card")?.addEventListener("click", exitSampleProjectWorkspace);
  document.querySelectorAll("[data-sp-insp-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      switchSampleProjectInspectorTab(btn.dataset.spInspTab || "work");
    });
  });
  $("btn-sp-manage-sources")?.addEventListener("click", () => {
    if (state.activeSampleProject) {
      openSampleProjectModal("edit", state.activeSampleProject);
    }
  });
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

  $("btn-hud-layers-toggle")?.addEventListener("click", (e) => {
    e.stopPropagation();
    const pop = $("hud-layers-popover");
    const btn = $("btn-hud-layers-toggle");
    if (!pop) return;
    const willOpen = pop.classList.contains("hidden");
    pop.classList.toggle("hidden", !willOpen);
    btn?.setAttribute("aria-expanded", willOpen ? "true" : "false");
  });
  $("chk-layer-mvt").addEventListener("change", () => {
    updateHudLayersSummary();
    syncEarthVectorScene();
  });
  $("chk-layer-quicklook").addEventListener("change", () => {
    updateHudLayersSummary();
    applyActiveRasterLayers();
  });
  $("chk-layer-cog").addEventListener("change", () => {
    updateHudLayersSummary();
    applyActiveRasterLayers();
  });
  $("chk-layer-decloud")?.addEventListener("change", () => {
    updateHudLayersSummary();
    if (getActiveChangeDetectionPair()) {
      syncEarthBaseLayers();
    }
    applyActiveRasterLayers();
  });
  updateHudLayersSummary();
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
  $("btn-layer-probe")?.addEventListener("click", () => {
    setPixelProbeMode(!state.pixelProbeActive);
  });
  $("btn-layer-transect")?.addEventListener("click", () => {
    setSpatialTransectMode(!state.transectActive);
  });
  $("btn-close-probe-card")?.addEventListener("click", () => {
    setPixelProbeMode(false);
    $("map-probe-card")?.classList.add("hidden");
    state.probePinCoords = null;
    syncEarthVectorScene();
  });
  $("btn-close-transect-card")?.addEventListener("click", () => {
    setSpatialTransectMode(false);
    clearSpatialTransectState();
  });
  $("btn-transect-clear")?.addEventListener("click", () => {
    state.transectStartPt = null;
    state.transectCoords = null;
    state.transectReport = null;
    state.transectHoverPt = null;
    if (!state.transectActive) {
      setSpatialTransectMode(true);
    }
    if ($("map-transect-summary")) {
      $("map-transect-summary").textContent = "请在影像上依次点击起点 A 与终点 B";
    }
    renderTransectChart();
    syncEarthVectorScene();
  });
  $("sel-transect-metric")?.addEventListener("change", () => {
    renderTransectChart();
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

  document.querySelectorAll("#cd-raster-target-group [data-cd-style-target]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const nextTarget = btn.dataset.cdStyleTarget || "both";
      state.cdStyleTarget = nextTarget;
      if (nextTarget === "t1") {
        writeHudRasterStyleInputs(state.cdStyleT1);
      } else {
        writeHudRasterStyleInputs(state.cdStyleT2);
      }
      syncCdRasterTargetUi();
    });
  });

  $("sel-band-preset").addEventListener("change", (e) => {
    const val = e.target.value;
    const isCustom = val === "custom";
    $("inp-custom-bands").classList.toggle("hidden", !isCustom);
    const stretchSel = $("sel-stretch-preset");
    if (stretchSel) {
      const curStretch = stretchSel.value;
      if (val.startsWith("sar_")) {
        if (curStretch === "s2" || curStretch.startsWith("minmax:")) {
          stretchSel.value = val === "sar_water" ? "sar_water" : "sar";
        }
      } else if (curStretch.startsWith("sar")) {
        stretchSel.value = "";
      }
    }
    if (!isCustom) applyHudRasterStyleChange();
  });
  $("inp-custom-bands").addEventListener("change", () => applyHudRasterStyleChange());
  $("sel-stretch-preset").addEventListener("change", () => applyHudRasterStyleChange());

  $("btn-basemap-cfg").addEventListener("click", (e) => {
    e.stopPropagation();
    const pop = $("basemap-popover");
    const willShow = pop.classList.contains("hidden");
    pop.classList.toggle("hidden", !willShow);
    if (willShow) {
      updateCustomBasemapPopoverUi();
    }
  });

  const applyCustomBasemapFromInputs = ({ closePopover = true } = {}) => {
    let rawUrl = ($("inp-custom-basemap-url")?.value || "").trim();
    const rawName = ($("inp-custom-basemap-name")?.value || "").trim() || "自定义地图";
    const maxLevel = Math.min(
      22,
      Math.max(2, Number($("inp-custom-basemap-maxz")?.value) || 19)
    );
    const tkInputVal = ($("inp-tianditu-tk")?.value || "").trim();
    if (tkInputVal) {
      state.tiandituTk = tkInputVal;
      localStorage.setItem(EARTH_TIANDITU_TK_STORAGE_KEY, tkInputVal);
    } else if (rawUrl.includes("tianditu.gov.cn")) {
      const m = /[?&]tk=([a-zA-Z0-9_-]{16,64})/.exec(rawUrl);
      if (m && !m[1].includes("tk")) {
        state.tiandituTk = m[1];
        localStorage.setItem(EARTH_TIANDITU_TK_STORAGE_KEY, m[1]);
        if ($("inp-tianditu-tk")) $("inp-tianditu-tk").value = m[1];
      }
    }

    if (!rawUrl) {
      updateCustomBasemapPopoverUi("请先填写瓦片 URL 模板", { syncInputs: false });
      $("inp-custom-basemap-url")?.focus();
      return false;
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
      return false;
    }
    if (isTiandituBasemapUrl(rawUrl)) {
      $("wrap-tianditu-tk")?.classList.remove("hidden");
      const effectiveTk = (state.tiandituTk || tkInputVal || "").trim();
      const hasEmbeddedRealTk =
        /[?&]tk=([a-zA-Z0-9_-]{16,64})/.test(rawUrl) && !rawUrl.includes("{tk}");
      if (!effectiveTk && !hasEmbeddedRealTk) {
        updateCustomBasemapPopoverUi(
          "天地图官方接口需填写免费申请的浏览器端 Key (tk)，填好后点「保存并应用」",
          { syncInputs: false }
        );
        $("inp-tianditu-tk")?.focus();
        return false;
      }
      if (effectiveTk && rawUrl.includes("{tk}")) {
        rawUrl = rawUrl.replace(/\{tk\}/g, effectiveTk);
        if ($("inp-custom-basemap-url")) {
          $("inp-custom-basemap-url").value = rawUrl;
        }
      }
    }

    state.earthCustomBasemap = { url: rawUrl, name: rawName, maxLevel };
    state.earthBasemapSource = 2;
    localStorage.setItem(
      EARTH_CUSTOM_BASEMAP_STORAGE_KEY,
      JSON.stringify(state.earthCustomBasemap)
    );
    localStorage.setItem(EARTH_SOURCE_STORAGE_KEY, "2");
    syncEarthBaseLayers();
    updateCustomBasemapPopoverUi("", { syncInputs: false });
    if (closePopover) {
      $("basemap-popover").classList.add("hidden");
    }
    showToast(`已切换地球底图：${rawName}`);
    return true;
  };

  $("btn-apply-custom-basemap")?.addEventListener("click", () =>
    applyCustomBasemapFromInputs({ closePopover: true })
  );
  $("btn-close-basemap-popover")?.addEventListener("click", () => {
    $("basemap-popover")?.classList.add("hidden");
  });
  $("inp-custom-basemap-url")?.addEventListener("input", () => {
    const cur = ($("inp-custom-basemap-url")?.value || "").trim();
    $("wrap-tianditu-tk")?.classList.toggle("hidden", !isTiandituBasemapUrl(cur));
  });
  $("inp-custom-basemap-url")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      applyCustomBasemapFromInputs({ closePopover: true });
    }
  });
  $("inp-tianditu-tk")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      applyCustomBasemapFromInputs({ closePopover: true });
    }
  });

  document.querySelectorAll(".link-preset-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const pName = btn.dataset.presetName || "自定义地图";
      const pMaxz = btn.dataset.presetMaxz || "19";
      let pUrl = btn.dataset.presetUrl || "";
      const isTdt = btn.dataset.presetProvider === "tianditu" || isTiandituBasemapUrl(pUrl);
      const savedTk = (($("inp-tianditu-tk")?.value || state.tiandituTk) || "").trim();
      if (isTdt && savedTk && pUrl.includes("{tk}")) {
        pUrl = pUrl.replace(/\{tk\}/g, savedTk);
      }
      if ($("inp-custom-basemap-name")) {
        $("inp-custom-basemap-name").value = pName;
      }
      if ($("inp-custom-basemap-maxz")) {
        $("inp-custom-basemap-maxz").value = pMaxz;
      }
      if ($("inp-custom-basemap-url")) {
        $("inp-custom-basemap-url").value = pUrl;
      }
      $("wrap-tianditu-tk")?.classList.toggle("hidden", !isTdt);
      // 免 Key 预设或已配置好天地图 tk 时，点击即一键实时切换底图（保持面板可连续对比不同底图）
      applyCustomBasemapFromInputs({ closePopover: false });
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
        nextSrc === 0 ? "已切换至 ImageBot 全球卫星影像" : "已切换至 OpenStreetMap 街道底图"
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
  bindDatasetSamplesAndInferencesEvents();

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
    } else if (act === "remote-pull-config") {
      if (isAdminUser()) openSystemParamsModal("remote-pull");
    } else if (act === "filter-receiving") {
      setJobFilterAndReload("RECEIVING");
    } else if (act === "filter-review") {
      setJobFilterAndReload("NEEDS_REVIEW");
    } else if (act === "filter-queue") {
      setJobFilterAndReload("QUEUED");
    } else if (act === "open-search") {
      document.querySelector('.tab[data-tab="search"]')?.click();
    }
  });
}

// ---------------- 数据集交互标绘样本与多版本解译成果前端控制器 ----------------

const DS_EYE_ON_ICON =
  '<svg viewBox="0 0 16 16" width="13.5" height="13.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M1.4 8s2.4-4.4 6.6-4.4S14.6 8 14.6 8s-2.4 4.4-6.6 4.4S1.4 8 1.4 8Z"/><circle cx="8" cy="8" r="2.1"/></svg>';
const DS_EYE_OFF_ICON =
  '<svg viewBox="0 0 16 16" width="13.5" height="13.5" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.1 2.1l11.8 11.8"/><path d="M6.7 3.8A6.9 6.9 0 0 1 8 3.6c4.2 0 6.6 4.4 6.6 4.4a11.7 11.7 0 0 1-2.2 2.8M4.1 5.6A11.4 11.4 0 0 0 1.4 8s2.4 4.4 6.6 4.4c1.2 0 2.3-.3 3.2-.8"/></svg>';

function getActiveDatasetPermSet() {
  const info = state.activeMosaicInfo;
  if (!info) return parseDatasetPermString("read");
  if (isAdminUser() || (state.authenticated && info.createdBy === state.username)) {
    return parseDatasetPermString("owner");
  }
  return parseDatasetPermString(info.myPermission || "read");
}

function isActiveSampleProjectOwner() {
  return Boolean(
    isAdminUser() ||
      (state.authenticated &&
        state.activeSampleProject &&
        state.activeSampleProject.created_by === state.username)
  );
}

function getActiveSampleProjectPermSet() {
  const proj = state.activeSampleProject;
  if (!proj) return parseSampleProjectPermString("000");
  if (isActiveSampleProjectOwner()) {
    return parseSampleProjectPermString("owner");
  }
  const raw = proj.myPermission || state.spMyGridPermission || "000";
  return parseSampleProjectPermString(raw);
}

function canEditActiveDatasetImagery() {
  const p = getActiveDatasetPermSet();
  return p.isOwner || p.imagery_edit;
}

function canEditActiveDatasetSamples() {
  if (state.workspaceCardMode === "sample-project" && state.activeSampleProject) {
    const sp = getActiveSampleProjectPermSet();
    return sp.isOwner || sp.edit || sp.review;
  }
  if (isActiveSampleProjectOwner()) return true;
  const p = getActiveDatasetPermSet();
  return p.isOwner || p.sample_edit || p.sample_review;
}

function canReviewActiveDatasetSamples() {
  if (state.workspaceCardMode === "sample-project" && state.activeSampleProject) {
    const sp = getActiveSampleProjectPermSet();
    return sp.isOwner || sp.review;
  }
  if (isActiveSampleProjectOwner()) return true;
  const p = getActiveDatasetPermSet();
  return p.isOwner || p.sample_review;
}

function canExportActiveDatasetSamples() {
  if (state.workspaceCardMode === "sample-project" && state.activeSampleProject) {
    const sp = getActiveSampleProjectPermSet();
    return sp.isOwner || sp.export;
  }
  if (isActiveSampleProjectOwner()) return true;
  const p = getActiveDatasetPermSet();
  return p.isOwner || p.sample_export;
}

function canEditActiveDataset() {
  return canEditActiveDatasetImagery();
}

function isActiveDatasetFrozen() {
  if (state.activeSampleProject) {
    return Boolean(state.activeSampleProject.is_frozen);
  }
  return Boolean(state.activeMosaicInfo?.isFrozen);
}

function getFocusedGridCell() {
  if (!state.dsFocusedGridCellId) return null;
  return (state.dsGridCells || []).find((c) => c.cell_id === state.dsFocusedGridCellId) || null;
}

function getFocusedGridCellEditStatus() {
  const taskType = getActiveSampleTaskType();
  const cell = getFocusedGridCell();
  const baseWrite = canEditActiveDatasetSamples() && !isActiveDatasetFrozen();
  if (!baseWrite) {
    return {
      hasCell: Boolean(cell),
      cell,
      editable: false,
      reason: isActiveDatasetFrozen() ? "当前样本工程已锁定版本" : "当前账号无样本编辑权限",
    };
  }
  if (taskType === "classification") {
    return { hasCell: Boolean(cell), cell, editable: true, reason: "" };
  }
  if (!cell) {
    return {
      hasCell: false,
      cell: null,
      editable: false,
      reason: "请先在地图或左侧列表点选一个责任格后再开始编辑",
    };
  }
  if (cell.status === "APPROVED") {
    return {
      hasCell: true,
      cell,
      editable: false,
      reason: `责任格 ${cell.cell_code} 已质检审核通过（只读查看，退回待审后可编辑）`,
    };
  }
  const canManageAll = canReviewActiveDatasetSamples() || Boolean(state.dsGridCanManageAll);
  const assignee = cell.assignee ? String(cell.assignee).trim() : "";
  if (!canManageAll && assignee && assignee !== state.username) {
    return {
      hasCell: true,
      cell,
      editable: false,
      reason: `责任格 ${cell.cell_code} 已分配给 @${assignee}（当前仅只读查看）`,
    };
  }
  return { hasCell: true, cell, editable: true, reason: "" };
}

function canEditFocusedCellSamples() {
  return getFocusedGridCellEditStatus().editable;
}

function touchFocusedGridCellTimestamp() {
  const fc = getFocusedGridCell();
  if (fc) {
    fc.updated_at = new Date().toISOString();
  }
}

function syncFocusedCellLocalSampleCounts(deltaTotal = 0, { touchTimestamp = true } = {}) {
  if (touchTimestamp) {
    touchFocusedGridCellTimestamp();
  }
  if (Number.isFinite(deltaTotal) && deltaTotal !== 0) {
    state.dsSourceTotalSampleCount = Math.max(
      0,
      (Number(state.dsSourceTotalSampleCount) || 0) + deltaTotal
    );
  }
  const fc = getFocusedGridCell();
  if (!fc || !Array.isArray(fc.core_bbox) || fc.core_bbox.length !== 4) return;
  const [cw, cs, ce, cn] = fc.core_bbox;
  let cnt = 0;
  for (const s of state.dsSamples || []) {
    if (!s || s.feature_kind === "ROI_BOX") continue;
    const b = Array.isArray(s.bbox) && s.bbox.length === 4 ? s.bbox : computeGeojsonGeometryBbox(s.geometry);
    if (!b || !(b[2] < cw || b[0] > ce || b[3] < cs || b[1] > cn)) {
      cnt += 1;
    }
  }
  fc.annotation_count = cnt;
}

function withSampleProjectQuery(baseUrl) {
  const proj = state.activeSampleProject;
  if (!proj || !proj.project_id) return baseUrl;
  const src = getActiveSampleProjectSource();
  const sep = baseUrl.includes("?") ? "&" : "?";
  const parts = [`project_id=${encodeURIComponent(proj.project_id)}`];
  if (src && src.source_id) {
    parts.push(`source_id=${encodeURIComponent(src.source_id)}`);
  }
  return `${baseUrl}${sep}${parts.join("&")}`;
}

function withSampleProjectCellQuery(baseUrl) {
  const url = withSampleProjectQuery(baseUrl);
  if (!state.dsFocusedGridCellId) return url;
  const sep = url.includes("?") ? "&" : "?";
  return `${url}${sep}cell_id=${encodeURIComponent(state.dsFocusedGridCellId)}`;
}

function activeSampleProjectBodyFields() {
  const proj = state.activeSampleProject;
  if (!proj || !proj.project_id) return {};
  const src = getActiveSampleProjectSource();
  const out = { project_id: proj.project_id };
  if (src && src.source_id) {
    out.source_id = src.source_id;
  }
  if (state.dsFocusedGridCellId) {
    out.cell_id = state.dsFocusedGridCellId;
  }
  return out;
}

function labelSampleTaskShort(taskType) {
  switch (normalizeSampleTaskTypeClient(taskType)) {
    case "detection":
      return "目标检测";
    case "change_detection":
      return "变化检测";
    case "classification":
      return "场景分类";
    default:
      return "地物分割";
  }
}

const TASK_ALLOWED_TOOLS = {
  segmentation: [
    "none",
    "box-select",
    "polygon",
    "rot-rect",
    "rect",
    "road-line",
    "lasso",
    "magic-wand",
    "modify",
    "split",
    "erase",
    "clone",
    "pick-grid",
  ],
  detection: ["none", "box-select", "obb-rect", "rect", "modify", "clone", "pick-grid"],
  change_detection: [
    "none",
    "box-select",
    "polygon",
    "rot-rect",
    "lasso",
    "magic-wand",
    "modify",
    "split",
    "erase",
    "clone",
    "pick-grid",
  ],
  classification: ["none", "cls-paint", "cls-box", "cls-erase", "pick-grid"],
};

function setFloatIconTip(el, tip) {
  if (!el || !tip) return;
  el.dataset.tip = tip;
  el.setAttribute("aria-label", tip);
}

function syncSampleToolbarForActiveTask() {
  const taskType = getActiveSampleTaskType();
  const tagEl = $("ds-float-task-tag");
  if (tagEl) {
    const tagLabels = {
      segmentation: "分割",
      detection: "检测",
      change_detection: "变化",
      classification: "分类",
    };
    tagEl.textContent = tagLabels[taskType] || "工具";
  }

  document.querySelectorAll("#ds-sample-floating-dock [data-task-modes]").forEach((el) => {
    const modes = String(el.dataset.taskModes || "")
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    el.classList.toggle("hidden", !modes.includes(taskType));
  });

  const allowed = TASK_ALLOWED_TOOLS[taskType] || TASK_ALLOWED_TOOLS.segmentation;
  if (state.dsSampleTool !== "none" && !allowed.includes(state.dsSampleTool)) {
    setDatasetSampleTool("none");
  }

  const swipeBtn = $("btn-ds-cd-swipe-toggle");
  if (swipeBtn) {
    swipeBtn.classList.toggle("active", Boolean(state.overlaySwipeEnabled));
    setFloatIconTip(
      swipeBtn,
      state.overlaySwipeEnabled
        ? "T1↔T2 双时相卷帘：已开启（点击关闭）"
        : "T1↔T2 双时相卷帘拉动对比（点击开启）"
    );
  }
  const blinkBtn = $("btn-ds-cd-blink-toggle");
  if (blinkBtn) {
    blinkBtn.classList.toggle("active", Boolean(state.cdBlinkShowT1Only));
    setFloatIconTip(
      blinkBtn,
      state.cdBlinkShowT1Only
        ? "当前仅显示前期 T1（点击或按 Space 切回后期 T2）"
        : "同位置闪现切换前期 T1 / 后期 T2 (Space)"
    );
  }
  const diffBtn = $("btn-ds-obb-difficult-toggle");
  if (diffBtn) {
    const selObj = (state.dsSamples || []).find((s) => s.sample_id === state.dsSelectedSampleId);
    const isDiff = selObj
      ? Boolean(selObj.properties?.["cangling:difficult"])
      : Boolean(state.dsDetectionDifficult);
    diffBtn.classList.toggle("active", isDiff);
    diffBtn.disabled = !canEditFocusedCellSamples();
    setFloatIconTip(
      diffBtn,
      isDiff
        ? "困难样本 (difficult=1)：已开启 (D)"
        : "困难样本：标记遮挡/模糊目标 difficult=1 (D)"
    );
  }
  const mlBtn = $("btn-ds-cls-multilabel-toggle");
  if (mlBtn) {
    mlBtn.classList.toggle("active", Boolean(state.dsClsMultiLabel));
    mlBtn.disabled = !canEditActiveDatasetSamples() || isActiveDatasetFrozen();
    setFloatIconTip(
      mlBtn,
      state.dsClsMultiLabel
        ? "多标签叠加模式：已开启 (M)"
        : "多标签叠加模式：已关闭 · 当前为单标签替换 (M)"
    );
  }
}

function formatSampleAreaText(areaM2) {
  const m2 = Number(areaM2) || 0;
  if (m2 <= 0.01) return "点位";
  if (m2 >= 1_000_000) {
    return `${(m2 / 1_000_000).toFixed(2)} km²`;
  }
  if (m2 >= 666.67) {
    const mu = m2 / 666.6667;
    return `${mu.toFixed(1)} 亩 (${Math.round(m2)} m²)`;
  }
  return `${m2 >= 100 ? Math.round(m2) : m2.toFixed(1)} m²`;
}

async function refreshActiveDatasetLogsQuiet() {
  const code = state.activeMosaicDatasetCode;
  if (!code) return;
  try {
    const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}/logs?limit=60`);
    if (!resp.ok) return;
    const data = await resp.json();
    if (state.activeMosaicDatasetCode !== code || !state.activeMosaicInfo) return;
    if (Array.isArray(data.logs)) {
      state.activeMosaicInfo.activityLogs = data.logs;
      if ($("ds-insp-tab-history-count")) {
        $("ds-insp-tab-history-count").textContent =
          data.logs.length > 0 ? String(data.logs.length) : "";
      }
      renderDatasetInspectorHistoryPage(data.logs);
    }
  } catch {
    // ignore background log refresh error
  }
}

async function fetchSamplesForFocusedGridCell(code = state.activeMosaicDatasetCode) {
  const seq = ++state.dsCellFetchSeq;
  const cell = getFocusedGridCell();
  const taskType = getActiveSampleTaskType();
  if (
    !code ||
    state.workspaceCardMode !== "sample-project" ||
    !cell ||
    taskType === "classification"
  ) {
    state.dsLoadingCellSamples = false;
    state.dsSamples = [];
    setSelectedSampleIds([]);
    updateDatasetSampleAndInferenceTabCounts();
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    return;
  }

  state.dsLoadingCellSamples = true;
  renderDatasetInspectorSamplesPane();
  try {
    const resp = await fetch(
      withSampleProjectQuery(
        `/api/v1/model/datasets/${encodeURIComponent(code)}/samples?cell_id=${encodeURIComponent(
          cell.cell_id
        )}`
      )
    );
    if (
      seq !== state.dsCellFetchSeq ||
      state.activeMosaicDatasetCode !== code ||
      state.dsFocusedGridCellId !== cell.cell_id
    ) {
      return;
    }
    if (resp.ok) {
      const sData = await resp.json();
      if (Array.isArray(sData.classes) && sData.classes.length > 0) {
        state.dsLabelClasses = sData.classes;
        if (!state.dsLabelClasses.some((c) => c.id === state.dsActiveClassId)) {
          const firstPos = state.dsLabelClasses.find((c) => c.id > 0) || state.dsLabelClasses[0];
          state.dsActiveClassId = firstPos ? firstPos.id : 1;
        }
      }
      state.dsSamples = Array.isArray(sData.samples)
        ? sData.samples.map(normalizeSampleRecordClient)
        : [];
      setSelectedSampleIds(getOrderedSelectedSampleIds());
      syncFocusedCellLocalSampleCounts(0, { touchTimestamp: false });
    }
  } catch (err) {
    console.warn("[fetchSamplesForFocusedGridCell]", err);
  } finally {
    if (seq === state.dsCellFetchSeq) {
      state.dsLoadingCellSamples = false;
      updateDatasetSampleAndInferenceTabCounts();
      renderDatasetInspectorSamplesPane();
      syncEarthVectorScene();
    }
  }
}

async function fetchDatasetSamplesAndGridForActiveProject(
  code,
  { autoShowLatestVector = false, reloadAssets = true } = {}
) {
  if (!code) return;
  const reqs = [
    fetch(withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/grid`)),
  ];
  if (reloadAssets) {
    reqs.push(fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}/assets`));
  }
  const [gResp, aResp] = await Promise.all(reqs);
  if (state.activeMosaicDatasetCode !== code) return;

  if (gResp.ok) {
    const gData = await gResp.json();
    if (Array.isArray(gData.classes) && gData.classes.length > 0) {
      state.dsLabelClasses = gData.classes;
      if (!state.dsLabelClasses.some((c) => c.id === state.dsActiveClassId)) {
        const firstPos = state.dsLabelClasses.find((c) => c.id > 0) || state.dsLabelClasses[0];
        state.dsActiveClassId = firstPos ? firstPos.id : 1;
      }
    } else if (Array.isArray(state.activeSampleProject?.label_classes)) {
      state.dsLabelClasses = state.activeSampleProject.label_classes;
    }
    if (gData.totalSampleCount != null) {
      state.dsSourceTotalSampleCount = Number(gData.totalSampleCount) || 0;
    }
    state.dsGridSpec = gData.spec || null;
    state.dsGridSummary = gData.summary || null;
    state.dsGridCells = Array.isArray(gData.cells) ? gData.cells : [];
    state.dsGridAssignableUsers = Array.isArray(gData.assignableUsers)
      ? gData.assignableUsers
      : [];
    state.dsGridCanManageAll = Boolean(gData.canManageAll);
    state.spMyGridPermission = gData.myPermission || null;
    state.spCanManageMembers =
      gData.canManageMembers != null
        ? Boolean(gData.canManageMembers)
        : isActiveSampleProjectOwner();
    if (Array.isArray(gData.projectMembers)) {
      state.spMembers = gData.projectMembers;
      state.spMembersOwner = state.activeSampleProject?.created_by || "admin";
    }
    if (
      state.dsFocusedGridCellId &&
      !state.dsGridCells.some((c) => c.cell_id === state.dsFocusedGridCellId)
    ) {
      state.dsFocusedGridCellId = null;
    }
  }

  // 仅当已明确选中某个责任格时才拉取与该责任格相交的样本对象；未选中责任格时不拉取、不渲染任何样本
  if (state.dsFocusedGridCellId && getActiveSampleTaskType() !== "classification") {
    await fetchSamplesForFocusedGridCell(code);
  } else {
    state.dsCellFetchSeq += 1;
    state.dsLoadingCellSamples = false;
    state.dsSamples = [];
    setSelectedSampleIds([]);
  }

  if (reloadAssets && aResp && aResp.ok) {
    const aData = await aResp.json();
    state.dsAssets = Array.isArray(aData.assets) ? aData.assets : [];
    if (autoShowLatestVector && state.dsAssets.length > 0 && state.dsVisibleAssetIds.size === 0) {
      const firstRenderable = state.dsAssets.find(
        (a) => a.data_format === "VECTOR" || a.data_format === "RASTER_MASK"
      );
      if (firstRenderable) {
        await toggleDatasetAssetOverlay(firstRenderable.asset_id, { forceOn: true, silent: true });
      }
    }
  }
}

function selectActiveSampleSourceForDataset(proj, code) {
  const sources = Array.isArray(proj?.sources) ? proj.sources : [];
  if (!sources.length) {
    state.activeSampleSourceId = null;
    return;
  }
  if (
    state.activeSampleSourceId &&
    sources.some(
      (s) =>
        s.source_id === state.activeSampleSourceId &&
        (s.dataset_code === code || s.compare_dataset_code === code)
    )
  ) {
    return;
  }
  const byT1 = sources.find((s) => s.dataset_code === code);
  if (byT1) {
    state.activeSampleSourceId = byT1.source_id;
    return;
  }
  const byT2 = sources.find((s) => s.compare_dataset_code === code);
  if (byT2) {
    state.activeSampleSourceId = byT2.source_id;
    return;
  }
  state.activeSampleSourceId = sources[0].source_id;
}

async function loadActiveDatasetSamplesAndAssets(
  code,
  { autoShowLatestVector = false, preferProjectId = null } = {}
) {
  if (!code) return;
  try {
    // 1. “数据集”模式：仅加载模型解译成果资产，不加载样本图斑或责任格，保持与样本工程彻底独立
    if (state.workspaceCardMode !== "sample-project") {
      state.dsSamples = [];
      state.dsGridCells = [];
      state.dsGridSpec = null;
      state.dsGridSummary = null;
      const aResp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}/assets`);
      if (state.activeMosaicDatasetCode !== code || state.workspaceCardMode === "sample-project") {
        return;
      }
      if (aResp.ok) {
        const aData = await aResp.json();
        state.dsAssets = Array.isArray(aData.assets) ? aData.assets : [];
        if (autoShowLatestVector && state.dsAssets.length > 0 && state.dsVisibleAssetIds.size === 0) {
          const firstRenderable = state.dsAssets.find(
            (a) => a.data_format === "VECTOR" || a.data_format === "RASTER_MASK"
          );
          if (firstRenderable) {
            await toggleDatasetAssetOverlay(firstRenderable.asset_id, {
              forceOn: true,
              silent: true,
            });
          }
        }
      }
      updateDatasetSampleAndInferenceTabCounts();
      renderDatasetInspectorInferencesPane();
      applyActiveRasterLayers();
      syncEarthVectorScene();
      return;
    }

    // 2. “样本工程”模式：刷新当前激活的样本工程元信息、当前采区样本矢量与责任网格
    const targetPid =
      preferProjectId ||
      state.pendingSampleProjectId ||
      state.activeSampleProject?.project_id ||
      null;
    state.pendingSampleProjectId = null;

    if (targetPid) {
      const pResp = await fetch(
        `/api/v1/model/sample-projects/${encodeURIComponent(targetPid)}`
      );
      if (state.activeMosaicDatasetCode !== code || state.workspaceCardMode !== "sample-project") {
        return;
      }
      if (pResp.ok) {
        const freshProj = await pResp.json();
        state.activeSampleProject = freshProj;
        selectActiveSampleSourceForDataset(freshProj, code);
        if (Array.isArray(freshProj.label_classes) && freshProj.label_classes.length > 0) {
          state.dsLabelClasses = freshProj.label_classes;
          if (!state.dsLabelClasses.some((c) => c.id === state.dsActiveClassId)) {
            const firstPos =
              state.dsLabelClasses.find((c) => c.id > 0) || state.dsLabelClasses[0];
            state.dsActiveClassId = firstPos ? firstPos.id : 1;
          }
        }
      }
    }

    await fetchDatasetSamplesAndGridForActiveProject(code, {
      autoShowLatestVector: false,
      reloadAssets: false,
    });
    if (state.activeMosaicDatasetCode !== code || state.workspaceCardMode !== "sample-project") {
      return;
    }

    updateDatasetSampleAndInferenceTabCounts();
    renderSampleProjectInspector();
    syncChangeDetectionDualCompareMode();
    applyActiveRasterLayers();
    syncEarthVectorScene();
  } catch (err) {
    console.warn("[loadActiveDatasetSamplesAndAssets]", err);
  }
}

function updateDatasetSampleAndInferenceTabCounts() {
  if ($("sp-insp-tab-work-count")) {
    const taskType = getActiveSampleTaskType();
    if (taskType === "classification") {
      const clsCnt = (state.dsGridCells || []).filter(
        (c) => Array.isArray(c.class_ids) && c.class_ids.length > 0
      ).length;
      $("sp-insp-tab-work-count").textContent = clsCnt > 0 ? String(clsCnt) : "";
    } else {
      const totalCnt = Math.max(
        (state.dsSamples || []).filter((s) => s.feature_kind !== "ROI_BOX").length,
        Number(state.dsSourceTotalSampleCount) || 0
      );
      $("sp-insp-tab-work-count").textContent = totalCnt > 0 ? String(totalCnt) : "";
    }
  }
  if ($("sp-insp-tab-sources-count")) {
    const srcCnt = Array.isArray(state.activeSampleProject?.sources)
      ? state.activeSampleProject.sources.length
      : 0;
    $("sp-insp-tab-sources-count").textContent = srcCnt > 0 ? String(srcCnt) : "";
  }
  if ($("sp-insp-tab-members-count")) {
    const memCnt = state.activeSampleProject
      ? 1 + (Array.isArray(state.spMembers) ? state.spMembers.length : 0)
      : 0;
    $("sp-insp-tab-members-count").textContent = memCnt > 0 ? String(memCnt) : "";
  }
  if ($("ds-insp-tab-inferences-count")) {
    $("ds-insp-tab-inferences-count").textContent =
      state.dsAssets.length > 0 ? String(state.dsAssets.length) : "";
  }
}

function renderSampleProjectSwitcherBar() {
  const stripWrap = $("sp-work-sources-strip");
  const sourcesBar = $("ds-sample-proj-sources-bar");
  if (!sourcesBar) return;

  const activeProj = state.activeSampleProject;
  const taskType = getActiveSampleTaskType();
  const sources = Array.isArray(activeProj?.sources) ? activeProj.sources : [];
  if (!activeProj || sources.length === 0) {
    stripWrap?.classList.add("hidden");
    sourcesBar.innerHTML = "";
    return;
  }
  stripWrap?.classList.remove("hidden");

  const hasTargetGsd =
    Number.isFinite(Number(activeProj.target_gsd_m)) && Number(activeProj.target_gsd_m) > 0;
  const activeSrc = getActiveSampleProjectSource();
  const prefixLabel =
    taskType === "change_detection"
      ? "双时相"
      : sources.length > 1
        ? `采区(${sources.length})`
        : "底图采区";
  const chipsHtml = sources
    .map((s, idx) => {
      const isAct = activeSrc && s.source_id === activeSrc.source_id;
      let text;
      if (taskType === "change_detection") {
        const t1 = s.dataset_name || s.dataset_code;
        const t2 = s.compare_dataset_name || s.compare_dataset_code;
        text = t2 ? `T1 ${t1} ↔ T2 ${t2}` : `T1 ${t1} (待绑 T2)`;
      } else {
        const lbl = s.source_name || s.label || s.dataset_name || s.dataset_code;
        text = sources.length > 1 ? `#${idx + 1} ${lbl}` : lbl;
      }
      return `<button type="button" class="ds-proj-source-chip${
        isAct ? " active" : ""
      }" data-proj-source-id="${escapeHtml(
        s.source_id
      )}" title="点击切换定位至该采区底图并进行标注">${escapeHtml(text)}</button>`;
    })
    .join("");
  const nativeGsd = Number(state.dsGridSpec?.gsd_m);
  const gsdHtml = hasTargetGsd
    ? `<span class="ds-proj-gsd-tag" title="导出训练切片时跨采区统一重采样至该地面分辨率">统一 ${Number(
        activeProj.target_gsd_m
      ).toFixed(2)}m</span>`
    : Number.isFinite(nativeGsd) && nativeGsd > 0
      ? `<span class="ds-proj-gsd-tag" title="当前采区原生地面分辨率">${nativeGsd.toFixed(
          2
        )}m/px</span>`
      : "";
  sourcesBar.innerHTML = `<span class="sp-work-source-prefix">${escapeHtml(
    prefixLabel
  )}</span>${chipsHtml}${gsdHtml}`;

  sourcesBar.querySelectorAll("[data-proj-source-id]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const sid = btn.dataset.projSourceId;
      const pickedSrc = sources.find((x) => x.source_id === sid);
      if (!pickedSrc || !activeProj) return;
      await switchActiveSampleProjectSource(pickedSrc);
    });
  });
}

async function switchActiveSampleProjectSource(pickedSrc) {
  const activeProj = state.activeSampleProject;
  if (!pickedSrc || !activeProj) return;
  state.activeSampleSourceId = pickedSrc.source_id;
  state.dsFocusedGridCellId = null;
  state.dsSamples = [];
  setSelectedSampleIds([]);
  state.dsSampleUndoStack = [];
  setDatasetSampleTool("none");
  if (pickedSrc.dataset_code && pickedSrc.dataset_code !== state.activeMosaicDatasetCode) {
    state.pendingSampleProjectId = activeProj.project_id;
    await activateDatasetMosaic(pickedSrc.dataset_code, {
      forSampleProject: true,
      preserveCamera: false,
    });
    return;
  }
  await fetchDatasetSamplesAndGridForActiveProject(state.activeMosaicDatasetCode, {
    reloadAssets: false,
  });
  updateDatasetSampleAndInferenceTabCounts();
  renderSampleProjectInspector();
  syncChangeDetectionDualCompareMode();
  applyActiveRasterLayers();
  syncEarthVectorScene();
}

function renderSampleProjectInspector() {
  const card = $("sample-project-inspector-card");
  const proj = state.activeSampleProject;
  if (!card || !proj) return;
  $("dataset-inspector-card")?.classList.add("hidden");
  card.classList.remove("hidden");

  const taskType = normalizeSampleTaskTypeClient(proj.task_type);
  const taskShort = labelSampleTaskShort(taskType);

  const lockIconEl = $("sp-insp-lock-icon");
  if (lockIconEl) {
    lockIconEl.innerHTML = proj.is_frozen ? LOCKED_VERSION_ICON : UNLOCKED_VERSION_ICON;
    lockIconEl.className = `insp-lead-icon ${proj.is_frozen ? "is-locked" : "is-draft"}`;
    lockIconEl.title = proj.is_frozen ? "工程版本已锁定固化" : "标注进行中";
  }

  const badgeEl = $("sp-insp-task-badge");
  if (badgeEl) {
    badgeEl.textContent = taskShort;
    badgeEl.className = `ds-proj-task-badge is-${taskType}`;
  }

  const titleEl = $("sp-insp-title");
  if (titleEl) {
    titleEl.textContent = proj.name || proj.code;
    titleEl.title = `${proj.name || proj.code} (${proj.code})`;
  }

  updateDatasetSampleAndInferenceTabCounts();
  switchSampleProjectInspectorTab(state.spInspectorTab || "work");

  const canManageProj = isActiveSampleProjectOwner();
  const info = state.activeMosaicInfo;
  const fitBbox =
    (Array.isArray(info?.regionBbox) && info.regionBbox.length === 4 && info.regionBbox) ||
    (Array.isArray(info?.bbox) && info.bbox.length === 4 && info.bbox) ||
    null;

  const linksEl = $("sp-insp-links");
  if (linksEl) {
    linksEl.innerHTML = `
      ${
        fitBbox
          ? `<button type="button" class="insp-icon-btn" id="btn-sp-insp-fit" aria-label="定位至当前采区范围" title="定位至当前采区影像范围">${INSP_CROSSHAIR_ICON}</button>`
          : ""
      }
      ${
        canManageProj
          ? `<button type="button" class="insp-icon-btn" id="btn-sp-insp-edit" aria-label="配置样本工程" title="配置工程参数、重采样 GSD 与多源底图采区">${DS_EDIT_ICON}</button>`
          : ""
      }
    `;
    $("btn-sp-insp-fit")?.addEventListener("click", () => {
      if (Array.isArray(info?.regionBbox) && info.regionBbox.length === 4) {
        flyEarthToBbox(info.regionBbox, { padFactor: 1.75 });
        syncEarthVectorScene();
      } else if (Array.isArray(info?.bbox) && info.bbox.length === 4) {
        flyEarthToBbox(info.bbox, { padFactor: 1.35 });
        syncEarthVectorScene();
      }
    });
    $("btn-sp-insp-edit")?.addEventListener("click", () => {
      openSampleProjectModal("edit", proj);
    });
  }

  renderDatasetInspectorSamplesPane();
  renderSampleProjectSourcesPane();
  renderSampleProjectMembersPane();
  renderSampleProjectInfoPane();
}

function renderSampleProjectSourcesPane() {
  const proj = state.activeSampleProject;
  const listEl = $("sp-insp-sources-list");
  const sumEl = $("sp-insp-sources-summary");
  const manageBtn = $("btn-sp-manage-sources");
  const scenesTitleEl = $("sp-active-source-scenes-title");
  const scenesListEl = $("sp-active-source-scenes-list");
  if (!listEl || !proj) return;

  const taskType = normalizeSampleTaskTypeClient(proj.task_type);
  const sources = Array.isArray(proj.sources) ? proj.sources : [];
  const activeSrc = getActiveSampleProjectSource();
  const canManageProj = isActiveSampleProjectOwner();
  if (manageBtn) {
    manageBtn.classList.toggle("hidden", !canManageProj);
  }
  if (sumEl) {
    sumEl.textContent =
      taskType === "change_detection"
        ? `已挂载 ${sources.length} 组双时相底图对 (T1 ↔ T2)`
        : `已挂载 ${sources.length} 个影像底图采区`;
  }

  if (!sources.length) {
    listEl.innerHTML = `<div class="ds-empty-note">尚未挂载影像底图数据集，请点击右上角「+ 管理采区」绑定底图。</div>`;
  } else {
    listEl.innerHTML = sources
      .map((s, idx) => {
        const isAct = activeSrc && s.source_id === activeSrc.source_id;
        const alias = s.source_name || s.label || "";
        let mainTitle;
        let subDatasetInfo;
        if (taskType === "change_detection") {
          const t1 = s.dataset_name || s.dataset_code;
          const t2 = s.compare_dataset_name || s.compare_dataset_code || "待绑 T2";
          mainTitle = alias ? `${alias}（T1 ${t1} ↔ T2 ${t2}）` : `T1 ${t1} ↔ T2 ${t2}`;
          subDatasetInfo = `${s.dataset_code} ↔ ${s.compare_dataset_code || "--"}`;
        } else {
          const dsTitle = s.dataset_name || s.dataset_code;
          mainTitle = alias ? `${alias} · ${dsTitle}` : `采区 #${idx + 1} · ${dsTitle}`;
          subDatasetInfo = `底图编码: ${s.dataset_code}`;
        }
        const doneC = isAct
          ? (state.dsGridCells || []).filter(
              (c) => c.status === "COMPLETED" || c.status === "APPROVED"
            ).length
          : Number(s.completed_cell_count) || 0;
        const totC = isAct
          ? (state.dsGridCells || []).length
          : Number(s.cell_count) || 0;
        const sampC = isAct
          ? (state.dsSamples || []).filter((x) => x.feature_kind !== "ROI_BOX").length
          : Number(s.sample_count) || 0;
        const metrics =
          taskType === "classification"
            ? `责任格 ${doneC}/${totC}`
            : `已完成 ${doneC}/${totC} 格 · 样本 ${sampC}`;

        return `
          <div class="sp-source-card${isAct ? " is-active" : ""}" data-sp-pick-source="${escapeHtml(
            s.source_id
          )}" role="button" tabindex="0" title="点击切换至该采区并在地图定位">
            <div class="sp-source-card-top">
              <span class="insp-dot ${isAct ? "is-local" : "is-remote"}"></span>
              <span class="sp-source-card-title">${escapeHtml(mainTitle)}</span>
              <span class="ds-badge-mini">${isAct ? "当前作业" : "点击切换"}</span>
            </div>
            <div class="sp-source-card-sub">
              <span class="is-mono" translate="no">${escapeHtml(subDatasetInfo)}</span>
              <span>·</span>
              <span>${escapeHtml(metrics)}</span>
            </div>
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll("[data-sp-pick-source]").forEach((el) => {
      el.addEventListener("click", async () => {
        const picked = sources.find((x) => x.source_id === el.dataset.spPickSource);
        if (picked) {
          await switchActiveSampleProjectSource(picked);
        }
      });
    });
  }

  // 当前激活采区的底图镶嵌单景显隐列表（只读图层开关，不污染修改原数据集）
  if (!scenesListEl) return;
  const scenes = Array.isArray(state.activeMosaicScenes) ? state.activeMosaicScenes : [];
  if (scenesTitleEl) {
    const dsLabel = state.activeMosaicDatasetName || state.activeMosaicDatasetCode || "当前采区";
    scenesTitleEl.textContent = `当前采区「${dsLabel}」参与镶嵌影像 (${scenes.length} 景)`;
  }
  if (!scenes.length) {
    scenesListEl.innerHTML = `<div class="insp-empty-row">当前底图采区暂无本地镶嵌影像</div>`;
    return;
  }
  scenesListEl.innerHTML = scenes
    .map((sc, idx) => {
      const layerNum = idx + 1;
      const sid = String(sc.id || "");
      const isHidden = Boolean(sid && state.hiddenMosaicSceneIds.has(sid));
      const titleText = formatSceneAcqDateTitle(sc.acquisition_time, sc.stac_id);
      const satPart = sc.satellite_id ? `${sc.satellite_id} · ` : "";
      const gsdStr = sc.gsd != null ? `${Number(sc.gsd).toFixed(2)} m` : "-";
      const cloudVal = sc.cloud_cover != null ? Number(sc.cloud_cover) : NaN;
      const cloudPart = Number.isFinite(cloudVal)
        ? ` · 云 ${cloudVal % 1 === 0 ? cloudVal.toFixed(0) : cloudVal.toFixed(1)}%`
        : "";
      return `
        <div class="insp-flat-row ds-scene-row-wrap${isHidden ? " is-scene-hidden" : ""}">
          <div class="ds-scene-left-prefix">
            <span class="ds-scene-order-badge${layerNum === 1 ? " is-top-layer" : ""}" translate="no">${layerNum}</span>
            <input type="checkbox" class="ds-scene-vis-chk sp-scene-vis-chk" data-sp-scene-id="${escapeHtml(
              sid
            )}" ${!isHidden ? "checked" : ""} title="标注时临时显示/隐藏该景底图图层" />
          </div>
          <button type="button" class="ds-scene-fly-hit btn-sp-scene-fly" data-sp-scene-idx="${idx}" title="点击将相机定位至该景底图范围">
            <span class="insp-dot ${sc.has_local_cog ? "is-local" : "is-remote"}"></span>
            <span class="insp-row-body">
              <span class="insp-row-top">
                <span class="insp-row-title is-mono" translate="no">${escapeHtml(titleText)}</span>
              </span>
              <span class="insp-row-sub is-mono" translate="no">${escapeHtml(
                `${satPart}${gsdStr}${cloudPart}`
              )}</span>
            </span>
          </button>
        </div>
      `;
    })
    .join("");

  scenesListEl.querySelectorAll(".sp-scene-vis-chk").forEach((chk) => {
    chk.addEventListener("change", () => {
      const sid = chk.dataset.spSceneId;
      if (!sid) return;
      if (chk.checked) state.hiddenMosaicSceneIds.delete(sid);
      else state.hiddenMosaicSceneIds.add(sid);
      renderSampleProjectSourcesPane();
      applyActiveRasterLayers();
      syncEarthVectorScene();
    });
  });

  scenesListEl.querySelectorAll(".btn-sp-scene-fly").forEach((btn) => {
    btn.addEventListener("click", () => {
      const sc = scenes[Number(btn.dataset.spSceneIdx)];
      if (sc && Array.isArray(sc.bbox) && sc.bbox.length === 4) {
        flyEarthToBbox(sc.bbox, { padFactor: 1.5 });
      }
    });
  });
}

async function quickPatchActiveSampleProject(patchFields, successMsg) {
  const proj = state.activeSampleProject;
  if (!proj) return;
  try {
    const resp = await fetch(
      `/api/v1/model/sample-projects/${encodeURIComponent(proj.project_id)}`,
      {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(patchFields),
      }
    );
    const updated = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(updated.error || "更新样本工程状态失败");
      return;
    }
    state.activeSampleProject = updated;
    showToast(successMsg);
    renderSampleProjectInspector();
    loadAllSampleProjects({ preservePage: true });
  } catch (err) {
    showToast(`更新样本工程异常: ${err}`);
  }
}

function renderSampleProjectInfoPane() {
  const gridEl = $("sp-insp-meta-grid");
  const proj = state.activeSampleProject;
  if (!gridEl || !proj) return;

  const taskType = normalizeSampleTaskTypeClient(proj.task_type);
  const taskShort = labelSampleTaskShort(taskType);
  const formatDescMap = {
    segmentation: "语义/实例分割（images/ + masks/ + boundaries/ 三值防粘连边界）",
    detection: "有向/水平目标检测（YOLO-OBB + DOTA + COCO）",
    change_detection: "双时相变化检测（LEVIR-CD 标准 A/ + B/ + label/）",
    classification: "场景多标签/单标签分类（PyTorch ImageFolder + labels.csv）",
  };
  const canManageProj = isActiveSampleProjectOwner();
  const patchSize = Number(proj.default_patch_size) || 512;
  const overlap = Number(proj.default_overlap ?? 64);
  const hasTargetGsd =
    Number.isFinite(Number(proj.target_gsd_m)) && Number(proj.target_gsd_m) > 0;
  const gsdHtml = hasTargetGsd
    ? `<strong class="insp-mono-num">统一 ${Number(proj.target_gsd_m).toFixed(2)} m/px</strong>`
    : `<span class="insp-dim">跟随各挂载采区原生分辨率</span>`;

  const classes = Array.isArray(state.dsLabelClasses) ? state.dsLabelClasses : [];
  const classesHtml = classes.length
    ? `<div class="sp-info-class-list">${classes
        .map((c) => {
          const ic = resolveClassNerdIcon(c);
          const col = escapeHtml(c.color || "#2ecc71");
          return `<span class="sp-info-class-chip" title="全局/类别 ID=${c.id} (${escapeHtml(
            c.key || ""
          )})"><span class="ds-class-icon-badge" style="--cls-color:${col}"><i class="nf-icon" aria-hidden="true">${escapeHtml(
            ic
          )}</i></span><span>${escapeHtml(
            c.name
          )}</span><span class="ds-class-id-badge" translate="no">#${c.id}</span></span>`;
        })
        .join("")}</div>`
    : `<span class="insp-dim">未定义类别</span>`;

  const sourcesCnt = Array.isArray(proj.sources) ? proj.sources.length : 0;
  const doneCells = Number(proj.completed_cell_count) || 0;
  const totalCells = Number(proj.total_cell_count) || 0;
  const totalSamples = Number(proj.total_sample_count) || 0;
  const progressHtml =
    taskType === "classification"
      ? `已完成 <strong class="insp-mono-num">${doneCells} / ${totalCells}</strong> 格`
      : `责任格 <strong class="insp-mono-num">${doneCells} / ${totalCells}</strong> <span class="insp-sep">·</span> 累计样本 <strong class="insp-mono-num">${totalSamples}</strong> 条`;

  const creator = proj.created_by || "admin";
  const createdAtStr = formatDsDate(proj.created_at) || "";
  const visBadge = proj.is_public
    ? ` <span class="ds-open-mark">· 开放共享</span>`
    : ` <span class="insp-dim">· 私有</span>`;
  const toggleVisBtn = canManageProj
    ? `<button type="button" id="btn-sp-quick-toggle-public" class="insp-row-toggle-btn">${
        proj.is_public ? "设为私有" : "设为共享"
      }</button>`
    : "";
  const toggleLockBtn = canManageProj
    ? `<button type="button" id="btn-sp-quick-toggle-lock" class="insp-row-toggle-btn">${
        proj.is_frozen ? "解锁" : "锁定"
      }</button>`
    : "";

  const codeCopyHtml = `<button type="button" id="btn-sp-copy-code" class="insp-inline-copy" translate="no" title="点击复制样本工程编码">${escapeHtml(
    proj.code
  )} ${INSP_COPY_ICON}</button>`;

  gridEl.innerHTML = `
    <dt>工程编码</dt>
    <dd>${codeCopyHtml}</dd>
    <dt>任务范式</dt>
    <dd><span class="ds-proj-task-badge is-${escapeHtml(taskType)}">${escapeHtml(
      taskShort
    )}</span> <span class="insp-dim">${escapeHtml(formatDescMap[taskType] || "")}</span></dd>
    <dt>样本类别</dt>
    <dd>${classesHtml}</dd>
    <dt>默认切片</dt>
    <dd>${escapeHtml(`${patchSize} × ${patchSize} px`)}${
      taskType === "classification"
        ? ""
        : ` <span class="insp-dim">（重叠 ${escapeHtml(String(overlap))} px）</span>`
    }</dd>
    <dt>分辨率策略</dt>
    <dd>${gsdHtml}</dd>
    <dt>挂载底图</dt>
    <dd>${escapeHtml(buildSampleProjectSourcesSummary(proj))} <span class="insp-dim">（共 ${sourcesCnt} 组）</span></dd>
    <dt>总体进度</dt>
    <dd>${progressHtml}</dd>
    <dt>创建信息</dt>
    <dd class="insp-dd-row"><span class="insp-dd-row-main">${escapeHtml(
      creator
    )}${visBadge} <span class="insp-dim insp-mono-num">${escapeHtml(
      createdAtStr
    )}</span></span>${toggleVisBtn}</dd>
    <dt>版本状态</dt>
    <dd class="insp-dd-row"><span class="insp-dd-row-main">${
      proj.is_frozen
        ? "已锁定固化（只读保护）"
        : '<span class="insp-dim">标注进行中（可编辑样本与派单）</span>'
    }</span>${toggleLockBtn}</dd>
    ${proj.description ? `<dt>工程说明</dt><dd>${escapeHtml(proj.description)}</dd>` : ""}
  `;

  $("btn-sp-copy-code")?.addEventListener("click", async () => {
    await navigator.clipboard.writeText(proj.code);
    showToast("已复制样本工程编码");
  });
  $("btn-sp-quick-toggle-public")?.addEventListener("click", async (e) => {
    e.currentTarget.disabled = true;
    await quickPatchActiveSampleProject(
      { is_public: !proj.is_public },
      !proj.is_public ? "已切换为开放共享样本工程" : "已切换为私有样本工程"
    );
  });
  $("btn-sp-quick-toggle-lock")?.addEventListener("click", async (e) => {
    e.currentTarget.disabled = true;
    await quickPatchActiveSampleProject(
      { is_frozen: !proj.is_frozen },
      !proj.is_frozen ? "已锁定固化当前样本工程版本" : "已解锁样本工程，可继续标注与派单"
    );
  });
}

async function loadActiveSampleProjectMembers({ silent = false } = {}) {
  const proj = state.activeSampleProject;
  if (!proj || !proj.project_id) return;
  try {
    const resp = await fetch(
      `/api/v1/model/sample-projects/${encodeURIComponent(proj.project_id)}/members`
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      if (!silent) showToast(data.error || "读取作业人员失败");
      return;
    }
    if (state.activeSampleProject?.project_id !== proj.project_id) return;
    state.spMembersOwner = data.owner || proj.created_by || "admin";
    state.spCanManageMembers =
      data.canManage != null ? Boolean(data.canManage) : isActiveSampleProjectOwner();
    state.spMembers = Array.isArray(data.members) ? data.members : [];

    // 同步可参与分派责任格的作业人列表（创建人 + 拥有编辑或审核权限的成员）
    const assignable = [state.spMembersOwner];
    for (const m of state.spMembers) {
      const pset = parseSampleProjectPermString(m.permission);
      if ((pset.edit || pset.review) && !assignable.includes(m.username)) {
        assignable.push(m.username);
      }
    }
    state.dsGridAssignableUsers = assignable;

    updateDatasetSampleAndInferenceTabCounts();
    renderSampleProjectMembersPane();
  } catch (err) {
    if (!silent) showToast(`读取作业人员异常: ${err}`);
  }
}

function renderSampleProjectMembersPane() {
  const proj = state.activeSampleProject;
  const listEl = $("sp-insp-members-list");
  const sumEl = $("sp-insp-members-summary");
  const addBtn = $("btn-sp-add-member");
  if (!listEl || !proj) return;

  const canManage = isActiveSampleProjectOwner() || Boolean(state.spCanManageMembers);
  const members = Array.isArray(state.spMembers) ? state.spMembers : [];
  const ownerName = proj.created_by || state.spMembersOwner || "admin";
  const cells = state.dsGridCells || [];

  if (addBtn) {
    addBtn.classList.toggle("hidden", !canManage);
  }
  if (sumEl) {
    sumEl.textContent = `共 ${1 + members.length} 名作业人员（支持编辑 / 审核 / 导出三点授权）`;
  }

  const countCellsForUser = (uname) => {
    const assigned = cells.filter((c) => c.assignee === uname);
    const done = assigned.filter(
      (c) => c.status === "COMPLETED" || c.status === "APPROVED"
    ).length;
    return { total: assigned.length, done };
  };

  const ownerStats = countCellsForUser(ownerName);
  const ownerGridNote =
    ownerStats.total > 0
      ? ` · 当前采区责任格 ${ownerStats.done}/${ownerStats.total}`
      : "";

  const ownerRow = `
    <div class="ds-collab-row is-stacked-perm">
      <div class="ds-row-top">
        <div class="ds-collab-info">
          <div class="ds-collab-primary">
            <strong>${escapeHtml(ownerName)}</strong>
            <span class="ds-perm-tag is-write">创建人 · 负责人</span>
          </div>
          <div class="ds-collab-sub">拥有样本工程全部编辑、审核、导出与人员管理权限${escapeHtml(
            ownerGridNote
          )}</div>
        </div>
      </div>
      <div class="ds-perm-pills">
        ${renderSampleProjectPermPillsHtml("111", { interactive: false })}
      </div>
    </div>
  `;

  const memberRows = members.length
    ? members
        .map((m) => {
          const disp = m.display_name ? `${m.display_name} (${m.username})` : m.username;
          const sourceTag =
            m.auth_source === "oidc" ? `<span class="user-source-tag">OIDC</span>` : "";
          const st = countCellsForUser(m.username);
          const subParts = [];
          if (m.email) subParts.push(m.email);
          if (st.total > 0) subParts.push(`当前采区责任格 ${st.done}/${st.total}`);
          if (m.added_by) subParts.push(`由 ${m.added_by} 添加`);
          const canonicalPerm = serializeSampleProjectPermSet(
            parseSampleProjectPermString(m.permission)
          );
          const removeBtnHtml = canManage
            ? `<button type="button" class="btn btn-xs danger-outline btn-remove-sp-member" data-sp-member-user="${escapeHtml(
                m.username
              )}">移除</button>`
            : "";
          const pillsHtml = renderSampleProjectPermPillsHtml(canonicalPerm, {
            interactive: canManage,
            dataAttrs: `data-sp-member-perm-user="${escapeHtml(
              m.username
            )}" data-sp-member-cur-perm="${escapeHtml(canonicalPerm)}"`,
          });
          return `
            <div class="ds-collab-row is-stacked-perm">
              <div class="ds-row-top">
                <div class="ds-collab-info">
                  <div class="ds-collab-primary">
                    <strong>${escapeHtml(disp)}</strong>${sourceTag}
                  </div>
                  <div class="ds-collab-sub">${escapeHtml(
                    subParts.join(" · ") || "作业成员"
                  )}</div>
                </div>
                ${removeBtnHtml}
              </div>
              <div class="ds-perm-pills">
                ${pillsHtml}
                <span class="ds-perm-code-hint" translate="no" title="3 位权限码（编辑/审核/导出）">${escapeHtml(
                  canonicalPerm
                )}</span>
              </div>
            </div>
          `;
        })
        .join("")
    : `<div class="ds-empty-note">暂未添加其他作业人员。${
        canManage
          ? "点击右上角「+ 添加人员」选择成员并勾选（编辑、审核、导出）权限，即可在「分配责任格」中参与平均分包。"
          : ""
      }</div>`;

  listEl.innerHTML = ownerRow + memberRows;

  listEl.querySelectorAll("[data-sp-member-perm-user]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const uname = btn.dataset.spMemberPermUser;
      const curPerm = btn.dataset.spMemberCurPerm || "100";
      const clickedKey = btn.dataset.spPermPoint;
      const nextPerm = toggleSampleProjectPermPoint(curPerm, clickedKey);
      if (nextPerm === curPerm) return;
      btn.disabled = true;
      await upsertActiveSampleProjectMembers([uname], nextPerm);
    });
  });

  listEl.querySelectorAll(".btn-remove-sp-member").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const uname = btn.dataset.spMemberUser;
      if (!uname) return;
      btn.disabled = true;
      await removeActiveSampleProjectMember(uname);
    });
  });
}

async function upsertActiveSampleProjectMembers(usernames, permission) {
  const proj = state.activeSampleProject;
  if (!proj || !proj.project_id || !Array.isArray(usernames) || !usernames.length) return;
  try {
    const resp = await fetch(
      `/api/v1/model/sample-projects/${encodeURIComponent(proj.project_id)}/members`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ usernames, permission }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "更新作业人员失败");
      renderSampleProjectMembersPane();
      return;
    }
    state.spMembersOwner = data.owner || proj.created_by || "admin";
    state.spCanManageMembers = Boolean(data.canManage);
    state.spMembers = Array.isArray(data.members) ? data.members : [];

    const assignable = [state.spMembersOwner];
    for (const m of state.spMembers) {
      const pset = parseSampleProjectPermString(m.permission);
      if ((pset.edit || pset.review) && !assignable.includes(m.username)) {
        assignable.push(m.username);
      }
    }
    state.dsGridAssignableUsers = assignable;

    showToast(
      `已更新作业人员权限（${formatSampleProjectPermSummary(permission)}）：${usernames.join(", ")}`
    );
    updateDatasetSampleAndInferenceTabCounts();
    renderSampleProjectMembersPane();
    renderDatasetGridPanel();
  } catch (err) {
    showToast(`更新作业人员异常: ${err}`);
    renderSampleProjectMembersPane();
  }
}

async function removeActiveSampleProjectMember(username) {
  const proj = state.activeSampleProject;
  if (!proj || !proj.project_id || !username) return;
  try {
    const resp = await fetch(
      `/api/v1/model/sample-projects/${encodeURIComponent(
        proj.project_id
      )}/members/${encodeURIComponent(username)}`,
      { method: "DELETE" }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "移除作业人员失败");
      renderSampleProjectMembersPane();
      return;
    }
    showToast(`已移除作业人员 ${username}`);
    await loadActiveSampleProjectMembers({ silent: true });
    renderDatasetGridPanel();
  } catch (err) {
    showToast(`移除作业人员异常: ${err}`);
    renderSampleProjectMembersPane();
  }
}

function openBatchAddGridModal() {
  const proj = state.activeSampleProject;
  const code = state.activeMosaicDatasetCode;
  const spec = state.dsGridSpec;
  if (!code || !spec) return;

  const cells = state.dsGridCells || [];
  const unassignedCnt = cells.filter((c) => !c.assignee || !String(c.assignee).trim()).length;
  const taskType = getActiveSampleTaskType();
  const taskShort = labelSampleTaskShort(taskType);
  const activeSrc = getActiveSampleProjectSource();
  const srcTitle =
    activeSrc?.source_name ||
    activeSrc?.label ||
    activeSrc?.dataset_name ||
    state.activeMosaicDatasetName ||
    code;

  const sumBox = $("sp-batch-grid-summary");
  if (sumBox) {
    const gsdStr = spec.gsd_m ? `${Number(spec.gsd_m).toFixed(2)} m/px` : "--";
    sumBox.innerHTML =
      `<div><span class="ds-proj-task-badge is-${escapeHtml(
        taskType
      )}" style="margin-right:6px">${escapeHtml(taskShort)}</span><strong>${escapeHtml(
        proj ? proj.name || proj.code : srcTitle
      )}</strong></div>` +
      `<div class="muted-text" style="margin-top:4px;font-size:11.5px">当前底图采区：${escapeHtml(
        srcTitle
      )}（原生分辨率 ${escapeHtml(gsdStr)}）· 已有责任格 ${
        cells.length
      } 个（其中未分配 ${unassignedCnt} 个）</div>`;
  }

  const cfg = spec.grid_config || {};
  const stratSel = $("sel-ds-grid-strategy");
  if (stratSel) {
    if (cells.length === 0 && taskType === "classification") {
      const defPx = proj?.default_patch_size || 512;
      const cand = `fixed:${defPx === 1024 ? 1024 : 512}`;
      if (Array.from(stratSel.options).some((o) => o.value === cand)) {
        stratSel.value = cand;
      }
    } else if (cfg.grid_mode === "quadtree") {
      stratSel.value = "quadtree";
    } else {
      const cand = `fixed:${cfg.block_px || 4096}`;
      if (Array.from(stratSel.options).some((o) => o.value === cand)) {
        stratSel.value = cand;
      }
    }
  }
  const isQuad = stratSel?.value === "quadtree";
  $("wrap-ds-grid-target-objs")?.classList.toggle("hidden", !isQuad);
  if ($("inp-ds-grid-target-objs") && cfg.target_objects_per_cell) {
    $("inp-ds-grid-target-objs").value = String(cfg.target_objects_per_cell);
  }
  if ($("btn-ds-grid-clear")) {
    $("btn-ds-grid-clear").disabled = cells.length === 0;
  }

  openModal("modal-sp-batch-add-grid");
}

async function openAssignGridModal() {
  const proj = state.activeSampleProject;
  const code = state.activeMosaicDatasetCode;
  if (!code) return;

  if (proj && proj.project_id) {
    await loadActiveSampleProjectMembers({ silent: true });
  }

  const cells = state.dsGridCells || [];
  const unassignedCells = cells.filter((c) => !c.assignee || !String(c.assignee).trim());
  const assignedCnt = cells.length - unassignedCells.length;
  const activeSrc = getActiveSampleProjectSource();
  const srcTitle =
    activeSrc?.source_name ||
    activeSrc?.label ||
    activeSrc?.dataset_name ||
    state.activeMosaicDatasetName ||
    code;

  const sumBox = $("sp-assign-grid-summary");
  if (sumBox) {
    sumBox.innerHTML =
      `<div><strong>当前采区：${escapeHtml(srcTitle)}</strong></div>` +
      `<div class="muted-text" style="margin-top:4px;font-size:12px">总责任格 <strong>${
        cells.length
      }</strong> 个 · 待分配（未分配）<strong style="color:var(--accent)">${
        unassignedCells.length
      }</strong> 个 · 已分配 <strong>${assignedCnt}</strong> 个</div>`;
  }

  // 构建可选作业人员列表：样本工程创建人 + 已添加且拥有“编辑”或“审核”权限的作业人员
  const ownerName = proj?.created_by || state.spMembersOwner || state.username || "admin";
  const candidateRecords = [];
  const seen = new Set();
  const pushCandidate = (uname, displayName, roleLabel) => {
    if (!uname || seen.has(uname)) return;
    seen.add(uname);
    const curAssigned = cells.filter((c) => c.assignee === uname).length;
    candidateRecords.push({
      username: uname,
      display: displayName ? `${displayName} (@${uname})` : `@${uname}`,
      roleLabel,
      curAssigned,
    });
  };

  pushCandidate(ownerName, null, "负责人");
  for (const m of state.spMembers || []) {
    const pset = parseSampleProjectPermString(m.permission);
    if (pset.edit || pset.review) {
      pushCandidate(
        m.username,
        m.display_name || null,
        formatSampleProjectPermSummary(m.permission)
      );
    }
  }
  for (const u of state.dsGridAssignableUsers || []) {
    pushCandidate(u, null, "作业人");
  }

  const usersListEl = $("sp-assign-users-list");
  if (usersListEl) {
    usersListEl.innerHTML = candidateRecords
      .map(
        (rec) => `
          <label class="sp-assign-user-row is-checked">
            <span class="sp-assign-user-main">
              <input type="checkbox" class="chk-sp-assign-user" value="${escapeHtml(
                rec.username
              )}" checked />
              <span class="sp-assign-user-name">${escapeHtml(rec.display)}</span>
            </span>
            <span class="sp-assign-user-meta">
              <span class="ds-badge-mini">${escapeHtml(rec.roleLabel)}</span>
              <span>已领 ${rec.curAssigned} 格</span>
            </span>
          </label>
        `
      )
      .join("");

    usersListEl.querySelectorAll(".chk-sp-assign-user").forEach((chk) => {
      chk.addEventListener("change", () => {
        chk.closest(".sp-assign-user-row")?.classList.toggle("is-checked", chk.checked);
        updateAssignGridPreviewHint();
      });
    });
  }

  updateAssignGridPreviewHint();
  openModal("modal-sp-assign-grid");
}

function updateAssignGridPreviewHint() {
  const hintEl = $("sp-assign-preview-hint");
  const confirmBtn = $("btn-sp-assign-confirm");
  const cells = state.dsGridCells || [];
  const unassignedCnt = cells.filter((c) => !c.assignee || !String(c.assignee).trim()).length;
  const checkedUsers = Array.from(
    document.querySelectorAll("#sp-assign-users-list .chk-sp-assign-user:checked")
  ).map((el) => el.value);

  if (confirmBtn) {
    confirmBtn.disabled = unassignedCnt === 0 || checkedUsers.length === 0;
  }
  if (!hintEl) return;

  if (cells.length === 0) {
    hintEl.textContent = "当前采区尚无责任格，请先点击「+ 批量添加」或「点选加格」生成责任格。";
    return;
  }
  if (unassignedCnt === 0) {
    hintEl.textContent = `当前采区全部 ${cells.length} 个责任格均已分配完毕，暂无未分配责任格。`;
    return;
  }
  if (checkedUsers.length === 0) {
    hintEl.textContent = `当前共有 ${unassignedCnt} 个未分配责任格，请至少勾选 1 名作业人参与平均分配。`;
    return;
  }
  const k = checkedUsers.length;
  const minPer = Math.floor(unassignedCnt / k);
  const maxPer = Math.ceil(unassignedCnt / k);
  const perText = minPer === maxPer ? `${minPer} 格` : `${minPer} ~ ${maxPer} 格`;
  hintEl.textContent = `待分配 ${unassignedCnt} 个未分配责任格 · 已选 ${k} 名作业人 → 每人将按空间相邻区块平均分配 ${perText}`;
}

async function handleConfirmAssignUnassignedGrid() {
  const code = state.activeMosaicDatasetCode;
  if (!code) return;
  const assignees = Array.from(
    document.querySelectorAll("#sp-assign-users-list .chk-sp-assign-user:checked")
  ).map((el) => el.value);
  if (assignees.length === 0) {
    showToast("请至少勾选 1 名作业人员");
    return;
  }
  const btn = $("btn-sp-assign-confirm");
  if (btn) btn.disabled = true;
  try {
    const resp = await fetch(
      withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/grid/assign`),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          assignees,
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "分配责任格失败");
      updateAssignGridPreviewHint();
      return;
    }
    closeModal("modal-sp-assign-grid");
    const cnt = Number(data.assignedCount) || 0;
    showToast(
      cnt > 0
        ? `已将 ${cnt} 个未分配责任格平均分配给 ${assignees.length} 名作业人`
        : "当前没有需要分配的未分配责任格"
    );
    await loadActiveDatasetSamplesAndAssets(code);
    refreshActiveDatasetLogsQuiet();
  } catch (err) {
    showToast(`分配责任格异常: ${err}`);
    updateAssignGridPreviewHint();
  }
}

function renderDatasetGridPanel() {
  const specEl = $("ds-grid-spec-label");
  const cellsListEl = $("ds-grid-cells-list");
  if (!specEl || !cellsListEl) return;

  const canEditSamples = canEditActiveDatasetSamples() && !isActiveDatasetFrozen();
  const canReviewSamples = canReviewActiveDatasetSamples() && !isActiveDatasetFrozen();
  const canExportSamples = canExportActiveDatasetSamples();
  const spec = state.dsGridSpec;
  const cells = state.dsGridCells || [];
  const doneCnt = cells.filter((c) => c.status === "COMPLETED" || c.status === "APPROVED").length;
  const unassignedCnt = cells.filter((c) => !c.assignee || !String(c.assignee).trim()).length;

  const pickSizeSel = $("sel-sp-pick-grid-size");
  const pickGridBtn = document.querySelector('#ds-grid-panel [data-sample-tool="pick-grid"]');
  const scopeKey = `${state.activeSampleProject?.project_id || ""}::${state.activeMosaicDatasetCode || ""}`;
  if (pickSizeSel) {
    pickSizeSel.disabled = !canEditSamples || !spec;
    if (spec && state.spPickGridScopeKey !== scopeKey) {
      state.spPickGridScopeKey = scopeKey;
      const cfg = spec.grid_config || {};
      const taskType = getActiveSampleTaskType();
      let initVal =
        cfg.grid_mode === "quadtree"
          ? "quadtree"
          : `fixed:${cfg.block_px || spec.core_px || 4096}`;
      if (cells.length === 0 && taskType === "classification" && cfg.grid_mode !== "quadtree") {
        initVal = "fixed:512";
      }
      if (!Array.from(pickSizeSel.options).some((o) => o.value === initVal)) {
        initVal = "fixed:4096";
      }
      state.spPickGridSize = initVal;
      pickSizeSel.value = initVal;
    } else if (state.spPickGridSize && Array.from(pickSizeSel.options).some((o) => o.value === state.spPickGridSize)) {
      pickSizeSel.value = state.spPickGridSize;
    }
  }
  if (pickGridBtn) {
    pickGridBtn.disabled = !canEditSamples || !spec;
  }

  if (spec) {
    const cfg = spec.grid_config || {};
    const activePickRaw = pickSizeSel?.value || state.spPickGridSize || (cfg.grid_mode === "quadtree" ? "quadtree" : `fixed:${cfg.block_px || spec.core_px || 4096}`);
    if (activePickRaw === "quadtree") {
      const minPx = cfg.min_block_px || 1024;
      const maxPx = cfg.max_block_px || 8192;
      const tgt = cfg.target_objects_per_cell || 20;
      specEl.textContent = `四叉树责任格 (${minPx}~${maxPx}px)`;
      specEl.title = `按地物密度在 ${minPx}~${maxPx}px 之间四叉树自适应划分责任格（每格约 ${tgt} 个目标），导出时再按任意模型尺寸重叠滑窗切块`;
    } else {
      const blk = Number(String(activePickRaw).split(":")[1]) || cfg.block_px || spec.core_px || 4096;
      const spanM = blk * (spec.gsd_m || 0.65);
      const spanLabel = spanM >= 1000 ? `${(spanM / 1000).toFixed(2)} km` : `${Math.round(spanM)} m`;
      specEl.textContent = `约 ${spanLabel} / 格`;
      specEl.title = `点选添加尺寸 ${blk}×${blk}px（地面跨度约 ${spanLabel}）；导出训练集时再按模型所需的 256/512/1024 尺寸与重叠度动态滑窗切分`;
    }

    const exportModal = $("modal-export-sample-patches");
    if (exportModal && exportModal.classList.contains("hidden")) {
      const prefSize = state.activeSampleProject?.default_patch_size || spec.tile_size;
      const prefOverlap = state.activeSampleProject?.default_overlap ?? spec.overlap;
      const psSel = $("sel-ds-export-patch-size");
      if (psSel && Array.from(psSel.options).some((o) => Number(o.value) === Number(prefSize))) {
        psSel.value = String(prefSize);
      }
      const ovSel = $("sel-ds-export-overlap");
      if (ovSel && Array.from(ovSel.options).some((o) => Number(o.value) === Number(prefOverlap))) {
        ovSel.value = String(prefOverlap);
      }
    }
  } else {
    specEl.textContent = "待关联影像后自动生成大尺度/自适应责任网格";
  }

  if ($("btn-sp-grid-batch-add")) {
    $("btn-sp-grid-batch-add").disabled = !canReviewSamples || !spec;
    $("btn-sp-grid-batch-add").title = canReviewSamples
      ? "弹出对话框，按大尺度或四叉树密度批量添加未分配责任格"
      : "需作业人员「审核」权限或工程创建人权限才可批量添加责任格";
  }
  if ($("btn-sp-grid-assign")) {
    $("btn-sp-grid-assign").disabled = !canReviewSamples || !spec;
    $("btn-sp-grid-assign").textContent =
      unassignedCnt > 0 ? `分配责任格 (${unassignedCnt})` : "分配责任格";
    $("btn-sp-grid-assign").title = canReviewSamples
      ? unassignedCnt > 0
        ? `当前有 ${unassignedCnt} 个未分配责任格，点击选择作业人员执行平均分配`
        : "弹出对话框查看责任格分配状态并选择作业人平均分配未分配责任格"
      : "需作业人员「审核」权限或工程创建人权限才可分配责任格";
  }
  const totalProjDoneCnt = Math.max(
    doneCnt,
    Number(state.activeSampleProject?.completed_cell_count) || 0
  );
  if ($("btn-ds-export-patches")) {
    $("btn-ds-export-patches").disabled = totalProjDoneCnt === 0 || !canExportSamples;
    $("btn-ds-export-patches").title = canExportSamples
      ? totalProjDoneCnt > 0
        ? "打开导出对话框，按目标模型尺寸与重叠度滑窗导出原生标准训练集 ZIP"
        : "请先完成至少 1 个责任格并点击「完成本格」后再导出训练包"
      : "需作业人员「导出」权限才可导出训练切片包";
  }
  updateExportPatchesEstimateHint();

  document.querySelectorAll("[data-grid-filter]").forEach((btn) => {
    const f = btn.dataset.gridFilter;
    btn.classList.toggle("active", state.dsGridFilter === f);
    if (f === "all") btn.textContent = `全部 ${cells.length}`;
    else if (f === "mine") {
      const mine = cells.filter((c) => c.assignee === state.username).length;
      btn.textContent = `我的 ${mine}`;
    } else if (f === "pending") {
      btn.textContent = `待完成 ${cells.length - doneCnt}`;
    } else if (f === "done") {
      btn.textContent = `已完成 ${doneCnt}`;
    }
  });

  document.querySelectorAll("[data-grid-view]").forEach((btn) => {
    const active = (btn.dataset.gridView || "list") === state.dsGridViewMode;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-pressed", active ? "true" : "false");
  });
  const isGridView = state.dsGridViewMode === "grid";
  cellsListEl.classList.toggle("is-grid-view", isGridView && cells.length > 0);

  if (cells.length === 0) {
    cellsListEl.innerHTML = `<div class="ds-empty-note">尚未添加责任格。点击上方「+ 批量添加」按规格批量生成未分配责任格（或点击「点选加格」在地图连续点击加格），再点击「分配责任格」选择作业人平均分配。</div>`;
    return;
  }

  const filtered = cells
    .filter((c) => {
      if (state.dsGridFilter === "mine") return c.assignee === state.username;
      if (state.dsGridFilter === "pending")
        return c.status !== "COMPLETED" && c.status !== "APPROVED";
      if (state.dsGridFilter === "done")
        return c.status === "COMPLETED" || c.status === "APPROVED";
      return true;
    })
    .sort((a, b) => {
      const ta = Date.parse(a?.updated_at || a?.created_at || "") || 0;
      const tb = Date.parse(b?.updated_at || b?.created_at || "") || 0;
      if (tb !== ta) return tb - ta;
      return String(a?.cell_code || "").localeCompare(String(b?.cell_code || ""));
    });

  if (filtered.length === 0) {
    cellsListEl.classList.remove("is-grid-view");
    cellsListEl.innerHTML = `<div class="ds-empty-note">当前筛选条件下暂无网格任务</div>`;
    return;
  }

  const gsdM = spec?.gsd_m || 0.65;
  cellsListEl.innerHTML = filtered
    .map((c) => {
      const isDone = c.status === "COMPLETED" || c.status === "APPROVED";
      const isApproved = c.status === "APPROVED";
      const focused = c.cell_id === state.dsFocusedGridCellId;
      const canOperateCell =
        canEditSamples &&
        (canReviewSamples || state.dsGridCanManageAll || !c.assignee || c.assignee === state.username);
      const assigneeStr = c.assignee ? `@${c.assignee}` : "未分配";
      const cellPx = Number(c.block_px) || spec?.core_px || 4096;
      const cellSpanM = cellPx * gsdM;
      const spanBadge =
        cellSpanM >= 1000 ? `${(cellSpanM / 1000).toFixed(1)}km` : `${Math.round(cellSpanM)}m`;
      const estPart =
        c.estimated_targets != null && Number(c.estimated_targets) > 0
          ? `预估~${c.estimated_targets} · `
          : "";
      const clsIds = Array.isArray(c.class_ids) ? c.class_ids : [];
      const clsNames = clsIds
        .map((cid) => (state.dsLabelClasses || []).find((x) => x.id === cid)?.name || `#${cid}`)
        .join("+");
      const annStr =
        getActiveSampleTaskType() === "classification"
          ? clsNames
            ? `场景: ${clsNames}`
            : "待赋类"
          : `${estPart}已标 ${c.annotation_count || 0}`;
      const shortAnnStr =
        getActiveSampleTaskType() === "classification"
          ? clsNames || "待赋类"
          : `已标 ${c.annotation_count || 0}`;
      const opTimeRaw = c.updated_at || c.created_at;
      const opTimeTip = opTimeRaw
        ? ` · 最近操作 ${new Date(opTimeRaw).toLocaleString("zh-CN", { hour12: false })}`
        : "";

      if (isGridView) {
        return `<div class="ds-grid-cell-tile${isDone ? " is-done" : ""}${
          focused ? " is-focused" : ""
        }" data-grid-cell-row="${escapeHtml(c.cell_id)}" title="${escapeHtml(
          `${c.cell_code} (${cellPx}×${cellPx}px · ${spanBadge} · ${c.sample_split}) · ${assigneeStr} · ${annStr}${opTimeTip}（点击定位）`
        )}">
          <div class="ds-grid-tile-top">
            <span class="ds-grid-dot${isDone ? " is-done" : ""}"></span>
            <span class="ds-grid-code">${escapeHtml(c.cell_code)}</span>
            ${focused ? `<span class="ds-grid-focus-pill">当前</span>` : ""}
            <span class="ds-badge-mini">${escapeHtml(c.sample_split)}</span>
          </div>
          <div class="ds-grid-tile-mid">${escapeHtml(`${shortAnnStr} · ${assigneeStr}`)}</div>
          <div class="ds-grid-tile-foot">
            <span class="ds-badge-mini">${escapeHtml(spanBadge)}</span>
            <div class="ds-grid-tile-actions">
              ${
                canOperateCell
                  ? `<button type="button" class="ds-grid-done-btn${
                      isDone ? " is-done" : ""
                    }" data-grid-toggle-done="${escapeHtml(c.cell_id)}" title="${
                      isDone ? "点击退回标注中" : "标记本格已完成"
                    }">${isDone ? "✓完成" : "完成"}</button>`
                  : ""
              }
              ${
                canReviewSamples && isDone
                  ? `<button type="button" class="ds-grid-approve-btn${
                      isApproved ? " is-approved" : ""
                    }" data-grid-approve="${escapeHtml(c.cell_id)}" title="${
                      isApproved ? "已通过质检审核（点击退回）" : "质检审核通过"
                    }">${isApproved ? "✓审" : "审"}</button>`
                  : ""
              }
            </div>
          </div>
        </div>`;
      }

      return `<div class="ds-grid-cell-row${focused ? " is-focused" : ""}" data-grid-cell-row="${escapeHtml(
        c.cell_id
      )}">
        <div class="ds-grid-cell-left">
          <span class="ds-grid-dot${isDone ? " is-done" : ""}" title="${
            isDone ? "已完成完备标注" : "待完成标注"
          }"></span>
          <span class="ds-grid-code" title="${cellPx}×${cellPx}px (${spanBadge})">${escapeHtml(
            c.cell_code
          )}</span>
          ${focused ? `<span class="ds-grid-focus-pill">当前</span>` : ""}
          <span class="ds-badge-mini">${escapeHtml(spanBadge)}</span>
          <span class="ds-badge-mini">${escapeHtml(c.sample_split)}</span>
          <span class="ds-grid-meta" title="${escapeHtml(`${assigneeStr} · ${annStr}${opTimeTip}`)}">${escapeHtml(
            `${assigneeStr} · ${annStr}`
          )}</span>
        </div>
        <div class="ds-row-actions">
          <button type="button" class="insp-icon-btn" data-grid-fly="${escapeHtml(
            c.cell_id
          )}" title="定位聚焦该责任格开始标绘">${INSP_CROSSHAIR_ICON}</button>
          ${
            canOperateCell
              ? `<button type="button" class="ds-grid-done-btn${
                  isDone ? " is-done" : ""
                }" data-grid-toggle-done="${escapeHtml(c.cell_id)}" title="${
                  isDone
                    ? "点击退回为标注中继续编辑"
                    : "格内地物已全部画完（或确认无目标），标记为完备标注样本格"
                }">${isDone ? "✓ 已完成" : "完成本格"}</button>`
              : ""
          }
          ${
            canReviewSamples && isDone
              ? `<button type="button" class="ds-grid-approve-btn${
                  isApproved ? " is-approved" : ""
                }" data-grid-approve="${escapeHtml(c.cell_id)}" title="${
                  isApproved ? "已通过样本质检审核（点击退回为已完成待审）" : "样本审核：将该格标记为质检通过 (APPROVED)"
                }">${isApproved ? "✓ 已审核" : "审核通过"}</button>`
              : ""
          }
        </div>
      </div>`;
    })
    .join("");

  cellsListEl.querySelectorAll("[data-grid-cell-row]").forEach((row) => {
    row.addEventListener("click", (e) => {
      if (e.target.closest("button")) return;
      focusDatasetGridCell(row.dataset.gridCellRow, { flyTo: true });
    });
  });

  cellsListEl.querySelectorAll("[data-grid-fly]").forEach((btn) => {
    btn.addEventListener("click", () => {
      focusDatasetGridCell(btn.dataset.gridFly, { flyTo: true });
    });
  });

  cellsListEl.querySelectorAll("[data-grid-toggle-done]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const cid = btn.dataset.gridToggleDone;
      const cell = cells.find((x) => x.cell_id === cid);
      if (!cell || !state.activeMosaicDatasetCode) return;
      const wasDone = cell.status === "COMPLETED" || cell.status === "APPROVED";
      const nextStatus = wasDone ? "IN_PROGRESS" : "COMPLETED";
      btn.disabled = true;
      try {
        const resp = await fetch(
          withSampleProjectQuery(
            `/api/v1/model/datasets/${encodeURIComponent(state.activeMosaicDatasetCode)}/grid/cells`
          ),
          {
            method: "PATCH",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              ...activeSampleProjectBodyFields(),
              cell_ids: [cid],
              status: nextStatus,
            }),
          }
        );
        const data = await resp.json().catch(() => ({}));
        if (!resp.ok) {
          showToast(data.error || "更新网格状态失败");
          btn.disabled = false;
          return;
        }
        await loadActiveDatasetSamplesAndAssets(state.activeMosaicDatasetCode);
        refreshActiveDatasetLogsQuiet();
        if (!wasDone) {
          showToast(`责任格 ${cell.cell_code} 已打卡完成，可按任意模型尺寸滑窗导出`);
        }
      } catch (err) {
        showToast(`更新网格状态异常: ${err}`);
        btn.disabled = false;
      }
    });
  });

  cellsListEl.querySelectorAll("[data-grid-approve]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const cid = btn.dataset.gridApprove;
      const cell = cells.find((x) => x.cell_id === cid);
      if (!cell || !state.activeMosaicDatasetCode) return;
      const nextStatus = cell.status === "APPROVED" ? "COMPLETED" : "APPROVED";
      btn.disabled = true;
      try {
        const resp = await fetch(
          withSampleProjectQuery(
            `/api/v1/model/datasets/${encodeURIComponent(state.activeMosaicDatasetCode)}/grid/cells`
          ),
          {
            method: "PATCH",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              ...activeSampleProjectBodyFields(),
              cell_ids: [cid],
              status: nextStatus,
            }),
          }
        );
        const data = await resp.json().catch(() => ({}));
        if (!resp.ok) {
          showToast(data.error || "审核责任格失败");
          btn.disabled = false;
          return;
        }
        await loadActiveDatasetSamplesAndAssets(state.activeMosaicDatasetCode);
        refreshActiveDatasetLogsQuiet();
        showToast(
          nextStatus === "APPROVED"
            ? `责任格 ${cell.cell_code} 已质检审核通过`
            : `责任格 ${cell.cell_code} 已退回待审状态`
        );
      } catch (err) {
        showToast(`审核责任格异常: ${err}`);
        btn.disabled = false;
      }
    });
  });
}

function parseGridStrategyValue(raw) {
  if (raw === "quadtree") {
    const tgt = Math.max(
      3,
      Math.min(500, Number($("inp-ds-grid-target-objs")?.value) || 20)
    );
    return {
      grid_mode: "quadtree",
      target_objects_per_cell: tgt,
    };
  }
  const parts = String(raw || "fixed:4096").split(":");
  const blk = Math.max(512, Math.min(16384, Number(parts[1]) || 4096));
  return {
    grid_mode: "fixed",
    block_px: blk,
  };
}

function readSelectedGridStrategyPayload() {
  return parseGridStrategyValue($("sel-ds-grid-strategy")?.value || "fixed:4096");
}

function readPickGridStrategyPayload() {
  const raw =
    $("sel-sp-pick-grid-size")?.value ||
    state.spPickGridSize ||
    $("sel-ds-grid-strategy")?.value ||
    "fixed:4096";
  return parseGridStrategyValue(raw);
}

function estimateSlidingPatchesForCellClient(cell, gsdM, patchSize, overlap) {
  if (!cell || !Array.isArray(cell.core_bbox) || cell.core_bbox.length !== 4) return 1;
  const [w, s, e, n] = cell.core_bbox;
  const midLatRad = (((s + n) * 0.5) * Math.PI) / 180;
  const cosLat = Math.max(0.15, Math.cos(midLatRad));
  const coreWidthM = Math.max(1, (e - w) * 111320 * cosLat);
  const coreHeightM = Math.max(1, (n - s) * 110540);
  const padPx = Math.floor(overlap / 2);
  const totalWidthPx = coreWidthM / Math.max(0.05, gsdM) + 2 * padPx;
  const totalHeightPx = coreHeightM / Math.max(0.05, gsdM) + 2 * padPx;
  const stridePx = Math.max(32, patchSize - overlap);
  const nCols =
    totalWidthPx <= patchSize * 1.02
      ? 1
      : Math.ceil(Math.max(0, totalWidthPx - patchSize) / stridePx) + 1;
  const nRows =
    totalHeightPx <= patchSize * 1.02
      ? 1
      : Math.ceil(Math.max(0, totalHeightPx - patchSize) / stridePx) + 1;
  return Math.max(1, nRows * nCols);
}

function openExportSamplePatchesModal() {
  const proj = state.activeSampleProject;
  const code = state.activeMosaicDatasetCode;
  if (!proj && !code) return;

  const taskType = getActiveSampleTaskType();
  const taskShort = labelSampleTaskShort(taskType);
  const sumBox = $("sp-export-project-summary");
  if (sumBox) {
    const titleStr = proj ? proj.name || proj.code : state.activeMosaicDatasetName || code;
    const codeStr = proj ? proj.code : code;
    const srcSummary = proj
      ? buildSampleProjectSourcesSummary(proj)
      : `底图数据集: ${codeStr}`;
    sumBox.innerHTML =
      `<div><span class="ds-proj-task-badge is-${escapeHtml(taskType)}" style="margin-right:6px">${escapeHtml(
        taskShort
      )}</span><strong>${escapeHtml(titleStr)}</strong> <code class="mono-text" translate="no">${escapeHtml(
        codeStr
      )}</code></div>` +
      `<div class="muted-text" style="margin-top:4px;font-size:11.5px">${escapeHtml(srcSummary)}</div>`;
  }

  const prefSize = proj?.default_patch_size || state.dsGridSpec?.tile_size || 512;
  const prefOverlap = proj?.default_overlap ?? state.dsGridSpec?.overlap ?? 64;
  const psSel = $("sel-ds-export-patch-size");
  if (psSel && Array.from(psSel.options).some((o) => Number(o.value) === Number(prefSize))) {
    psSel.value = String(prefSize);
  }
  const ovSel = $("sel-ds-export-overlap");
  if (ovSel && Array.from(ovSel.options).some((o) => Number(o.value) === Number(prefOverlap))) {
    ovSel.value = String(prefOverlap);
  }
  const decloudChk = $("chk-ds-export-decloud");
  if (decloudChk) {
    decloudChk.checked = $("chk-layer-decloud") ? $("chk-layer-decloud").checked : true;
  }

  updateExportPatchesEstimateHint();
  openModal("modal-export-sample-patches");
}

function updateExportPatchesEstimateHint() {
  const hintEl = $("ds-export-estimate-hint");
  const bannerEl = $("ds-export-format-banner");
  const taskType = getActiveSampleTaskType();

  $("wrap-ds-export-boundary")?.classList.toggle("hidden", taskType !== "segmentation");
  $("wrap-ds-export-mask-mode")?.classList.toggle(
    "hidden",
    taskType !== "segmentation" && taskType !== "change_detection"
  );
  $("wrap-ds-export-overlap")?.classList.toggle("hidden", taskType === "classification");
  $("wrap-ds-export-skip-empty")?.classList.toggle("hidden", taskType === "classification");

  if (bannerEl) {
    if (taskType === "detection") {
      bannerEl.textContent =
        "导出规格：YOLO-OBB (labels/*.txt + dataset.yaml) + DOTA (labelTxt/) + COCO JSON（自动滤除边缘截断残框 <25%）";
    } else if (taskType === "change_detection") {
      bannerEl.textContent =
        "导出规格：标准双时相包 A/{split}/*.png (前期T1) + B/{split}/*.png (后期T2) + label/{split}/*.png + list/";
    } else if (taskType === "classification") {
      bannerEl.textContent =
        "导出规格：PyTorch ImageFolder ({split}/{class_key}/*.png) + 多标签清单 labels.csv";
    } else {
      bannerEl.textContent =
        "导出规格：images/{split}/*.png + masks/{split}/*.png + boundaries/{split}/*.png（地块防粘连三分类边界）";
    }
  }

  if (!hintEl) return;
  const proj = state.activeSampleProject;
  const multiSrcCnt = Array.isArray(proj?.sources) ? proj.sources.length : 1;
  const cells = (state.dsGridCells || []).filter(
    (c) => c.status === "COMPLETED" || c.status === "APPROVED"
  );
  if (cells.length === 0 && multiSrcCnt <= 1) {
    hintEl.textContent =
      taskType === "classification"
        ? "请先使用「点选赋类 / 框选刷类」给责任格打上场景标签"
        : "尚无已完成责任格，请先将完成标绘的责任格点击「完成本格」";
    return;
  }
  const patchSize = Number($("sel-ds-export-patch-size")?.value) || 512;
  if (taskType === "classification") {
    const clsDone = (state.dsGridCells || []).filter(
      (c) => Array.isArray(c.class_ids) && c.class_ids.length > 0
    ).length;
    hintEl.textContent = `当前采区已赋类 ${clsDone} 格${
      multiSrcCnt > 1 ? `（工程共挂载 ${multiSrcCnt} 个采区联合导出）` : ""
    } → 输出 ${patchSize}×${patchSize}px 场景切片`;
    return;
  }
  const overlap = Math.min(
    Math.floor(patchSize / 2),
    Number($("sel-ds-export-overlap")?.value) || 0
  );
  const stride = patchSize - overlap;
  const gsdM = proj?.target_gsd_m || state.dsGridSpec?.gsd_m || 0.65;
  const estTotal = cells.reduce(
    (acc, c) => acc + estimateSlidingPatchesForCellClient(c, gsdM, patchSize, overlap),
    0
  );
  const multiPart = multiSrcCnt > 1 ? `（含全部 ${multiSrcCnt} 个挂载采区合并导出）` : "";
  hintEl.textContent = `当前采区已完成 ${cells.length} 格 → 按 ${patchSize}px (步长 ${stride}px) 预计切出 ~${estTotal} 组切片${multiPart}`;
}

function unfocusDatasetGridCell() {
  if (!state.dsFocusedGridCellId && (state.dsSamples || []).length === 0) return;
  state.dsFocusedGridCellId = null;
  state.dsCellFetchSeq += 1;
  state.dsLoadingCellSamples = false;
  state.dsSamples = [];
  setSelectedSampleIds([]);
  state.dsSampleUndoStack = [];
  state.dsSampleDraftCoords = [];
  state.dsSampleDraftHover = null;
  state.dsSnapHit = null;
  const taskType = getActiveSampleTaskType();
  if (
    taskType !== "classification" &&
    state.dsSampleTool !== "none" &&
    state.dsSampleTool !== "pick-grid"
  ) {
    setDatasetSampleTool("none");
    return;
  }
  updateDatasetSampleAndInferenceTabCounts();
  renderDatasetInspectorSamplesPane();
  syncEarthVectorScene();
}

function scrollFocusedGridCellIntoPanelView(cellId) {
  if (!cellId) return;
  const listEl = $("ds-grid-cells-list");
  if (!listEl) return;
  const selector = `[data-grid-cell-row="${CSS.escape(String(cellId))}"]`;
  const targetEl = listEl.querySelector(selector);
  if (targetEl) {
    targetEl.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }
}

async function focusDatasetGridCell(cellId, { flyTo = true, toggleIfSame = false } = {}) {
  if (!cellId || (toggleIfSame && state.dsFocusedGridCellId === cellId)) {
    unfocusDatasetGridCell();
    return;
  }
  const cell = (state.dsGridCells || []).find((c) => c.cell_id === cellId);
  if (!cell) return;
  const switchedCell = state.dsFocusedGridCellId !== cell.cell_id;
  state.dsFocusedGridCellId = cell.cell_id;
  state.dsActiveSplit = cell.sample_split || "train";
  if (switchedCell) {
    state.dsSamples = [];
    setSelectedSampleIds([]);
    state.dsSampleUndoStack = [];
    state.dsSampleDraftCoords = [];
    state.dsSampleDraftHover = null;
    state.dsSnapHit = null;
    // 若当前筛选条件把刚从地图上点选的责任格过滤隐藏了，自动切回“全部”确保左侧可见定位
    const isDone = cell.status === "COMPLETED" || cell.status === "APPROVED";
    if (
      (state.dsGridFilter === "mine" && (!state.username || cell.assignee !== state.username)) ||
      (state.dsGridFilter === "pending" && isDone) ||
      (state.dsGridFilter === "done" && !isDone)
    ) {
      state.dsGridFilter = "all";
    }
  }
  const editSt = getFocusedGridCellEditStatus();
  if (
    !editSt.editable &&
    state.dsSampleTool !== "none" &&
    state.dsSampleTool !== "pick-grid"
  ) {
    setDatasetSampleTool("none");
  }
  renderDatasetInspectorSamplesPane();
  if (switchedCell) {
    requestAnimationFrame(() => scrollFocusedGridCellIntoPanelView(cell.cell_id));
  }
  syncEarthVectorScene();
  if (flyTo && Array.isArray(cell.patch_bbox) && cell.patch_bbox.length === 4) {
    flyEarthToBbox(cell.patch_bbox, { padFactor: 1.35 });
  }
  await fetchSamplesForFocusedGridCell();
}

function getOrderedSelectedSampleIds() {
  const validSet = new Set((state.dsSamples || []).map((s) => s.sample_id));
  const raw = Array.isArray(state.dsSelectedSampleIds) ? state.dsSelectedSampleIds : [];
  const out = [];
  for (const id of raw) {
    if (id && validSet.has(id) && !out.includes(id)) {
      out.push(id);
    }
  }
  if (out.length === 0 && state.dsSelectedSampleId && validSet.has(state.dsSelectedSampleId)) {
    out.push(state.dsSelectedSampleId);
  }
  return out;
}

function setSelectedSampleIds(nextIds) {
  const validSet = new Set((state.dsSamples || []).map((s) => s.sample_id));
  const clean = [];
  for (const id of Array.isArray(nextIds) ? nextIds : []) {
    if (id && validSet.has(id) && !clean.includes(id)) {
      clean.push(id);
    }
  }
  state.dsSelectedSampleIds = clean;
  state.dsSelectedSampleId = clean.length > 0 ? clean[clean.length - 1] : null;
}

function selectSampleById(sampleId, { shiftKey = false } = {}) {
  if (!sampleId) {
    setSelectedSampleIds([]);
    return;
  }
  if (!shiftKey) {
    setSelectedSampleIds([sampleId]);
    return;
  }
  const cur = getOrderedSelectedSampleIds();
  if (cur.includes(sampleId)) {
    setSelectedSampleIds(cur.filter((id) => id !== sampleId));
  } else {
    setSelectedSampleIds([...cur, sampleId]);
  }
}

function pickBestSampleAtLonLat(lon, lat) {
  if (!Number.isFinite(lon) || !Number.isFinite(lat)) return null;
  const hits = [];
  for (const s of state.dsSamples || []) {
    if (
      s?.geometry &&
      s.feature_kind !== "ROI_BOX" &&
      (s.geometry.type === "Polygon" || s.geometry.type === "MultiPolygon") &&
      pointInGeojsonGeometry(lon, lat, s.geometry)
    ) {
      hits.push(s);
    }
  }
  if (hits.length === 0) return null;
  // 面积更小的嵌套/局部图斑优先命中，方便在大图斑内部轻松点选小切割图斑
  hits.sort((a, b) => (Number(a.area_m2) || 0) - (Number(b.area_m2) || 0));
  return hits[0];
}

async function deleteSelectedDatasetSample() {
  const selIds = getOrderedSelectedSampleIds();
  const code = state.activeMosaicDatasetCode;
  if (!selIds.length || !code || !canEditFocusedCellSamples()) return;
  try {
    const deletedObjs = [];
    const removedIdSet = new Set();
    for (const sid of selIds) {
      const resp = await fetch(
        withSampleProjectCellQuery(
          `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/${encodeURIComponent(sid)}`
        ),
        { method: "DELETE" }
      );
      if (!resp.ok) {
        const err = await resp.json().catch(() => ({}));
        showToast(err.error || "删除样本失败");
        break;
      }
      const obj = state.dsSamples.find((s) => s.sample_id === sid);
      if (obj) deletedObjs.push(JSON.parse(JSON.stringify(obj)));
      removedIdSet.add(sid);
    }
    if (deletedObjs.length > 0) {
      pushDatasetSampleUndoEntry({
        type: "delete",
        deletedSamples: deletedObjs,
      });
      state.dsSamples = state.dsSamples.filter((s) => !removedIdSet.has(s.sample_id));
      setSelectedSampleIds([]);
      syncFocusedCellLocalSampleCounts(-deletedObjs.length);
      updateDatasetSampleAndInferenceTabCounts();
      renderDatasetInspectorSamplesPane();
      syncEarthVectorScene();
      refreshActiveDatasetLogsQuiet();
      if (deletedObjs.length > 1) {
        showToast(`已批量删除 ${deletedObjs.length} 个选中对象（可 Ctrl+Z 撤销）`);
      }
    }
  } catch (err) {
    showToast(`删除样本失败: ${err}`);
  }
}

function renderDatasetInspectorSamplesPane() {
  syncDatasetSampleFloatingDockVisibility();
  renderDatasetGridPanel();

  const sumEl = $("ds-insp-samples-summary");
  const paletteEl = $("ds-sample-class-palette");
  if (!paletteEl) return;

  const taskType = getActiveSampleTaskType();
  const projectCanWrite = canEditActiveDatasetSamples() && !isActiveDatasetFrozen();
  const editSt = getFocusedGridCellEditStatus();
  const canWrite = editSt.editable;
  const canExport = canExportActiveDatasetSamples();
  const samples = (state.dsSamples || []).filter((s) => s.feature_kind !== "ROI_BOX");
  const totalProjSamples = Math.max(
    samples.length,
    Number(state.dsSourceTotalSampleCount) || 0,
    Number(state.activeSampleProject?.total_sample_count) || 0
  );
  const cells = state.dsGridCells || [];
  const doneCells = cells.filter((c) => c.status === "COMPLETED" || c.status === "APPROVED").length;
  const taggedCells = cells.filter((c) => Array.isArray(c.class_ids) && c.class_ids.length > 0);

  if (sumEl) {
    if (taskType === "classification") {
      sumEl.textContent =
        cells.length > 0
          ? `场景网格已赋类 ${taggedCells.length} / ${cells.length} 格`
          : "用「点选赋类」或「+ 批量添加」生成网格后刷类";
    } else {
      const noun =
        taskType === "detection"
          ? "目标框"
          : taskType === "change_detection"
            ? "变化图斑"
            : "地物图斑";
      if (editSt.cell) {
        sumEl.textContent = state.dsLoadingCellSamples
          ? `正在加载责任格 ${editSt.cell.cell_code} 相交${noun}…`
          : `当前格 ${editSt.cell.cell_code} · 相交${noun} ${samples.length} 条${
              !editSt.editable ? "（只读）" : ""
            }`;
      } else {
        sumEl.textContent =
          cells.length > 0
            ? `网格 ${doneCells}/${cells.length} 完成 · 点选责任格加载相交${noun}并编辑`
            : isActiveDatasetFrozen()
              ? "工程已锁定 · 暂无责任格"
              : `请先添加并点选责任格，再标绘格内${noun}`;
      }
    }
  }

  if ($("btn-ds-sample-import")) {
    $("btn-ds-sample-import").classList.toggle("hidden", taskType === "classification");
    $("btn-ds-sample-import").disabled = !projectCanWrite;
  }
  if ($("btn-ds-class-add-toggle")) {
    $("btn-ds-class-add-toggle").disabled = !projectCanWrite;
  }
  if ($("btn-ds-sample-export")) {
    $("btn-ds-sample-export").classList.toggle("hidden", taskType === "classification");
    $("btn-ds-sample-export").disabled = totalProjSamples === 0 || !canExport;
    $("btn-ds-sample-export").title = canExport
      ? "导出当前工程全部样本矢量为标准 GeoJSON 文件"
      : "需「样本导出 (sample_export)」权限才可导出样本矢量";
  }

  const selIds = getOrderedSelectedSampleIds();
  const selIdSet = new Set(selIds);
  if ($("ds-float-classbar-title")) {
    $("ds-float-classbar-title").textContent =
      canWrite && taskType !== "classification" && selIds.length >= 2
        ? `样本类型 · 改选(${selIds.length})`
        : "样本类型";
  }

  const classes = state.dsLabelClasses || [];
  paletteEl.innerHTML = classes
    .map((cls) => {
      const active = cls.id === state.dsActiveClassId;
      const tipText =
        canWrite && taskType !== "classification" && selIds.length >= 2
          ? `点击将已选中的 ${selIds.length} 个对象统一设为「${cls.name}」(ID=${cls.id})`
          : `类别 ID=${cls.id} (${cls.key})`;
      const iconChar = resolveClassNerdIcon(cls);
      const col = escapeHtml(cls.color || "#2ecc71");
      return `<button type="button" class="ds-class-chip${active ? " active" : ""}" role="radio" aria-checked="${
        active ? "true" : "false"
      }" data-sample-class-id="${cls.id}" title="${escapeHtml(tipText)}">
        <span class="ds-class-icon-badge" style="--cls-color:${col}"><i class="nf-icon" aria-hidden="true">${escapeHtml(iconChar)}</i></span>
        <span class="ds-class-name">${escapeHtml(cls.name)}</span>
        <span class="ds-class-id-badge" translate="no">#${cls.id}</span>
      </button>`;
    })
    .join("");

  paletteEl.querySelectorAll("[data-sample-class-id]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const nextCid = Number(btn.dataset.sampleClassId);
      state.dsActiveClassId = nextCid;
      const curSelIds = getOrderedSelectedSampleIds();
      const shouldApplyToSelection =
        canWrite &&
        taskType !== "classification" &&
        (curSelIds.length >= 2 ||
          (curSelIds.length === 1 &&
            (state.dsSampleTool === "none" || state.dsSampleTool === "modify")));
      if (shouldApplyToSelection) {
        await batchUpdateSelectedSamplesClass(nextCid, curSelIds);
        return;
      }
      renderDatasetInspectorSamplesPane();
    });
  });

  if ($("btn-ds-snap-toggle")) {
    $("btn-ds-snap-toggle").classList.toggle("active", Boolean(state.dsSnapEnabled));
    $("btn-ds-snap-toggle").disabled = !canWrite;
    setFloatIconTip(
      $("btn-ds-snap-toggle"),
      state.dsSnapEnabled
        ? "自动磁吸：已开启 · 吸附顶点/边线与责任格（Alt 临时跳过 · M）"
        : "自动磁吸：已关闭（点击或按 M 开启）"
    );
  }
  if ($("btn-ds-avoid-overlap-toggle")) {
    $("btn-ds-avoid-overlap-toggle").classList.toggle("active", Boolean(state.dsAvoidOverlap));
    $("btn-ds-avoid-overlap-toggle").disabled = !canWrite;
    setFloatIconTip(
      $("btn-ds-avoid-overlap-toggle"),
      state.dsAvoidOverlap
        ? "防重叠：已开启 · 新绘多边形越界自动单向裁边避让 (V)"
        : "防重叠：已关闭 · 新绘或编辑重叠多边形结束时自动相互分割为独立图斑 (V)"
    );
  }
  if ($("btn-ds-resolve-overlaps")) {
    $("btn-ds-resolve-overlaps").disabled = !canWrite || samples.length < 2;
  }
  if ($("btn-ds-sample-undo-action")) {
    $("btn-ds-sample-undo-action").disabled =
      !canWrite ||
      ((state.dsSampleUndoStack || []).length === 0 &&
        (state.dsSampleDraftCoords || []).length === 0);
  }
  const aiBtn = $("btn-ds-ai-extract");
  if (aiBtn) {
    const activeCls = (state.dsLabelClasses || []).find((c) => c.id === state.dsActiveClassId);
    const clsText = activeCls ? `「${activeCls.name}」` : `类别 #${state.dsActiveClassId || 1}`;
    aiBtn.classList.toggle("is-loading", Boolean(state.dsAiExtracting));
    const lblEl = aiBtn.querySelector(".ai-btn-label");
    if (lblEl) {
      lblEl.textContent = state.dsAiExtracting ? "提取中" : "AI";
    }
    aiBtn.disabled = !canWrite || Boolean(state.dsAiExtracting);
    if (state.dsAiExtracting) {
      setFloatIconTip(
        aiBtn,
        `正在对责任格 ${editSt.cell?.cell_code || ""} 执行 AI 自动提取…`
      );
    } else if (canWrite && editSt.cell) {
      setFloatIconTip(
        aiBtn,
        `AI 自动提取责任格 ${editSt.cell.cell_code} → ${clsText}（左键立即提取 · 右键设置模型/灵敏度 · A）`
      );
    } else {
      setFloatIconTip(
        aiBtn,
        `AI 自动提取：${editSt.reason || "请先点选一个可编辑的责任格"}（右键可预设模型 · A）`
      );
    }
  }
  const selObj = (state.dsSamples || []).find((s) => s.sample_id === state.dsSelectedSampleId);
  if ($("btn-ds-sample-ortho")) {
    const isPoly =
      selObj?.geometry &&
      (selObj.geometry.type === "Polygon" || selObj.geometry.type === "MultiPolygon");
    $("btn-ds-sample-ortho").disabled = !canWrite || !isPoly;
  }
  const polySelCount = (state.dsSamples || []).filter(
    (s) =>
      selIdSet.has(s.sample_id) &&
      s.geometry &&
      (s.geometry.type === "Polygon" || s.geometry.type === "MultiPolygon")
  ).length;
  if ($("btn-ds-merge-selected")) {
    $("btn-ds-merge-selected").disabled = !canWrite || polySelCount < 2;
    setFloatIconTip(
      $("btn-ds-merge-selected"),
      polySelCount >= 2
        ? `合并多选对象：将已选中的 ${polySelCount} 个多边形合并为一个整体 (G)`
        : "合并多选对象（请先按住 Shift 点击选择至少 2 个多边形 · G）"
    );
  }
  const canBreakMulti =
    canWrite &&
    selIds.length >= 2 &&
    Boolean(
      selObj?.geometry &&
        (selObj.geometry.type === "Polygon" || selObj.geometry.type === "MultiPolygon")
    );
  if ($("btn-ds-break-discard")) {
    $("btn-ds-break-discard").disabled = !canBreakMulti;
    setFloatIconTip(
      $("btn-ds-break-discard"),
      selIds.length >= 2
        ? `Break 分割 · 不保留自己（将用末选橙色对象切割其余 ${selIds.length - 1} 个对象 · B）`
        : "Break 分割 · 不保留自己（请先按住 Shift 点击选择至少 2 个对象 · B）"
    );
  }
  if ($("btn-ds-break-keep")) {
    $("btn-ds-break-keep").disabled = !canBreakMulti;
    setFloatIconTip(
      $("btn-ds-break-keep"),
      selIds.length >= 2
        ? `Break All · 保留自己（将用末选橙色对象切割其余 ${selIds.length - 1} 个对象并保留自己 · Shift+B）`
        : "Break All · 保留自己（请先按住 Shift 点击选择至少 2 个对象 · Shift+B）"
    );
  }
  if ($("btn-ds-sample-delete-selected")) {
    $("btn-ds-sample-delete-selected").disabled = !canWrite || selIds.length === 0;
    setFloatIconTip(
      $("btn-ds-sample-delete-selected"),
      selIds.length > 1
        ? `批量删除已选中的 ${selIds.length} 个对象 (Delete / Backspace)`
        : "删除选中对象 (Delete / Backspace)"
    );
  }
  syncPolygonDraftHudButtons();
  syncSampleToolbarForActiveTask();

  document.querySelectorAll("[data-sample-tool]").forEach((btn) => {
    const tool = btn.dataset.sampleTool;
    const isBrowse = tool === "none";
    const isBoxSelect = tool === "box-select";
    const isPickGrid = tool === "pick-grid";
    const isClsTool = tool === "cls-paint" || tool === "cls-box" || tool === "cls-erase";
    if (isBrowse) {
      btn.disabled = false;
    } else if (isBoxSelect) {
      btn.disabled = !editSt.hasCell;
    } else if (isPickGrid || isClsTool) {
      btn.disabled = !projectCanWrite;
    } else {
      btn.disabled = !canWrite;
    }
    btn.classList.toggle("active", state.dsSampleTool === tool);
  });
}

function flyEarthToSampleOrAssetBbox(bbox) {
  if (!Array.isArray(bbox) || bbox.length !== 4) return;
  const [w, s, e, n] = bbox.map(Number);
  const span = Math.max(Math.abs(e - w), Math.abs(n - s));
  if (span < 0.002) {
    const pad = 0.0018;
    flyEarthToBbox([w - pad, s - pad, e + pad, n + pad], { padFactor: 1.6 });
  } else {
    flyEarthToBbox([w, s, e, n], { padFactor: 1.5 });
  }
}

function renderDatasetInspectorInferencesPane() {
  const sumEl = $("ds-insp-inferences-summary");
  const listEl = $("ds-insp-inferences-list");
  if (!listEl) return;

  const canWrite =
    state.workspaceCardMode === "sample-project"
      ? canEditActiveDatasetSamples()
      : canEditActiveDatasetImagery();
  const canExport =
    state.workspaceCardMode === "sample-project"
      ? canExportActiveDatasetSamples()
      : true;
  const canPromote = Boolean(
    state.workspaceCardMode === "sample-project" &&
      state.activeSampleProject &&
      canWrite &&
      !isActiveDatasetFrozen()
  );
  if ($("btn-ds-asset-upload-toggle")) {
    $("btn-ds-asset-upload-toggle").classList.toggle("hidden", !canWrite);
  }

  const assets = (state.dsAssets || []).filter((a) => a.asset_category === "INFERENCE");
  if (sumEl) {
    sumEl.textContent =
      assets.length > 0 ? `共 ${assets.length} 项模型解译成果` : "暂无模型解译成果";
  }

  if (assets.length === 0) {
    listEl.innerHTML = `<div class="ds-empty-note">可点击右上角「+ 上传成果」挂载 GeoJSON 解译图斑或无损 PNG / ZSTD COG 分类掩膜，亦可通过 AI 推理脚本自动回写至本列表并开启卷帘对比。</div>`;
    return;
  }

  listEl.innerHTML = assets
    .map((a) => {
      const isOn = state.dsVisibleAssetIds.has(a.asset_id);
      const isVec = a.data_format === "VECTOR";
      const isMask = a.data_format === "RASTER_MASK";
      const canOverlay = isVec || isMask;
      const fmtBadge = isVec ? "矢量图斑" : isMask ? "栅格掩膜" : "归档包";
      const modelBadge = a.model_name
        ? `<span class="ds-badge-mini is-model">${escapeHtml(a.model_name)}</span>`
        : "";
      const detailParts = [];
      if (a.feature_count != null) {
        detailParts.push(`${a.feature_count} 图斑`);
      } else if (a.raster_meta?.width && a.raster_meta?.height) {
        detailParts.push(`${a.raster_meta.width}×${a.raster_meta.height}`);
      }
      if (a.area_km2 != null && Number(a.area_km2) > 0) {
        detailParts.push(formatCompactAreaKm2(a.area_km2));
      }
      if (a.file_size_bytes != null) {
        detailParts.push(formatBytes(a.file_size_bytes));
      }
      detailParts.push(formatSceneAcqDateTitle(a.created_at));

      return `<div class="ds-infer-row${isOn ? " is-visible-layer" : ""}" data-asset-row="${escapeHtml(
        a.asset_id
      )}">
        ${
          canOverlay
            ? `<button type="button" class="ds-eye-btn${isOn ? " is-on" : ""}" data-asset-toggle="${escapeHtml(
                a.asset_id
              )}" title="${isOn ? "隐藏地图叠加图层" : "叠加至地图（支持左右/上下卷帘对比）"}">${
                isOn ? DS_EYE_ON_ICON : DS_EYE_OFF_ICON
              }</button>`
            : ""
        }
        <div class="ds-infer-main">
          <div class="ds-infer-title-line">
            <span>${escapeHtml(a.title)}</span>
            <span class="ds-badge-mini">${fmtBadge}</span>
            ${modelBadge}
          </div>
          <div class="ds-infer-sub-line">${escapeHtml(detailParts.join(" · "))}</div>
        </div>
        <div class="ds-row-actions">
          ${
            Array.isArray(a.bbox) && a.bbox.length === 4
              ? `<button type="button" class="insp-icon-btn" data-asset-fly="${escapeHtml(
                  a.asset_id
                )}" title="定位至解译结果空间范围">${INSP_CROSSHAIR_ICON}</button>`
              : ""
          }
          ${
            isVec && canPromote
              ? `<button type="button" class="ds-sort-pill" data-asset-promote="${escapeHtml(
                  a.asset_id
                )}" title="将该矢量解译结果图斑批量复制转入交互样本库">转样本</button>`
              : ""
          }
          ${
            canExport
              ? `<a class="insp-icon-btn" href="${escapeHtml(
                  a.downloadUrl ||
                    `/api/v1/model/datasets/${encodeURIComponent(
                      state.activeMosaicDatasetCode
                    )}/assets/${encodeURIComponent(a.asset_id)}/download`
                )}" download title="下载解译成果原文件">${INSP_DOWNLOAD_ICON}</a>`
              : ""
          }
          ${
            canWrite
              ? `<button type="button" class="insp-icon-btn is-danger" data-asset-del="${escapeHtml(
                  a.asset_id
                )}" title="删除解译成果">${DS_TRASH_ICON}</button>`
              : ""
          }
        </div>
      </div>`;
    })
    .join("");

  listEl.querySelectorAll("[data-asset-toggle]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      await toggleDatasetAssetOverlay(btn.dataset.assetToggle);
    });
  });

  listEl.querySelectorAll("[data-asset-fly]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const target = assets.find((x) => x.asset_id === btn.dataset.assetFly);
      if (!target) return;
      if (!state.dsVisibleAssetIds.has(target.asset_id)) {
        await toggleDatasetAssetOverlay(target.asset_id, { forceOn: true });
      }
      if (Array.isArray(target.bbox) && target.bbox.length === 4) {
        flyEarthToSampleOrAssetBbox(target.bbox);
      }
    });
  });

  listEl.querySelectorAll("[data-asset-promote]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const target = assets.find((x) => x.asset_id === btn.dataset.assetPromote);
      if (!target || !state.activeMosaicDatasetCode) return;
      btn.disabled = true;
      try {
        const resp = await fetch(
          withSampleProjectQuery(
            `/api/v1/model/datasets/${encodeURIComponent(
              state.activeMosaicDatasetCode
            )}/assets/${encodeURIComponent(target.asset_id)}/promote-to-samples`
          ),
          {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              ...activeSampleProjectBodyFields(),
              sample_split: state.dsActiveSplit || "train",
            }),
          }
        );
        const data = await resp.json().catch(() => ({}));
        if (!resp.ok) {
          showToast(data.error || "转入样本失败");
          btn.disabled = false;
          return;
        }
        showToast(`已将 ${data.promotedCount || 0} 条解译图斑转入样本库`);
        await loadActiveDatasetSamplesAndAssets(state.activeMosaicDatasetCode);
        refreshActiveDatasetLogsQuiet();
        if (state.workspaceCardMode === "sample-project") {
          switchSampleProjectInspectorTab("work");
        }
      } catch (err) {
        showToast(`转入样本异常: ${err}`);
      } finally {
        btn.disabled = false;
      }
    });
  });

  listEl.querySelectorAll("[data-asset-del]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const aid = btn.dataset.assetDel;
      if (!aid || !state.activeMosaicDatasetCode) return;
      btn.disabled = true;
      try {
        const resp = await fetch(
          `/api/v1/model/datasets/${encodeURIComponent(
            state.activeMosaicDatasetCode
          )}/assets/${encodeURIComponent(aid)}`,
          { method: "DELETE" }
        );
        const data = await resp.json().catch(() => ({}));
        if (!resp.ok) {
          showToast(data.error || "删除解译资产失败");
          btn.disabled = false;
          return;
        }
        state.dsVisibleAssetIds.delete(aid);
        state.dsLoadedVectorAssets.delete(aid);
        if (state.dsPickedInferFeature?.assetId === aid) {
          hideInferPickBanner();
        }
        state.dsAssets = state.dsAssets.filter((a) => a.asset_id !== aid);
        updateDatasetSampleAndInferenceTabCounts();
        renderDatasetInspectorInferencesPane();
        applyActiveRasterLayers();
        syncEarthVectorScene();
        refreshActiveDatasetLogsQuiet();
        showToast("已删除解译成果");
      } catch (err) {
        showToast(`删除解译成果异常: ${err}`);
        btn.disabled = false;
      }
    });
  });
}

async function toggleDatasetAssetOverlay(
  assetId,
  { forceOn = false, silent = false } = {}
) {
  const asset = (state.dsAssets || []).find((a) => a.asset_id === assetId);
  if (!asset || !state.activeMosaicDatasetCode) return;

  const willTurnOn = forceOn || !state.dsVisibleAssetIds.has(assetId);
  if (!willTurnOn) {
    state.dsVisibleAssetIds.delete(assetId);
    if (state.dsPickedInferFeature?.assetId === assetId) {
      hideInferPickBanner();
    }
    renderDatasetInspectorInferencesPane();
    applyActiveRasterLayers();
    syncEarthVectorScene();
    return;
  }

  if (asset.data_format === "VECTOR" && !state.dsLoadedVectorAssets.has(assetId)) {
    try {
      const url =
        asset.downloadUrl ||
        `/api/v1/model/datasets/${encodeURIComponent(
          state.activeMosaicDatasetCode
        )}/assets/${encodeURIComponent(assetId)}/download`;
      const resp = await fetch(url);
      if (!resp.ok) {
        if (!silent) showToast("拉取矢量解译 GeoJSON 失败");
        return;
      }
      const gj = await resp.json();
      state.dsLoadedVectorAssets.set(assetId, gj);
    } catch (err) {
      if (!silent) showToast(`解析矢量解译文件失败: ${err}`);
      return;
    }
  }

  state.dsVisibleAssetIds.add(assetId);
  renderDatasetInspectorInferencesPane();
  applyActiveRasterLayers();
  syncEarthVectorScene();
}

function resolveInferenceFeatureColor(props) {
  if (props && typeof props.color === "string" && props.color.startsWith("#")) {
    return props.color;
  }
  if (props && typeof props.class_color === "string" && props.class_color.startsWith("#")) {
    return props.class_color;
  }
  const cid = Number(props?.class_id ?? props?.category_id);
  const rawName = String(
    props?.class_name || props?.class || props?.label || props?.category || ""
  ).trim();
  const classes = state.dsLabelClasses || [];
  if (Number.isFinite(cid)) {
    const byId = classes.find((c) => c.id === cid);
    if (byId) return byId.color;
  }
  if (rawName) {
    const byName = classes.find(
      (c) =>
        c.name.toLowerCase() === rawName.toLowerCase() ||
        c.key.toLowerCase() === rawName.toLowerCase()
    );
    if (byName) return byName.color;
  }
  return "#06b6d4";
}

function computeSwipeClipBoxForOverlayVectors(baseClipBox) {
  if (!state.overlaySwipeEnabled) return baseClipBox;
  const earth = getEarth();
  if (!earth || !earth.isReady()) return baseClipBox;
  const axis = state.overlaySwipeAxis === "y" ? "y" : "x";
  const isY = axis === "y";
  const ratio = Number(isY ? state.overlaySwipeRatioY : state.overlaySwipeRatioX);
  const flipped = Boolean(isY ? state.overlaySwipeFlippedY : state.overlaySwipeFlippedX);
  if (!Number.isFinite(ratio)) return baseClipBox;

  const box = baseClipBox
    ? { ...baseClipBox }
    : { w: -180, s: -90, e: 180, n: 90 };
  const hit = isY ? earth.pickNormalized(0.5, ratio) : earth.pickNormalized(ratio, 0.5);
  if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) {
    return box;
  }
  if (isY) {
    // 默认 flipped=false：上方显示数据集/解译层 (lat >= splitLat)，flipped=true：下方显示 (lat <= splitLat)
    if (flipped) {
      box.n = Math.min(box.n, hit.latitude);
    } else {
      box.s = Math.max(box.s, hit.latitude);
    }
  } else {
    // 默认 flipped=false：左侧显示数据集/解译层 (lon <= splitLon)，flipped=true：右侧显示 (lon >= splitLon)
    if (flipped) {
      box.w = Math.max(box.w, hit.longitude);
    } else {
      box.e = Math.min(box.e, hit.longitude);
    }
  }
  return box;
}

function makeTinyHandlePolygon(lon, lat, degHalf) {
  return {
    type: "Polygon",
    coordinates: [
      [
        [lon - degHalf, lat - degHalf],
        [lon + degHalf, lat - degHalf],
        [lon + degHalf, lat + degHalf],
        [lon - degHalf, lat + degHalf],
        [lon - degHalf, lat - degHalf],
      ],
    ],
  };
}

function buildDatasetInferenceAndSampleVectorLayers(clipBox) {
  const out = [];
  if (!state.activeMosaicDatasetCode) return out;

  const earth = getEarth();
  const camHeight = Number(earth?.getView()?.height) || 50_000;
  const handleHalfDeg = Math.min(0.05, Math.max(0.000012, (camHeight / 111_000) * 0.0055));

  // 1. 已开启叠加的矢量解译结果（支持卷帘半平面实时裁剪）
  if (state.dsVisibleAssetIds.size > 0) {
    const swipeBox = computeSwipeClipBoxForOverlayVectors(clipBox);
    const inferColorBuckets = new Map();
    for (const asset of state.dsAssets || []) {
      if (
        !asset ||
        asset.data_format !== "VECTOR" ||
        !state.dsVisibleAssetIds.has(asset.asset_id)
      ) {
        continue;
      }
      const gj = state.dsLoadedVectorAssets.get(asset.asset_id);
      const rawFeatures = Array.isArray(gj?.features)
        ? gj.features
        : gj?.type === "Feature"
          ? [gj]
          : [];
      const maxRender = 2500;
      for (let idx = 0; idx < rawFeatures.length && idx < maxRender; idx++) {
        const f = rawFeatures[idx];
        const rawGeom = sanitizeEarthRenderableGeometry(f?.geometry);
        if (!rawGeom) continue;
        let geom = rawGeom;
        if (rawGeom.type === "Point") {
          const [plon, plat] = rawGeom.coordinates || [];
          if (!Number.isFinite(plon) || !Number.isFinite(plat)) continue;
          geom = makeTinyHandlePolygon(plon, plat, handleHalfDeg * 1.3);
        }
        if (swipeBox) {
          if (swipeBox.w >= swipeBox.e || swipeBox.s >= swipeBox.n) continue;
          geom = clipWireframeGeometryToBox(decimateGeojsonGeometry(geom, 96), swipeBox);
          if (!geom) continue;
        }
        const color = resolveInferenceFeatureColor(f.properties);
        if (!inferColorBuckets.has(color)) {
          inferColorBuckets.set(color, []);
        }
        inferColorBuckets.get(color).push({
          type: "Feature",
          properties: {
            id: `infer:${asset.asset_id}:${idx}`,
            inferAssetId: asset.asset_id,
            inferFeatureIdx: idx,
          },
          geometry: geom,
        });
      }
    }
    let colorSeq = 0;
    for (const [color, feats] of inferColorBuckets.entries()) {
      if (!feats.length || colorSeq >= 6) break;
      colorSeq += 1;
      out.push({
        path: `ds-infer-vec-${colorSeq}`,
        visible: true,
        style: {
          strokeColor: color,
          strokeOpacity: 0.95,
          fillColor: color,
          fillOpacity: 0.2,
        },
        data: { type: "FeatureCollection", features: feats },
      });
    }
  }

  // 2. 作业责任网格（仅在“样本工程”模式下绘制；默认纯单像素线框无填充，场景分类模式下已赋类网格按场景类别着色）
  if (state.workspaceCardMode !== "sample-project" || !state.activeSampleProject) {
    return out;
  }
  if ((state.dsGridCells || []).length > 0) {
    const isClsMode = getActiveSampleTaskType() === "classification";
    const pendingOtherFeats = [];
    const pendingMineFeats = [];
    const doneFeats = [];
    const clsTaggedBuckets = new Map();
    let focusedCell = null;

    for (const c of state.dsGridCells) {
      if (!c || !Array.isArray(c.core_bbox) || c.core_bbox.length !== 4) continue;
      if (c.cell_id === state.dsFocusedGridCellId) {
        focusedCell = c;
        if (!isClsMode || !Array.isArray(c.class_ids) || c.class_ids.length === 0) {
          continue;
        }
      }
      const [cw, cs, ce, cn] = c.core_bbox;
      if (
        clipBox &&
        (ce < clipBox.w - clipBox.dLon ||
          cw > clipBox.e + clipBox.dLon ||
          cn < clipBox.s - clipBox.dLat ||
          cs > clipBox.n + clipBox.dLat)
      ) {
        continue;
      }
      const isTaggedCls = isClsMode && Array.isArray(c.class_ids) && c.class_ids.length > 0;
      // 责任格仅 4 条边，直接输出完整闭合环而不做视口线段截断，彻底避免平移相机时责任格左侧或边缘边框被提前裁掉
      const geom = isTaggedCls
        ? bboxToGeojsonPolygon(c.core_bbox)
        : {
            type: "LineString",
            coordinates: [
              [cw, cs],
              [ce, cs],
              [ce, cn],
              [cw, cn],
              [cw, cs],
            ],
          };
      const feat = {
        type: "Feature",
        properties: {
          id: `grid:${c.cell_id}`,
          gridCellId: c.cell_id,
        },
        geometry: geom,
      };
      if (isTaggedCls) {
        const primaryCid = c.class_ids[0];
        const clsObj = (state.dsLabelClasses || []).find((x) => x.id === primaryCid);
        const col = clsObj?.color || "#a855f7";
        if (!clsTaggedBuckets.has(col)) clsTaggedBuckets.set(col, []);
        clsTaggedBuckets.get(col).push(feat);
      } else if (c.status === "COMPLETED" || c.status === "APPROVED") {
        doneFeats.push(feat);
      } else if (c.assignee && c.assignee === state.username) {
        pendingMineFeats.push(feat);
      } else {
        pendingOtherFeats.push(feat);
      }
    }

    let clsBucketIdx = 0;
    for (const [col, feats] of clsTaggedBuckets.entries()) {
      if (!feats.length || clsBucketIdx >= 8) break;
      clsBucketIdx += 1;
      out.push({
        path: `ds-grid-cls-${clsBucketIdx}`,
        visible: true,
        style: {
          strokeColor: col,
          strokeOpacity: 0.96,
          fillColor: col,
          fillOpacity: 0.2,
        },
        data: { type: "FeatureCollection", features: feats },
      });
    }

    if (pendingOtherFeats.length > 0) {
      out.push({
        path: "ds-grid-pending",
        visible: true,
        style: {
          strokeColor: "#f59e0b",
          strokeOpacity: 0.85,
          fillColor: "#000000",
          fillOpacity: 0.0,
        },
        data: { type: "FeatureCollection", features: pendingOtherFeats },
      });
    }
    if (pendingMineFeats.length > 0) {
      out.push({
        path: "ds-grid-mine",
        visible: true,
        style: {
          strokeColor: "#38bdf8",
          strokeOpacity: 0.92,
          fillColor: "#000000",
          fillOpacity: 0.0,
        },
        data: { type: "FeatureCollection", features: pendingMineFeats },
      });
    }
    if (doneFeats.length > 0) {
      out.push({
        path: "ds-grid-done",
        visible: true,
        style: {
          strokeColor: "#10b981",
          strokeOpacity: 0.92,
          fillColor: "#000000",
          fillOpacity: 0.0,
        },
        data: { type: "FeatureCollection", features: doneFeats },
      });
    }

    if (focusedCell && Array.isArray(focusedCell.core_bbox) && focusedCell.core_bbox.length === 4) {
      const [fw, fs, fe, fn] = focusedCell.core_bbox;
      const cellW = Math.max(1e-7, fe - fw);
      const cellH = Math.max(1e-7, fn - fs);
      const midLat = (fs + fn) * 0.5;
      const cosLat = Math.max(0.2, Math.cos((midLat * Math.PI) / 180));

      // 随相机高度自适应的紧贴外沿加粗高亮外框 + 四角 L 型取景角标（统一采用逆时针 CCW 矩形 Polygon，无暗幕、四边完整不截断）
      const bandLat = Math.min(
        cellH * 0.015,
        Math.max(0.000004, (camHeight / 111_000) * 0.0018)
      );
      const bandLon = Math.min(cellW * 0.015, bandLat / cosLat);

      const mkRectFeat = (x0, y0, x1, y1, decoId) => ({
        type: "Feature",
        properties: { id: decoId },
        geometry: bboxToGeojsonPolygon([x0, y0, x1, y1]),
      });

      const bandFeatures = [
        mkRectFeat(fw - bandLon, fn, fe + bandLon, fn + bandLat, "grid-deco:band"),
        mkRectFeat(fw - bandLon, fs - bandLat, fe + bandLon, fs, "grid-deco:band"),
        mkRectFeat(fw - bandLon, fs, fw, fn, "grid-deco:band"),
        mkRectFeat(fe, fs, fe + bandLon, fn, "grid-deco:band"),
      ];

      out.push({
        path: "ds-grid-focus-core",
        visible: true,
        style: {
          strokeColor: "#22d3ee",
          strokeOpacity: 0.0,
          fillColor: "#22d3ee",
          fillOpacity: 0.92,
        },
        data: {
          type: "FeatureCollection",
          features: bandFeatures,
        },
      });

      out.push({
        path: "ds-grid-focus-wire",
        visible: true,
        style: {
          strokeColor: "#67e8f9",
          strokeOpacity: 1.0,
          fillColor: "#000000",
          fillOpacity: 0.0,
        },
        data: {
          type: "FeatureCollection",
          features: [
            {
              type: "Feature",
              properties: { id: `grid:${focusedCell.cell_id}` },
              geometry: {
                type: "LineString",
                coordinates: [
                  [fw, fs],
                  [fe, fs],
                  [fe, fn],
                  [fw, fn],
                  [fw, fs],
                ],
              },
            },
          ],
        },
      });

      const brLat = Math.min(cellH * 0.028, bandLat * 2.1);
      const brLon = Math.min(cellW * 0.028, bandLon * 2.1);
      const armLat = Math.min(
        cellH * 0.16,
        Math.max(brLat * 4.5, (camHeight / 111_000) * 0.017)
      );
      const armLon = Math.min(cellW * 0.16, armLat / cosLat);

      const cornerFeatures = [
        // NW
        mkRectFeat(fw - brLon, fn, fw + armLon, fn + brLat, "grid-deco:corners"),
        mkRectFeat(fw - brLon, fn - armLat, fw, fn, "grid-deco:corners"),
        // NE
        mkRectFeat(fe - armLon, fn, fe + brLon, fn + brLat, "grid-deco:corners"),
        mkRectFeat(fe, fn - armLat, fe + brLon, fn, "grid-deco:corners"),
        // SE
        mkRectFeat(fe - armLon, fs - brLat, fe + brLon, fs, "grid-deco:corners"),
        mkRectFeat(fe, fs, fe + brLon, fs + armLat, "grid-deco:corners"),
        // SW
        mkRectFeat(fw - brLon, fs - brLat, fw + armLon, fs, "grid-deco:corners"),
        mkRectFeat(fw - brLon, fs, fw, fs + armLat, "grid-deco:corners"),
      ];

      out.push({
        path: "ds-grid-focus-corners",
        visible: true,
        style: {
          strokeColor: "#fde047",
          strokeOpacity: 0.0,
          fillColor: "#fde047",
          fillOpacity: 0.98,
        },
        data: {
          type: "FeatureCollection",
          features: cornerFeatures,
        },
      });
    }
  }

  // 3. 数据集交互标绘地物图斑（仅在已选中某个责任格时显示与该责任格相交的编辑对象）+ OBB 朝向指示箭头
  const roiFeats = [];
  const obbArrowFeats = [];
  const sampleBuckets = new Map();
  let selectedSampleObj = null;

  const showCellSamples =
    Boolean(state.dsFocusedGridCellId) && getActiveSampleTaskType() !== "classification";
  for (const s of showCellSamples ? state.dsSamples || [] : []) {
    if (!s || !s.geometry) continue;
    let geom = sanitizeEarthRenderableGeometry(s.geometry);
    if (!geom) continue;
    if (s.sample_id === state.dsSelectedSampleId) {
      selectedSampleObj = s.geometry === geom ? s : { ...s, geometry: geom };
    }
    if (geom.type === "Point") {
      const [plon, plat] = geom.coordinates || [];
      if (!Number.isFinite(plon) || !Number.isFinite(plat)) continue;
      geom = makeTinyHandlePolygon(plon, plat, handleHalfDeg * 1.4);
    }
    const feat = {
      type: "Feature",
      properties: {
        id: `sample:${s.sample_id}`,
        sampleId: s.sample_id,
      },
      geometry: geom,
    };
    if (s.feature_kind === "ROI_BOX") {
      roiFeats.push(feat);
    } else {
      const color = s.class_color || "#2ecc71";
      if (!sampleBuckets.has(color)) {
        sampleBuckets.set(color, []);
      }
      sampleBuckets.get(color).push(feat);

      const obbCorners = s.properties?.["cangling:obb_corners"];
      if (Array.isArray(obbCorners) && obbCorners.length === 4) {
        const arrowLines = buildObbHeadingArrowLineFeatures(obbCorners);
        for (const af of arrowLines) obbArrowFeats.push(af);
      }
    }
  }

  if (roiFeats.length > 0) {
    out.push({
      path: "ds-samples-roi",
      visible: true,
      style: {
        strokeColor: "#f59e0b",
        strokeOpacity: 0.95,
        fillColor: "#f59e0b",
        fillOpacity: 0.05,
      },
      data: { type: "FeatureCollection", features: roiFeats },
    });
  }

  let sampleBucketIdx = 0;
  for (const [color, feats] of sampleBuckets.entries()) {
    if (!feats.length || sampleBucketIdx >= 8) break;
    sampleBucketIdx += 1;
    out.push({
      path: `ds-samples-cls-${sampleBucketIdx}`,
      visible: true,
      style: {
        strokeColor: color,
        strokeOpacity: 0.96,
        fillColor: color,
        fillOpacity: 0.25,
      },
      data: { type: "FeatureCollection", features: feats },
    });
  }

  if (obbArrowFeats.length > 0) {
    out.push({
      path: "ds-samples-obb-arrows",
      visible: true,
      style: {
        strokeColor: "#fde047",
        strokeOpacity: 0.98,
        fillColor: "#000000",
        fillOpacity: 0.0,
      },
      data: { type: "FeatureCollection", features: obbArrowFeats },
    });
  }

  // 3b. 当前选中的样本高亮框（支持 Shift+点击多选：前序被切割目标显示青色高亮，最后选中的切割刀对象显示亮橙色高亮）+ 编辑顶点手柄
  const orderedSelIds = getOrderedSelectedSampleIds();
  const isMultiSel = orderedSelIds.length >= 2;
  if (isMultiSel) {
    const targetIdSet = new Set(orderedSelIds.slice(0, -1));
    const multiTargetFeats = [];
    for (const s of state.dsSamples || []) {
      if (!s?.geometry || !targetIdSet.has(s.sample_id)) continue;
      let tGeom = sanitizeEarthRenderableGeometry(s.geometry);
      if (!tGeom) continue;
      if (tGeom.type === "Point") {
        const [plon, plat] = tGeom.coordinates || [];
        tGeom = makeTinyHandlePolygon(plon, plat, handleHalfDeg * 1.8);
      }
      multiTargetFeats.push({
        type: "Feature",
        properties: { id: `sample:${s.sample_id}` },
        geometry: tGeom,
      });
    }
    if (multiTargetFeats.length > 0) {
      out.push({
        path: "ds-samples-multi-targets",
        visible: true,
        style: {
          strokeColor: "#22d3ee",
          strokeOpacity: 1.0,
          fillColor: "#22d3ee",
          fillOpacity: 0.2,
        },
        data: { type: "FeatureCollection", features: multiTargetFeats },
      });
    }
  }

  if (selectedSampleObj && selectedSampleObj.geometry) {
    let selGeom = selectedSampleObj.geometry;
    if (selGeom.type === "Point") {
      const [plon, plat] = selGeom.coordinates || [];
      selGeom = makeTinyHandlePolygon(plon, plat, handleHalfDeg * 1.8);
    }
    const selHighlightColor = isMultiSel ? "#fb923c" : "#22d3ee";
    out.push({
      path: "ds-sample-selected",
      visible: true,
      style: {
        strokeColor: selHighlightColor,
        strokeOpacity: 1.0,
        fillColor: selHighlightColor,
        fillOpacity: isMultiSel ? 0.28 : 0.18,
      },
      data: {
        type: "FeatureCollection",
        features: [
          {
            type: "Feature",
            properties: { id: `sample:${selectedSampleObj.sample_id}` },
            geometry: selGeom,
          },
        ],
      },
    });

    if (state.dsSampleTool === "modify") {
      const handleFeats = [];
      const pushRingHandles = (ring) => {
        if (!Array.isArray(ring)) return;
        const limit = Math.min(ring.length - 1, 200);
        for (let i = 0; i < limit; i++) {
          const pt = ring[i];
          if (Array.isArray(pt) && pt.length >= 2) {
            handleFeats.push({
              type: "Feature",
              properties: {},
              geometry: makeTinyHandlePolygon(pt[0], pt[1], handleHalfDeg),
            });
          }
        }
      };
      if (selectedSampleObj.geometry.type === "Polygon") {
        (selectedSampleObj.geometry.coordinates || []).forEach(pushRingHandles);
      } else if (selectedSampleObj.geometry.type === "MultiPolygon") {
        (selectedSampleObj.geometry.coordinates || []).forEach((poly) =>
          (poly || []).forEach(pushRingHandles)
        );
      }
      if (handleFeats.length > 0) {
        out.push({
          path: "ds-sample-handles",
          visible: true,
          style: {
            strokeColor: "#0284c7",
            strokeOpacity: 1.0,
            fillColor: "#ffffff",
            fillOpacity: 0.95,
          },
          data: { type: "FeatureCollection", features: handleFeats },
        });
      }
    }
  }

  // 4. 正在绘制中的各类高级几何草稿预览（多边形 / 三点斜矩形 / 道路定宽缓冲 / 套索 / 一刀切分 / 挖洞 / 复制阵列）与磁吸靶环
  const activeCls =
    (state.dsLabelClasses || []).find((c) => c.id === state.dsActiveClassId) || null;
  let draftColor = activeCls ? activeCls.color : "#22d3ee";
  let draftFillOpacity = 0.24;
  const draftFeats = [];
  const tool = state.dsSampleTool;
  const dCoords = state.dsSampleDraftCoords || [];
  const hoverPt = state.dsSampleDraftHover;

  if ((tool === "polygon" || tool === "lasso" || tool === "erase") && dCoords.length > 0) {
    if (tool === "erase") {
      draftColor = "#ef4444";
      draftFillOpacity = 0.22;
    }
    const pts = hoverPt && tool !== "lasso" ? [...dCoords, hoverPt] : [...dCoords];
    if (pts.length >= 3) {
      draftFeats.push({
        type: "Feature",
        properties: {},
        geometry: { type: "Polygon", coordinates: [[...pts, pts[0]]] },
      });
    } else if (pts.length === 2) {
      draftFeats.push({
        type: "Feature",
        properties: {},
        geometry: { type: "LineString", coordinates: pts },
      });
    }
    if (tool !== "lasso") {
      for (const p of dCoords) {
        draftFeats.push({
          type: "Feature",
          properties: {},
          geometry: makeTinyHandlePolygon(p[0], p[1], handleHalfDeg * 0.85),
        });
      }
    }
  } else if ((tool === "rot-rect" || tool === "obb-rect") && dCoords.length > 0) {
    if (dCoords.length === 1 && hoverPt) {
      draftFeats.push({
        type: "Feature",
        properties: {},
        geometry: { type: "LineString", coordinates: [dCoords[0], hoverPt] },
      });
    } else if (dCoords.length >= 2) {
      const p3 = hoverPt || dCoords[1];
      const meta = buildObbRectMetaMeters(dCoords[0], dCoords[1], p3);
      if (meta) {
        draftFeats.push({
          type: "Feature",
          properties: {},
          geometry: { type: "Polygon", coordinates: [meta.ring] },
        });
        if (tool === "obb-rect") {
          for (const af of buildObbHeadingArrowLineFeatures(meta.corners)) {
            draftFeats.push(af);
          }
        }
      } else {
        draftFeats.push({
          type: "Feature",
          properties: {},
          geometry: { type: "LineString", coordinates: [dCoords[0], dCoords[1]] },
        });
      }
    }
    for (const p of dCoords) {
      draftFeats.push({
        type: "Feature",
        properties: {},
        geometry: makeTinyHandlePolygon(p[0], p[1], handleHalfDeg * 0.85),
      });
    }
  } else if (tool === "road-line" && dCoords.length > 0) {
    const pts = hoverPt ? [...dCoords, hoverPt] : [...dCoords];
    if (pts.length >= 2) {
      const roadPoly = buildClientRoadBufferPreviewPolygon(pts, state.dsRoadWidthM || 6.0);
      if (roadPoly) {
        draftFeats.push({
          type: "Feature",
          properties: {},
          geometry: roadPoly,
        });
      }
      draftFeats.push({
        type: "Feature",
        properties: {},
        geometry: { type: "LineString", coordinates: pts },
      });
    }
    for (const p of dCoords) {
      draftFeats.push({
        type: "Feature",
        properties: {},
        geometry: makeTinyHandlePolygon(p[0], p[1], handleHalfDeg * 0.8),
      });
    }
  } else if (tool === "split" && dCoords.length > 0) {
    draftColor = "#f97316";
    draftFillOpacity = 0.0;
    const pts = hoverPt ? [...dCoords, hoverPt] : [...dCoords];
    if (pts.length >= 2) {
      draftFeats.push({
        type: "Feature",
        properties: {},
        geometry: { type: "LineString", coordinates: pts },
      });
    }
    for (const p of dCoords) {
      draftFeats.push({
        type: "Feature",
        properties: {},
        geometry: makeTinyHandlePolygon(p[0], p[1], handleHalfDeg * 0.85),
      });
    }
  } else if (tool === "clone" && hoverPt && state.dsSelectedSampleId) {
    const tpl = (state.dsSamples || []).find((s) => s.sample_id === state.dsSelectedSampleId);
    if (tpl?.geometry) {
      draftColor = tpl.class_color || draftColor;
      const ghostGeom = translateGeojsonGeometryToCentroid(tpl.geometry, hoverPt[0], hoverPt[1]);
      if (ghostGeom) {
        draftFeats.push({
          type: "Feature",
          properties: {},
          geometry: ghostGeom,
        });
      }
    }
  } else if (tool === "magic-wand" && state.dsMagicWandPreviewGeom) {
    draftFillOpacity = 0.34;
    draftFeats.push({
      type: "Feature",
      properties: {},
      geometry: state.dsMagicWandPreviewGeom,
    });
  }

  if (draftFeats.length > 0) {
    out.push({
      path: "ds-sample-draft",
      visible: true,
      style: {
        strokeColor: draftColor,
        strokeOpacity: 1.0,
        fillColor: draftColor,
        fillOpacity: draftFillOpacity,
      },
      data: { type: "FeatureCollection", features: draftFeats },
    });
  }

  if (state.dsSnapHit && tool !== "none" && tool !== "pick-grid") {
    out.push({
      path: "ds-sample-snap-indicator",
      visible: true,
      style: {
        strokeColor: "#fbbf24",
        strokeOpacity: 1.0,
        fillColor: state.dsSnapHit.kind === "vertex" ? "#fbbf24" : "#000000",
        fillOpacity: state.dsSnapHit.kind === "vertex" ? 0.85 : 0.0,
      },
      data: {
        type: "FeatureCollection",
        features: [
          {
            type: "Feature",
            properties: {},
            geometry: makeTinyHandlePolygon(
              state.dsSnapHit.lon,
              state.dsSnapHit.lat,
              handleHalfDeg * 1.35
            ),
          },
        ],
      },
    });
  }

  return out;
}

// ---------------- 高效几何计算、磁吸咬合、直角化与多步撤销辅助器 ----------------

function lonLatToLocalMeters(lon, lat, originLon, originLat) {
  const cosLat = Math.max(0.15, Math.cos((originLat * Math.PI) / 180));
  return [(lon - originLon) * 111320 * cosLat, (lat - originLat) * 110540];
}

function localMetersToLonLat(xm, ym, originLon, originLat) {
  const cosLat = Math.max(0.15, Math.cos((originLat * Math.PI) / 180));
  return [originLon + xm / (111320 * cosLat), originLat + ym / 110540];
}

function buildObbRectMetaMeters(p1, p2, p3) {
  if (!p1 || !p2 || !p3) return null;
  const [lon0, lat0] = p1;
  const [vx, vy] = lonLatToLocalMeters(p2[0], p2[1], lon0, lat0);
  const baseLen = Math.hypot(vx, vy);
  if (baseLen < 0.15) return null;
  const ux = vx / baseLen;
  const uy = vy / baseLen;
  const nx = -uy;
  const ny = ux;
  const [p3x, p3y] = lonLatToLocalMeters(p3[0], p3[1], lon0, lat0);
  const h = p3x * nx + p3y * ny;
  if (Math.abs(h) < 0.15) return null;
  const c1 = [lon0, lat0];
  const c2 = [p2[0], p2[1]];
  const c3 = localMetersToLonLat(vx + h * nx, vy + h * ny, lon0, lat0);
  const c4 = localMetersToLonLat(h * nx, h * ny, lon0, lat0);
  // 航向角：0°=正北，顺时针 0~360°（车尾/船尾 p1 指向车头/船首 p2）
  const rawHeading = (Math.atan2(vx, vy) * 180) / Math.PI;
  const angleDeg = ((rawHeading % 360) + 360) % 360;
  return {
    ring: [c1, c2, c3, c4, c1],
    corners: [c1, c2, c3, c4],
    angleDeg,
  };
}

function buildRotatedRectRingMeters(p1, p2, p3) {
  const meta = buildObbRectMetaMeters(p1, p2, p3);
  return meta ? meta.ring : null;
}

function buildObbHeadingArrowLineFeatures(corners) {
  if (!Array.isArray(corners) || corners.length !== 4) return [];
  const [c1, c2, c3, c4] = corners;
  if (![c1, c2, c3, c4].every((p) => Array.isArray(p) && p.length >= 2)) return [];
  const cx = 0.25 * (c1[0] + c2[0] + c3[0] + c4[0]);
  const cy = 0.25 * (c1[1] + c2[1] + c3[1] + c4[1]);
  const headLon = 0.5 * (c2[0] + c3[0]);
  const headLat = 0.5 * (c2[1] + c3[1]);
  const [hxM, hyM] = lonLatToLocalMeters(headLon, headLat, cx, cy);
  const lenM = Math.hypot(hxM, hyM);
  if (lenM < 0.08) return [];
  const ux = hxM / lenM;
  const uy = hyM / lenM;
  const nx = -uy;
  const ny = ux;
  const wingBack = lenM * 0.42;
  const wingSide = lenM * 0.28;
  const tip = [headLon, headLat];
  const wLeft = localMetersToLonLat(
    hxM - ux * wingBack + nx * wingSide,
    hyM - uy * wingBack + ny * wingSide,
    cx,
    cy
  );
  const wRight = localMetersToLonLat(
    hxM - ux * wingBack - nx * wingSide,
    hyM - uy * wingBack - ny * wingSide,
    cx,
    cy
  );
  return [
    {
      type: "Feature",
      properties: {},
      geometry: { type: "LineString", coordinates: [[cx, cy], tip] },
    },
    {
      type: "Feature",
      properties: {},
      geometry: { type: "LineString", coordinates: [wLeft, tip, wRight] },
    },
  ];
}

function buildClientRoadBufferPreviewPolygon(coords, widthM) {
  if (!Array.isArray(coords) || coords.length < 2) return null;
  const halfW = Math.max(0.15, (Number(widthM) || 6.0) * 0.5);
  const [lon0, lat0] = coords[0];
  const ptsM = [];
  for (const c of coords) {
    const m = lonLatToLocalMeters(c[0], c[1], lon0, lat0);
    const prev = ptsM[ptsM.length - 1];
    if (!prev || Math.hypot(m[0] - prev[0], m[1] - prev[1]) > 0.08) {
      ptsM.push(m);
    }
  }
  if (ptsM.length < 2) return null;

  const segNormals = [];
  for (let i = 0; i < ptsM.length - 1; i++) {
    const dx = ptsM[i + 1][0] - ptsM[i][0];
    const dy = ptsM[i + 1][1] - ptsM[i][1];
    const len = Math.max(1e-6, Math.hypot(dx, dy));
    segNormals.push([-dy / len, dx / len]);
  }

  const leftPts = [];
  const rightPts = [];
  for (let i = 0; i < ptsM.length; i++) {
    let mx;
    let my;
    if (i === 0) {
      [mx, my] = segNormals[0];
    } else if (i === ptsM.length - 1) {
      [mx, my] = segNormals[segNormals.length - 1];
    } else {
      const nPrev = segNormals[i - 1];
      const nNext = segNormals[i];
      let bx = nPrev[0] + nNext[0];
      let by = nPrev[1] + nNext[1];
      const blen = Math.hypot(bx, by);
      if (blen < 1e-4) {
        [mx, my] = nNext;
      } else {
        bx /= blen;
        by /= blen;
        const cosHalf = Math.max(0.38, bx * nNext[0] + by * nNext[1]);
        const scale = Math.min(2.2, 1.0 / cosHalf);
        mx = bx * scale;
        my = by * scale;
      }
    }
    leftPts.push(
      localMetersToLonLat(ptsM[i][0] + mx * halfW, ptsM[i][1] + my * halfW, lon0, lat0)
    );
    rightPts.push(
      localMetersToLonLat(ptsM[i][0] - mx * halfW, ptsM[i][1] - my * halfW, lon0, lat0)
    );
  }
  const ring = [...leftPts, ...rightPts.reverse(), leftPts[0]];
  return { type: "Polygon", coordinates: [ring] };
}

function simplifyPolylineMeters(coords, toleranceM) {
  if (!Array.isArray(coords) || coords.length <= 3) return coords;
  const [lon0, lat0] = coords[0];
  const pts = coords.map((c) => ({
    ll: c,
    m: lonLatToLocalMeters(c[0], c[1], lon0, lat0),
  }));
  const keep = new Uint8Array(pts.length);
  keep[0] = 1;
  keep[pts.length - 1] = 1;
  const stack = [[0, pts.length - 1]];
  const tol2 = toleranceM * toleranceM;

  while (stack.length > 0) {
    const [first, last] = stack.pop();
    if (last <= first + 1) continue;
    const [x1, y1] = pts[first].m;
    const [x2, y2] = pts[last].m;
    const dx = x2 - x1;
    const dy = y2 - y1;
    const len2 = dx * dx + dy * dy;
    let maxDist2 = -1;
    let splitIdx = -1;
    for (let i = first + 1; i < last; i++) {
      const [px, py] = pts[i].m;
      let d2;
      if (len2 <= 1e-12) {
        d2 = (px - x1) * (px - x1) + (py - y1) * (py - y1);
      } else {
        const t = Math.max(0, Math.min(1, ((px - x1) * dx + (py - y1) * dy) / len2));
        const qx = x1 + t * dx;
        const qy = y1 + t * dy;
        d2 = (px - qx) * (px - qx) + (py - qy) * (py - qy);
      }
      if (d2 > maxDist2) {
        maxDist2 = d2;
        splitIdx = i;
      }
    }
    if (maxDist2 > tol2 && splitIdx > first) {
      keep[splitIdx] = 1;
      stack.push([first, splitIdx], [splitIdx, last]);
    }
  }
  return pts.filter((_, idx) => keep[idx] === 1).map((p) => p.ll);
}

function computeGeometryCentroidLonLat(geom) {
  let sumX = 0;
  let sumY = 0;
  let cnt = 0;
  const visitRing = (ring) => {
    if (!Array.isArray(ring)) return;
    const end = ring.length > 1 ? ring.length - 1 : ring.length;
    for (let i = 0; i < end; i++) {
      const pt = ring[i];
      if (Array.isArray(pt) && Number.isFinite(pt[0]) && Number.isFinite(pt[1])) {
        sumX += pt[0];
        sumY += pt[1];
        cnt += 1;
      }
    }
  };
  if (geom?.type === "Polygon") {
    visitRing(geom.coordinates?.[0]);
  } else if (geom?.type === "MultiPolygon") {
    (geom.coordinates || []).forEach((poly) => visitRing(poly?.[0]));
  }
  return cnt > 0 ? [sumX / cnt, sumY / cnt] : null;
}

function translateGeojsonGeometryToCentroid(geom, targetLon, targetLat) {
  const c = computeGeometryCentroidLonLat(geom);
  if (!c) return null;
  const [dxM, dyM] = lonLatToLocalMeters(targetLon, targetLat, c[0], c[1]);
  const shiftRing = (ring) =>
    (ring || []).map((pt) => {
      const [pxM, pyM] = lonLatToLocalMeters(pt[0], pt[1], c[0], c[1]);
      return localMetersToLonLat(pxM + dxM, pyM + dyM, c[0], c[1]);
    });
  if (geom.type === "Polygon") {
    return {
      type: "Polygon",
      coordinates: (geom.coordinates || []).map(shiftRing),
    };
  }
  if (geom.type === "MultiPolygon") {
    return {
      type: "MultiPolygon",
      coordinates: (geom.coordinates || []).map((poly) => (poly || []).map(shiftRing)),
    };
  }
  return null;
}

function orthogonalizeRingMeters(ring) {
  if (!Array.isArray(ring) || ring.length < 5) return ring;
  const open = ring.slice(0, -1);
  const n = open.length;
  if (n < 4) return ring;
  let lon0 = 0;
  let lat0 = 0;
  for (const p of open) {
    lon0 += p[0];
    lat0 += p[1];
  }
  lon0 /= n;
  lat0 /= n;
  const pts = open.map((p) => lonLatToLocalMeters(p[0], p[1], lon0, lat0));

  // 使用 4 倍角加权圆均值求解主正交轴角 theta（对 0°/90°/180°/270° 四条正交边同相叠加）
  let sumSin4 = 0;
  let sumCos4 = 0;
  let origSignedArea2 = 0;
  for (let i = 0; i < n; i++) {
    const a = pts[i];
    const b = pts[(i + 1) % n];
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const len = Math.hypot(dx, dy);
    if (len > 1e-4) {
      const ang = Math.atan2(dy, dx);
      sumSin4 += len * Math.sin(4 * ang);
      sumCos4 += len * Math.cos(4 * ang);
    }
    origSignedArea2 += a[0] * b[1] - b[0] * a[1];
  }
  const origArea = Math.abs(origSignedArea2) * 0.5;
  if (origArea < 0.05) return ring;
  const theta = 0.25 * Math.atan2(sumSin4, sumCos4);
  const cosT = Math.cos(-theta);
  const sinT = Math.sin(-theta);
  const rot = pts.map(([x, y]) => [x * cosT - y * sinT, x * sinT + y * cosT]);

  let aligned;
  if (n === 4) {
    // 4 顶点建筑/大棚：直接拟合等面积旋转外接矩形，保证四个角严格 90.00°
    const xs = rot.map((p) => p[0]).sort((a, b) => a - b);
    const ys = rot.map((p) => p[1]).sort((a, b) => a - b);
    const cx = 0.25 * (xs[0] + xs[1] + xs[2] + xs[3]);
    const cy = 0.25 * (ys[0] + ys[1] + ys[2] + ys[3]);
    let halfW = Math.max(0.2, 0.25 * (xs[2] + xs[3] - xs[0] - xs[1]));
    let halfH = Math.max(0.2, 0.25 * (ys[2] + ys[3] - ys[0] - ys[1]));
    const rectArea = 4 * halfW * halfH;
    if (rectArea > 1e-3) {
      const scale = Math.sqrt(origArea / rectArea);
      halfW *= scale;
      halfH *= scale;
    }
    const ccw = origSignedArea2 >= 0;
    aligned = ccw
      ? [
          [cx - halfW, cy - halfH],
          [cx + halfW, cy - halfH],
          [cx + halfW, cy + halfH],
          [cx - halfW, cy + halfH],
        ]
      : [
          [cx - halfW, cy - halfH],
          [cx - halfW, cy + halfH],
          [cx + halfW, cy + halfH],
          [cx + halfW, cy - halfH],
        ];
  } else {
    // L 形 / 多拐角建筑：在旋转主轴坐标系下将近似水平/垂直边对齐到正交直线并求交点
    const edgeModes = [];
    const edgeConsts = [];
    for (let i = 0; i < n; i++) {
      const a = rot[i];
      const b = rot[(i + 1) % n];
      const dx = b[0] - a[0];
      const dy = b[1] - a[1];
      if (Math.abs(dx) >= Math.abs(dy)) {
        edgeModes.push("H"); // y = const
        edgeConsts.push(0.5 * (a[1] + b[1]));
      } else {
        edgeModes.push("V"); // x = const
        edgeConsts.push(0.5 * (a[0] + b[0]));
      }
    }
    aligned = [];
    for (let i = 0; i < n; i++) {
      const prevIdx = (i - 1 + n) % n;
      const m1 = edgeModes[prevIdx];
      const m2 = edgeModes[i];
      if (m1 === "H" && m2 === "V") {
        aligned.push([edgeConsts[i], edgeConsts[prevIdx]]);
      } else if (m1 === "V" && m2 === "H") {
        aligned.push([edgeConsts[prevIdx], edgeConsts[i]]);
      } else if (m1 === "H" && m2 === "H") {
        aligned.push([rot[i][0], 0.5 * (edgeConsts[prevIdx] + edgeConsts[i])]);
      } else {
        aligned.push([0.5 * (edgeConsts[prevIdx] + edgeConsts[i]), rot[i][1]]);
      }
    }
  }

  const cosB = Math.cos(theta);
  const sinB = Math.sin(theta);
  const outOpen = aligned.map(([rx, ry]) =>
    localMetersToLonLat(rx * cosB - ry * sinB, rx * sinB + ry * cosB, lon0, lat0)
  );
  return [...outOpen, outOpen[0]];
}

function orthogonalizePolygonGeometry(geom) {
  if (!geom) return null;
  if (geom.type === "Polygon") {
    return {
      type: "Polygon",
      coordinates: (geom.coordinates || []).map(orthogonalizeRingMeters),
    };
  }
  if (geom.type === "MultiPolygon") {
    return {
      type: "MultiPolygon",
      coordinates: (geom.coordinates || []).map((poly) =>
        (poly || []).map(orthogonalizeRingMeters)
      ),
    };
  }
  return null;
}

function snapSampleLonLat(rawLon, rawLat, { altKey = false, excludeSampleId = null } = {}) {
  if (!state.dsSnapEnabled || altKey) {
    state.dsSnapHit = null;
    return [rawLon, rawLat];
  }
  const earth = getEarth();
  const camHeight = Number(earth?.getView()?.height) || 50_000;
  const tolM = Math.min(240, Math.max(0.3, camHeight * 0.011));

  let bestVertex = null;
  let bestVertexDistM = tolM;

  // 0. 优先磁吸当前多边形草稿起点（便于精准闭合）
  if (
    (state.dsSampleTool === "polygon" || state.dsSampleTool === "erase") &&
    state.dsSampleDraftCoords.length >= 3
  ) {
    const p0 = state.dsSampleDraftCoords[0];
    const [dx, dy] = lonLatToLocalMeters(p0[0], p0[1], rawLon, rawLat);
    const d = Math.hypot(dx, dy);
    if (d < bestVertexDistM * 1.15) {
      bestVertexDistM = d;
      bestVertex = { lon: p0[0], lat: p0[1], kind: "vertex" };
    }
  }

  const checkRingVertices = (ring) => {
    if (!Array.isArray(ring) || ring.length < 2) return;
    const end = ring.length - 1;
    for (let i = 0; i < end; i++) {
      const pt = ring[i];
      const [dx, dy] = lonLatToLocalMeters(pt[0], pt[1], rawLon, rawLat);
      const d = Math.hypot(dx, dy);
      if (d < bestVertexDistM) {
        bestVertexDistM = d;
        bestVertex = { lon: pt[0], lat: pt[1], kind: "vertex" };
      }
    }
  };

  for (const s of state.dsSamples || []) {
    if (!s?.geometry || s.sample_id === excludeSampleId) continue;
    const b = s.bbox;
    if (
      Array.isArray(b) &&
      b.length === 4 &&
      (rawLon < b[0] - 0.03 || rawLon > b[2] + 0.03 || rawLat < b[1] - 0.03 || rawLat > b[3] + 0.03)
    ) {
      continue;
    }
    if (s.geometry.type === "Polygon") {
      (s.geometry.coordinates || []).forEach(checkRingVertices);
    } else if (s.geometry.type === "MultiPolygon") {
      (s.geometry.coordinates || []).forEach((poly) => (poly || []).forEach(checkRingVertices));
    }
  }

  // 同时支持磁吸已激活责任格的四个角点
  for (const gc of state.dsGridCells || []) {
    if (!Array.isArray(gc?.core_bbox) || gc.core_bbox.length !== 4) continue;
    const [w, s, e, n] = gc.core_bbox;
    if (rawLon < w - 0.03 || rawLon > e + 0.03 || rawLat < s - 0.03 || rawLat > n + 0.03) continue;
    checkRingVertices([
      [w, s],
      [e, s],
      [e, n],
      [w, n],
      [w, s],
    ]);
  }

  if (bestVertex) {
    state.dsSnapHit = bestVertex;
    return [bestVertex.lon, bestVertex.lat];
  }

  // 2. 次优磁吸已有样本边线与责任格边框投影点
  let bestEdge = null;
  let bestEdgeDistM = tolM * 0.85;
  const checkRingEdges = (ring) => {
    if (!Array.isArray(ring) || ring.length < 2) return;
    for (let i = 0; i < ring.length - 1; i++) {
      const a = ring[i];
      const b = ring[i + 1];
      const [ax, ay] = lonLatToLocalMeters(a[0], a[1], rawLon, rawLat);
      const [bx, by] = lonLatToLocalMeters(b[0], b[1], rawLon, rawLat);
      const dx = bx - ax;
      const dy = by - ay;
      const len2 = dx * dx + dy * dy;
      if (len2 < 1e-8) continue;
      const t = Math.max(0, Math.min(1, (-ax * dx + -ay * dy) / len2));
      const px = ax + t * dx;
      const py = ay + t * dy;
      const d = Math.hypot(px, py);
      if (d < bestEdgeDistM) {
        bestEdgeDistM = d;
        const [sLon, sLat] = localMetersToLonLat(px, py, rawLon, rawLat);
        bestEdge = { lon: sLon, lat: sLat, kind: "edge" };
      }
    }
  };

  for (const s of state.dsSamples || []) {
    if (!s?.geometry || s.sample_id === excludeSampleId) continue;
    const b = s.bbox;
    if (
      Array.isArray(b) &&
      b.length === 4 &&
      (rawLon < b[0] - 0.03 || rawLon > b[2] + 0.03 || rawLat < b[1] - 0.03 || rawLat > b[3] + 0.03)
    ) {
      continue;
    }
    if (s.geometry.type === "Polygon") {
      (s.geometry.coordinates || []).forEach(checkRingEdges);
    } else if (s.geometry.type === "MultiPolygon") {
      (s.geometry.coordinates || []).forEach((poly) => (poly || []).forEach(checkRingEdges));
    }
  }
  for (const gc of state.dsGridCells || []) {
    if (!Array.isArray(gc?.core_bbox) || gc.core_bbox.length !== 4) continue;
    const [w, s, e, n] = gc.core_bbox;
    if (rawLon < w - 0.03 || rawLon > e + 0.03 || rawLat < s - 0.03 || rawLat > n + 0.03) continue;
    checkRingEdges([
      [w, s],
      [e, s],
      [e, n],
      [w, n],
      [w, s],
    ]);
  }

  state.dsSnapHit = bestEdge;
  return bestEdge ? [bestEdge.lon, bestEdge.lat] : [rawLon, rawLat];
}

function pushDatasetSampleUndoEntry(entry) {
  if (!entry) return;
  if (!Array.isArray(state.dsSampleUndoStack)) {
    state.dsSampleUndoStack = [];
  }
  state.dsSampleUndoStack.push(entry);
  if (state.dsSampleUndoStack.length > 30) {
    state.dsSampleUndoStack.shift();
  }
  if ($("btn-ds-sample-undo-action")) {
    $("btn-ds-sample-undo-action").disabled = false;
  }
}

async function performDatasetSampleUndo() {
  if ((state.dsSampleDraftCoords || []).length > 0) {
    state.dsSampleDraftCoords.pop();
    syncPolygonDraftHudButtons();
    syncEarthVectorScene();
    return;
  }
  const code = state.activeMosaicDatasetCode;
  if (!code || !Array.isArray(state.dsSampleUndoStack) || state.dsSampleUndoStack.length === 0) {
    return;
  }
  if (!canEditFocusedCellSamples()) {
    showToast(getFocusedGridCellEditStatus().reason || "请先选择一个可编辑的责任格");
    return;
  }
  const entry = state.dsSampleUndoStack.pop();
  try {
    if (entry.type === "create") {
      for (const sid of entry.sampleIds || []) {
        await fetch(
          withSampleProjectCellQuery(
            `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/${encodeURIComponent(sid)}`
          ),
          { method: "DELETE" }
        );
      }
      showToast("已撤销新增样本");
    } else if (entry.type === "modify") {
      await fetch(
        withSampleProjectCellQuery(
          `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/${encodeURIComponent(
            entry.sampleId
          )}`
        ),
        {
          method: "PATCH",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            geometry: entry.prevGeometry,
          }),
        }
      );
      showToast("已撤销几何修改");
    } else if (entry.type === "delete") {
      const toRestore = (entry.deletedSamples || []).map((s) => ({
        feature_kind: s.feature_kind || "ANNOTATION",
        class_id: s.class_id,
        class_name: s.class_name,
        class_color: s.class_color,
        sample_split: s.sample_split || "train",
        geometry: s.geometry,
        notes: s.notes,
        properties: s.properties,
      }));
      if (toRestore.length > 0) {
        await fetch(
          withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/samples`),
          {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              ...activeSampleProjectBodyFields(),
              samples: toRestore,
            }),
          }
        );
      }
      showToast("已恢复删除的样本");
    } else if (entry.type === "replace_batch") {
      for (const sid of entry.createdIds || []) {
        await fetch(
          withSampleProjectCellQuery(
            `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/${encodeURIComponent(sid)}`
          ),
          { method: "DELETE" }
        );
      }
      for (const upd of entry.updatedRevertList || []) {
        await fetch(
          withSampleProjectCellQuery(
            `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/${encodeURIComponent(
              upd.sample_id
            )}`
          ),
          {
            method: "PATCH",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              ...activeSampleProjectBodyFields(),
              geometry: upd.geometry,
            }),
          }
        );
      }
      const toReinsert = (entry.reinsertList || []).map((s) => ({
        feature_kind: s.feature_kind || "ANNOTATION",
        class_id: s.class_id,
        class_name: s.class_name,
        class_color: s.class_color,
        sample_split: s.sample_split || "train",
        geometry: s.geometry,
        notes: s.notes,
        properties: s.properties,
      }));
      if (toReinsert.length > 0) {
        await fetch(
          withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/samples`),
          {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              ...activeSampleProjectBodyFields(),
              samples: toReinsert,
            }),
          }
        );
      }
      showToast("已撤销拓扑切分/合并/挖洞操作");
    } else if (entry.type === "batch_class") {
      const byCid = new Map();
      for (const item of entry.previousClasses || []) {
        if (!item?.sample_id || !Number.isFinite(Number(item.class_id))) continue;
        const cid = Number(item.class_id);
        if (!byCid.has(cid)) byCid.set(cid, []);
        byCid.get(cid).push(item.sample_id);
      }
      for (const [cid, sids] of byCid.entries()) {
        await fetch(
          withSampleProjectQuery(
            `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/batch-class`
          ),
          {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
              ...activeSampleProjectBodyFields(),
              sample_ids: sids,
              class_id: cid,
            }),
          }
        );
      }
      showToast("已撤销批量样本类型修改");
    }
    await loadActiveDatasetSamplesAndAssets(code);
    refreshActiveDatasetLogsQuiet();
  } catch (err) {
    showToast(`撤销操作异常: ${err}`);
  }
}

function openAiExtractSettingsModal() {
  const modal = $("modal-sp-ai-extract");
  if (!modal) return;
  const prefs = state.aiExtractPrefs || {
    model: "auto",
    sensitivity: 0.5,
    replaceExisting: false,
  };
  if ($("sel-sp-ai-model")) {
    $("sel-sp-ai-model").value = prefs.model || "auto";
  }
  if ($("sel-sp-ai-sensitivity")) {
    const sVal = Number(prefs.sensitivity);
    $("sel-sp-ai-sensitivity").value =
      sVal <= 0.38 ? "0.3" : sVal >= 0.65 ? "0.72" : "0.5";
  }
  if ($("sel-sp-ai-replace")) {
    $("sel-sp-ai-replace").value = prefs.replaceExisting ? "replace" : "append";
  }
  const editSt = getFocusedGridCellEditStatus();
  const activeCls = (state.dsLabelClasses || []).find((c) => c.id === state.dsActiveClassId);
  const clsLabel = activeCls ? `「${activeCls.name} (#${activeCls.id})」` : `#${state.dsActiveClassId || 1}`;
  if ($("sp-ai-extract-cell-desc")) {
    $("sp-ai-extract-cell-desc").textContent = editSt.cell
      ? `当前选中责任格：${editSt.cell.cell_code} · 提取结果将赋予当前激活类别 ${clsLabel}（支持 Ctrl+Z 一键撤销）。`
      : `当前尚未选中责任格（可先预设模型与灵敏度偏好，点选责任格后左键点击 AI 按钮或按 A 键立即提取）。`;
  }
  if ($("btn-sp-ai-run-now")) {
    $("btn-sp-ai-run-now").disabled = !editSt.editable || Boolean(state.dsAiExtracting);
  }
  openModal("modal-sp-ai-extract");
}

function saveAiExtractSettingsFromModal() {
  const model = $("sel-sp-ai-model")?.value || "auto";
  const sensitivity = Number($("sel-sp-ai-sensitivity")?.value || "0.5");
  const replaceExisting = $("sel-sp-ai-replace")?.value === "replace";
  state.aiExtractPrefs = {
    model,
    sensitivity: Number.isFinite(sensitivity) ? sensitivity : 0.5,
    replaceExisting,
  };
}

async function runAiExtractOnFocusedCell() {
  if (state.dsAiExtracting) return;
  const code = state.activeMosaicDatasetCode;
  const editSt = getFocusedGridCellEditStatus();
  if (!code || !editSt.editable || !editSt.cell) {
    showToast(editSt.reason || "请先点选一个可编辑的责任格后再执行 AI 自动提取");
    return;
  }

  const targetCell = editSt.cell;
  const taskType = getActiveSampleTaskType();
  const prefs = state.aiExtractPrefs || {
    model: "auto",
    sensitivity: 0.5,
    replaceExisting: false,
  };
  const activeCid = state.dsActiveClassId || (state.dsLabelClasses?.[0]?.id ?? 1);
  const activeCls = (state.dsLabelClasses || []).find((c) => c.id === activeCid);
  const clsName = activeCls ? activeCls.name : `类别 #${activeCid}`;

  const hudStyle =
    typeof readHudRasterStyleInputs === "function" ? readHudRasterStyleInputs() : {};
  const t1Stretch =
    taskType === "change_detection"
      ? state.cdStyleT1?.stretch || hudStyle.stretch || ""
      : hudStyle.stretch || "";
  const t2Stretch =
    taskType === "change_detection"
      ? state.cdStyleT2?.stretch || hudStyle.stretch || ""
      : "";
  const decloudOn = $("chk-raster-decloud") ? Boolean($("chk-raster-decloud").checked) : true;

  state.dsAiExtracting = true;
  renderDatasetInspectorSamplesPane();
  const sumEl = $("ds-insp-samples-summary");
  if (sumEl) {
    sumEl.textContent = `正在对责任格 ${targetCell.cell_code} 执行 AI 自动提取…`;
  }

  try {
    const resp = await fetch(
      withSampleProjectQuery(
        `/api/v1/model/datasets/${encodeURIComponent(code)}/grid/cells/${encodeURIComponent(
          targetCell.cell_id
        )}/ai-extract`
      ),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          class_id: activeCid,
          model: prefs.model || "auto",
          sensitivity: Number.isFinite(Number(prefs.sensitivity))
            ? Number(prefs.sensitivity)
            : 0.5,
          replace_existing: Boolean(prefs.replaceExisting),
          decloud: decloudOn,
          t1_stretch: t1Stretch || undefined,
          t2_stretch: t2Stretch || undefined,
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || `AI 自动提取失败 (HTTP ${resp.status})`);
      return;
    }

    if (data.updatedCell && Array.isArray(state.dsGridCells)) {
      const idx = state.dsGridCells.findIndex((c) => c.cell_id === data.updatedCell.cell_id);
      if (idx >= 0) {
        state.dsGridCells[idx] = { ...state.dsGridCells[idx], ...data.updatedCell };
      }
    }

    const modelLabel = data.modelUsed || "AI";
    const costText = Number.isFinite(Number(data.inferenceMs))
      ? ` · ${Math.round(Number(data.inferenceMs))} ms`
      : "";

    if (taskType === "classification") {
      const cids = Array.isArray(data.classIds) ? data.classIds : [];
      syncEarthVectorScene();
      refreshActiveDatasetLogsQuiet();
      showToast(
        `AI 场景识别完成（${modelLabel}${costText}）：责任格 ${targetCell.cell_code} 赋予 ${cids.length} 个标签`
      );
      return;
    }

    const createdSamples = Array.isArray(data.samples) ? data.samples : [];
    const createdIds = createdSamples.map((s) => s.sample_id).filter(Boolean);
    const beforeSamples = Array.isArray(data.replacedBeforeSamples)
      ? data.replacedBeforeSamples
      : [];
    const updatedSamples = Array.isArray(data.replacedUpdatedSamples)
      ? data.replacedUpdatedSamples
      : [];
    const deletedIds = Array.isArray(data.replacedDeletedIds) ? data.replacedDeletedIds : [];

    if (beforeSamples.length > 0) {
      const updSet = new Set(updatedSamples.map((s) => s.sample_id));
      const delSet = new Set(deletedIds);
      pushDatasetSampleUndoEntry({
        type: "replace_batch",
        createdIds,
        updatedRevertList: beforeSamples.filter((s) => updSet.has(s.sample_id)),
        reinsertList: beforeSamples.filter((s) => delSet.has(s.sample_id)),
      });
    } else if (createdIds.length > 0) {
      pushDatasetSampleUndoEntry({
        type: "create",
        sampleIds: createdIds,
      });
    }

    const delSet = new Set(deletedIds);
    const updMap = new Map(updatedSamples.map((s) => [s.sample_id, s]));
    const createdIdSet = new Set(createdIds);
    const nextList = [
      ...createdSamples,
      ...(state.dsSamples || [])
        .filter((s) => !delSet.has(s.sample_id) && !createdIdSet.has(s.sample_id))
        .map((s) => updMap.get(s.sample_id) || s),
    ];
    state.dsSamples = nextList;
    setSelectedSampleIds([]);
    syncFocusedCellLocalSampleCounts(createdSamples.length - deletedIds.length);
    updateDatasetSampleAndInferenceTabCounts();
    syncEarthVectorScene();
    refreshActiveDatasetLogsQuiet();

    if (createdSamples.length > 0) {
      showToast(
        `AI 提取完成（${modelLabel}${costText}）：责任格 ${targetCell.cell_code} 新增 ${createdSamples.length} 个「${clsName}」对象（Ctrl+Z 可撤销）`
      );
    } else {
      showToast(
        `AI 提取完成（${modelLabel}${costText}）：责任格 ${targetCell.cell_code} 未检出新的显著目标（可右键 AI 按钮调高灵敏度）`
      );
    }
  } catch (err) {
    showToast(`AI 自动提取请求异常: ${err}`);
  } finally {
    state.dsAiExtracting = false;
    renderDatasetInspectorSamplesPane();
  }
}

async function orthogonalizeSelectedDatasetSample() {
  const code = state.activeMosaicDatasetCode;
  if (!code || !canEditFocusedCellSamples()) return;
  const sel = (state.dsSamples || []).find((s) => s.sample_id === state.dsSelectedSampleId);
  if (!sel?.geometry) {
    showToast("请先点选一个多边形样本后再执行直角化 (Q)");
    return;
  }
  const prevGeom = JSON.parse(JSON.stringify(sel.geometry));
  const orthoGeom = orthogonalizePolygonGeometry(sel.geometry);
  if (!orthoGeom) {
    showToast("当前样本几何类型不支持直角化");
    return;
  }
  try {
    const resp = await fetch(
      withSampleProjectCellQuery(
        `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/${encodeURIComponent(
          sel.sample_id
        )}`
      ),
      {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          geometry: orthoGeom,
          avoid_overlap: shouldAvoidSampleOverlapClient(),
          split_overlaps: shouldAutoSplitSampleOverlapsClient(),
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok || !data.sample) {
      showToast(data.error || "直角化规整失败");
      return;
    }
    const replaced = Array.isArray(data.replacedSamples) ? data.replacedSamples : [];
    const created = Array.isArray(data.createdSamples) ? data.createdSamples : [];
    if (data.splitTriggered && replaced.length > 0 && created.length > 0) {
      const restoredReplaced = replaced.map((s) =>
        s.sample_id === sel.sample_id ? { ...s, geometry: prevGeom } : s
      );
      pushDatasetSampleUndoEntry({
        type: "replace_batch",
        createdIds: created.map((s) => s.sample_id),
        reinsertList: restoredReplaced,
        updatedRevertList: [],
      });
      const repSet = new Set(replaced.map((s) => s.sample_id));
      state.dsSamples = [
        ...created,
        ...state.dsSamples.filter((s) => !repSet.has(s.sample_id)),
      ];
      setSelectedSampleIds([created[0].sample_id]);
      renderDatasetInspectorSamplesPane();
      syncEarthVectorScene();
      showToast(`已直角化并将重叠区域自动分割为 ${created.length} 个独立多边形（可 Ctrl+Z 撤销）`);
      return;
    }
    pushDatasetSampleUndoEntry({
      type: "modify",
      sampleId: sel.sample_id,
      prevGeometry: prevGeom,
    });
    const idx = state.dsSamples.findIndex((x) => x.sample_id === sel.sample_id);
    if (idx >= 0) state.dsSamples[idx] = data.sample;
    touchFocusedGridCellTimestamp();
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    showToast("已规整为 90° 标准直角");
  } catch (err) {
    showToast(`直角化异常: ${err}`);
  }
}

const VALID_SAMPLE_TOOLS = [
  "box-select",
  "polygon",
  "rot-rect",
  "obb-rect",
  "rect",
  "road-line",
  "lasso",
  "magic-wand",
  "cls-paint",
  "cls-box",
  "cls-erase",
  "modify",
  "split",
  "erase",
  "clone",
  "pick-grid",
];

function setDatasetSampleTool(nextTool) {
  const tool = VALID_SAMPLE_TOOLS.includes(nextTool) ? nextTool : "none";
  if (tool === "box-select") {
    const editSt = getFocusedGridCellEditStatus();
    if (!editSt.hasCell) {
      showToast("请先点选一个责任格加载格内对象后再拉框选择");
      nextTool = "none";
    }
  } else if (
    tool !== "none" &&
    tool !== "pick-grid" &&
    tool !== "cls-paint" &&
    tool !== "cls-box" &&
    tool !== "cls-erase"
  ) {
    const editSt = getFocusedGridCellEditStatus();
    if (!editSt.editable) {
      showToast(editSt.reason || "请先选择一个可编辑的责任格");
      nextTool = "none";
    }
  }
  const finalTool = VALID_SAMPLE_TOOLS.includes(nextTool) ? nextTool : "none";
  if (finalTool !== "none" && state.drawAoiActive) {
    setDrawAoiMode(false);
  }
  if (finalTool === "pick-grid" && state.dsFocusedGridCellId) {
    state.dsFocusedGridCellId = null;
    state.dsSamples = [];
    setSelectedSampleIds([]);
  }
  state.dsSampleTool = finalTool;
  state.dsSampleDraftCoords = [];
  state.dsSampleDraftHover = null;
  state.dsMagicWandPreviewGeom = null;
  state.dsSnapHit = null;

  const glass = $("sample-draw-glass");
  const hud = $("sample-draw-hud");
  const hudText = $("sample-draw-hud-text");
  const roadWidthWrap = $("wrap-sample-road-width");
  const wandTolWrap = $("wrap-sample-wand-tol");
  const undoBtn = $("btn-sample-draw-undo");
  const finishBtn = $("btn-sample-draw-finish");
  const cancelBtn = $("btn-sample-draw-cancel");
  if (cancelBtn) {
    cancelBtn.classList.remove("hidden");
    cancelBtn.textContent = "退出";
  }
  $("sample-drag-rect")?.classList.add("hidden");

  if (glass) {
    glass.classList.toggle("hidden", finalTool === "none");
    glass.classList.toggle("is-modify-mode", finalTool === "modify");
    glass.classList.remove("is-modify-dragging", "is-right-panning");
  }
  roadWidthWrap?.classList.toggle("hidden", finalTool !== "road-line");
  if ($("inp-sample-road-width")) {
    $("inp-sample-road-width").value = String(state.dsRoadWidthM || 6);
  }
  wandTolWrap?.classList.toggle("hidden", finalTool !== "magic-wand");
  if ($("inp-sample-wand-tol")) {
    $("inp-sample-wand-tol").value = String(state.dsMagicWandTolerance || 22);
  }

  if (hud && hudText) {
    hud.classList.toggle("hidden", finalTool === "none");
    if (finalTool === "box-select") {
      hudText.textContent =
        "拉框选择：按住左键拖拽框选目标（Shift+拉框追加 · Alt+拉框仅选全包含 · 单击点选/清空 · 右键平移）";
    } else if (finalTool === "polygon") {
      hudText.textContent = "左键落点（支持磁吸）· 右键拖动平移地图 · 双击或按 Enter / 空格 闭合保存";
    } else if (finalTool === "obb-rect") {
      hudText.textContent =
        "有向旋转框(OBB)：点 1→2 沿目标车尾→车头/船首定朝向与长度，点 3 推出宽度（右键拖动平移）";
    } else if (finalTool === "rot-rect") {
      hudText.textContent = "点第 1、2 点定底边，点第 3 点推出斜矩形（右键拖动平移地图）";
    } else if (finalTool === "rect") {
      hudText.textContent = "按住左键拖拽拉出水平正框 (HBB) · 右键拖动平移地图";
    } else if (finalTool === "cls-paint") {
      hudText.textContent = `点选赋类：点击任意影像处为网格赋予当前场景类别${
        state.dsClsMultiLabel ? "（多标签叠加模式）" : ""
      } · 右键拖动平移`;
    } else if (finalTool === "cls-box") {
      hudText.textContent = "框选刷类：按住左键拉框，批量将框内责任格赋予当前场景类别 · 右键拖动平移";
    } else if (finalTool === "cls-erase") {
      hudText.textContent = "擦除标签：点击单个网格或拖拽拉框清空场景类别标签 · 右键拖动平移";
    } else if (finalTool === "road-line") {
      hudText.textContent = "沿道路中心点画折线（Alt+滚轮调宽，右键拖动平移）· 双击生成路面";
    } else if (finalTool === "lasso") {
      hudText.textContent = "按住左键沿边界顺滑拖拽闭合 · 右键拖动平移地图";
    } else if (finalTool === "magic-wand") {
      hudText.textContent =
        "魔术棒：单击提取相邻同色像素 · 按住左键左右拖拽实时预览容差 · Alt+滚轮微调容差 · 右键平移";
    } else if (finalTool === "split") {
      hudText.textContent = "画切分折线贯穿目标图斑（右键拖动平移）· 双击或按 Enter / 空格 一刀切分";
    } else if (finalTool === "erase") {
      hudText.textContent = "按住左键拉框（或连续点画多边形双击）挖洞擦除 · 右键拖动平移";
    } else if (finalTool === "clone") {
      if (!state.dsSelectedSampleId && state.dsSamples.length > 0) {
        state.dsSelectedSampleId = state.dsSamples[0].sample_id;
      }
      hudText.textContent = state.dsSelectedSampleId
        ? "移动鼠标预览 · 左键连续摆放阵列 · 右键拖动平移地图（Esc 退出）"
        : "请先点选一个模板样本以复制阵列（右键拖动平移地图）";
    } else if (finalTool === "pick-grid") {
      const pickStrat = readPickGridStrategyPayload();
      if (pickStrat.grid_mode === "quadtree") {
        hudText.textContent = "连续左键点击激活多处四叉树责任格（不自动缩放 · 右键拖动平移 · Esc 退出）";
      } else {
        const blk = pickStrat.block_px || 4096;
        hudText.textContent = `连续左键点击添加 ${blk}×${blk}px 责任格（不自动缩放 · 右键拖动平移 · Esc 退出）`;
      }
    } else if (finalTool === "modify") {
      if (!state.dsSelectedSampleId && state.dsSamples.length > 0) {
        state.dsSelectedSampleId = state.dsSamples[0].sample_id;
      }
      hudText.textContent = state.dsSelectedSampleId
        ? "左键拖拽顶点/边线修边 · 右键单击顶点删点 · Q 直角化 · Enter / 空格 完成编辑"
        : "请先点选一条已有样本后再编辑顶点（右键拖动平移地图）";
    }
  }
  undoBtn?.classList.add("hidden");
  finishBtn?.classList.add("hidden");

  document.querySelectorAll("[data-sample-tool]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.sampleTool === finalTool);
  });
  renderDatasetInspectorSamplesPane();
  syncEarthVectorScene();
}

function syncPolygonDraftHudButtons() {
  const tool = state.dsSampleTool;
  const n = state.dsSampleDraftCoords.length;
  const hud = $("sample-draw-hud");
  const hudText = $("sample-draw-hud-text");
  const cancelBtn = $("btn-sample-draw-cancel");
  if (tool === "none") {
    const multiIds = getOrderedSelectedSampleIds();
    const taskType = getActiveSampleTaskType();
    const editSt = getFocusedGridCellEditStatus();
    if (
      hud &&
      hudText &&
      editSt.editable &&
      multiIds.length >= 2 &&
      (taskType === "segmentation" || taskType === "change_detection")
    ) {
      hud.classList.remove("hidden");
      $("wrap-sample-road-width")?.classList.add("hidden");
      $("wrap-sample-wand-tol")?.classList.add("hidden");
      $("btn-sample-draw-undo")?.classList.add("hidden");
      $("btn-sample-draw-finish")?.classList.add("hidden");
      if (cancelBtn) {
        cancelBtn.classList.remove("hidden");
        cancelBtn.textContent = "取消多选";
      }
      hudText.textContent = `已多选 ${multiIds.length} 个对象 · 合并 [G] · 点击右侧「样本类型」统一改类 · Break 分割 [B / Shift+B]`;
    } else if (hud && hudText && taskType !== "classification") {
      $("wrap-sample-road-width")?.classList.add("hidden");
      $("wrap-sample-wand-tol")?.classList.add("hidden");
      $("btn-sample-draw-undo")?.classList.add("hidden");
      $("btn-sample-draw-finish")?.classList.add("hidden");
      if (!editSt.hasCell) {
        hud.classList.remove("hidden");
        cancelBtn?.classList.add("hidden");
        hudText.textContent =
          (state.dsGridCells || []).length > 0
            ? "未选责任格 · 请在地图或左侧列表点选一个责任格，加载相交对象后解锁编辑"
            : "请先在左侧点击「+ 批量添加」生成责任格，再点选责任格开始编辑";
      } else {
        hud.classList.remove("hidden");
        if (cancelBtn) {
          cancelBtn.classList.remove("hidden");
          cancelBtn.textContent = "退出选格";
        }
        const cellSampleCnt = (state.dsSamples || []).filter((s) => s.feature_kind !== "ROI_BOX").length;
        hudText.textContent = !editSt.editable
          ? editSt.reason
          : state.dsLoadingCellSamples
            ? `责任格 ${editSt.cell.cell_code} · 正在拉取相交对象…`
            : `当前责任格：${editSt.cell.cell_code}（相交对象 ${cellSampleCnt} 个）· 已解锁编辑工具`;
      }
    } else {
      hud?.classList.add("hidden");
    }
    return;
  }
  if (cancelBtn) {
    cancelBtn.classList.remove("hidden");
    cancelBtn.textContent = "退出";
  }
  const multiVertexTools = ["polygon", "rot-rect", "obb-rect", "road-line", "split", "erase"];
  $("btn-sample-draw-undo")?.classList.toggle(
    "hidden",
    !multiVertexTools.includes(tool) || n === 0
  );
  const canFinish =
    ((tool === "polygon" || tool === "erase") && n >= 3) ||
    ((tool === "road-line" || tool === "split") && n >= 2);
  $("btn-sample-draw-finish")?.classList.toggle("hidden", !canFinish);
  $("wrap-sample-wand-tol")?.classList.toggle("hidden", tool !== "magic-wand");

  if (!hudText) return;
  if (tool === "magic-wand" && !state.dsMagicWandPreviewGeom) {
    hudText.textContent =
      "魔术棒：单击提取相邻同色像素 · 按住左键左右拖拽实时预览容差 · Alt+滚轮微调容差 · 右键平移";
    return;
  }
  if (tool === "box-select") {
    const selCount = getOrderedSelectedSampleIds().length;
    hudText.textContent =
      selCount > 0
        ? `拉框选择：已选中 ${selCount} 个对象 · Delete 批量删除 · 点右侧「样本类型」统一改类 · G 合并 · B 分割（Shift+拉框追加）`
        : "拉框选择：按住左键拖拽框选目标（Shift+拉框追加 · Alt+拉框仅选全包含 · 单击空白清空 · 右键平移）";
    return;
  }
  if (tool === "polygon") {
    hudText.textContent =
      n === 0
        ? "点击影像添加多边形起点（滚轮缩放，Alt 临时关闭磁吸）"
        : n < 3
          ? `已落 ${n} 个点 · 继续点击添加顶点`
          : `已落 ${n} 个点 · 双击或按 Enter / 空格 闭合保存`;
  } else if (tool === "obb-rect") {
    hudText.textContent =
      n === 0
        ? "点击目标尾部（第 1 点）或按住拖拽快速拉正框"
        : n === 1
          ? "点击目标头部（第 2 点）锁定主轴朝向与长度"
          : "移动鼠标预览朝向箭头，点击第 3 点确定目标宽度";
  } else if (tool === "rot-rect") {
    hudText.textContent =
      n === 0
        ? "点击第 1 个角点确定底边起点（或直接按住拖拽拉框）"
        : n === 1
          ? "点击第 2 个角点锁定底边朝向与长度"
          : "移动鼠标并点击第 3 点确定垂直宽度，生成标准 90° 斜矩形";
  } else if (tool === "road-line") {
    hudText.textContent =
      n === 0
        ? "点击道路/沟渠中心起点（Alt+滚轮可随时调路宽）"
        : `已落 ${n} 个中心点 · 双击或按 Enter / 空格 生成 ${(state.dsRoadWidthM || 6).toFixed(1)}m 宽道路面`;
  } else if (tool === "split") {
    hudText.textContent =
      n === 0
        ? "在待切分图斑外侧点击起点，画折线完整贯穿图斑"
        : `已落 ${n} 个切分点 · 双击或按 Enter / 空格 零缝隙一刀切分`;
  } else if (tool === "erase") {
    hudText.textContent =
      n === 0
        ? "按住拖拽拉框挖洞，或点击落点勾画多边形擦除区"
        : n < 3
          ? `挖洞多边形已落 ${n} 个点 · 继续点击`
          : `挖洞多边形已落 ${n} 个点 · 双击或按 Enter / 空格 执行挖洞擦除`;
  }
}

function shouldAvoidSampleOverlapClient() {
  if (!state.dsAvoidOverlap) return false;
  const taskType = getActiveSampleTaskType();
  return taskType === "segmentation" || taskType === "change_detection";
}

function shouldAutoSplitSampleOverlapsClient() {
  if (state.dsAvoidOverlap) return false;
  const taskType = getActiveSampleTaskType();
  return taskType === "segmentation" || taskType === "change_detection";
}

async function resolveActiveDatasetSampleOverlaps() {
  const code = state.activeMosaicDatasetCode;
  if (!code || !canEditFocusedCellSamples()) return;
  const btn = $("btn-ds-resolve-overlaps");
  if (btn) btn.disabled = true;
  try {
    const resp = await fetch(
      withSampleProjectQuery(
        `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/resolve-overlaps`
      ),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "拓扑去重叠失败");
      return;
    }
    const beforeList = Array.isArray(data.beforeSamples) ? data.beforeSamples : [];
    const updatedList = Array.isArray(data.updatedSamples) ? data.updatedSamples : [];
    const deletedIds = Array.isArray(data.deletedIds) ? data.deletedIds : [];
    if (beforeList.length === 0) {
      showToast("当前责任格相交多边形均无重叠");
      return;
    }
    const delSet = new Set(deletedIds);
    pushDatasetSampleUndoEntry({
      type: "replace_batch",
      createdIds: [],
      reinsertList: beforeList.filter((s) => delSet.has(s.sample_id)),
      updatedRevertList: beforeList.filter((s) => !delSet.has(s.sample_id)),
    });

    const updMap = new Map(updatedList.map((s) => [s.sample_id, s]));
    state.dsSamples = state.dsSamples
      .filter((s) => !delSet.has(s.sample_id))
      .map((s) => updMap.get(s.sample_id) || s);
    if (delSet.has(state.dsSelectedSampleId)) {
      setSelectedSampleIds(updatedList[0] ? [updatedList[0].sample_id] : []);
    } else {
      setSelectedSampleIds(getOrderedSelectedSampleIds());
    }
    syncFocusedCellLocalSampleCounts(-deletedIds.length);
    showToast(
      `已自动裁齐 ${updatedList.length} 个重叠多边形${
        deletedIds.length ? `（移除完全重复 ${deletedIds.length} 个）` : ""
      }，可按 Ctrl+Z 撤销`
    );
    updateDatasetSampleAndInferenceTabCounts();
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    refreshActiveDatasetLogsQuiet();
  } catch (err) {
    showToast(`拓扑去重叠异常: ${err}`);
  } finally {
    renderDatasetInspectorSamplesPane();
  }
}

async function submitBreakSelectedSamples({ keepCutter = false } = {}) {
  const code = state.activeMosaicDatasetCode;
  if (!code || !canEditFocusedCellSamples()) return;
  const selIds = getOrderedSelectedSampleIds();
  if (selIds.length < 2) {
    showToast("请先按住 Shift 点击选择至少 2 个多边形（最后点选的为切割对象）");
    return;
  }
  const cutterId = selIds[selIds.length - 1];
  const targetIds = selIds.slice(0, -1);

  const btnDiscard = $("btn-ds-break-discard");
  const btnKeep = $("btn-ds-break-keep");
  if (btnDiscard) btnDiscard.disabled = true;
  if (btnKeep) btnKeep.disabled = true;

  try {
    const resp = await fetch(
      withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/samples/break`),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          target_sample_ids: targetIds,
          cutter_sample_id: cutterId,
          keep_cutter: Boolean(keepCutter),
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "Break 分割失败");
      return;
    }
    const replaced = Array.isArray(data.replacedSamples) ? data.replacedSamples : [];
    const created = Array.isArray(data.createdSamples) ? data.createdSamples : [];
    const repIdSet = new Set(replaced.map((s) => s.sample_id));

    pushDatasetSampleUndoEntry({
      type: "replace_batch",
      createdIds: created.map((s) => s.sample_id),
      reinsertList: replaced,
      updatedRevertList: [],
    });

    state.dsSamples = [
      ...created,
      ...state.dsSamples.filter((s) => !repIdSet.has(s.sample_id)),
    ];
    if (keepCutter) {
      setSelectedSampleIds([cutterId]);
    } else {
      setSelectedSampleIds(created.length > 0 ? [created[0].sample_id] : []);
    }
    syncFocusedCellLocalSampleCounts(created.length - replaced.length);
    showToast(
      keepCutter
        ? `Break All 完成：分割生成 ${created.length} 个子对象，并保留了末选对象（可 Ctrl+Z 撤销）`
        : `Break 分割完成：分割生成 ${created.length} 个子对象，已移除末选切割对象（可 Ctrl+Z 撤销）`
    );
    updateDatasetSampleAndInferenceTabCounts();
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    refreshActiveDatasetLogsQuiet();
  } catch (err) {
    showToast(`Break 分割异常: ${err}`);
  } finally {
    renderDatasetInspectorSamplesPane();
  }
}

async function submitMergeSelectedSamples() {
  const code = state.activeMosaicDatasetCode;
  if (!code || !canEditFocusedCellSamples()) return;
  const selIds = getOrderedSelectedSampleIds();
  if (selIds.length < 2) {
    showToast("请先按住 Shift 点击选择至少 2 个多边形后再执行合并 (G)");
    return;
  }
  const btnMerge = $("btn-ds-merge-selected");
  if (btnMerge) btnMerge.disabled = true;

  try {
    const resp = await fetch(
      withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/samples/merge`),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          sample_ids: selIds,
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok || !data.mergedSample) {
      showToast(data.error || "合并多选多边形失败");
      return;
    }
    const merged = normalizeSampleRecordClient(data.mergedSample);
    const replaced = Array.isArray(data.replacedSamples)
      ? data.replacedSamples.map(normalizeSampleRecordClient)
      : [];
    const repIdSet = new Set(replaced.map((s) => s.sample_id));

    pushDatasetSampleUndoEntry({
      type: "replace_batch",
      createdIds: [merged.sample_id],
      reinsertList: replaced,
      updatedRevertList: [],
    });

    state.dsSamples = [
      merged,
      ...state.dsSamples.filter((s) => !repIdSet.has(s.sample_id)),
    ];
    state.dsActiveClassId = merged.class_id;
    setSelectedSampleIds([merged.sample_id]);
    syncFocusedCellLocalSampleCounts(1 - replaced.length);
    showToast(
      `已将 ${replaced.length} 个多选多边形合并为 1 个「${merged.class_name}」整体对象（可 Ctrl+Z 撤销）`
    );
    updateDatasetSampleAndInferenceTabCounts();
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    refreshActiveDatasetLogsQuiet();
  } catch (err) {
    showToast(`合并多边形异常: ${err}`);
  } finally {
    renderDatasetInspectorSamplesPane();
  }
}

async function batchUpdateSelectedSamplesClass(nextClassId, explicitIds = null) {
  const code = state.activeMosaicDatasetCode;
  if (!code || !canEditFocusedCellSamples()) {
    renderDatasetInspectorSamplesPane();
    return;
  }
  const targetIds = Array.isArray(explicitIds) && explicitIds.length > 0
    ? [...explicitIds]
    : getOrderedSelectedSampleIds();
  if (targetIds.length === 0) {
    renderDatasetInspectorSamplesPane();
    return;
  }
  const idSet = new Set(targetIds);
  const selectedObjs = (state.dsSamples || []).filter((s) => idSet.has(s.sample_id));
  const needsChange = selectedObjs.some((s) => Number(s.class_id) !== Number(nextClassId));
  if (!needsChange) {
    renderDatasetInspectorSamplesPane();
    return;
  }

  try {
    const resp = await fetch(
      withSampleProjectQuery(
        `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/batch-class`
      ),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          sample_ids: targetIds,
          class_id: Number(nextClassId),
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "批量设定样本类型失败");
      renderDatasetInspectorSamplesPane();
      return;
    }
    const updatedList = Array.isArray(data.updatedSamples) ? data.updatedSamples : [];
    const prevList = Array.isArray(data.previousClasses) ? data.previousClasses : [];
    if (prevList.length > 0) {
      pushDatasetSampleUndoEntry({
        type: "batch_class",
        previousClasses: prevList,
      });
    }
    const updMap = new Map(updatedList.map((s) => [s.sample_id, s]));
    state.dsSamples = state.dsSamples.map((s) => updMap.get(s.sample_id) || s);
    setSelectedSampleIds(targetIds);
    touchFocusedGridCellTimestamp();

    const clsObj = (state.dsLabelClasses || []).find((c) => c.id === Number(nextClassId));
    const clsLabel = clsObj?.name || updatedList[0]?.class_name || `类别 ${nextClassId}`;
    showToast(
      updatedList.length > 1
        ? `已将 ${updatedList.length} 个选中对象统一设定为「${clsLabel}」（可 Ctrl+Z 撤销）`
        : `已将选中对象类型修改为「${clsLabel}」（可 Ctrl+Z 撤销）`
    );
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    refreshActiveDatasetLogsQuiet();
  } catch (err) {
    showToast(`批量设定样本类型异常: ${err}`);
    renderDatasetInspectorSamplesPane();
  }
}

async function submitDrawnDatasetSample(
  geometry,
  featureKind = "ANNOTATION",
  extraProperties = null
) {
  const code = state.activeMosaicDatasetCode;
  if (!code || !geometry || !canEditFocusedCellSamples()) return;
  try {
    const payload = {
      ...activeSampleProjectBodyFields(),
      feature_kind: featureKind,
      class_id: state.dsActiveClassId,
      sample_split: state.dsActiveSplit || "train",
      geometry,
      avoid_overlap: featureKind === "ANNOTATION" && shouldAvoidSampleOverlapClient(),
      split_overlaps: featureKind === "ANNOTATION" && shouldAutoSplitSampleOverlapsClient(),
    };
    if (extraProperties && typeof extraProperties === "object") {
      payload.properties = extraProperties;
    }
    const resp = await fetch(
      withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/samples`),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "保存标注样本失败");
      return;
    }
    const added = Array.isArray(data.samples) ? data.samples : [];
    const replaced = Array.isArray(data.replacedSamples) ? data.replacedSamples : [];
    if (replaced.length > 0 && added.length > 0) {
      pushDatasetSampleUndoEntry({
        type: "replace_batch",
        createdIds: added.map((s) => s.sample_id),
        reinsertList: replaced,
        updatedRevertList: [],
      });
      const repIdSet = new Set(replaced.map((s) => s.sample_id));
      state.dsSamples = [
        ...added,
        ...state.dsSamples.filter((s) => !repIdSet.has(s.sample_id)),
      ];
      setSelectedSampleIds([added[0].sample_id]);
      syncFocusedCellLocalSampleCounts(added.length - replaced.length);
      showToast(
        `重叠多边形已自动分割为 ${added.length} 个独立图斑（可 Shift+点击 多选合并或改类，Ctrl+Z 撤销）`
      );
    } else if (added.length > 0) {
      pushDatasetSampleUndoEntry({
        type: "create",
        sampleIds: added.map((s) => s.sample_id),
      });
      state.dsSamples = [...added, ...state.dsSamples];
      setSelectedSampleIds([added[0].sample_id]);
      syncFocusedCellLocalSampleCounts(added.length);
    }
    updateDatasetSampleAndInferenceTabCounts();
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    refreshActiveDatasetLogsQuiet();
  } catch (err) {
    showToast(`保存样本异常: ${err}`);
  }
}

async function toggleSelectedSampleDifficult() {
  const code = state.activeMosaicDatasetCode;
  const sel = (state.dsSamples || []).find((s) => s.sample_id === state.dsSelectedSampleId);
  if (sel && code && canEditFocusedCellSamples()) {
    const nextDiff = !Boolean(sel.properties?.["cangling:difficult"]);
    const nextProps = {
      ...(sel.properties || {}),
      "cangling:difficult": nextDiff,
    };
    try {
      const resp = await fetch(
        withSampleProjectCellQuery(
          `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/${encodeURIComponent(
            sel.sample_id
          )}`
        ),
        {
          method: "PATCH",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            properties: nextProps,
          }),
        }
      );
      const data = await resp.json().catch(() => ({}));
      if (resp.ok && data.sample) {
        const idx = state.dsSamples.findIndex((x) => x.sample_id === sel.sample_id);
        if (idx >= 0) state.dsSamples[idx] = data.sample;
        state.dsDetectionDifficult = nextDiff;
        renderDatasetInspectorSamplesPane();
        syncEarthVectorScene();
        showToast(nextDiff ? "已将选中目标标记为困难样本 (difficult=1)" : "已取消困难样本标记");
        return;
      }
    } catch (err) {
      showToast(`更新困难样本标记失败: ${err}`);
      return;
    }
  }
  state.dsDetectionDifficult = !state.dsDetectionDifficult;
  renderDatasetInspectorSamplesPane();
  showToast(
    state.dsDetectionDifficult
      ? "后续新绘检测框将默认标记为困难样本 (difficult=1)"
      : "已恢复普通样本模式 (difficult=0)"
  );
}

async function patchClassificationGridCells(cellIds, nextClassIds) {
  const code = state.activeMosaicDatasetCode;
  if (!code || !Array.isArray(cellIds) || cellIds.length === 0) return false;
  try {
    const resp = await fetch(
      withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/grid/cells`),
      {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          cell_ids: cellIds,
          class_ids: nextClassIds,
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "场景网格赋类失败");
      return false;
    }
    const idSet = new Set(cellIds);
    for (const c of state.dsGridCells || []) {
      if (idSet.has(c.cell_id)) {
        c.class_ids = [...nextClassIds];
        if (nextClassIds.length > 0 && c.status !== "APPROVED") {
          c.status = "COMPLETED";
        } else if (nextClassIds.length === 0 && c.status !== "APPROVED") {
          c.status = "PENDING";
        }
      }
    }
    updateDatasetSampleAndInferenceTabCounts();
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    refreshActiveDatasetLogsQuiet();
    return true;
  } catch (err) {
    showToast(`场景网格赋类异常: ${err}`);
    return false;
  }
}

async function applyClassificationTagAtLonLat(lon, lat, { erase = false } = {}) {
  const code = state.activeMosaicDatasetCode;
  if (!code) return;
  let hitCell = (state.dsGridCells || []).find((c) => {
    if (!Array.isArray(c?.core_bbox) || c.core_bbox.length !== 4) return false;
    const [w, s, e, n] = c.core_bbox;
    return lon >= w && lon <= e && lat >= s && lat <= n;
  });

  if (!hitCell) {
    if (erase) {
      showToast("该位置尚无已赋类场景网格");
      return;
    }
    const defPx = state.activeSampleProject?.default_patch_size || 512;
    try {
      const assignees = state.username ? [state.username] : [];
      const aResp = await fetch(
        withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/grid/activate`),
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            mode: "point",
            lonlat: [lon, lat],
            assignees,
            auto_split: false,
            grid_mode: "fixed",
            block_px: defPx,
          }),
        }
      );
      const aData = await aResp.json().catch(() => ({}));
      if (!aResp.ok) {
        showToast(aData.error || "该位置激活场景切片格失败");
        return;
      }
      hitCell = Array.isArray(aData.cells) ? aData.cells[0] : null;
      await fetchDatasetSamplesAndGridForActiveProject(code, { reloadAssets: false });
      if (hitCell) {
        hitCell =
          (state.dsGridCells || []).find((x) => x.cell_id === hitCell.cell_id) || hitCell;
      }
    } catch (err) {
      showToast(`激活场景网格失败: ${err}`);
      return;
    }
  }

  if (!hitCell) return;
  let nextIds = [];
  if (!erase) {
    if (state.dsClsMultiLabel) {
      const cur = Array.isArray(hitCell.class_ids) ? [...hitCell.class_ids] : [];
      if (cur.includes(state.dsActiveClassId)) {
        nextIds = cur.filter((x) => x !== state.dsActiveClassId);
      } else {
        nextIds = [...cur, state.dsActiveClassId];
      }
    } else {
      nextIds = [state.dsActiveClassId];
    }
  }
  state.dsFocusedGridCellId = hitCell.cell_id;
  await patchClassificationGridCells([hitCell.cell_id], nextIds);
}

async function applyClassificationTagInBbox([w, s, eLon, n], { erase = false } = {}) {
  const hitCells = (state.dsGridCells || []).filter((c) => {
    if (!Array.isArray(c?.core_bbox) || c.core_bbox.length !== 4) return false;
    const [cw, cs, ce, cn] = c.core_bbox;
    return !(ce < w || cw > eLon || cn < s || cs > n);
  });
  if (hitCells.length === 0) {
    showToast(
      erase
        ? "框选范围内无已赋类网格"
        : "框选范围内尚无激活网格，请先点击「+ 抽样派单」生成场景网格，或用「点选赋类」即点即建"
    );
    return;
  }
  if (erase) {
    await patchClassificationGridCells(
      hitCells.map((c) => c.cell_id),
      []
    );
    showToast(`已清空 ${hitCells.length} 个网格的场景标签`);
    return;
  }
  if (!state.dsClsMultiLabel) {
    await patchClassificationGridCells(
      hitCells.map((c) => c.cell_id),
      [state.dsActiveClassId]
    );
    showToast(`已为 ${hitCells.length} 个网格批量赋予场景类别`);
    return;
  }
  for (const c of hitCells) {
    const cur = Array.isArray(c.class_ids) ? [...c.class_ids] : [];
    if (!cur.includes(state.dsActiveClassId)) {
      cur.push(state.dsActiveClassId);
      await patchClassificationGridCells([c.cell_id], cur);
    }
  }
  showToast(`已为 ${hitCells.length} 个网格叠加场景标签`);
}

async function submitRoadBufferSample(lineCoords) {
  const code = state.activeMosaicDatasetCode;
  if (!code || !Array.isArray(lineCoords) || lineCoords.length < 2 || !canEditFocusedCellSamples()) {
    return;
  }
  const widthM = Math.max(0.3, Math.min(300, Number(state.dsRoadWidthM) || 6.0));
  try {
    const resp = await fetch(
      withSampleProjectQuery(
        `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/road-buffer`
      ),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          geometry: { type: "LineString", coordinates: lineCoords },
          width_m: widthM,
          class_id: state.dsActiveClassId,
          sample_split: state.dsActiveSplit || "train",
          avoid_overlap: shouldAvoidSampleOverlapClient(),
          split_overlaps: shouldAutoSplitSampleOverlapsClient(),
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok || !data.sample) {
      showToast(data.error || "道路定宽缓冲生成失败");
      return;
    }
    const replaced = Array.isArray(data.replacedSamples) ? data.replacedSamples : [];
    const created = Array.isArray(data.createdSamples) && data.createdSamples.length > 0
      ? data.createdSamples
      : [data.sample];
    if (replaced.length > 0) {
      pushDatasetSampleUndoEntry({
        type: "replace_batch",
        createdIds: created.map((s) => s.sample_id),
        reinsertList: replaced,
        updatedRevertList: [],
      });
      const repSet = new Set(replaced.map((s) => s.sample_id));
      state.dsSamples = [
        ...created,
        ...state.dsSamples.filter((s) => !repSet.has(s.sample_id)),
      ];
      setSelectedSampleIds([created[0].sample_id]);
      syncFocusedCellLocalSampleCounts(created.length - replaced.length);
      showToast(`道路面已与重叠多边形自动分割为 ${created.length} 个独立图斑（可 Ctrl+Z 撤销）`);
    } else {
      pushDatasetSampleUndoEntry({
        type: "create",
        sampleIds: created.map((s) => s.sample_id),
      });
      state.dsSamples = [...created, ...state.dsSamples];
      setSelectedSampleIds([created[0].sample_id]);
      syncFocusedCellLocalSampleCounts(created.length);
    }
    updateDatasetSampleAndInferenceTabCounts();
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    refreshActiveDatasetLogsQuiet();
  } catch (err) {
    showToast(`道路定宽缓冲异常: ${err}`);
  }
}

async function submitSplitSamplesByLine(lineCoords) {
  const code = state.activeMosaicDatasetCode;
  if (!code || !Array.isArray(lineCoords) || lineCoords.length < 2 || !canEditFocusedCellSamples()) {
    return;
  }
  try {
    const resp = await fetch(
      withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/samples/split`),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          blade_line: { type: "LineString", coordinates: lineCoords },
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "一刀切分图斑失败");
      return;
    }
    const replaced = Array.isArray(data.replacedSamples) ? data.replacedSamples : [];
    const created = Array.isArray(data.createdSamples) ? data.createdSamples : [];
    if (created.length > 0) {
      pushDatasetSampleUndoEntry({
        type: "replace_batch",
        createdIds: created.map((s) => s.sample_id),
        reinsertList: replaced,
        updatedRevertList: [],
      });
      const removedSet = new Set(replaced.map((s) => s.sample_id));
      state.dsSamples = [
        ...created,
        ...state.dsSamples.filter((s) => !removedSet.has(s.sample_id)),
      ];
      setSelectedSampleIds([created[0].sample_id]);
      syncFocusedCellLocalSampleCounts(created.length - replaced.length);
      showToast(`已将 ${replaced.length} 个图斑切分为 ${created.length} 个零缝隙共边图斑`);
      updateDatasetSampleAndInferenceTabCounts();
      renderDatasetInspectorSamplesPane();
      syncEarthVectorScene();
      refreshActiveDatasetLogsQuiet();
    }
  } catch (err) {
    showToast(`切分图斑异常: ${err}`);
  }
}

async function submitEraseSamplesByPolygon(polyGeom) {
  const code = state.activeMosaicDatasetCode;
  if (!code || !polyGeom || !canEditFocusedCellSamples()) return;
  try {
    const resp = await fetch(
      withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/samples/erase`),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          eraser_polygon: polyGeom,
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "挖洞/擦除失败");
      return;
    }
    const beforeList = Array.isArray(data.beforeSamples) ? data.beforeSamples : [];
    const updatedList = Array.isArray(data.updatedSamples) ? data.updatedSamples : [];
    const deletedIds = Array.isArray(data.deletedIds) ? data.deletedIds : [];
    const delSet = new Set(deletedIds);

    pushDatasetSampleUndoEntry({
      type: "replace_batch",
      createdIds: [],
      reinsertList: beforeList.filter((s) => delSet.has(s.sample_id)),
      updatedRevertList: beforeList.filter((s) => !delSet.has(s.sample_id)),
    });

    const updMap = new Map(updatedList.map((s) => [s.sample_id, s]));
    state.dsSamples = state.dsSamples
      .filter((s) => !delSet.has(s.sample_id))
      .map((s) => updMap.get(s.sample_id) || s);
    if (updatedList.length > 0) {
      setSelectedSampleIds([updatedList[0].sample_id]);
    } else if (delSet.has(state.dsSelectedSampleId)) {
      setSelectedSampleIds([]);
    }
    syncFocusedCellLocalSampleCounts(-deletedIds.length);
    showToast(
      `挖洞/擦除完成（更新 ${updatedList.length} 个图斑${
        deletedIds.length ? `，移除 ${deletedIds.length} 个` : ""
      }）`
    );
    updateDatasetSampleAndInferenceTabCounts();
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    refreshActiveDatasetLogsQuiet();
  } catch (err) {
    showToast(`挖洞/擦除异常: ${err}`);
  }
}

async function finishActivePolygonDraft() {
  const tool = state.dsSampleTool;
  const coords = [...(state.dsSampleDraftCoords || [])];
  if ((tool === "polygon" || tool === "erase") && coords.length >= 3) {
    state.dsSampleDraftCoords = [];
    state.dsSampleDraftHover = null;
    syncPolygonDraftHudButtons();
    syncEarthVectorScene();
    const poly = { type: "Polygon", coordinates: [[...coords, coords[0]]] };
    if (tool === "erase") {
      await submitEraseSamplesByPolygon(poly);
    } else {
      await submitDrawnDatasetSample(poly, "ANNOTATION");
    }
    return;
  }
  if (tool === "road-line" && coords.length >= 2) {
    state.dsSampleDraftCoords = [];
    state.dsSampleDraftHover = null;
    syncPolygonDraftHudButtons();
    syncEarthVectorScene();
    await submitRoadBufferSample(coords);
    return;
  }
  if (tool === "split" && coords.length >= 2) {
    state.dsSampleDraftCoords = [];
    state.dsSampleDraftHover = null;
    syncPolygonDraftHudButtons();
    syncEarthVectorScene();
    await submitSplitSamplesByLine(coords);
  }
}

function findEditableVertexOrEdgeTarget(lon, lat) {
  const earth = getEarth();
  const camHeight = Number(earth?.getView()?.height) || 50_000;
  const tolDeg = Math.min(0.15, Math.max(0.00004, (camHeight / 111_000) * 0.022));

  const candidates = [];
  const sel = state.dsSamples.find((s) => s.sample_id === state.dsSelectedSampleId);
  if (sel) candidates.push(sel);
  for (const s of state.dsSamples) {
    if (!sel || s.sample_id !== sel.sample_id) candidates.push(s);
  }

  // 1. 优先匹配已有顶点
  let bestHit = null;
  let bestDist = tolDeg;
  const inspectRingVertices = (sample, polyIdx, ringIdx, ring) => {
    if (!Array.isArray(ring) || ring.length < 4) return;
    for (let i = 0; i < ring.length - 1; i++) {
      const d = Math.hypot(ring[i][0] - lon, ring[i][1] - lat);
      if (d < bestDist) {
        bestDist = d;
        bestHit = { sample, polyIdx, ringIdx, vertexIdx: i, insertEdge: false };
      }
    }
  };
  for (const s of candidates) {
    if (s.geometry?.type === "Polygon") {
      (s.geometry.coordinates || []).forEach((r, rIdx) => inspectRingVertices(s, 0, rIdx, r));
    } else if (s.geometry?.type === "MultiPolygon") {
      (s.geometry.coordinates || []).forEach((poly, pIdx) =>
        (poly || []).forEach((r, rIdx) => inspectRingVertices(s, pIdx, rIdx, r))
      );
    }
    if (bestHit && s === sel) break;
  }
  if (bestHit) return bestHit;

  // 2. 若点击落在当前选中样本的边线上，则自动在该边插入一个新顶点供拖拽微调
  if (sel) {
    let bestEdge = null;
    let bestEdgeDist = tolDeg * 0.85;
    const inspectRingEdges = (polyIdx, ringIdx, ring) => {
      if (!Array.isArray(ring) || ring.length < 4) return;
      for (let i = 0; i < ring.length - 1; i++) {
        const [x1, y1] = ring[i];
        const [x2, y2] = ring[i + 1];
        const dx = x2 - x1;
        const dy = y2 - y1;
        const len2 = dx * dx + dy * dy;
        if (len2 <= 1e-16) continue;
        const t = Math.max(0.12, Math.min(0.88, ((lon - x1) * dx + (lat - y1) * dy) / len2));
        const projX = x1 + t * dx;
        const projY = y1 + t * dy;
        const d = Math.hypot(lon - projX, lat - projY);
        if (d < bestEdgeDist) {
          bestEdgeDist = d;
          bestEdge = { sample: sel, polyIdx, ringIdx, vertexIdx: i + 1, insertEdge: true };
        }
      }
    };
    if (sel.geometry?.type === "Polygon") {
      (sel.geometry.coordinates || []).forEach((r, rIdx) => inspectRingEdges(0, rIdx, r));
    } else if (sel.geometry?.type === "MultiPolygon") {
      (sel.geometry.coordinates || []).forEach((poly, pIdx) =>
        (poly || []).forEach((r, rIdx) => inspectRingEdges(pIdx, rIdx, r))
      );
    }
    if (bestEdge) return bestEdge;
  }

  // 3. 若点击在另一条样本内部，则切换选中该样本
  for (const s of state.dsSamples) {
    if (s.geometry && pointInGeojsonGeometry(lon, lat, s.geometry)) {
      return { sample: s, selectOnly: true };
    }
  }
  return null;
}

// ---------------- 拉框选择（精确多边形-矩形几何相交 / 全包含测试） ----------------

function segmentsIntersect2D(ax, ay, bx, by, cx, cy, dx, dy) {
  const orient = (px, py, qx, qy, rx, ry) => (qx - px) * (ry - py) - (qy - py) * (rx - px);
  const onSeg = (px, py, qx, qy, rx, ry) =>
    qx >= Math.min(px, rx) - 1e-12 &&
    qx <= Math.max(px, rx) + 1e-12 &&
    qy >= Math.min(py, ry) - 1e-12 &&
    qy <= Math.max(py, ry) + 1e-12;

  const o1 = orient(ax, ay, bx, by, cx, cy);
  const o2 = orient(ax, ay, bx, by, dx, dy);
  const o3 = orient(cx, cy, dx, dy, ax, ay);
  const o4 = orient(cx, cy, dx, dy, bx, by);

  if (((o1 > 0 && o2 < 0) || (o1 < 0 && o2 > 0)) && ((o3 > 0 && o4 < 0) || (o3 < 0 && o4 > 0))) {
    return true;
  }
  if (Math.abs(o1) <= 1e-15 && onSeg(ax, ay, cx, cy, bx, by)) return true;
  if (Math.abs(o2) <= 1e-15 && onSeg(ax, ay, dx, dy, bx, by)) return true;
  if (Math.abs(o3) <= 1e-15 && onSeg(cx, cy, ax, ay, dx, dy)) return true;
  if (Math.abs(o4) <= 1e-15 && onSeg(cx, cy, bx, by, dx, dy)) return true;
  return false;
}

function sampleGeometryMatchesSelectBox(geom, [w, s, eLon, n], { containOnly = false } = {}) {
  if (!geom || !geom.type) return false;
  const ptInBox = (lon, lat) => lon >= w && lon <= eLon && lat >= s && lat <= n;

  if (geom.type === "Point") {
    const [lon, lat] = geom.coordinates || [];
    return Number.isFinite(lon) && Number.isFinite(lat) && ptInBox(lon, lat);
  }

  const rings = [];
  if (geom.type === "Polygon") {
    if (Array.isArray(geom.coordinates?.[0])) rings.push(geom.coordinates[0]);
  } else if (geom.type === "MultiPolygon") {
    for (const poly of geom.coordinates || []) {
      if (Array.isArray(poly?.[0])) rings.push(poly[0]);
    }
  } else if (geom.type === "LineString") {
    if (Array.isArray(geom.coordinates)) rings.push(geom.coordinates);
  }
  if (rings.length === 0) return false;

  if (containOnly) {
    for (const ring of rings) {
      if (!ring.length) return false;
      for (const pt of ring) {
        if (!Array.isArray(pt) || pt.length < 2 || !ptInBox(pt[0], pt[1])) {
          return false;
        }
      }
    }
    return true;
  }

  // 相交模式：1. 快速 AABB 排除；2. 任一多边形顶点在框内；3. 任一框角点在多边形内；4. 任一边与框四边相交
  const boxEdges = [
    [w, s, eLon, s],
    [eLon, s, eLon, n],
    [eLon, n, w, n],
    [w, n, w, s],
  ];
  for (const ring of rings) {
    let rMinX = Infinity;
    let rMinY = Infinity;
    let rMaxX = -Infinity;
    let rMaxY = -Infinity;
    for (const pt of ring) {
      if (!Array.isArray(pt) || pt.length < 2) continue;
      const [px, py] = pt;
      if (ptInBox(px, py)) return true;
      if (px < rMinX) rMinX = px;
      if (px > rMaxX) rMaxX = px;
      if (py < rMinY) rMinY = py;
      if (py > rMaxY) rMaxY = py;
    }
    if (rMaxX < w || rMinX > eLon || rMaxY < s || rMinY > n) continue;

    for (let i = 0; i < ring.length - 1; i++) {
      const a = ring[i];
      const b = ring[i + 1];
      if (!a || !b) continue;
      for (const [cx, cy, dx, dy] of boxEdges) {
        if (segmentsIntersect2D(a[0], a[1], b[0], b[1], cx, cy, dx, dy)) {
          return true;
        }
      }
    }
  }
  const corners = [
    [w, s],
    [eLon, s],
    [eLon, n],
    [w, n],
  ];
  if (geom.type === "Polygon" || geom.type === "MultiPolygon") {
    for (const [cx, cy] of corners) {
      if (pointInGeojsonGeometry(cx, cy, geom)) return true;
    }
  }
  return false;
}

function applyBoxSelectionInBbox([w, s, eLon, n], { shiftKey = false, altKey = false } = {}) {
  const candidates = (state.dsSamples || []).filter(
    (item) =>
      item &&
      item.sample_id &&
      item.feature_kind !== "ROI_BOX" &&
      item.geometry &&
      sampleGeometryMatchesSelectBox(item.geometry, [w, s, eLon, n], {
        containOnly: Boolean(altKey),
      })
  );
  const hitIds = candidates.map((item) => item.sample_id);
  if (shiftKey) {
    const merged = [...getOrderedSelectedSampleIds()];
    for (const id of hitIds) {
      if (!merged.includes(id)) merged.push(id);
    }
    setSelectedSampleIds(merged);
  } else {
    setSelectedSampleIds(hitIds);
  }
  renderDatasetInspectorSamplesPane();
  syncEarthVectorScene();
  if (hitIds.length > 0) {
    showToast(
      `已框选 ${getOrderedSelectedSampleIds().length} 个目标${
        altKey ? "（严格全包含模式）" : ""
      }`
    );
  } else if (!shiftKey) {
    showToast(
      altKey
        ? "框内无完全包含的目标（松开 Alt 拉框可选择相交目标）"
        : "选框内未命中任何标注目标"
    );
  }
}

// ---------------- 纯前端离屏瓦片 Canvas 魔术棒（Flood-Fill + 60FPS 容差实时预览） ----------------

function lonLatToWebMercatorGlobalPx(lon, lat, z) {
  const clampedLat = Math.max(-85.05112878, Math.min(85.05112878, lat));
  const sinLat = Math.sin((clampedLat * Math.PI) / 180);
  const worldPx = 256 * Math.pow(2, z);
  const gx = ((lon + 180) / 360) * worldPx;
  const gy = (0.5 - Math.log((1 + sinLat) / (1 - sinLat)) / (4 * Math.PI)) * worldPx;
  return [gx, gy];
}

function webMercatorGlobalPxToLonLat(gx, gy, z) {
  const worldPx = 256 * Math.pow(2, z);
  const lon = (gx / worldPx) * 360 - 180;
  const mercN = Math.PI - (2 * Math.PI * gy) / worldPx;
  const lat = (180 / Math.PI) * Math.atan(0.5 * (Math.exp(mercN) - Math.exp(-mercN)));
  return [Math.round(lon * 1e7) / 1e7, Math.round(lat * 1e7) / 1e7];
}

function resolveMagicWandVisibleTileSource(nx, ny) {
  const cdPair = getActiveChangeDetectionPair();
  const decloudOn = $("chk-layer-decloud") ? $("chk-layer-decloud").checked : true;
  const decloudParam = decloudOn ? "&decloud=1" : "";

  if (cdPair) {
    let showT1 = Boolean(state.cdBlinkShowT1Only);
    if (!showT1 && state.overlaySwipeEnabled) {
      const isAxisY = state.overlaySwipeAxis === "y";
      const rawRatio = isAxisY ? state.overlaySwipeRatioY : state.overlaySwipeRatioX;
      const ratio = Number.isFinite(rawRatio) ? rawRatio : 0.5;
      const isSwapped = Boolean(
        isAxisY ? state.overlaySwipeFlippedY : state.overlaySwipeFlippedX
      );
      const coord = isAxisY ? ny : nx;
      // 未互换时 < ratio 为上层 T2，>= ratio 为下层 T1；互换后相反
      showT1 = isSwapped ? coord < ratio : coord >= ratio;
    }
    const role = showT1 ? "cd_t1" : "cd_t2";
    const dsCode = showT1 ? cdPair.t1Code : cdPair.t2Code;
    const qs = getRasterStyleQueryForRole(role);
    const ampStyle = qs ? `&${qs.slice(1)}` : "";
    const meta = state.cdMosaicInfoCache.get(dsCode);
    const maxZoom = maxZoomForGsd(Number.isFinite(meta?.minGsd) ? meta.minGsd : 10.0);
    return {
      layerTag: showT1 ? "t1" : "t2",
      maxZoom,
      urlTpl: `/tiles/dataset/${encodeURIComponent(dsCode)}/{z}/{x}/{y}.webp?cd_role=${
        showT1 ? "t1" : "t2"
      }${ampStyle}${decloudParam}`,
    };
  }

  const code = state.activeMosaicDatasetCode;
  if (!code) return null;
  const qs = getCurrentRasterStyleQuery();
  const ampStyle = qs ? `&${qs.slice(1)}` : "";
  const hiddenIds = state.hiddenMosaicSceneIds || new Set();
  const localScenes = (state.activeMosaicScenes || []).filter(
    (s) => s && !hiddenIds.has(String(s.id || "")) && s.has_local_cog
  );
  const dsRev = shortDatasetRevision(localScenes);
  const excludeParam =
    hiddenIds.size > 0
      ? `&exclude_items=${encodeURIComponent(Array.from(hiddenIds).join(","))}`
      : "";
  const dsMinGsd = localScenes.reduce((acc, sc) => {
    const g = Number(sc?.gsd);
    return Number.isFinite(g) && g > 0 ? Math.min(acc, g) : acc;
  }, Infinity);
  const maxZoom = maxZoomForGsd(Number.isFinite(dsMinGsd) ? dsMinGsd : 0.65);
  return {
    layerTag: "mosaic",
    maxZoom,
    urlTpl: `/tiles/dataset/${encodeURIComponent(code)}/{z}/{x}/{y}.webp?rev=${encodeURIComponent(
      dsRev
    )}${ampStyle}${decloudParam}${excludeParam}`,
  };
}

function loadTileImageAsync(url) {
  return new Promise((resolve) => {
    const img = new Image();
    img.decoding = "async";
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = url;
  });
}

async function ensureMagicWandRasterCache(cell, seedLon, seedLat, tileSrc) {
  const inBox = (b) =>
    Array.isArray(b) &&
    b.length === 4 &&
    b[2] > b[0] &&
    b[3] > b[1] &&
    seedLon >= b[0] &&
    seedLon <= b[2] &&
    seedLat >= b[1] &&
    seedLat <= b[3];

  const winBbox = inBox(cell.core_bbox)
    ? cell.core_bbox
    : inBox(cell.patch_bbox)
      ? cell.patch_bbox
      : null;
  if (!winBbox) {
    throw new Error(`请点击在当前选中责任格 ${cell.cell_code} 范围内提取相邻同色像素`);
  }

  const [bw, bs, be, bn] = winBbox;
  const midLatRad = (((bs + bn) * 0.5) * Math.PI) / 180;
  const cosLat = Math.max(0.2, Math.cos(midLatRad));
  const earth = getEarth();
  const camH = Number(earth?.getView()?.height) || 2500;
  // 匹配当前屏幕视口实际显示的瓦片精细层级（H 米相机高度对应约 H/1100 米/像素）
  const screenGsd = Math.max(0.15, camH / 1100);
  const screenZ = Math.round(Math.log2((156_543.03 * cosLat) / screenGsd));
  const z = Math.max(
    4,
    Math.min(20, Number(tileSrc.maxZoom) || 19, screenZ)
  );

  const nTiles = Math.pow(2, z);
  const [gxBox0, gyBox0] = lonLatToWebMercatorGlobalPx(bw, bn, z);
  const [gxBox1, gyBox1] = lonLatToWebMercatorGlobalPx(be, bs, z);
  const cellTx0 = Math.max(0, Math.min(nTiles - 1, Math.floor(gxBox0 / 256)));
  const cellTy0 = Math.max(0, Math.min(nTiles - 1, Math.floor(gyBox0 / 256)));
  const cellTx1 = Math.max(0, Math.min(nTiles - 1, Math.floor(gxBox1 / 256)));
  const cellTy1 = Math.max(0, Math.min(nTiles - 1, Math.floor(gyBox1 / 256)));

  const [seedGx, seedGy] = lonLatToWebMercatorGlobalPx(seedLon, seedLat, z);
  const seedTx = Math.max(0, Math.min(nTiles - 1, Math.floor(seedGx / 256)));
  const seedTy = Math.max(0, Math.min(nTiles - 1, Math.floor(seedGy / 256)));

  // 若高倍率下整个责任格超过 3x3 瓦片，则以点击瓦片为中心取 3x3（768x768px）高精局部窗口并仍严格裁剪在责任格内
  const tx0 = cellTx1 - cellTx0 <= 2 ? cellTx0 : Math.max(cellTx0, seedTx - 1);
  const tx1 = cellTx1 - cellTx0 <= 2 ? cellTx1 : Math.min(cellTx1, seedTx + 1);
  const ty0 = cellTy1 - cellTy0 <= 2 ? cellTy0 : Math.max(cellTy0, seedTy - 1);
  const ty1 = cellTy1 - cellTy0 <= 2 ? cellTy1 : Math.min(cellTy1, seedTy + 1);

  const cacheKey = `${tileSrc.urlTpl}|${cell.cell_id}|${winBbox.join(",")}|${z}|${tx0},${ty0},${tx1},${ty1}`;
  if (state.dsMagicWandRasterCache && state.dsMagicWandRasterCache.cacheKey === cacheKey) {
    return state.dsMagicWandRasterCache;
  }

  const cols = tx1 - tx0 + 1;
  const rows = ty1 - ty0 + 1;
  const rawW = cols * 256;
  const rawH = rows * 256;
  const scale = Math.max(1, Math.max(rawW, rawH) / 640);
  const w = Math.max(16, Math.round(rawW / scale));
  const h = Math.max(16, Math.round(rawH / scale));
  const tileDrawW = 256 / scale;
  const tileDrawH = 256 / scale;

  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx2d = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx2d) {
    throw new Error("浏览器不支持离屏 2D Canvas 像素读取");
  }

  const jobs = [];
  for (let ty = ty0; ty <= ty1; ty++) {
    for (let tx = tx0; tx <= tx1; tx++) {
      const url = tileSrc.urlTpl
        .replace("{z}", String(z))
        .replace("{x}", String(tx))
        .replace("{y}", String(ty));
      jobs.push(
        loadTileImageAsync(url).then((img) => ({
          img,
          dx: (tx - tx0) * tileDrawW,
          dy: (ty - ty0) * tileDrawH,
        }))
      );
    }
  }
  const loaded = await Promise.all(jobs);
  let drawnAny = false;
  for (const item of loaded) {
    if (item.img) {
      ctx2d.drawImage(item.img, item.dx, item.dy, tileDrawW, tileDrawH);
      drawnAny = true;
    }
  }
  if (!drawnAny) {
    throw new Error("未能读取当前区域的影像瓦片，请稍候待底图瓦片加载完成后点击");
  }

  const rgba = ctx2d.getImageData(0, 0, w, h).data;
  const n = w * h;
  const rawR = new Float32Array(n);
  const rawG = new Float32Array(n);
  const rawB = new Float32Array(n);
  const valid = new Uint8Array(n);
  const originGx = tx0 * 256;
  const originGy = ty0 * 256;
  const [boxGx0, boxGy0] = lonLatToWebMercatorGlobalPx(bw, bn, z);
  const [boxGx1, boxGy1] = lonLatToWebMercatorGlobalPx(be, bs, z);

  for (let y = 0; y < h; y++) {
    const gy = originGy + (y + 0.5) * scale;
    const inLat = gy >= boxGy0 && gy <= boxGy1;
    for (let x = 0; x < w; x++) {
      const idx = y * w + x;
      const off = idx * 4;
      const rv = rgba[off];
      const gv = rgba[off + 1];
      const bv = rgba[off + 2];
      const av = rgba[off + 3];
      rawR[idx] = rv;
      rawG[idx] = gv;
      rawB[idx] = bv;
      const gx = originGx + (x + 0.5) * scale;
      if (inLat && gx >= boxGx0 && gx <= boxGx1 && av > 24 && (rv > 2 || gv > 2 || bv > 2)) {
        valid[idx] = 1;
      }
    }
  }

  // 预计算一次 3x3 轻度平滑场以抑制遥感传感器单像元散粒噪声，后续实时拖拽容差直接复用
  const br = new Float32Array(n);
  const bg = new Float32Array(n);
  const bb = new Float32Array(n);
  for (let y = 0; y < h; y++) {
    const y0 = Math.max(0, y - 1);
    const y1 = Math.min(h - 1, y + 1);
    for (let x = 0; x < w; x++) {
      const x0 = Math.max(0, x - 1);
      const x1 = Math.min(w - 1, x + 1);
      let sr = 0;
      let sg = 0;
      let sb = 0;
      let cnt = 0;
      for (let yy = y0; yy <= y1; yy++) {
        const rowOff = yy * w;
        for (let xx = x0; xx <= x1; xx++) {
          const k = rowOff + xx;
          if (valid[k]) {
            sr += rawR[k];
            sg += rawG[k];
            sb += rawB[k];
            cnt += 1;
          }
        }
      }
      const idx = y * w + x;
      if (cnt > 0) {
        br[idx] = sr / cnt;
        bg[idx] = sg / cnt;
        bb[idx] = sb / cnt;
      } else {
        br[idx] = rawR[idx];
        bg[idx] = rawG[idx];
        bb[idx] = rawB[idx];
      }
    }
  }

  const cacheObj = {
    cacheKey,
    layerTag: tileSrc.layerTag,
    z,
    scale,
    originGx,
    originGy,
    w,
    h,
    br,
    bg,
    bb,
    valid,
    bbox: winBbox,
  };
  state.dsMagicWandRasterCache = cacheObj;
  return cacheObj;
}

function traceMagicWandOuterRingGrid(pixels, compMask, w, h) {
  // 有向边界边保持前景像素在右侧（x 向右、y 向下）：0=E, 1=S, 2=W, 3=N
  const adj = new Map();
  const vKey = (vx, vy) => vy * (w + 1) + vx;
  const pushEdge = (ux, uy, vx, vy, dir) => {
    const k = vKey(ux, uy);
    let arr = adj.get(k);
    if (!arr) {
      arr = [];
      adj.set(k, arr);
    }
    arr.push({ vx, vy, dir });
  };

  for (let i = 0; i < pixels.length; i++) {
    const p = pixels[i];
    const x = p % w;
    const y = (p - x) / w;
    if (y === 0 || !compMask[(y - 1) * w + x]) pushEdge(x, y, x + 1, y, 0);
    if (x + 1 >= w || !compMask[y * w + x + 1]) pushEdge(x + 1, y, x + 1, y + 1, 1);
    if (y + 1 >= h || !compMask[(y + 1) * w + x]) pushEdge(x + 1, y + 1, x, y + 1, 2);
    if (x === 0 || !compMask[y * w + x - 1]) pushEdge(x, y + 1, x, y, 3);
  }
  if (adj.size === 0) return null;

  let bestRing = null;
  let bestArea2 = 0;
  const maxGuard = pixels.length * 4 + 16;

  for (const [startKey, startList] of adj.entries()) {
    while (startList.length > 0) {
      const startVx = startKey % (w + 1);
      const startVy = (startKey - startVx) / (w + 1);
      const first = startList.pop();
      let curVx = first.vx;
      let curVy = first.vy;
      let dir = first.dir;
      const ring = [[startVx, startVy]];
      let guard = 0;

      while ((curVx !== startVx || curVy !== startVy) && guard < maxGuard) {
        guard += 1;
        ring.push([curVx, curVy]);
        const ck = vKey(curVx, curVy);
        const list = adj.get(ck);
        if (!list || list.length === 0) break;
        // 在度为 4 的对角捏合顶点优先右转 (dir + 1) % 4，彻底避免 8 字自相交环
        const prefDir = (dir + 1) & 3;
        let pickIdx = 0;
        for (let j = 0; j < list.length; j++) {
          if (list[j].dir === prefDir) {
            pickIdx = j;
            break;
          }
        }
        const nxt = list[pickIdx];
        list[pickIdx] = list[list.length - 1];
        list.pop();
        curVx = nxt.vx;
        curVy = nxt.vy;
        dir = nxt.dir;
      }

      if (curVx === startVx && curVy === startVy && ring.length >= 4) {
        // 合并共线网格顶点
        const compact = [];
        const m = ring.length;
        for (let j = 0; j < m; j++) {
          const prev = ring[(j + m - 1) % m];
          const pt = ring[j];
          const next = ring[(j + 1) % m];
          const dx1 = pt[0] - prev[0];
          const dy1 = pt[1] - prev[1];
          const dx2 = next[0] - pt[0];
          const dy2 = next[1] - pt[1];
          if (dx1 * dy2 !== dy1 * dx2) {
            compact.push(pt);
          }
        }
        if (compact.length >= 4) {
          let area2 = 0;
          for (let j = 0; j < compact.length; j++) {
            const a = compact[j];
            const b = compact[(j + 1) % compact.length];
            area2 += a[0] * b[1] - b[0] * a[1];
          }
          const absA = Math.abs(area2);
          if (absA > bestArea2) {
            bestArea2 = absA;
            bestRing = compact;
          }
        }
      }
    }
  }
  return bestRing;
}

function simplifyClosedGridRingPx(openGridPts, epsPx) {
  if (openGridPts.length < 6 || epsPx <= 0) return openGridPts;
  const anchor = openGridPts[0];
  let farIdx = 1;
  let farD2 = -1;
  for (let i = 1; i < openGridPts.length; i++) {
    const dx = openGridPts[i][0] - anchor[0];
    const dy = openGridPts[i][1] - anchor[1];
    const d2 = dx * dx + dy * dy;
    if (d2 > farD2) {
      farD2 = d2;
      farIdx = i;
    }
  }
  const eps2 = epsPx * epsPx;
  const rdpChain = (pts) => {
    if (pts.length <= 2) return pts;
    const a = pts[0];
    const b = pts[pts.length - 1];
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const len2 = dx * dx + dy * dy;
    let maxD2 = -1;
    let split = 0;
    for (let i = 1; i < pts.length - 1; i++) {
      const p = pts[i];
      let d2;
      if (len2 <= 1e-12) {
        d2 = (p[0] - a[0]) ** 2 + (p[1] - a[1]) ** 2;
      } else {
        const t = Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2));
        const px = a[0] + t * dx;
        const py = a[1] + t * dy;
        d2 = (p[0] - px) ** 2 + (p[1] - py) ** 2;
      }
      if (d2 > maxD2) {
        maxD2 = d2;
        split = i;
      }
    }
    if (maxD2 > eps2 && split > 0) {
      const left = rdpChain(pts.slice(0, split + 1));
      const right = rdpChain(pts.slice(split));
      return [...left.slice(0, -1), ...right];
    }
    return [a, b];
  };

  const half1 = rdpChain(openGridPts.slice(0, farIdx + 1));
  const half2 = rdpChain([...openGridPts.slice(farIdx), anchor]);
  const merged = [...half1.slice(0, -1), ...half2.slice(0, -1)];
  return merged.length >= 3 ? merged : openGridPts;
}

function computeMagicWandPolygonFromCache(cache, seedLon, seedLat, tolerance) {
  const { w, h, br, bg, bb, valid, z, scale, originGx, originGy } = cache;
  const [seedGx, seedGy] = lonLatToWebMercatorGlobalPx(seedLon, seedLat, z);
  const sx = Math.max(0, Math.min(w - 1, Math.floor((seedGx - originGx) / scale)));
  const sy = Math.max(0, Math.min(h - 1, Math.floor((seedGy - originGy) / scale)));
  const seedIdx = sy * w + sx;
  if (!valid[seedIdx]) {
    return null;
  }

  // 种子 3x3 邻域鲁棒光谱基准
  let sr = 0;
  let sg = 0;
  let sb = 0;
  let sc = 0;
  for (let yy = Math.max(0, sy - 1); yy <= Math.min(h - 1, sy + 1); yy++) {
    for (let xx = Math.max(0, sx - 1); xx <= Math.min(w - 1, sx + 1); xx++) {
      const k = yy * w + xx;
      if (valid[k]) {
        sr += br[k];
        sg += bg[k];
        sb += bb[k];
        sc += 1;
      }
    }
  }
  const r0 = sc > 0 ? sr / sc : br[seedIdx];
  const g0 = sc > 0 ? sg / sc : bg[seedIdx];
  const b0 = sc > 0 ? sb / sc : bb[seedIdx];

  const tol = Math.max(2, Math.min(110, Number(tolerance) || 22));
  const tolSq = tol * tol;
  const stepTol = Math.max(6.5, tol * 0.76);
  const stepTolSq = stepTol * stepTol;

  const n = w * h;
  const flooded = new Uint8Array(n);
  const queue = new Int32Array(n);
  let qHead = 0;
  let qTail = 0;
  flooded[seedIdx] = 1;
  queue[qTail++] = seedIdx;

  while (qHead < qTail) {
    const cidx = queue[qHead++];
    const cx = cidx % w;
    const cy = (cidx - cx) / w;
    const cr = br[cidx];
    const cg = bg[cidx];
    const cb = bb[cidx];

    const checkNbr = (nidx) => {
      if (flooded[nidx] || !valid[nidx]) return;
      const nr = br[nidx];
      const ng = bg[nidx];
      const nb = bb[nidx];
      const dr0 = nr - r0;
      const dg0 = ng - g0;
      const db0 = nb - b0;
      const dSeedSq = 0.3 * dr0 * dr0 + 0.59 * dg0 * dg0 + 0.11 * db0 * db0;
      if (dSeedSq > tolSq) return;
      const dr1 = nr - cr;
      const dg1 = ng - cg;
      const db1 = nb - cb;
      const dStepSq = 0.3 * dr1 * dr1 + 0.59 * dg1 * dg1 + 0.11 * db1 * db1;
      if (dStepSq <= stepTolSq) {
        flooded[nidx] = 1;
        queue[qTail++] = nidx;
      }
    };

    if (cx > 0) checkNbr(cidx - 1);
    if (cx + 1 < w) checkNbr(cidx + 1);
    if (cy > 0) checkNbr(cidx - w);
    if (cy + 1 < h) checkNbr(cidx + w);
  }

  // 填补内部微小噪点孔洞 (<= 64 px)
  const visitedBg = new Uint8Array(n);
  const holePix = [];
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const idx = y * w + x;
      if (flooded[idx] || visitedBg[idx]) continue;
      visitedBg[idx] = 1;
      let bh = 0;
      let bt = 0;
      queue[bt++] = idx;
      holePix.length = 0;
      let touchesBorder = false;
      while (bh < bt) {
        const cur = queue[bh++];
        holePix.push(cur);
        const cx = cur % w;
        const cy = (cur - cx) / w;
        if (cx === 0 || cy === 0 || cx + 1 === w || cy + 1 === h) touchesBorder = true;
        if (cx > 0 && !flooded[cur - 1] && !visitedBg[cur - 1]) {
          visitedBg[cur - 1] = 1;
          queue[bt++] = cur - 1;
        }
        if (cx + 1 < w && !flooded[cur + 1] && !visitedBg[cur + 1]) {
          visitedBg[cur + 1] = 1;
          queue[bt++] = cur + 1;
        }
        if (cy > 0 && !flooded[cur - w] && !visitedBg[cur - w]) {
          visitedBg[cur - w] = 1;
          queue[bt++] = cur - w;
        }
        if (cy + 1 < h && !flooded[cur + w] && !visitedBg[cur + w]) {
          visitedBg[cur + w] = 1;
          queue[bt++] = cur + w;
        }
      }
      if (!touchesBorder && holePix.length <= 64) {
        for (let k = 0; k < holePix.length; k++) flooded[holePix[k]] = 1;
      }
    }
  }

  // 3x3 闭运算（膨胀 -> 腐蚀）平顺锯齿边缘
  const dilated = new Uint8Array(n);
  for (let y = 0; y < h; y++) {
    const y0 = Math.max(0, y - 1);
    const y1 = Math.min(h - 1, y + 1);
    for (let x = 0; x < w; x++) {
      const x0 = Math.max(0, x - 1);
      const x1 = Math.min(w - 1, x + 1);
      let any = 0;
      for (let yy = y0; yy <= y1 && !any; yy++) {
        const rOff = yy * w;
        for (let xx = x0; xx <= x1; xx++) {
          if (flooded[rOff + xx]) {
            any = 1;
            break;
          }
        }
      }
      dilated[y * w + x] = any;
    }
  }
  const closed = new Uint8Array(n);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const idx = y * w + x;
      if (!dilated[idx]) continue;
      let all = 1;
      for (let dy = -1; dy <= 1 && all; dy++) {
        const ny = y + dy;
        if (ny < 0 || ny >= h) {
          all = 0;
          break;
        }
        for (let dx = -1; dx <= 1; dx++) {
          const nx = x + dx;
          if (nx < 0 || nx >= w || !dilated[ny * w + nx]) {
            all = 0;
            break;
          }
        }
      }
      closed[idx] = all;
    }
  }
  const activeMask = closed[seedIdx] ? closed : flooded;

  // 提取包含种子点的单一 4 连通分量
  const compMask = new Uint8Array(n);
  const compPixels = [];
  qHead = 0;
  qTail = 0;
  compMask[seedIdx] = 1;
  queue[qTail++] = seedIdx;
  while (qHead < qTail) {
    const cur = queue[qHead++];
    compPixels.push(cur);
    const cx = cur % w;
    const cy = (cur - cx) / w;
    if (cx > 0 && activeMask[cur - 1] && !compMask[cur - 1]) {
      compMask[cur - 1] = 1;
      queue[qTail++] = cur - 1;
    }
    if (cx + 1 < w && activeMask[cur + 1] && !compMask[cur + 1]) {
      compMask[cur + 1] = 1;
      queue[qTail++] = cur + 1;
    }
    if (cy > 0 && activeMask[cur - w] && !compMask[cur - w]) {
      compMask[cur - w] = 1;
      queue[qTail++] = cur - w;
    }
    if (cy + 1 < h && activeMask[cur + w] && !compMask[cur + w]) {
      compMask[cur + w] = 1;
      queue[qTail++] = cur + w;
    }
  }
  if (compPixels.length < 2) return null;

  const gridRing = traceMagicWandOuterRingGrid(compPixels, compMask, w, h);
  if (!gridRing || gridRing.length < 3) return null;
  const simpGrid = simplifyClosedGridRingPx(gridRing, 0.92);
  const lonLatRing = simpGrid.map(([vx, vy]) =>
    webMercatorGlobalPxToLonLat(originGx + vx * scale, originGy + vy * scale, z)
  );
  if (lonLatRing.length < 3) return null;

  let signedArea2 = 0;
  for (let i = 0; i < lonLatRing.length; i++) {
    const a = lonLatRing[i];
    const b = lonLatRing[(i + 1) % lonLatRing.length];
    signedArea2 += a[0] * b[1] - b[0] * a[1];
  }
  if (Math.abs(signedArea2) <= 1e-16) return null;
  if (signedArea2 < 0) lonLatRing.reverse();
  lonLatRing.push([...lonLatRing[0]]);

  return {
    type: "Polygon",
    coordinates: [lonLatRing],
  };
}

function initDatasetSampleDrawGlass() {
  const glass = $("sample-draw-glass");
  const rectEl = $("sample-drag-rect");
  if (!glass || !rectEl || glass.__sampleBound) return;
  glass.__sampleBound = true;

  let rectDragStart = null;
  let lassoActive = false;
  let magicWandDragCtx = null;
  let modifyDragCtx = null;
  let rightPanCtx = null;
  let lastClickMs = 0;

  // 允许在标绘模式下直接使用滚轮缩放底图；道路线 / 魔术棒模式下按住 Alt + 滚轮实时微调路宽或容差
  glass.addEventListener(
    "wheel",
    (e) => {
      const earth = getEarth();
      if (!earth || !earth.isReady()) return;
      e.preventDefault();
      if (state.dsSampleTool === "road-line" && e.altKey) {
        const cur = Number(state.dsRoadWidthM) || 6.0;
        const step = cur >= 16 ? 1.0 : 0.5;
        const next = Math.max(0.5, Math.min(200, cur + (e.deltaY < 0 ? step : -step)));
        state.dsRoadWidthM = Math.round(next * 10) / 10;
        if ($("inp-sample-road-width")) {
          $("inp-sample-road-width").value = String(state.dsRoadWidthM);
        }
        syncPolygonDraftHudButtons();
        syncEarthVectorScene();
        return;
      }
      if (state.dsSampleTool === "magic-wand" && e.altKey) {
        const cur = Number(state.dsMagicWandTolerance) || 22;
        const next = Math.max(2, Math.min(100, Math.round(cur + (e.deltaY < 0 ? 2 : -2))));
        state.dsMagicWandTolerance = next;
        if ($("inp-sample-wand-tol")) {
          $("inp-sample-wand-tol").value = String(next);
        }
        if (magicWandDragCtx?.cache) {
          magicWandDragCtx.liveTol = next;
          state.dsMagicWandPreviewGeom = computeMagicWandPolygonFromCache(
            magicWandDragCtx.cache,
            magicWandDragCtx.seedLon,
            magicWandDragCtx.seedLat,
            next
          );
          syncEarthVectorScene();
        }
        return;
      }
      earth.zoomByFactor(e.deltaY < 0 ? 0.84 : 1.19);
    },
    { passive: false }
  );

  // 标绘玻璃层全程拦截浏览器原生右键菜单，以便所有工具下均可使用右键拖动平滑移动地图；
  // 编辑顶点 (modify) 模式下若右键仅原地单击未拖动，则在松开右键时删除该顶点
  glass.addEventListener("contextmenu", (e) => {
    e.preventDefault();
  });

  const deleteHoveredVertexAtClientPoint = async (clientX, clientY) => {
    if (state.dsSampleTool !== "modify" || !state.activeMosaicDatasetCode) return;
    const earth = getEarth();
    if (!earth || !earth.isReady()) return;
    const bounds = glass.getBoundingClientRect();
    if (!bounds.width || !bounds.height) return;
    const hit = earth.pickNormalized(
      (clientX - bounds.left) / bounds.width,
      (clientY - bounds.top) / bounds.height
    );
    if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) return;
    const target = findEditableVertexOrEdgeTarget(hit.longitude, hit.latitude);
    if (!target || target.selectOnly || target.insertEdge) return;

    const prevGeom = JSON.parse(JSON.stringify(target.sample.geometry));
    const clonedGeom = JSON.parse(JSON.stringify(target.sample.geometry));
    const ring =
      clonedGeom.type === "Polygon"
        ? clonedGeom.coordinates[target.ringIdx]
        : clonedGeom.coordinates[target.polyIdx][target.ringIdx];
    if (!Array.isArray(ring) || ring.length <= 4) {
      showToast("多边形至少需保留 3 个顶点");
      return;
    }
    ring.splice(target.vertexIdx, 1);
    if (target.vertexIdx === 0) {
      ring[ring.length - 1] = [...ring[0]];
    }
    try {
      const resp = await fetch(
        withSampleProjectCellQuery(
          `/api/v1/model/datasets/${encodeURIComponent(
            state.activeMosaicDatasetCode
          )}/samples/${encodeURIComponent(target.sample.sample_id)}`
        ),
        {
          method: "PATCH",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            geometry: clonedGeom,
            avoid_overlap: shouldAvoidSampleOverlapClient(),
            split_overlaps: shouldAutoSplitSampleOverlapsClient(),
          }),
        }
      );
      const data = await resp.json().catch(() => ({}));
      if (resp.ok && data.sample) {
        const replaced = Array.isArray(data.replacedSamples) ? data.replacedSamples : [];
        const created = Array.isArray(data.createdSamples) ? data.createdSamples : [];
        if (data.splitTriggered && replaced.length > 0 && created.length > 0) {
          const restoredReplaced = replaced.map((s) =>
            s.sample_id === target.sample.sample_id ? { ...s, geometry: prevGeom } : s
          );
          pushDatasetSampleUndoEntry({
            type: "replace_batch",
            createdIds: created.map((s) => s.sample_id),
            reinsertList: restoredReplaced,
            updatedRevertList: [],
          });
          const repSet = new Set(replaced.map((s) => s.sample_id));
          state.dsSamples = [
            ...created,
            ...state.dsSamples.filter((s) => !repSet.has(s.sample_id)),
          ];
          setSelectedSampleIds([created[0].sample_id]);
          syncFocusedCellLocalSampleCounts(created.length - replaced.length);
          showToast(`编辑后重叠区域已自动分割为 ${created.length} 个独立图斑（可 Ctrl+Z 撤销）`);
        } else {
          pushDatasetSampleUndoEntry({
            type: "modify",
            sampleId: target.sample.sample_id,
            prevGeometry: prevGeom,
          });
          const idx = state.dsSamples.findIndex((x) => x.sample_id === data.sample.sample_id);
          if (idx >= 0) state.dsSamples[idx] = data.sample;
        }
        renderDatasetInspectorSamplesPane();
        syncEarthVectorScene();
      } else {
        showToast(data.error || "删除顶点失败");
      }
    } catch (err) {
      showToast(`删除顶点异常: ${err}`);
    }
  };

  glass.addEventListener("pointerdown", async (e) => {
    if (e.target.closest("#sample-draw-hud")) return;
    if (e.button === 2) {
      if (rectDragStart || lassoActive || modifyDragCtx) return;
      e.preventDefault();
      rightPanCtx = beginGlassRightDragPan(glass, e);
      return;
    }
    if (e.button !== 0 || rightPanCtx) return;
    const earth = getEarth();
    if (!earth || !earth.isReady()) return;
    const bounds = glass.getBoundingClientRect();
    if (!bounds.width || !bounds.height) return;
    const nx = (e.clientX - bounds.left) / bounds.width;
    const ny = (e.clientY - bounds.top) / bounds.height;
    const tool = state.dsSampleTool;

    if (tool === "pick-grid") {
      const hit = earth.pickNormalized(nx, ny);
      if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) {
        showToast("请点击在地球影像有效范围内");
        return;
      }
      activateGridCellAtLonLat(hit.longitude, hit.latitude);
      return;
    }

    if (tool === "clone") {
      const hit = earth.pickNormalized(nx, ny);
      if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) return;
      const tpl = (state.dsSamples || []).find((s) => s.sample_id === state.dsSelectedSampleId);
      if (!tpl) {
        // 若尚未选模板，点击某样本即选为复制模板
        const clicked = (state.dsSamples || []).find(
          (s) => s.geometry && pointInGeojsonGeometry(hit.longitude, hit.latitude, s.geometry)
        );
        if (clicked) {
          state.dsSelectedSampleId = clicked.sample_id;
          setDatasetSampleTool("clone");
        } else {
          showToast("请先点选一个已有样本作为复制阵列模板");
        }
        return;
      }
      const snapped = snapSampleLonLat(hit.longitude, hit.latitude, { altKey: e.altKey });
      const placedGeom = translateGeojsonGeometryToCentroid(tpl.geometry, snapped[0], snapped[1]);
      if (placedGeom) {
        const keepTplId = tpl.sample_id;
        state.dsActiveClassId = tpl.class_id;
        let cloneProps = null;
        if (tpl.properties && typeof tpl.properties === "object") {
          cloneProps = { ...tpl.properties };
          if (Array.isArray(cloneProps["cangling:obb_corners"])) {
            const c = computeGeometryCentroidLonLat(tpl.geometry);
            if (c) {
              const [dxM, dyM] = lonLatToLocalMeters(snapped[0], snapped[1], c[0], c[1]);
              cloneProps["cangling:obb_corners"] = cloneProps["cangling:obb_corners"].map((pt) => {
                const [pxM, pyM] = lonLatToLocalMeters(pt[0], pt[1], c[0], c[1]);
                return localMetersToLonLat(pxM + dxM, pyM + dyM, c[0], c[1]);
              });
            }
          }
        }
        await submitDrawnDatasetSample(placedGeom, "ANNOTATION", cloneProps);
        // 保持原模板或刚放置副本为最新模板，支持连续点击一排摆放
        state.dsSelectedSampleId = state.dsSamples[0]?.sample_id || keepTplId;
        syncEarthVectorScene();
      }
      return;
    }

    if (tool === "cls-paint") {
      const hit = earth.pickNormalized(nx, ny);
      if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) {
        showToast("请点击在地球影像有效范围内");
        return;
      }
      await applyClassificationTagAtLonLat(hit.longitude, hit.latitude, { erase: false });
      return;
    }

    if (tool === "box-select") {
      const hit = earth.pickNormalized(nx, ny);
      rectDragStart = {
        x: e.clientX - bounds.left,
        y: e.clientY - bounds.top,
        dragging: false,
        isBoxSelect: true,
        shiftKey: Boolean(e.shiftKey),
        altKey: Boolean(e.altKey),
        firstLonLat:
          hit && Number.isFinite(hit.longitude) && Number.isFinite(hit.latitude)
            ? [hit.longitude, hit.latitude]
            : null,
      };
      glass.setPointerCapture?.(e.pointerId);
      rectEl.classList.remove("is-roi-rect", "is-erase-rect");
      rectEl.classList.add("is-box-select-rect");
      return;
    }

    if (tool === "cls-box" || tool === "cls-erase") {
      const hit = earth.pickNormalized(nx, ny);
      rectDragStart = {
        x: e.clientX - bounds.left,
        y: e.clientY - bounds.top,
        dragging: tool === "cls-box",
        isClsBox: tool === "cls-box",
        isClsErase: tool === "cls-erase",
        firstLonLat:
          hit && Number.isFinite(hit.longitude) && Number.isFinite(hit.latitude)
            ? [hit.longitude, hit.latitude]
            : null,
      };
      glass.setPointerCapture?.(e.pointerId);
      rectEl.classList.remove("is-roi-rect");
      rectEl.classList.toggle("is-erase-rect", tool === "cls-erase");
      if (tool === "cls-box") {
        rectEl.style.left = `${rectDragStart.x}px`;
        rectEl.style.top = `${rectDragStart.y}px`;
        rectEl.style.width = "0px";
        rectEl.style.height = "0px";
        rectEl.classList.remove("hidden");
      }
      return;
    }

    if (tool === "lasso") {
      const hit = earth.pickNormalized(nx, ny);
      if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) return;
      const pt = snapSampleLonLat(hit.longitude, hit.latitude, { altKey: e.altKey });
      lassoActive = true;
      state.dsSampleDraftCoords = [pt];
      state.dsSampleDraftHover = null;
      glass.setPointerCapture?.(e.pointerId);
      syncEarthVectorScene();
      return;
    }

    if (tool === "magic-wand") {
      const editSt = getFocusedGridCellEditStatus();
      if (!editSt.editable || !editSt.cell) {
        showToast(editSt.reason || "请先选择一个可编辑的责任格后再使用魔术棒");
        return;
      }
      const hit = earth.pickNormalized(nx, ny);
      if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) {
        showToast("请点击在有效卫星影像区域内");
        return;
      }
      const tileSrc = resolveMagicWandVisibleTileSource(nx, ny);
      if (!tileSrc) return;

      const pointerId = e.pointerId;
      const startX = e.clientX;
      const baseTol = Math.max(2, Math.min(100, Number(state.dsMagicWandTolerance) || 22));
      const ctxObj = {
        pointerId,
        startX,
        baseTol,
        liveTol: baseTol,
        seedLon: hit.longitude,
        seedLat: hit.latitude,
        layerTag: tileSrc.layerTag,
        cancelSeq: state.dsMagicWandCancelSeq || 0,
        cache: null,
        ready: false,
        releasedBeforeReady: false,
        cancelled: false,
      };
      magicWandDragCtx = ctxObj;
      glass.setPointerCapture?.(pointerId);

      try {
        const cache = await ensureMagicWandRasterCache(
          editSt.cell,
          hit.longitude,
          hit.latitude,
          tileSrc
        );
        if (ctxObj.cancelled || magicWandDragCtx !== ctxObj) return;
        ctxObj.cache = cache;
        ctxObj.ready = true;
        const poly = computeMagicWandPolygonFromCache(
          cache,
          ctxObj.seedLon,
          ctxObj.seedLat,
          ctxObj.liveTol
        );
        if (ctxObj.releasedBeforeReady) {
          magicWandDragCtx = null;
          state.dsMagicWandPreviewGeom = null;
          syncEarthVectorScene();
          if (!poly) {
            showToast("点击位置无有效同色连通像素（可调大容差或点击在影像有效区内）");
            return;
          }
          await submitDrawnDatasetSample(poly, "ANNOTATION", {
            magic_wand: true,
            tolerance: ctxObj.liveTol,
            source_layer: ctxObj.layerTag,
          });
          return;
        }
        state.dsMagicWandPreviewGeom = poly;
        syncEarthVectorScene();
      } catch (err) {
        if (magicWandDragCtx === ctxObj) {
          magicWandDragCtx = null;
          state.dsMagicWandPreviewGeom = null;
          syncEarthVectorScene();
        }
        showToast(err?.message || String(err));
      }
      return;
    }

    if (tool === "rect") {
      rectDragStart = {
        x: e.clientX - bounds.left,
        y: e.clientY - bounds.top,
        dragging: true,
      };
      glass.setPointerCapture?.(e.pointerId);
      rectEl.classList.remove("is-roi-rect", "is-erase-rect");
      rectEl.style.left = `${rectDragStart.x}px`;
      rectEl.style.top = `${rectDragStart.y}px`;
      rectEl.style.width = "0px";
      rectEl.style.height = "0px";
      rectEl.classList.remove("hidden");
      return;
    }

    if (tool === "rot-rect" || tool === "obb-rect") {
      const hit = earth.pickNormalized(nx, ny);
      if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) {
        showToast("请点击在地球影像区域内落点");
        return;
      }
      const pt = snapSampleLonLat(hit.longitude, hit.latitude, { altKey: e.altKey });
      if (state.dsSampleDraftCoords.length === 0) {
        // 第 1 点同时支持：若用户按住直接拖出 > 8px 则退化为快捷正北拉框；若松手则是三点斜矩形/OBB第 1 点
        rectDragStart = {
          x: e.clientX - bounds.left,
          y: e.clientY - bounds.top,
          dragging: false,
          firstLonLat: pt,
        };
        glass.setPointerCapture?.(e.pointerId);
        return;
      }
      if (state.dsSampleDraftCoords.length === 1) {
        const p1 = state.dsSampleDraftCoords[0];
        const [dx, dy] = lonLatToLocalMeters(pt[0], pt[1], p1[0], p1[1]);
        if (Math.hypot(dx, dy) < 0.2) return;
        state.dsSampleDraftCoords.push(pt);
        syncPolygonDraftHudButtons();
        syncEarthVectorScene();
        return;
      }
      // 第 3 点：立即生成标准 90° 斜矩形 / 有向旋转框 (OBB) 并提交保存
      const meta = buildObbRectMetaMeters(
        state.dsSampleDraftCoords[0],
        state.dsSampleDraftCoords[1],
        pt
      );
      state.dsSampleDraftCoords = [];
      state.dsSampleDraftHover = null;
      syncPolygonDraftHudButtons();
      syncEarthVectorScene();
      if (meta) {
        const extraProps =
          tool === "obb-rect" || getActiveSampleTaskType() === "detection"
            ? {
                "cangling:box_type": "obb",
                "cangling:angle_deg": Number(meta.angleDeg.toFixed(2)),
                "cangling:obb_corners": meta.corners,
                "cangling:difficult": Boolean(state.dsDetectionDifficult),
              }
            : null;
        await submitDrawnDatasetSample(
          { type: "Polygon", coordinates: [meta.ring] },
          "ANNOTATION",
          extraProps
        );
      }
      return;
    }

    if (tool === "erase" && state.dsSampleDraftCoords.length === 0) {
      const hit = earth.pickNormalized(nx, ny);
      if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) return;
      const pt = snapSampleLonLat(hit.longitude, hit.latitude, { altKey: e.altKey });
      rectDragStart = {
        x: e.clientX - bounds.left,
        y: e.clientY - bounds.top,
        dragging: false,
        isErase: true,
        firstLonLat: pt,
      };
      glass.setPointerCapture?.(e.pointerId);
      return;
    }

    if (tool === "polygon" || tool === "road-line" || tool === "split" || tool === "erase") {
      const now = performance.now();
      const isRapidDouble = now - lastClickMs < 320;
      lastClickMs = now;
      const minPts = tool === "road-line" || tool === "split" ? 2 : 3;
      if (isRapidDouble && state.dsSampleDraftCoords.length >= minPts) {
        await finishActivePolygonDraft();
        return;
      }
      const hit = earth.pickNormalized(nx, ny);
      if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) {
        showToast("请点击在地球影像区域内落点");
        return;
      }
      const pt = snapSampleLonLat(hit.longitude, hit.latitude, { altKey: e.altKey });
      // 若多边形点击吸附到了起点且已有 >= 3 点，直接闭合完成
      if (
        (tool === "polygon" || tool === "erase") &&
        state.dsSampleDraftCoords.length >= 3 &&
        Math.hypot(
          pt[0] - state.dsSampleDraftCoords[0][0],
          pt[1] - state.dsSampleDraftCoords[0][1]
        ) < 1e-8
      ) {
        await finishActivePolygonDraft();
        return;
      }
      const prev = state.dsSampleDraftCoords[state.dsSampleDraftCoords.length - 1];
      if (!prev || Math.hypot(prev[0] - pt[0], prev[1] - pt[1]) > 1e-8) {
        state.dsSampleDraftCoords.push(pt);
      }
      syncPolygonDraftHudButtons();
      syncEarthVectorScene();
      return;
    }

    if (tool === "modify") {
      const hit = earth.pickNormalized(nx, ny);
      if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) return;
      if (e.shiftKey) {
        const pickedPoly = pickBestSampleAtLonLat(hit.longitude, hit.latitude);
        if (pickedPoly) {
          selectSampleById(pickedPoly.sample_id, { shiftKey: true });
          renderDatasetInspectorSamplesPane();
          syncEarthVectorScene();
        }
        return;
      }
      const target = findEditableVertexOrEdgeTarget(hit.longitude, hit.latitude);
      if (!target) return;
      if (
        target.sample.sample_id !== state.dsSelectedSampleId ||
        (state.dsSelectedSampleIds || []).length > 1
      ) {
        setSelectedSampleIds([target.sample.sample_id]);
        renderDatasetInspectorSamplesPane();
        syncEarthVectorScene();
      }
      if (target.selectOnly) return;

      const prevGeom = JSON.parse(JSON.stringify(target.sample.geometry));
      const clonedGeom = JSON.parse(JSON.stringify(target.sample.geometry));
      const ring =
        clonedGeom.type === "Polygon"
          ? clonedGeom.coordinates[target.ringIdx]
          : clonedGeom.coordinates[target.polyIdx][target.ringIdx];
      if (target.insertEdge) {
        ring.splice(target.vertexIdx, 0, [hit.longitude, hit.latitude]);
      }
      target.sample.geometry = clonedGeom;
      modifyDragCtx = {
        pointerId: e.pointerId,
        sample: target.sample,
        prevGeometry: prevGeom,
        ring,
        vertexIdx: target.vertexIdx,
        moved: target.insertEdge,
      };
      glass.classList.add("is-modify-dragging");
      glass.setPointerCapture?.(e.pointerId);
      syncEarthVectorScene();
    }
  });

  glass.addEventListener("pointermove", (e) => {
    if (rightPanCtx && e.pointerId === rightPanCtx.pointerId) {
      rightPanCtx.pendingX = e.clientX;
      rightPanCtx.pendingY = e.clientY;
      if (
        !rightPanCtx.moved &&
        Math.hypot(e.clientX - rightPanCtx.startX, e.clientY - rightPanCtx.startY) >= 3
      ) {
        rightPanCtx.moved = true;
        glass.classList.add("is-right-panning");
      }
      if (rightPanCtx.moved) {
        scheduleGlassRightDragPanStep(glass, rightPanCtx);
      }
      return;
    }

    const bounds = glass.getBoundingClientRect();
    if (!bounds.width || !bounds.height) return;
    const tool = state.dsSampleTool;

    if (rectDragStart) {
      const curX = Math.min(bounds.width, Math.max(0, e.clientX - bounds.left));
      const curY = Math.min(bounds.height, Math.max(0, e.clientY - bounds.top));
      const distPx = Math.hypot(curX - rectDragStart.x, curY - rectDragStart.y);
      if (!rectDragStart.dragging && distPx >= 6) {
        rectDragStart.dragging = true;
        rectEl.classList.remove("is-roi-rect");
        rectEl.classList.toggle("is-box-select-rect", Boolean(rectDragStart.isBoxSelect));
        rectEl.classList.toggle(
          "is-erase-rect",
          Boolean(rectDragStart.isErase || rectDragStart.isClsErase)
        );
        rectEl.classList.remove("hidden");
      }
      if (rectDragStart.dragging) {
        rectEl.style.left = `${Math.min(rectDragStart.x, curX)}px`;
        rectEl.style.top = `${Math.min(rectDragStart.y, curY)}px`;
        rectEl.style.width = `${Math.abs(curX - rectDragStart.x)}px`;
        rectEl.style.height = `${Math.abs(curY - rectDragStart.y)}px`;
        return;
      }
    }

    const earth = getEarth();
    if (!earth || !earth.isReady()) return;
    const nx = (e.clientX - bounds.left) / bounds.width;
    const ny = (e.clientY - bounds.top) / bounds.height;

    if (lassoActive && tool === "lasso") {
      const hit = earth.pickNormalized(nx, ny);
      if (hit && Number.isFinite(hit.longitude) && Number.isFinite(hit.latitude)) {
        const last = state.dsSampleDraftCoords[state.dsSampleDraftCoords.length - 1];
        const camH = Number(earth.getView()?.height) || 50_000;
        const minStepM = Math.max(0.2, camH * 0.0022);
        const [dx, dy] = last
          ? lonLatToLocalMeters(hit.longitude, hit.latitude, last[0], last[1])
          : [999, 999];
        if (Math.hypot(dx, dy) >= minStepM) {
          state.dsSampleDraftCoords.push([hit.longitude, hit.latitude]);
          syncEarthVectorScene();
        }
      }
      return;
    }

    if (magicWandDragCtx && tool === "magic-wand" && e.pointerId === magicWandDragCtx.pointerId) {
      if (magicWandDragCtx.cancelSeq !== (state.dsMagicWandCancelSeq || 0)) {
        magicWandDragCtx = null;
        return;
      }
      const dx = e.clientX - magicWandDragCtx.startX;
      if (Math.abs(dx) >= 4) {
        const nextTol = Math.max(
          2,
          Math.min(100, Math.round(magicWandDragCtx.baseTol + dx * 0.32))
        );
        if (nextTol !== magicWandDragCtx.liveTol) {
          magicWandDragCtx.liveTol = nextTol;
          state.dsMagicWandTolerance = nextTol;
          if ($("inp-sample-wand-tol")) {
            $("inp-sample-wand-tol").value = String(nextTol);
          }
          if ($("sample-draw-hud-text")) {
            $("sample-draw-hud-text").textContent =
              `魔术棒实时预览：当前容差 ${nextTol} · 左右拖动继续调节，松开左键生成图斑（Esc 取消）`;
          }
          if (magicWandDragCtx.ready && magicWandDragCtx.cache) {
            state.dsMagicWandPreviewGeom = computeMagicWandPolygonFromCache(
              magicWandDragCtx.cache,
              magicWandDragCtx.seedLon,
              magicWandDragCtx.seedLat,
              nextTol
            );
            syncEarthVectorScene();
          }
        }
      }
      return;
    }

    if (modifyDragCtx && tool === "modify") {
      const hit = earth.pickNormalized(nx, ny);
      if (!hit || !Number.isFinite(hit.longitude) || !Number.isFinite(hit.latitude)) return;
      const snapped = snapSampleLonLat(hit.longitude, hit.latitude, {
        altKey: e.altKey,
        excludeSampleId: modifyDragCtx.sample.sample_id,
      });
      const { ring, vertexIdx } = modifyDragCtx;
      ring[vertexIdx] = snapped;
      if (vertexIdx === 0) {
        ring[ring.length - 1] = [...snapped];
      }
      modifyDragCtx.moved = true;
      syncEarthVectorScene();
      return;
    }

    if (
      ["polygon", "rot-rect", "obb-rect", "road-line", "split", "erase", "clone"].includes(tool)
    ) {
      const hit = earth.pickNormalized(nx, ny);
      if (hit && Number.isFinite(hit.longitude) && Number.isFinite(hit.latitude)) {
        const prevSnap = state.dsSnapHit;
        const pt = snapSampleLonLat(hit.longitude, hit.latitude, { altKey: e.altKey });
        if (state.dsSampleDraftCoords.length > 0 || tool === "clone" || state.dsSnapHit !== prevSnap) {
          state.dsSampleDraftHover = pt;
          syncEarthVectorScene();
        }
      }
    }
  });

  const finishPointerUp = async (e) => {
    if (rightPanCtx && e.pointerId === rightPanCtx.pointerId) {
      const ctx = rightPanCtx;
      rightPanCtx = null;
      const wasMoved = stopGlassRightDragPan(glass, ctx, { flush: true });
      const curTool = state.dsSampleTool;
      if (!wasMoved && curTool === "modify") {
        await deleteHoveredVertexAtClientPoint(e.clientX, e.clientY);
        return;
      }
      if (wasMoved) {
        const curBounds = glass.getBoundingClientRect();
        const curEarth = getEarth();
        if (
          curEarth &&
          curEarth.isReady() &&
          curBounds.width > 0 &&
          curBounds.height > 0 &&
          ["polygon", "rot-rect", "obb-rect", "road-line", "split", "erase", "clone"].includes(
            curTool
          )
        ) {
          const hit = curEarth.pickNormalized(
            (e.clientX - curBounds.left) / curBounds.width,
            (e.clientY - curBounds.top) / curBounds.height
          );
          if (hit && Number.isFinite(hit.longitude) && Number.isFinite(hit.latitude)) {
            state.dsSampleDraftHover = snapSampleLonLat(hit.longitude, hit.latitude, {
              altKey: e.altKey,
            });
          }
        }
        syncEarthVectorScene();
      }
      return;
    }

    const bounds = glass.getBoundingClientRect();
    const tool = state.dsSampleTool;

    if (lassoActive && tool === "lasso") {
      lassoActive = false;
      const rawPts = [...state.dsSampleDraftCoords];
      state.dsSampleDraftCoords = [];
      state.dsSampleDraftHover = null;
      syncEarthVectorScene();
      if (rawPts.length >= 4) {
        const earth = getEarth();
        const camH = Number(earth?.getView()?.height) || 50_000;
        const tolM = Math.max(0.25, camH * 0.0018);
        const simplified = simplifyPolylineMeters(rawPts, tolM);
        if (simplified.length >= 3) {
          const ring = [...simplified, simplified[0]];
          await submitDrawnDatasetSample({ type: "Polygon", coordinates: [ring] }, "ANNOTATION");
        }
      }
      return;
    }

    if (magicWandDragCtx && e.pointerId === magicWandDragCtx.pointerId) {
      const ctxObj = magicWandDragCtx;
      if (ctxObj.cancelSeq !== (state.dsMagicWandCancelSeq || 0)) {
        magicWandDragCtx = null;
        state.dsMagicWandPreviewGeom = null;
        syncEarthVectorScene();
        return;
      }
      if (!ctxObj.ready) {
        // 瓦片首次异步解码尚未返回时用户已松开单击：标记在就绪后立即自动提交
        ctxObj.releasedBeforeReady = true;
        return;
      }
      magicWandDragCtx = null;
      const commitGeom =
        state.dsMagicWandPreviewGeom ||
        (ctxObj.cache
          ? computeMagicWandPolygonFromCache(
              ctxObj.cache,
              ctxObj.seedLon,
              ctxObj.seedLat,
              ctxObj.liveTol
            )
          : null);
      state.dsMagicWandPreviewGeom = null;
      if ($("sample-draw-hud-text") && state.dsSampleTool === "magic-wand") {
        $("sample-draw-hud-text").textContent =
          "魔术棒：单击提取相邻同色像素 · 按住左键左右拖拽实时预览容差 · Alt+滚轮微调容差 · 右键平移";
      }
      syncEarthVectorScene();
      if (!commitGeom) {
        showToast("点击位置无有效同色连通像素（可调大容差或点击在影像有效区内）");
        return;
      }
      await submitDrawnDatasetSample(commitGeom, "ANNOTATION", {
        magic_wand: true,
        tolerance: ctxObj.liveTol,
        source_layer: ctxObj.layerTag,
      });
      return;
    }

    if (rectDragStart) {
      const start = rectDragStart;
      rectDragStart = null;
      rectEl.classList.add("hidden");
      rectEl.classList.remove("is-erase-rect", "is-box-select-rect");

      if (!start.dragging && start.isBoxSelect) {
        if (start.firstLonLat) {
          const picked = pickBestSampleAtLonLat(start.firstLonLat[0], start.firstLonLat[1]);
          if (picked) {
            selectSampleById(picked.sample_id, { shiftKey: Boolean(e.shiftKey || start.shiftKey) });
          } else if (!e.shiftKey && !start.shiftKey) {
            setSelectedSampleIds([]);
          }
        } else if (!e.shiftKey && !start.shiftKey) {
          setSelectedSampleIds([]);
        }
        renderDatasetInspectorSamplesPane();
        syncEarthVectorScene();
        return;
      }

      if (!start.dragging && start.firstLonLat) {
        if (start.isClsErase) {
          await applyClassificationTagAtLonLat(start.firstLonLat[0], start.firstLonLat[1], {
            erase: true,
          });
          return;
        }
        // 用户未按住拖拽，而是单击：进入三点斜矩形/OBB或多边形挖洞的第 1 个顶点状态
        state.dsSampleDraftCoords = [start.firstLonLat];
        lastClickMs = performance.now();
        syncPolygonDraftHudButtons();
        syncEarthVectorScene();
        return;
      }

      const endX = Math.min(bounds.width, Math.max(0, e.clientX - bounds.left));
      const endY = Math.min(bounds.height, Math.max(0, e.clientY - bounds.top));
      const minX = Math.min(start.x, endX);
      const maxX = Math.max(start.x, endX);
      const minY = Math.min(start.y, endY);
      const maxY = Math.max(start.y, endY);
      if (maxX - minX < 6 || maxY - minY < 6 || !bounds.width || !bounds.height) return;

      const earth = getEarth();
      if (!earth || !earth.isReady()) return;
      const lons = [];
      const lats = [];
      for (let gx = 0; gx <= 2; gx++) {
        for (let gy = 0; gy <= 2; gy++) {
          const px = minX + ((maxX - minX) * gx) / 2;
          const py = minY + ((maxY - minY) * gy) / 2;
          const hit = earth.pickNormalized(px / bounds.width, py / bounds.height);
          if (hit && Number.isFinite(hit.longitude) && Number.isFinite(hit.latitude)) {
            lons.push(hit.longitude);
            lats.push(hit.latitude);
          }
        }
      }
      if (lons.length < 2) return;
      const w = Math.min(...lons);
      const eLon = Math.max(...lons);
      const s = Math.min(...lats);
      const n = Math.max(...lats);
      if (eLon - w <= 1e-7 || n - s <= 1e-7) return;
      const geom = {
        type: "Polygon",
        coordinates: [
          [
            [w, s],
            [eLon, s],
            [eLon, n],
            [w, n],
            [w, s],
          ],
        ],
      };
      if (start.isBoxSelect) {
        applyBoxSelectionInBbox([w, s, eLon, n], {
          shiftKey: Boolean(e.shiftKey || start.shiftKey),
          altKey: Boolean(e.altKey || start.altKey),
        });
      } else if (start.isClsBox || start.isClsErase) {
        await applyClassificationTagInBbox([w, s, eLon, n], {
          erase: Boolean(start.isClsErase),
        });
      } else if (start.isErase) {
        await submitEraseSamplesByPolygon(geom);
      } else {
        const kind = tool === "roi" ? "ROI_BOX" : "ANNOTATION";
        const extraProps =
          getActiveSampleTaskType() === "detection"
            ? {
                "cangling:box_type": "hbb",
                "cangling:angle_deg": 0,
                "cangling:difficult": Boolean(state.dsDetectionDifficult),
              }
            : null;
        await submitDrawnDatasetSample(geom, kind, extraProps);
      }
      return;
    }

    if (modifyDragCtx) {
      const ctx = modifyDragCtx;
      modifyDragCtx = null;
      state.dsSnapHit = null;
      glass.classList.remove("is-modify-dragging");
      if (ctx.moved && state.activeMosaicDatasetCode && canEditFocusedCellSamples()) {
        try {
          const resp = await fetch(
            withSampleProjectCellQuery(
              `/api/v1/model/datasets/${encodeURIComponent(
                state.activeMosaicDatasetCode
              )}/samples/${encodeURIComponent(ctx.sample.sample_id)}`
            ),
            {
              method: "PATCH",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({
                ...activeSampleProjectBodyFields(),
                geometry: ctx.sample.geometry,
                avoid_overlap: shouldAvoidSampleOverlapClient(),
                split_overlaps: shouldAutoSplitSampleOverlapsClient(),
              }),
            }
          );
          const data = await resp.json().catch(() => ({}));
          if (resp.ok && data.sample) {
            const replaced = Array.isArray(data.replacedSamples) ? data.replacedSamples : [];
            const created = Array.isArray(data.createdSamples) ? data.createdSamples : [];
            if (data.splitTriggered && replaced.length > 0 && created.length > 0) {
              const restoredReplaced = replaced.map((s) =>
                s.sample_id === ctx.sample.sample_id && ctx.prevGeometry
                  ? { ...s, geometry: ctx.prevGeometry }
                  : s
              );
              pushDatasetSampleUndoEntry({
                type: "replace_batch",
                createdIds: created.map((s) => s.sample_id),
                reinsertList: restoredReplaced,
                updatedRevertList: [],
              });
              const repSet = new Set(replaced.map((s) => s.sample_id));
              state.dsSamples = [
                ...created,
                ...state.dsSamples.filter((s) => !repSet.has(s.sample_id)),
              ];
              setSelectedSampleIds([created[0].sample_id]);
              showToast(`编辑后重叠区域已自动分割为 ${created.length} 个独立图斑（可 Ctrl+Z 撤销）`);
            } else {
              if (ctx.prevGeometry) {
                pushDatasetSampleUndoEntry({
                  type: "modify",
                  sampleId: ctx.sample.sample_id,
                  prevGeometry: ctx.prevGeometry,
                });
              }
              const idx = state.dsSamples.findIndex((x) => x.sample_id === data.sample.sample_id);
              if (idx >= 0) state.dsSamples[idx] = data.sample;
            }
            touchFocusedGridCellTimestamp();
            renderDatasetInspectorSamplesPane();
            syncEarthVectorScene();
          } else if (!resp.ok) {
            if (ctx.prevGeometry) {
              ctx.sample.geometry = ctx.prevGeometry;
              syncEarthVectorScene();
            }
            showToast(data.error || "更新顶点几何失败");
          }
        } catch (err) {
          showToast(`更新顶点异常: ${err}`);
        }
      }
    }
  };

  glass.addEventListener("pointerup", finishPointerUp);
  glass.addEventListener("pointercancel", () => {
    if (rightPanCtx) {
      stopGlassRightDragPan(glass, rightPanCtx);
      rightPanCtx = null;
    }
    rectDragStart = null;
    lassoActive = false;
    modifyDragCtx = null;
    state.dsSnapHit = null;
    rectEl.classList.add("hidden");
    rectEl.classList.remove("is-erase-rect");
    glass.classList.remove("is-modify-dragging");
  });
}

function showInferPickBanner(pickInfo) {
  state.dsPickedInferFeature = pickInfo;
  const banner = $("infer-pick-banner");
  const dot = $("infer-pick-dot");
  const sum = $("infer-pick-summary");
  const promoteBtn = $("btn-infer-pick-promote");
  if (!banner || !sum) return;
  if (dot) dot.style.background = pickInfo.color || "#06b6d4";
  const parts = [];
  if (pickInfo.modelName) parts.push(`[${pickInfo.modelName}]`);
  parts.push(pickInfo.className || "解译目标");
  if (pickInfo.confidence != null) {
    parts.push(`置信度 ${(Number(pickInfo.confidence) * 100).toFixed(1)}%`);
  }
  if (pickInfo.areaM2 != null && pickInfo.areaM2 > 0) {
    parts.push(formatSampleAreaText(pickInfo.areaM2));
  }
  sum.textContent = parts.join(" · ");
  if (promoteBtn) {
    promoteBtn.classList.toggle(
      "hidden",
      !(
        state.workspaceCardMode === "sample-project" &&
        state.activeSampleProject &&
        canEditActiveDatasetSamples() &&
        !isActiveDatasetFrozen()
      )
    );
  }
  banner.classList.remove("hidden");
}

function hideInferPickBanner() {
  state.dsPickedInferFeature = null;
  $("infer-pick-banner")?.classList.add("hidden");
}

function handleDatasetFeatureVectorPick(props, { shiftKey = false, ground = null } = {}) {
  const rawId = String(props?.id || "");
  if (rawId.startsWith("grid:")) {
    if (state.workspaceCardMode !== "sample-project") return;
    const cid = rawId.slice("grid:".length);
    switchSampleProjectInspectorTab("work");
    focusDatasetGridCell(cid, { flyTo: false });
    return;
  }
  if (rawId.startsWith("sample:")) {
    if (state.workspaceCardMode !== "sample-project") return;
    let sid = rawId.slice("sample:".length);
    if (
      ground &&
      Number.isFinite(Number(ground.longitude)) &&
      Number.isFinite(Number(ground.latitude))
    ) {
      const best = pickBestSampleAtLonLat(Number(ground.longitude), Number(ground.latitude));
      if (best) sid = best.sample_id;
    }
    if (state.dsSamples.some((s) => s.sample_id === sid)) {
      selectSampleById(sid, { shiftKey });
      switchSampleProjectInspectorTab("work");
      renderDatasetInspectorSamplesPane();
      syncEarthVectorScene();
    }
    return;
  }
  if (rawId.startsWith("infer:")) {
    const parts = rawId.split(":");
    const assetId = parts[1];
    const featIdx = Number(parts[2]);
    inspectPickedInferenceFeature(assetId, featIdx);
  }
}

function inspectPickedInferenceFeature(assetId, featIdx) {
  const asset = (state.dsAssets || []).find((a) => a.asset_id === assetId);
  const gj = state.dsLoadedVectorAssets.get(assetId);
  const rawFeatures = Array.isArray(gj?.features)
    ? gj.features
    : gj?.type === "Feature"
      ? [gj]
      : [];
  const feat = rawFeatures[featIdx];
  if (!asset || !feat) return;
  const fp = feat.properties || {};
  const className =
    fp.class_name || fp.class || fp.label || fp.category || asset.title || "解译图斑";
  const confRaw = fp.confidence ?? fp.score ?? null;
  const confidence = confRaw != null && Number.isFinite(Number(confRaw)) ? Number(confRaw) : null;
  const areaM2 =
    fp.area_m2 != null
      ? Number(fp.area_m2)
      : fp.area_ha != null
        ? Number(fp.area_ha) * 10_000
        : null;
  showInferPickBanner({
    assetId,
    assetTitle: asset.title,
    modelName: asset.model_name,
    featureIndex: featIdx,
    className: String(className),
    color: resolveInferenceFeatureColor(fp),
    confidence,
    areaM2,
  });
}

function tryPickDatasetSampleOrInferenceAtLonLat(lon, lat, { shiftKey = false } = {}) {
  // 1. 先命中当前可见的矢量解译图斑
  for (const asset of state.dsAssets || []) {
    if (
      !asset ||
      asset.data_format !== "VECTOR" ||
      !state.dsVisibleAssetIds.has(asset.asset_id)
    ) {
      continue;
    }
    const gj = state.dsLoadedVectorAssets.get(asset.asset_id);
    const feats = Array.isArray(gj?.features) ? gj.features : [];
    for (let i = 0; i < feats.length; i++) {
      const g = feats[i]?.geometry;
      if (g && (g.type === "Polygon" || g.type === "MultiPolygon") && pointInGeojsonGeometry(lon, lat, g)) {
        inspectPickedInferenceFeature(asset.asset_id, i);
        return true;
      }
    }
  }
  // 2. 再命中交互标注样本（仅在“样本工程”模式下响应；嵌套重叠时优先命中面积较小的图斑，支持 Shift+点击累加/取消多选）
  if (state.workspaceCardMode !== "sample-project") {
    return false;
  }
  const hitSample = pickBestSampleAtLonLat(lon, lat);
  if (hitSample) {
    selectSampleById(hitSample.sample_id, { shiftKey });
    switchSampleProjectInspectorTab("work");
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    return true;
  }
  // 3. 命中已激活的规则网格任务单元（点击当前已选责任格内空白处取消选中样本；点击其他责任格直接切换加载该格相交样本）
  for (const c of state.dsGridCells || []) {
    if (Array.isArray(c?.core_bbox) && c.core_bbox.length === 4) {
      const [w, s, e, n] = c.core_bbox;
      if (lon >= w && lon <= e && lat >= s && lat <= n) {
        switchSampleProjectInspectorTab("work");
        if (c.cell_id === state.dsFocusedGridCellId) {
          if (
            !shiftKey &&
            (state.dsSelectedSampleId || (state.dsSelectedSampleIds || []).length > 0)
          ) {
            setSelectedSampleIds([]);
            renderDatasetInspectorSamplesPane();
            syncEarthVectorScene();
          }
        } else {
          focusDatasetGridCell(c.cell_id, { flyTo: false });
        }
        return true;
      }
    }
  }
  return false;
}

async function activateGridCellAtLonLat(lon, lat) {
  const code = state.activeMosaicDatasetCode;
  if (!code) return;
  const keepPickTool = state.dsSampleTool === "pick-grid";
  try {
    const resp = await fetch(
      withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/grid/activate`),
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...activeSampleProjectBodyFields(),
          mode: "point",
          lonlat: [lon, lat],
          assignees: [],
          auto_split: false,
          ...readPickGridStrategyPayload(),
        }),
      }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "激活该处网格失败");
      return;
    }
    const created = Array.isArray(data.cells) ? data.cells[0] : null;
    await loadActiveDatasetSamplesAndAssets(code);
    if (keepPickTool && state.dsSampleTool !== "pick-grid") {
      setDatasetSampleTool("pick-grid");
    } else if (!keepPickTool && created) {
      focusDatasetGridCell(created.cell_id, { flyTo: false });
    }
    refreshActiveDatasetLogsQuiet();
  } catch (err) {
    showToast(`激活网格异常: ${err}`);
  }
}

function readFileAsBase64Data(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ""));
    reader.onerror = () => reject(new Error("读取本地文件失败"));
    reader.readAsDataURL(file);
  });
}

async function ensureDatasetsCatalogLoadedForModal() {
  if (Array.isArray(state.datasetsAll) && state.datasetsAll.length > 0) {
    return state.datasetsAll;
  }
  try {
    const resp = await fetch("/api/v1/model/datasets");
    if (resp.ok) {
      const list = await resp.json();
      if (Array.isArray(list)) {
        state.datasetsAll = list;
        return list;
      }
    }
  } catch {
    // ignore
  }
  return state.datasetsAll || [];
}

function selectSpModalTaskCard(nextTask) {
  const taskType = normalizeSampleTaskTypeClient(nextTask);
  if (state.spModalState) {
    const prevTask = state.spModalState.taskType;
    state.spModalState.taskType = taskType;
    if (
      state.spModalState.mode === "create" &&
      !state.spModalState.classesCustomized &&
      prevTask !== taskType
    ) {
      state.spModalState.labelClasses = getRecommendedClassesForTaskClient(taskType);
    }
  }
  document.querySelectorAll("#sp-task-cards [data-sp-task]").forEach((btn) => {
    const active = btn.dataset.spTask === taskType;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-checked", active ? "true" : "false");
  });
  const headEl = $("sp-sources-heading");
  if (headEl) {
    headEl.textContent =
      taskType === "change_detection"
        ? "挂载双时相底图对（前期基准 T1 ↔ 后期监测 T2，可配对多组区域联合训练）"
        : "挂载影像底图采区（可组合多个跨区域/跨传感器数据集统一导出）";
  }
  renderSampleProjectModalClassesPreview();
  renderSampleProjectModalSources();
}

function renderSampleProjectModalSources() {
  const listEl = $("sp-sources-list");
  const st = state.spModalState;
  if (!listEl || !st) return;

  const datasets = Array.isArray(state.datasetsAll) ? [...state.datasetsAll] : [];
  if (
    state.activeMosaicDatasetCode &&
    !datasets.some((d) => d.code === state.activeMosaicDatasetCode)
  ) {
    datasets.unshift({
      code: state.activeMosaicDatasetCode,
      name: state.activeMosaicDatasetName || state.activeMosaicDatasetCode,
    });
  }

  const isCd = st.taskType === "change_detection";
  if (!Array.isArray(st.sources) || st.sources.length === 0) {
    const defT1 = state.activeMosaicDatasetCode || datasets[0]?.code || "";
    const defT2 =
      isCd && datasets.length > 1
        ? datasets.find((d) => d.code !== defT1)?.code || defT1
        : "";
    st.sources = [
      {
        dataset_code_or_id: defT1,
        compare_dataset_code_or_id: defT2,
        label: "",
      },
    ];
  } else if (datasets.length > 0) {
    for (const row of st.sources) {
      if (row._allowEmpty) continue;
      const matched = datasets.some(
        (d) => d.code === row.dataset_code_or_id || d.dataset_id === row.dataset_code_or_id
      );
      if (!row.dataset_code_or_id || !matched) {
        row.dataset_code_or_id = state.activeMosaicDatasetCode || datasets[0].code;
      }
    }
  }

  const resolveDsLabel = (selectedVal, emptyLabel) => {
    if (!selectedVal) {
      return { text: emptyLabel, isPlaceholder: true };
    }
    const found = datasets.find(
      (d) => d.code === selectedVal || d.dataset_id === selectedVal
    );
    if (!found) {
      return { text: String(selectedVal), isPlaceholder: false };
    }
    const text =
      found.name && found.name !== found.code
        ? `${found.name} (${found.code})`
        : found.code;
    return { text, isPlaceholder: false };
  };

  const pickerLeadSvg =
    '<svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="7" cy="7" r="4.6"/><path d="m10.4 10.4 3.1 3.1"/></svg>';
  const pickerTrailSvg =
    '<svg viewBox="0 0 12 12" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.75 4.5 6 7.75 9.25 4.5"/></svg>';

  const buildPickerBtnHtml = (attrName, idx, selectedVal, emptyLabel, btnTitle) => {
    const info = resolveDsLabel(selectedVal, emptyLabel);
    return `<button type="button" class="sp-ds-picker-btn${
      info.isPlaceholder ? " is-placeholder" : ""
    }" ${attrName}="${idx}" title="${escapeHtml(
      `${btnTitle}：${info.text}（点击打开搜索对话框选择数据集）`
    )}">
      <span class="sp-ds-picker-icon">${pickerLeadSvg}</span>
      <span class="sp-ds-picker-label">${escapeHtml(info.text)}</span>
      <span class="sp-ds-picker-trail">${pickerTrailSvg}</span>
    </button>`;
  };

  listEl.innerHTML = st.sources
    .map((row, idx) => {
      const t1BtnHtml = buildPickerBtnHtml(
        "data-sp-src-t1",
        idx,
        row.dataset_code_or_id,
        isCd ? "点击选择前期 T1 数据集…" : "点击搜索选择数据集…",
        isCd ? "前期基准底图 (T1)" : "影像底图数据集"
      );
      const t2Html = isCd
        ? `<span class="sp-source-arrow" aria-hidden="true">↔</span>
           ${buildPickerBtnHtml(
             "data-sp-src-t2",
             idx,
             row.compare_dataset_code_or_id,
             "点击选择后期 T2 数据集…",
             "后期监测底图 (T2)"
           )}`
        : "";
      const delBtn =
        st.sources.length > 1
          ? `<button type="button" class="insp-icon-btn is-danger" data-sp-src-del="${idx}" title="移除此采区">${DS_TRASH_ICON}</button>`
          : "";
      return `<div class="sp-source-row">
        ${t1BtnHtml}
        ${t2Html}
        <input type="text" class="sp-src-label-inp" data-sp-src-label="${idx}" maxlength="40" value="${escapeHtml(
          row.label || ""
        )}" placeholder="采区别名(可选)" />
        ${delBtn}
      </div>`;
    })
    .join("");

  listEl.querySelectorAll("[data-sp-src-t1]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const idx = Number(btn.dataset.spSrcT1);
      const curRow = st.sources[idx];
      if (!curRow) return;
      openDatasetPickerForSelection({
        title: isCd ? "选择前期基准数据集 (T1)" : "选择挂载影像底图数据集",
        selectedCode: curRow.dataset_code_or_id || "",
        onSelect: (ds) => {
          if (st.sources[idx]) {
            st.sources[idx].dataset_code_or_id = ds.code;
            delete st.sources[idx]._allowEmpty;
            renderSampleProjectModalSources();
          }
        },
      });
    });
  });
  listEl.querySelectorAll("[data-sp-src-t2]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const idx = Number(btn.dataset.spSrcT2);
      const curRow = st.sources[idx];
      if (!curRow) return;
      openDatasetPickerForSelection({
        title: "选择后期监测数据集 (T2)",
        selectedCode: curRow.compare_dataset_code_or_id || "",
        onSelect: (ds) => {
          if (st.sources[idx]) {
            st.sources[idx].compare_dataset_code_or_id = ds.code;
            renderSampleProjectModalSources();
          }
        },
      });
    });
  });
  listEl.querySelectorAll("[data-sp-src-label]").forEach((inp) => {
    inp.addEventListener("input", () => {
      const idx = Number(inp.dataset.spSrcLabel);
      if (st.sources[idx]) st.sources[idx].label = inp.value;
    });
  });
  listEl.querySelectorAll("[data-sp-src-del]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const idx = Number(btn.dataset.spSrcDel);
      if (st.sources.length > 1) {
        st.sources.splice(idx, 1);
        renderSampleProjectModalSources();
      }
    });
  });
}

async function openSampleProjectModal(mode = "create", explicitProject = null) {
  if (!state.authenticated) {
    openModal("modal-login");
    return;
  }
  const datasets = await ensureDatasetsCatalogLoadedForModal();
  const errEl = $("sp-modal-error");
  errEl?.classList.add("hidden");

  const targetProj = explicitProject || state.activeSampleProject;
  const isEdit = mode === "edit" && Boolean(targetProj);
  const proj = isEdit ? targetProj : null;
  const fallbackDs = Array.isArray(datasets) && datasets.length > 0 ? datasets[0] : null;
  const dsName =
    state.activeMosaicDatasetName ||
    state.activeMosaicDatasetCode ||
    fallbackDs?.name ||
    fallbackDs?.code ||
    "遥感";
  const dsCode = state.activeMosaicDatasetCode || fallbackDs?.code || "";

  const initTask = proj
    ? normalizeSampleTaskTypeClient(proj.task_type)
    : "segmentation";

  const initSources =
    proj && Array.isArray(proj.sources) && proj.sources.length > 0
      ? proj.sources.map((s) => ({
          dataset_code_or_id: s.dataset_code,
          compare_dataset_code_or_id: s.compare_dataset_code || "",
          label: s.source_name || s.label || "",
        }))
      : [
          {
            dataset_code_or_id: dsCode,
            compare_dataset_code_or_id: "",
            label: "",
          },
        ];

  await ensureGlobalLabelCatalogLoaded();
  const initClasses =
    isEdit && Array.isArray(proj?.label_classes) && proj.label_classes.length > 0
      ? proj.label_classes.map((c) => ({ ...c }))
      : getRecommendedClassesForTaskClient(initTask);

  state.spModalState = {
    mode: isEdit ? "edit" : "create",
    project: proj,
    taskType: initTask,
    sources: initSources,
    labelClasses: initClasses,
    classesCustomized: isEdit,
  };

  if ($("modal-sample-project-title")) {
    $("modal-sample-project-title").textContent = isEdit
      ? `配置样本工程 · ${proj.name}`
      : "新建多任务样本工程";
  }
  if ($("inp-sp-name")) {
    $("inp-sp-name").value = isEdit ? proj.name || "" : `${dsName} · 新样本工程`;
  }
  if ($("inp-sp-code")) {
    const randSuffix = Math.random().toString(36).slice(2, 6);
    const codePrefix = dsCode || "sample";
    $("inp-sp-code").value = isEdit ? proj.code : `${codePrefix}-proj-${randSuffix}`;
    $("inp-sp-code").readOnly = isEdit;
  }
  if ($("sel-sp-patch-size")) {
    $("sel-sp-patch-size").value = String(proj?.default_patch_size || 512);
  }
  if ($("sel-sp-overlap")) {
    $("sel-sp-overlap").value = String(proj?.default_overlap ?? 64);
  }
  if ($("inp-sp-target-gsd")) {
    $("inp-sp-target-gsd").value =
      proj && Number.isFinite(Number(proj.target_gsd_m)) && Number(proj.target_gsd_m) > 0
        ? String(proj.target_gsd_m)
        : "";
  }
  if ($("inp-sp-desc")) {
    $("inp-sp-desc").value = isEdit ? proj.description || "" : "";
  }
  if ($("chk-sp-public")) {
    $("chk-sp-public").checked = isEdit ? Boolean(proj.is_public) : true;
  }
  if ($("chk-sp-frozen")) {
    $("chk-sp-frozen").checked = isEdit ? Boolean(proj.is_frozen) : false;
  }
  $("btn-sp-delete")?.classList.toggle("hidden", !isEdit);

  selectSpModalTaskCard(initTask);
  openModal("modal-sample-project");
  if (!isEdit) {
    setTimeout(() => $("inp-sp-name")?.select(), 40);
  }
}

async function handleSaveSampleProject(evt) {
  evt.preventDefault();
  const st = state.spModalState;
  if (!st) return;
  const errEl = $("sp-modal-error");
  errEl?.classList.add("hidden");

  const name = ($("inp-sp-name")?.value || "").trim();
  const code = ($("inp-sp-code")?.value || "").trim();
  const patchSize = Number($("sel-sp-patch-size")?.value) || 512;
  const overlap = Math.min(
    Math.floor(patchSize / 2),
    Number($("sel-sp-overlap")?.value) || 0
  );
  const rawGsd = ($("inp-sp-target-gsd")?.value || "").trim();
  const targetGsd = rawGsd ? Number(rawGsd) : null;
  const description = ($("inp-sp-desc")?.value || "").trim();
  const isPublic = Boolean($("chk-sp-public")?.checked);
  const isFrozen = Boolean($("chk-sp-frozen")?.checked);

  if (!name || !code) {
    if (errEl) {
      errEl.textContent = "请填写样本工程名称与编码";
      errEl.classList.remove("hidden");
    }
    return;
  }
  if (rawGsd && (!Number.isFinite(targetGsd) || targetGsd <= 0)) {
    if (errEl) {
      errEl.textContent = "统一重采样 GSD 须为大于 0 的米数（或留空使用各采区原生分辨率）";
      errEl.classList.remove("hidden");
    }
    return;
  }

  const sourcesPayload = (st.sources || [])
    .filter((r) => r && r.dataset_code_or_id)
    .map((r) => ({
      dataset_code_or_id: r.dataset_code_or_id,
      compare_dataset_code_or_id:
        st.taskType === "change_detection" && r.compare_dataset_code_or_id
          ? r.compare_dataset_code_or_id
          : null,
      source_name: (r.label || "").trim() || null,
    }));

  if (sourcesPayload.length === 0) {
    if (errEl) {
      errEl.textContent = "请至少挂载 1 个影像底图采区";
      errEl.classList.remove("hidden");
    }
    return;
  }
  if (st.taskType === "change_detection") {
    for (const s of sourcesPayload) {
      if (!s.compare_dataset_code_or_id) {
        if (errEl) {
          errEl.textContent = "变化检测工程须为每组采区同时选择前期基准底图 (T1) 与后期监测底图 (T2)";
          errEl.classList.remove("hidden");
        }
        return;
      }
      if (s.compare_dataset_code_or_id === s.dataset_code_or_id) {
        if (errEl) {
          errEl.textContent = "变化检测的前期 (T1) 与后期 (T2) 不能选择同一个数据集";
          errEl.classList.remove("hidden");
        }
        return;
      }
    }
  }

  const saveBtn = $("btn-sp-save");
  if (saveBtn) saveBtn.disabled = true;
  try {
    const isEdit = st.mode === "edit" && st.project;
    const url = isEdit
      ? `/api/v1/model/sample-projects/${encodeURIComponent(st.project.project_id)}`
      : "/api/v1/model/sample-projects";
    const method = isEdit ? "PATCH" : "POST";
    const modalClasses =
      Array.isArray(st.labelClasses) && st.labelClasses.length > 0 ? st.labelClasses : null;
    const payload = isEdit
      ? {
          name,
          task_type: st.taskType,
          description,
          label_classes: modalClasses,
          target_gsd_m: targetGsd,
          clear_target_gsd: !rawGsd,
          default_patch_size: patchSize,
          default_overlap: overlap,
          is_public: isPublic,
          is_frozen: isFrozen,
          sources: sourcesPayload,
        }
      : {
          code,
          name,
          task_type: st.taskType,
          description: description || null,
          label_classes: modalClasses,
          target_gsd_m: targetGsd,
          default_patch_size: patchSize,
          default_overlap: overlap,
          is_public: isPublic,
          sources: sourcesPayload,
        };

    const resp = await fetch(url, {
      method,
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const saved = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      if (errEl) {
        errEl.textContent = saved.error || "保存样本工程失败";
        errEl.classList.remove("hidden");
      }
      return;
    }

    closeModal("modal-sample-project");
    showToast(
      isEdit
        ? `已更新样本工程「${saved.name}」`
        : `已创建${labelSampleTaskShort(saved.task_type)}工程「${saved.name}」`
    );

    const curDs = state.activeMosaicDatasetCode;
    const savedSources = Array.isArray(saved.sources) ? saved.sources : [];
    const matchedSrc =
      (curDs &&
        savedSources.find(
          (s) => s.dataset_code === curDs || s.compare_dataset_code === curDs
        )) ||
      savedSources[0] ||
      null;
    await activateSampleProjectWorkspace(saved, {
      sourceId: matchedSrc?.source_id || null,
      preserveCamera: Boolean(curDs && matchedSrc && matchedSrc.dataset_code === curDs),
      initialTab: state.workspaceCardMode === "sample-project" ? state.spInspectorTab : "work",
    });
    loadAllSampleProjects({ preservePage: true });
  } catch (err) {
    if (errEl) {
      errEl.textContent = `保存异常: ${err}`;
      errEl.classList.remove("hidden");
    }
  } finally {
    if (saveBtn) saveBtn.disabled = false;
  }
}

async function handleDeleteSampleProject() {
  const proj = state.spModalState?.project;
  if (!proj) return;
  const ok = await showConfirmDialog({
    title: "删除样本工程",
    targetHtml: `<strong>${escapeHtml(proj.name)}</strong> <code translate="no">${escapeHtml(
      proj.code
    )}</code>`,
    message:
      "仅删除该样本工程及其归属的样本图斑与网格状态，不会影响任何底层卫星影像数据集或其他独立样本工程。",
    confirmLabel: "确认删除",
    danger: true,
  });
  if (!ok) return;
  try {
    const resp = await fetch(
      `/api/v1/model/sample-projects/${encodeURIComponent(proj.project_id)}`,
      { method: "DELETE" }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      showToast(data.error || "删除样本工程失败");
      return;
    }
    closeModal("modal-sample-project");
    const wasActiveProj = state.activeSampleProject?.project_id === proj.project_id;
    showToast(`已删除样本工程「${proj.name}」`);
    if (wasActiveProj && state.workspaceCardMode === "sample-project") {
      exitSampleProjectWorkspace();
    }
    loadAllSampleProjects({ preservePage: true });
  } catch (err) {
    showToast(`删除样本工程异常: ${err}`);
  }
}

function bindDatasetSamplesAndInferencesEvents() {
  // 多任务样本工程选择器与模态框事件
  $("sel-ds-sample-project")?.addEventListener("change", async (e) => {
    const pid = e.target.value;
    const picked = (state.dsSampleProjects || []).find((p) => p.project_id === pid);
    if (!picked || !state.activeMosaicDatasetCode) return;
    setDatasetSampleTool("none");
    state.dsSampleUndoStack = [];
    state.dsSelectedSampleId = null;
    state.activeSampleProject = picked;
    selectActiveSampleSourceForDataset(picked, state.activeMosaicDatasetCode);
    if (Array.isArray(picked.label_classes) && picked.label_classes.length > 0) {
      state.dsLabelClasses = picked.label_classes;
      const firstPos = state.dsLabelClasses.find((c) => c.id > 0) || state.dsLabelClasses[0];
      state.dsActiveClassId = firstPos ? firstPos.id : 1;
    }
    await fetchDatasetSamplesAndGridForActiveProject(state.activeMosaicDatasetCode, {
      reloadAssets: false,
    });
    updateDatasetSampleAndInferenceTabCounts();
    renderDatasetInspectorSamplesPane();
    syncChangeDetectionDualCompareMode();
    applyActiveRasterLayers();
    syncEarthVectorScene();
  });

  $("btn-ds-new-sample-project")?.addEventListener("click", () => {
    openSampleProjectModal("create");
  });
  $("btn-ds-edit-sample-project")?.addEventListener("click", () => {
    openSampleProjectModal("edit");
  });
  document.querySelectorAll("#sp-task-cards [data-sp-task]").forEach((btn) => {
    btn.addEventListener("click", () => {
      selectSpModalTaskCard(btn.dataset.spTask);
    });
  });
  $("btn-sp-add-source")?.addEventListener("click", () => {
    if (!state.spModalState) return;
    const isCd = state.spModalState.taskType === "change_detection";
    const newRow = {
      dataset_code_or_id: "",
      compare_dataset_code_or_id: "",
      label: "",
      _allowEmpty: true,
    };
    state.spModalState.sources.push(newRow);
    const newIdx = state.spModalState.sources.length - 1;
    renderSampleProjectModalSources();
    openDatasetPickerForSelection({
      title: isCd ? "选择新增采区 · 前期基准数据集 (T1)" : "选择新增采区数据集",
      selectedCode: "",
      onSelect: (ds) => {
        const st = state.spModalState;
        if (st && st.sources[newIdx] === newRow) {
          newRow.dataset_code_or_id = ds.code;
          delete newRow._allowEmpty;
          renderSampleProjectModalSources();
        }
      },
      onCancel: () => {
        const st = state.spModalState;
        if (
          st &&
          st.sources.length > 1 &&
          st.sources[newIdx] === newRow &&
          !newRow.dataset_code_or_id
        ) {
          st.sources.splice(newIdx, 1);
          renderSampleProjectModalSources();
        }
      },
    });
  });
  $("form-sample-project")?.addEventListener("submit", handleSaveSampleProject);
  $("btn-sp-delete")?.addEventListener("click", handleDeleteSampleProject);

  // 变化检测 T1↔T2 卷帘开关与闪现对比按钮
  $("btn-ds-cd-swipe-toggle")?.addEventListener("click", () => {
    state.cdAutoEnabledSwipe = false;
    setOverlaySwipeEnabled(!state.overlaySwipeEnabled, { axis: "x" });
    syncSampleToolbarForActiveTask();
  });
  $("btn-ds-cd-blink-toggle")?.addEventListener("click", () => {
    state.cdBlinkShowT1Only = !state.cdBlinkShowT1Only;
    applyActiveRasterLayers();
    syncOverlaySwipeState();
    syncSampleToolbarForActiveTask();
  });

  // 目标检测困难样本切换 & 场景分类多标签模式切换
  $("btn-ds-obb-difficult-toggle")?.addEventListener("click", () => {
    toggleSelectedSampleDifficult();
  });
  $("btn-ds-cls-multilabel-toggle")?.addEventListener("click", () => {
    state.dsClsMultiLabel = !state.dsClsMultiLabel;
    renderDatasetInspectorSamplesPane();
    showToast(
      state.dsClsMultiLabel
        ? "已开启场景分类多标签叠加模式"
        : "已切换为场景分类单标签替换模式"
    );
  });

  document.querySelectorAll("#ds-sample-floating-dock button").forEach((btn) => {
    btn.addEventListener("click", () => {
      // 点击后立即释放按钮键盘焦点，防止后续按空格/回车误触发按钮默认点击
      btn.blur?.();
    });
  });

  document.querySelectorAll("[data-sample-tool]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const targetTool = btn.dataset.sampleTool;
      setDatasetSampleTool(state.dsSampleTool === targetTool ? "none" : targetTool);
    });
  });

  $("sel-ds-sample-split")?.addEventListener("change", (e) => {
    state.dsActiveSplit = e.target.value || "train";
  });

  $("btn-ds-snap-toggle")?.addEventListener("click", () => {
    state.dsSnapEnabled = !state.dsSnapEnabled;
    state.dsSnapHit = null;
    renderDatasetInspectorSamplesPane();
    syncEarthVectorScene();
    showToast(state.dsSnapEnabled ? "已开启顶点与边线自动磁吸" : "已关闭自动磁吸");
  });

  $("btn-ds-avoid-overlap-toggle")?.addEventListener("click", () => {
    state.dsAvoidOverlap = !state.dsAvoidOverlap;
    renderDatasetInspectorSamplesPane();
    showToast(
      state.dsAvoidOverlap
        ? "已开启防重叠单向避让（新绘多边形越界自动裁齐共边）"
        : "已切换为重叠自动分割（绘制或编辑重叠多边形结束时自动分割各个图斑）"
    );
  });

  $("btn-ds-resolve-overlaps")?.addEventListener("click", () => {
    resolveActiveDatasetSampleOverlaps();
  });

  $("btn-ds-sample-undo-action")?.addEventListener("click", () => {
    performDatasetSampleUndo();
  });

  $("btn-ds-ai-extract")?.addEventListener("click", (e) => {
    if (e.shiftKey) {
      openAiExtractSettingsModal();
      return;
    }
    runAiExtractOnFocusedCell();
  });
  $("btn-ds-ai-extract")?.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    e.stopPropagation();
    openAiExtractSettingsModal();
  });
  document.querySelector(".ds-float-toolbar")?.addEventListener("contextmenu", (e) => {
    const aiBtn = $("btn-ds-ai-extract");
    if (!aiBtn || aiBtn.classList.contains("hidden")) return;
    const rect = aiBtn.getBoundingClientRect();
    if (
      e.clientX >= rect.left &&
      e.clientX <= rect.right &&
      e.clientY >= rect.top &&
      e.clientY <= rect.bottom
    ) {
      e.preventDefault();
      e.stopPropagation();
      openAiExtractSettingsModal();
    }
  });
  $("btn-sp-ai-save-only")?.addEventListener("click", () => {
    saveAiExtractSettingsFromModal();
    closeModal("modal-sp-ai-extract");
    showToast("已保存 AI 自动提取参数偏好");
  });
  $("btn-sp-ai-run-now")?.addEventListener("click", () => {
    saveAiExtractSettingsFromModal();
    closeModal("modal-sp-ai-extract");
    runAiExtractOnFocusedCell();
  });

  $("btn-ds-sample-ortho")?.addEventListener("click", () => {
    orthogonalizeSelectedDatasetSample();
  });
  $("btn-ds-merge-selected")?.addEventListener("click", () => {
    submitMergeSelectedSamples();
  });
  $("btn-ds-break-discard")?.addEventListener("click", () => {
    submitBreakSelectedSamples({ keepCutter: false });
  });
  $("btn-ds-break-keep")?.addEventListener("click", () => {
    submitBreakSelectedSamples({ keepCutter: true });
  });
  $("btn-ds-sample-delete-selected")?.addEventListener("click", () => {
    deleteSelectedDatasetSample();
  });

  $("inp-sample-road-width")?.addEventListener("input", (e) => {
    const val = Number(e.target.value);
    if (Number.isFinite(val) && val >= 0.3 && val <= 300) {
      state.dsRoadWidthM = val;
      syncPolygonDraftHudButtons();
      syncEarthVectorScene();
    }
  });
  $("inp-sample-wand-tol")?.addEventListener("input", (e) => {
    const val = Number(e.target.value);
    if (Number.isFinite(val) && val >= 1 && val <= 120) {
      state.dsMagicWandTolerance = Math.round(val);
    }
  });

  $("btn-sample-draw-cancel")?.addEventListener("click", () => {
    if (state.dsSampleDraftCoords.length > 0) {
      state.dsSampleDraftCoords = [];
      state.dsSampleDraftHover = null;
      syncPolygonDraftHudButtons();
      syncEarthVectorScene();
    } else if (state.dsSampleTool === "none" && getOrderedSelectedSampleIds().length > 1) {
      setSelectedSampleIds([]);
      renderDatasetInspectorSamplesPane();
      syncEarthVectorScene();
    } else if (state.dsSampleTool === "none" && state.dsFocusedGridCellId) {
      unfocusDatasetGridCell();
    } else {
      setDatasetSampleTool("none");
    }
  });
  $("btn-sample-draw-undo")?.addEventListener("click", () => {
    if (state.dsSampleDraftCoords.length > 0) {
      state.dsSampleDraftCoords.pop();
      syncPolygonDraftHudButtons();
      syncEarthVectorScene();
    }
  });
  $("btn-sample-draw-finish")?.addEventListener("click", () => {
    finishActivePolygonDraft();
  });

  document.addEventListener(
    "keydown",
    (e) => {
      const spCard = $("sample-project-inspector-card");
      if (
        state.workspaceCardMode !== "sample-project" ||
        !state.activeSampleProject ||
        !state.activeMosaicDatasetCode ||
        !spCard ||
        spCard.classList.contains("hidden")
      ) {
        return;
      }
      if (e.target && ["INPUT", "TEXTAREA", "SELECT"].includes(e.target.tagName)) return;
      // 若有任何模态框打开则不拦截全局标绘快捷键
      if (document.querySelector(".overlay:not(.hidden)")) return;

      const inSamplesPane = state.spInspectorTab === "work" || state.dsSampleTool !== "none";
      if (!inSamplesPane) return;

      const taskType = getActiveSampleTaskType();
      const isSpaceKey = e.code === "Space" || e.key === " ";
      const isFinishKey = e.key === "Enter" || isSpaceKey;

      // 回车 (Enter) 或 空格 (Space) 均可结束当前标绘草稿或退出当前顶点编辑
      if (isFinishKey && !e.ctrlKey && !e.metaKey && !e.altKey) {
        const tool = state.dsSampleTool;
        const draftLen = state.dsSampleDraftCoords.length;
        const canFinishDraft =
          ((tool === "polygon" || tool === "erase") && draftLen >= 3) ||
          ((tool === "road-line" || tool === "split") && draftLen >= 2);
        if (canFinishDraft) {
          e.preventDefault();
          e.stopPropagation();
          finishActivePolygonDraft();
          return;
        }
        if (tool === "modify") {
          e.preventDefault();
          e.stopPropagation();
          setDatasetSampleTool("none");
          return;
        }
        // 在任何标绘工具激活期间拦截空格默认行为（防止页面滚动或误点焦点按钮）
        if (isSpaceKey && tool !== "none") {
          e.preventDefault();
          return;
        }
      }

      // 变化检测浏览模式下按 Space 键原位闪现切换前期 T1 / 后期 T2 影像
      if (isSpaceKey && taskType === "change_detection" && state.dsSampleTool === "none") {
        e.preventDefault();
        state.cdBlinkShowT1Only = !state.cdBlinkShowT1Only;
        applyActiveRasterLayers();
        syncOverlaySwipeState();
        syncSampleToolbarForActiveTask();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        performDatasetSampleUndo();
        return;
      }

      if (e.key === "Escape") {
        if (state.dsMagicWandPreviewGeom) {
          e.preventDefault();
          state.dsMagicWandCancelSeq = (state.dsMagicWandCancelSeq || 0) + 1;
          state.dsMagicWandPreviewGeom = null;
          if ($("sample-draw-hud-text") && state.dsSampleTool === "magic-wand") {
            $("sample-draw-hud-text").textContent =
              "已取消本次魔术棒预览 · 单击提取相邻同色像素，或按住左键左右拖拽实时预览容差";
          }
          syncEarthVectorScene();
        } else if (state.dsSampleDraftCoords.length > 0) {
          e.preventDefault();
          state.dsSampleDraftCoords = [];
          state.dsSampleDraftHover = null;
          syncPolygonDraftHudButtons();
          syncEarthVectorScene();
        } else if (state.dsSampleTool !== "none") {
          e.preventDefault();
          setDatasetSampleTool("none");
        } else if (getOrderedSelectedSampleIds().length > 0) {
          e.preventDefault();
          setSelectedSampleIds([]);
          renderDatasetInspectorSamplesPane();
          syncEarthVectorScene();
        } else if (state.dsFocusedGridCellId && taskType !== "classification") {
          e.preventDefault();
          unfocusDatasetGridCell();
        }
        return;
      }

    if (e.key === "Backspace" && state.dsSampleDraftCoords.length > 0) {
      e.preventDefault();
      state.dsSampleDraftCoords.pop();
      syncPolygonDraftHudButtons();
      syncEarthVectorScene();
      return;
    }

    if (
      (e.key === "Delete" || e.key === "Backspace") &&
      state.dsSampleDraftCoords.length === 0 &&
      state.dsSelectedSampleId &&
      canEditFocusedCellSamples()
    ) {
      e.preventDefault();
      deleteSelectedDatasetSample();
      return;
    }

    if (!canEditFocusedCellSamples()) return;
    if (e.ctrlKey || e.metaKey || e.altKey) return;

    const k = e.key.toLowerCase();
    let shortcutMap;
    if (taskType === "detection") {
      shortcutMap = {
        "1": "none",
        x: "box-select",
        "2": "obb-rect",
        "3": "rect",
        "6": "modify",
        c: "clone",
      };
    } else if (taskType === "classification") {
      shortcutMap = {
        "1": "none",
        "2": "cls-paint",
        "3": "cls-box",
        "4": "cls-erase",
      };
    } else if (taskType === "change_detection") {
      shortcutMap = {
        "1": "none",
        x: "box-select",
        "2": "polygon",
        "3": "rot-rect",
        "5": "lasso",
        w: "magic-wand",
        "6": "modify",
        "7": "split",
        s: "split",
        "8": "erase",
        e: "erase",
        c: "clone",
      };
    } else {
      shortcutMap = {
        "1": "none",
        x: "box-select",
        "2": "polygon",
        "3": "rot-rect",
        "4": "road-line",
        "5": "lasso",
        w: "magic-wand",
        "6": "modify",
        "7": "split",
        s: "split",
        "8": "erase",
        e: "erase",
        c: "clone",
      };
    }

    if (Object.prototype.hasOwnProperty.call(shortcutMap, k)) {
      e.preventDefault();
      const target = shortcutMap[k];
      setDatasetSampleTool(state.dsSampleTool === target && target !== "none" ? "none" : target);
      return;
    }
    if (k === "d" && taskType === "detection") {
      e.preventDefault();
      toggleSelectedSampleDifficult();
      return;
    }
    if (
      k === "g" &&
      (taskType === "segmentation" || taskType === "change_detection") &&
      getOrderedSelectedSampleIds().length >= 2
    ) {
      e.preventDefault();
      submitMergeSelectedSamples();
      return;
    }
    if (
      k === "b" &&
      (taskType === "segmentation" || taskType === "change_detection") &&
      getOrderedSelectedSampleIds().length >= 2
    ) {
      e.preventDefault();
      submitBreakSelectedSamples({ keepCutter: Boolean(e.shiftKey) });
      return;
    }
    if (k === "a") {
      e.preventDefault();
      if (e.shiftKey) {
        openAiExtractSettingsModal();
      } else {
        runAiExtractOnFocusedCell();
      }
      return;
    }
    if (k === "q" && (taskType === "segmentation" || taskType === "change_detection")) {
      e.preventDefault();
      orthogonalizeSelectedDatasetSample();
      return;
    }
    if (k === "v" && (taskType === "segmentation" || taskType === "change_detection")) {
      e.preventDefault();
      state.dsAvoidOverlap = !state.dsAvoidOverlap;
      renderDatasetInspectorSamplesPane();
      showToast(
        state.dsAvoidOverlap
          ? "已开启防重叠单向避让（新绘多边形越界自动裁齐共边）"
          : "已切换为重叠自动分割（绘制或编辑重叠多边形结束时自动分割各个图斑）"
      );
      return;
    }
      if (k === "m") {
        e.preventDefault();
        if (taskType === "classification") {
          state.dsClsMultiLabel = !state.dsClsMultiLabel;
          renderDatasetInspectorSamplesPane();
          showToast(
            state.dsClsMultiLabel
              ? "已开启场景分类多标签叠加模式"
              : "已切换为场景分类单标签替换模式"
          );
        } else {
          state.dsSnapEnabled = !state.dsSnapEnabled;
          state.dsSnapHit = null;
          renderDatasetInspectorSamplesPane();
          syncEarthVectorScene();
          showToast(state.dsSnapEnabled ? "已开启顶点与边线自动磁吸" : "已关闭自动磁吸");
        }
      }
    },
    true
  );

  // 全局 1~254 样本分类库与自定义类别 / Nerd Fonts 图标配置入口
  $("btn-ds-class-add-toggle")?.addEventListener("click", () => {
    openSampleLabelClassesModal({ targetMode: "active-project" });
  });
  $("btn-sp-pick-classes")?.addEventListener("click", () => {
    openSampleLabelClassesModal({ targetMode: "sp-modal" });
  });
  $("btn-sp-global-label-catalog")?.addEventListener("click", () => {
    openSampleLabelClassesModal({ targetMode: "global-catalog" });
  });
  $("btn-menu-label-catalog")?.addEventListener("click", () => {
    setUserMenuOpen(false);
    openSampleLabelClassesModal({ targetMode: "global-catalog" });
  });
  bindSampleLabelCatalogModalEvents();

  // 样本 GeoJSON 导入 / 导出 / 四类原生标准深度学习训练包下载
  $("btn-ds-sample-import")?.addEventListener("click", () => {
    $("inp-ds-sample-import")?.click();
  });
  $("inp-ds-sample-import")?.addEventListener("change", async (e) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file || !state.activeMosaicDatasetCode) return;
    try {
      const text = await file.text();
      const parsed = JSON.parse(text);
      const resp = await fetch(
        withSampleProjectQuery(
          `/api/v1/model/datasets/${encodeURIComponent(state.activeMosaicDatasetCode)}/samples`
        ),
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            class_id: state.dsActiveClassId,
            sample_split: state.dsActiveSplit || "train",
            feature_collection: parsed,
          }),
        }
      );
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        showToast(data.error || "导入 GeoJSON 样本失败");
        return;
      }
      showToast(`成功导入 ${data.addedCount || 0} 条标注样本`);
      await loadActiveDatasetSamplesAndAssets(state.activeMosaicDatasetCode);
      refreshActiveDatasetLogsQuiet();
    } catch (err) {
      showToast(`导入 GeoJSON 解析失败: ${err.message || err}`);
    }
  });

  $("btn-ds-sample-export")?.addEventListener("click", async () => {
    const code = state.activeMosaicDatasetCode;
    if (!code) return;
    try {
      const resp = await fetch(
        withSampleProjectQuery(
          `/api/v1/model/datasets/${encodeURIComponent(code)}/samples?export=true`
        )
      );
      const data = await resp.json();
      if (!resp.ok || !data.featureCollection) {
        showToast(data.error || "导出样本失败");
        return;
      }
      const blob = new Blob([JSON.stringify(data.featureCollection, null, 2)], {
        type: "application/geo+json",
      });
      const dlPrefix = state.activeSampleProject?.code || code;
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = `${dlPrefix}_samples.geojson`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 2000);
    } catch (err) {
      showToast(`导出样本异常: ${err}`);
    }
  });

  $("btn-ds-export-patches")?.addEventListener("click", () => {
    openExportSamplePatchesModal();
  });

  $("modal-export-sample-patches")?.addEventListener("click", (e) => {
    if (e.target === $("modal-export-sample-patches")) {
      closeModal("modal-export-sample-patches");
    }
  });

  $("sel-ds-export-patch-size")?.addEventListener("change", () => {
    const ps = Number($("sel-ds-export-patch-size")?.value) || 512;
    const ovSel = $("sel-ds-export-overlap");
    if (ovSel && Number(ovSel.value) > Math.floor(ps / 2)) {
      ovSel.value = String(Math.floor(ps / 2));
    }
    updateExportPatchesEstimateHint();
  });

  $("sel-ds-export-overlap")?.addEventListener("change", () => {
    updateExportPatchesEstimateHint();
  });

  $("btn-ds-export-confirm")?.addEventListener("click", () => {
    const code = state.activeMosaicDatasetCode;
    const proj = state.activeSampleProject;
    if (!code && !proj) return;
    const decloudOn = $("chk-ds-export-decloud")
      ? Boolean($("chk-ds-export-decloud").checked)
      : $("chk-layer-decloud")
        ? $("chk-layer-decloud").checked
        : true;
    const patchSize = Number($("sel-ds-export-patch-size")?.value) || 512;
    const overlap = Math.min(
      Math.floor(patchSize / 2),
      Number($("sel-ds-export-overlap")?.value) || 0
    );
    const skipEmpty = Boolean($("chk-ds-export-skip-empty")?.checked);
    const includeBoundary = $("chk-ds-export-boundary")
      ? Boolean($("chk-ds-export-boundary").checked)
      : true;
    const remapContiguous = $("sel-ds-export-remap-mode")?.value === "contiguous";
    const qs = new URLSearchParams({
      patch_size: String(patchSize),
      overlap: String(overlap),
      skip_empty: skipEmpty ? "true" : "false",
      decloud: decloudOn ? "true" : "false",
      include_boundary: includeBoundary ? "true" : "false",
      remap_contiguous: remapContiguous ? "true" : "false",
    });
    const url = proj
      ? `/api/v1/model/sample-projects/${encodeURIComponent(proj.code)}/export.zip?${qs.toString()}`
      : `/api/v1/model/datasets/${encodeURIComponent(code)}/samples/export-patches.zip?${qs.toString()}`;
    const taskSlug = proj ? proj.task_type : "patches";
    const prefix = proj ? proj.code : code;
    const a = document.createElement("a");
    a.href = url;
    a.download = `${prefix}_${taskSlug}_${patchSize}x${patchSize}_ov${overlap}.zip`;
    a.click();
    closeModal("modal-export-sample-patches");
  });

  // 作业人员管理、批量添加责任格对话框与分配责任格对话框事件
  $("btn-sp-add-member")?.addEventListener("click", () => {
    const proj = state.activeSampleProject;
    if (!proj) return;
    const excluded = [
      proj.created_by || state.spMembersOwner,
      ...(state.spMembers || []).map((m) => m.username),
    ].filter(Boolean);
    openSharedUserPicker({
      title: "添加样本工程作业人员",
      excludeUsernames: excluded,
      showPermissionSelect: true,
      permMode: "sample-project",
      defaultPermission: "100",
      multiSelect: true,
      confirmLabel: "确认添加",
      onConfirm: async ({ usernames, permission }) => {
        await upsertActiveSampleProjectMembers(usernames, permission);
      },
    });
  });

  $("btn-sp-grid-batch-add")?.addEventListener("click", () => {
    openBatchAddGridModal();
  });
  $("modal-sp-batch-add-grid")?.addEventListener("click", (e) => {
    if (e.target === $("modal-sp-batch-add-grid")) {
      closeModal("modal-sp-batch-add-grid");
    }
  });

  $("btn-sp-grid-assign")?.addEventListener("click", () => {
    openAssignGridModal();
  });
  $("modal-sp-assign-grid")?.addEventListener("click", (e) => {
    if (e.target === $("modal-sp-assign-grid")) {
      closeModal("modal-sp-assign-grid");
    }
  });
  $("btn-sp-assign-select-all")?.addEventListener("click", () => {
    document.querySelectorAll("#sp-assign-users-list .chk-sp-assign-user").forEach((chk) => {
      chk.checked = true;
      chk.closest(".sp-assign-user-row")?.classList.add("is-checked");
    });
    updateAssignGridPreviewHint();
  });
  $("btn-sp-assign-select-none")?.addEventListener("click", () => {
    document.querySelectorAll("#sp-assign-users-list .chk-sp-assign-user").forEach((chk) => {
      chk.checked = false;
      chk.closest(".sp-assign-user-row")?.classList.remove("is-checked");
    });
    updateAssignGridPreviewHint();
  });
  $("btn-sp-assign-goto-members")?.addEventListener("click", () => {
    closeModal("modal-sp-assign-grid");
    switchSampleProjectInspectorTab("members");
  });
  $("btn-sp-assign-confirm")?.addEventListener("click", () => {
    handleConfirmAssignUnassignedGrid();
  });

  $("sel-sp-pick-grid-size")?.addEventListener("change", (e) => {
    state.spPickGridSize = e.target.value || "fixed:4096";
    renderDatasetGridPanel();
    if (state.dsSampleTool === "pick-grid") {
      const hudText = $("sample-draw-hud-text");
      const pickStrat = readPickGridStrategyPayload();
      if (hudText) {
        hudText.textContent =
          pickStrat.grid_mode === "quadtree"
            ? "连续左键点击激活多处四叉树责任格（不自动缩放 · 右键拖动平移 · Esc 退出）"
            : `连续左键点击添加 ${pickStrat.block_px}×${pickStrat.block_px}px 责任格（不自动缩放 · 右键拖动平移 · Esc 退出）`;
      }
    }
  });

  $("sel-ds-grid-strategy")?.addEventListener("change", (e) => {
    const isQuad = e.target.value === "quadtree";
    $("wrap-ds-grid-target-objs")?.classList.toggle("hidden", !isQuad);
  });

  document.querySelectorAll("[data-grid-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.dsGridFilter = btn.dataset.gridFilter || "all";
      renderDatasetGridPanel();
    });
  });
  document.querySelectorAll("[data-grid-view]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const nextView = btn.dataset.gridView === "grid" ? "grid" : "list";
      if (state.dsGridViewMode === nextView) return;
      state.dsGridViewMode = nextView;
      renderDatasetGridPanel();
    });
  });

  $("btn-ds-grid-dispatch-submit")?.addEventListener("click", async () => {
    const code = state.activeMosaicDatasetCode;
    if (!code) return;
    const rawVal = $("sel-ds-grid-count")?.value || "16";
    const isAll = rawVal === "all";
    const count = isAll ? 300 : Number(rawVal) || 16;
    const strategyPayload = readSelectedGridStrategyPayload();
    const btn = $("btn-ds-grid-dispatch-submit");
    if (btn) btn.disabled = true;
    try {
      const resp = await fetch(
        withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/grid/activate`),
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            mode: isAll ? "all" : "sample",
            count,
            assignees: [],
            auto_split: true,
            ...strategyPayload,
          }),
        }
      );
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        showToast(data.error || "批量添加责任格失败");
        return;
      }
      closeModal("modal-sp-batch-add-grid");
      showToast(
        `已批量添加 ${data.activatedCount || 0} 个未分配责任格，可点击「分配责任格」按人员平均分配`
      );
      await loadActiveDatasetSamplesAndAssets(code);
      refreshActiveDatasetLogsQuiet();
    } catch (err) {
      showToast(`批量添加责任格异常: ${err}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  });

  $("btn-ds-grid-clear")?.addEventListener("click", async () => {
    const code = state.activeMosaicDatasetCode;
    if (!code) return;
    const btn = $("btn-ds-grid-clear");
    if (btn) btn.disabled = true;
    try {
      const resp = await fetch(
        withSampleProjectQuery(
          `/api/v1/model/datasets/${encodeURIComponent(code)}/grid/cells?clear_all=true`
        ),
        { method: "DELETE" }
      );
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        showToast(data.error || "清空网格失败");
        return;
      }
      state.dsFocusedGridCellId = null;
      closeModal("modal-sp-batch-add-grid");
      showToast(`已清空 ${data.removedCount || 0} 个未锁定责任格`);
      await loadActiveDatasetSamplesAndAssets(code);
      refreshActiveDatasetLogsQuiet();
    } catch (err) {
      showToast(`清空网格异常: ${err}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  });

  // 解译成果上传表单
  $("btn-ds-asset-upload-toggle")?.addEventListener("click", () => {
    $("ds-asset-upload-panel")?.classList.toggle("hidden");
  });
  $("btn-ds-asset-upload-cancel")?.addEventListener("click", () => {
    $("ds-asset-upload-panel")?.classList.add("hidden");
  });
  $("btn-ds-asset-upload-submit")?.addEventListener("click", async () => {
    const code = state.activeMosaicDatasetCode;
    const file = $("inp-ds-asset-file")?.files?.[0];
    if (!code) return;
    if (!file) {
      showToast("请先选择要上传的解译成果文件");
      return;
    }
    const titleRaw = ($("inp-ds-asset-title")?.value || "").trim();
    const title = titleRaw || file.name.replace(/\.[^.]+$/, "");
    const modelName = ($("inp-ds-asset-model")?.value || "").trim() || null;
    const dataFormat = ($("sel-ds-asset-format")?.value || "").trim() || null;
    const submitBtn = $("btn-ds-asset-upload-submit");
    if (submitBtn) submitBtn.disabled = true;
    try {
      const b64 = await readFileAsBase64Data(file);
      const resp = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}/assets`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          title,
          model_name: modelName,
          data_format: dataFormat,
          file_name: file.name,
          mime_type: file.type || undefined,
          data_base64: b64,
        }),
      });
      const saved = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        showToast(saved.error || "上传解译成果失败");
        return;
      }
      if ($("inp-ds-asset-title")) $("inp-ds-asset-title").value = "";
      if ($("inp-ds-asset-file")) $("inp-ds-asset-file").value = "";
      $("ds-asset-upload-panel")?.classList.add("hidden");
      showToast(`已挂载解译成果「${saved.title || title}」`);
      await loadActiveDatasetSamplesAndAssets(code);
      if (saved.asset_id) {
        await toggleDatasetAssetOverlay(saved.asset_id, { forceOn: true, silent: true });
      }
      refreshActiveDatasetLogsQuiet();
    } catch (err) {
      showToast(`上传解译成果异常: ${err}`);
    } finally {
      if (submitBtn) submitBtn.disabled = false;
    }
  });

  // 地图选中解译图斑快捷采纳为样本
  $("btn-infer-pick-close")?.addEventListener("click", hideInferPickBanner);
  $("btn-infer-pick-promote")?.addEventListener("click", async () => {
    const pick = state.dsPickedInferFeature;
    const code = state.activeMosaicDatasetCode;
    if (!pick || !code) return;
    const btn = $("btn-infer-pick-promote");
    if (btn) btn.disabled = true;
    try {
      const resp = await fetch(
        withSampleProjectQuery(
          `/api/v1/model/datasets/${encodeURIComponent(code)}/assets/${encodeURIComponent(
            pick.assetId
          )}/promote-to-samples`
        ),
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            feature_indices: [pick.featureIndex],
            sample_split: state.dsActiveSplit || "train",
          }),
        }
      );
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        showToast(data.error || "采纳为样本失败");
        return;
      }
      hideInferPickBanner();
      showToast("已将该解译图斑采纳转入样本库");
      await loadActiveDatasetSamplesAndAssets(code);
      refreshActiveDatasetLogsQuiet();
    } catch (err) {
      showToast(`采纳样本异常: ${err}`);
    } finally {
      if (btn) btn.disabled = false;
    }
  });
}

// ---------------- 全局 1~254 样本分类库与自托管 Nerd Fonts 图标选配 ----------------

const NERD_FONT_PRESET_ICONS = [
  { cp: 0xf07ea, label: "水田/稻谷 (md-rice)" },
  { cp: 0xf0073, label: "旱地/麦穗 (md-barley)" },
  { cp: 0xf002d, label: "设施大棚 (md-greenhouse)" },
  { cp: 0xf0e66, label: "果园/幼苗 (md-sprout)" },
  { cp: 0xf0405, label: "乔木松林 (md-pine_tree)" },
  { cp: 0xf032a, label: "灌木阔叶 (md-leaf)" },
  { cp: 0xf1510, label: "天然草地 (md-grass)" },
  { cp: 0xf024a, label: "城市绿地/花卉 (md-flower)" },
  { cp: 0xf07b8, label: "玉米作物 (md-corn)" },
  { cp: 0xf0892, label: "农机作业 (md-tractor)" },
  { cp: 0xf078d, label: "河流渠系 (md-waves)" },
  { cp: 0xf058c, label: "湖泊水库 (md-water)" },
  { cp: 0xf023a, label: "坑塘养殖 (md-fish)" },
  { cp: 0xf04e3, label: "滩涂湿地 (md-swim)" },
  { cp: 0xf0031, label: "港口锚地 (md-anchor)" },
  { cp: 0xf0213, label: "客货运轮渡 (md-ferry)" },
  { cp: 0xf0ec8, label: "帆船游艇 (md-sail_boat)" },
  { cp: 0x0f015, label: "居民住宅 (fa-house)" },
  { cp: 0xf0991, label: "商业办公楼 (md-office_building)" },
  { cp: 0xf0146, label: "城镇密集街区 (md-city)" },
  { cp: 0xf0f81, label: "仓储物流棚 (md-warehouse)" },
  { cp: 0xf0ff9, label: "体育场馆 (md-stadium)" },
  { cp: 0xf0474, label: "学校教育园区 (md-school)" },
  { cp: 0xf02e1, label: "医院医疗建筑 (md-hospital)" },
  { cp: 0x0ee17, label: "商超市场 (fa-store)" },
  { cp: 0xf020f, label: "工矿厂房 (md-factory)" },
  { cp: 0xf0d9b, label: "光伏阵列 (md-solar_panel)" },
  { cp: 0xf0da5, label: "风力发电机 (md-wind_turbine)" },
  { cp: 0xf03c7, label: "油气储罐 (md-oil)" },
  { cp: 0xf0d3e, label: "变电站/输电铁塔 (md-transmission_tower)" },
  { cp: 0xf0dda, label: "露天矿采场 (md-mine)" },
  { cp: 0xf0298, label: "加油加气站 (md-gas_station)" },
  { cp: 0xf0241, label: "电力能源设施 (md-flash)" },
  { cp: 0xf05f7, label: "高速与主干道 (md-highway)" },
  { cp: 0x0f018, label: "街巷与乡村路 (fa-road)" },
  { cp: 0xf052c, label: "铁路轨道 (md-train)" },
  { cp: 0xf0618, label: "跨江大桥/立交 (md-bridge)" },
  { cp: 0xf084b, label: "机场跑道停机坪 (md-airport)" },
  { cp: 0xf03e3, label: "露天停车场 (md-parking)" },
  { cp: 0x0f21a, label: "船舶舰艇 (fa-ship)" },
  { cp: 0xf001d, label: "固定翼飞机 (md-airplane)" },
  { cp: 0xf0ac2, label: "直升机 (md-helicopter)" },
  { cp: 0xf010b, label: "小型车辆 (md-car)" },
  { cp: 0xf0c67, label: "重型货车工程车 (md-dump_truck)" },
  { cp: 0xf0888, label: "港口龙门吊 (md-pier_crane)" },
  { cp: 0xf00e7, label: "公交大巴 (md-bus)" },
  { cp: 0x0ef08, label: "裸土与山体岩石 (fa-mountain)" },
  { cp: 0xf02f5, label: "积雪与冰川 (md-image_filter_hdr)" },
  { cp: 0xf1025, label: "新增建设/挖掘机 (md-excavator)" },
  { cp: 0xf0026, label: "拆除与告警变化 (md-alert)" },
  { cp: 0xf01a6, label: "动土推填施工区 (md-cube)" },
  { cp: 0xf0560, label: "通用矢量图斑 (md-vector_polygon)" },
  { cp: 0xf04fe, label: "重点监测目标 (md-target)" },
  { cp: 0x0f02b, label: "自定义分类标签 (fa-tag)" },
  { cp: 0xf0328, label: "专题叠加要素 (md-layers)" },
  { cp: 0xf02c1, label: "网格分区要素 (md-grid)" },
];

const DEFAULT_NERD_ICON = String.fromCodePoint(0xf0560);

const LEGACY_KEY_NERD_ICON_MAP = {
  paddy_field: 0xf07ea,
  dry_farmland: 0xf0073,
  farmland: 0xf0073,
  greenhouse: 0xf002d,
  orchard: 0xf0e66,
  orchard_tea: 0xf0e66,
  forest: 0xf0405,
  arbor_forest: 0xf0405,
  shrub_wood: 0xf032a,
  grassland: 0xf1510,
  urban_green: 0xf024a,
  water: 0xf078d,
  river_canal: 0xf078d,
  lake_reservoir: 0xf058c,
  aquaculture_pond: 0xf023a,
  water_port: 0xf0031,
  port_harbor: 0xf0031,
  building: 0x0f015,
  residential: 0x0f015,
  residential_bldg: 0x0f015,
  commercial_office: 0xf0991,
  urban_dense_block: 0xf0146,
  warehouse_shed: 0xf0f81,
  industrial: 0xf020f,
  industrial_plant: 0xf020f,
  solar_pv: 0xf0d9b,
  wind_turbine: 0xf0da5,
  facility: 0xf03c7,
  storage_tank: 0xf03c7,
  road: 0xf05f7,
  highway_arterial: 0xf05f7,
  rural_street: 0x0f018,
  ship: 0x0f21a,
  ship_vessel: 0x0f21a,
  aircraft: 0xf001d,
  airplane_target: 0xf001d,
  vehicle: 0xf010b,
  small_vehicle: 0xf010b,
  new_construction: 0xf1025,
  demolition: 0xf0026,
  demolition_change: 0xf0026,
  earthwork: 0xf01a6,
  earthwork_fill: 0xf01a6,
};

function parseNerdFontIconInput(raw) {
  const s = String(raw || "").trim();
  if (!s) return "";
  const hexMatch = s.match(/^(?:u\+|0x|\\u\{)?([0-9a-fA-F]{4,6})\}?$/);
  if (hexMatch) {
    const cp = parseInt(hexMatch[1], 16);
    if (Number.isFinite(cp) && cp >= 0x20 && cp <= 0x10ffff) {
      return String.fromCodePoint(cp);
    }
  }
  const chars = Array.from(s);
  return chars[0] || "";
}

function resolveClassNerdIcon(cls) {
  if (!cls) return DEFAULT_NERD_ICON;
  const direct = parseNerdFontIconInput(cls.icon);
  if (direct) return direct;
  const catalog = Array.isArray(state.globalLabelCatalog) ? state.globalLabelCatalog : [];
  const byId = catalog.find((it) => Number(it.class_id) === Number(cls.id));
  if (byId && byId.icon) {
    const parsed = parseNerdFontIconInput(byId.icon);
    if (parsed) return parsed;
  }
  const keyLower = String(cls.key || "").trim().toLowerCase();
  if (keyLower && Object.prototype.hasOwnProperty.call(LEGACY_KEY_NERD_ICON_MAP, keyLower)) {
    return String.fromCodePoint(LEGACY_KEY_NERD_ICON_MAP[keyLower]);
  }
  const byKey = catalog.find((it) => String(it.class_key || "").toLowerCase() === keyLower);
  if (byKey && byKey.icon) {
    const parsed = parseNerdFontIconInput(byKey.icon);
    if (parsed) return parsed;
  }
  return DEFAULT_NERD_ICON;
}

async function ensureGlobalLabelCatalogLoaded(force = false) {
  if (
    !force &&
    Array.isArray(state.globalLabelCatalog) &&
    state.globalLabelCatalog.length > 0
  ) {
    return state.globalLabelCatalog;
  }
  try {
    const resp = await fetch("/api/v1/model/label-catalog");
    const data = await resp.json().catch(() => ({}));
    if (resp.ok && Array.isArray(data.items)) {
      state.globalLabelCatalog = data.items;
      state.globalLabelCanEditAll = Boolean(data.canEditAll);
      state.globalLabelCanEditCustom = Boolean(data.canEditCustom);
      return state.globalLabelCatalog;
    }
  } catch (_) {
    // ignore offline fallback
  }
  return state.globalLabelCatalog || [];
}

function catalogItemToLabelClass(item) {
  return {
    id: Number(item.class_id),
    key: item.class_key,
    name: item.name,
    color: item.color || "#2ecc71",
    icon: parseNerdFontIconInput(item.icon) || DEFAULT_NERD_ICON,
    category_group: item.category_group || "custom",
  };
}

function getRecommendedClassesForTaskClient(taskType) {
  const norm = normalizeSampleTaskTypeClient(taskType);
  const preferredIdsByTask = {
    segmentation: [51, 12, 91, 31],
    detection: [101, 105, 102, 74],
    change_detection: [151, 152, 153],
    classification: [51, 71, 12, 21, 38],
  };
  const targetIds = preferredIdsByTask[norm] || preferredIdsByTask.segmentation;
  const catalog = Array.isArray(state.globalLabelCatalog) ? state.globalLabelCatalog : [];
  if (catalog.length > 0) {
    const picked = targetIds
      .map((cid) => catalog.find((it) => Number(it.class_id) === cid))
      .filter(Boolean)
      .map(catalogItemToLabelClass);
    if (picked.length > 0) return picked;
  }
  const fallbackMap = {
    segmentation: [
      { id: 51, key: "residential_bldg", name: "居民住宅", color: "#3b82f6", icon: String.fromCodePoint(0x0f015), category_group: "building_facility" },
      { id: 12, key: "dry_farmland", name: "旱地耕地", color: "#22c55e", icon: String.fromCodePoint(0xf0073), category_group: "agri_forest" },
      { id: 91, key: "highway_arterial", name: "高速与主干道", color: "#f59e0b", icon: String.fromCodePoint(0xf05f7), category_group: "transport_target" },
      { id: 31, key: "river_canal", name: "河流渠系", color: "#0ea5e9", icon: String.fromCodePoint(0xf078d), category_group: "water_wetland" },
    ],
    detection: [
      { id: 101, key: "ship_vessel", name: "船舶舰艇", color: "#06b6d4", icon: String.fromCodePoint(0x0f21a), category_group: "transport_target" },
      { id: 105, key: "small_vehicle", name: "小型车辆", color: "#f59e0b", icon: String.fromCodePoint(0xf010b), category_group: "transport_target" },
      { id: 102, key: "airplane_target", name: "固定翼飞机", color: "#ef4444", icon: String.fromCodePoint(0xf001d), category_group: "transport_target" },
      { id: 74, key: "storage_tank", name: "油气储罐", color: "#d946ef", icon: String.fromCodePoint(0xf03c7), category_group: "energy_industry" },
    ],
    change_detection: [
      { id: 151, key: "new_construction", name: "新增建设图斑", color: "#ef4444", icon: String.fromCodePoint(0xf1025), category_group: "terrain_change" },
      { id: 152, key: "demolition_change", name: "拆除与复垦变化", color: "#f97316", icon: String.fromCodePoint(0xf0026), category_group: "terrain_change" },
      { id: 153, key: "earthwork_fill", name: "动土推填施工区", color: "#eab308", icon: String.fromCodePoint(0xf01a6), category_group: "terrain_change" },
    ],
    classification: [
      { id: 51, key: "residential_bldg", name: "居民住宅", color: "#3b82f6", icon: String.fromCodePoint(0x0f015), category_group: "building_facility" },
      { id: 71, key: "industrial_plant", name: "工矿厂房", color: "#8b5cf6", icon: String.fromCodePoint(0xf020f), category_group: "energy_industry" },
      { id: 12, key: "dry_farmland", name: "旱地耕地", color: "#22c55e", icon: String.fromCodePoint(0xf0073), category_group: "agri_forest" },
      { id: 21, key: "arbor_forest", name: "乔木林地", color: "#15803d", icon: String.fromCodePoint(0xf0405), category_group: "agri_forest" },
      { id: 38, key: "port_harbor", name: "港口码头", color: "#0369a1", icon: String.fromCodePoint(0xf0031), category_group: "water_wetland" },
    ],
  };
  return (fallbackMap[norm] || fallbackMap.segmentation).map((c) => ({ ...c }));
}

function renderSampleProjectModalClassesPreview() {
  const box = $("sp-modal-classes-preview");
  const st = state.spModalState;
  if (!box || !st) return;
  const list = Array.isArray(st.labelClasses) ? st.labelClasses : [];
  if (list.length === 0) {
    box.innerHTML = `<span class="muted-text" style="font-size:12px">尚未选择任何类别，请点击右上角「从全局库选择 / 自定义…」</span>`;
    return;
  }
  box.innerHTML = list
    .map((c) => {
      const ic = resolveClassNerdIcon(c);
      const col = escapeHtml(c.color || "#2ecc71");
      return `<span class="sp-modal-class-pill" title="类别编号 #${c.id} (${escapeHtml(
        c.key || ""
      )})">
        <span class="ds-class-icon-badge" style="--cls-color:${col}"><i class="nf-icon" aria-hidden="true">${escapeHtml(
          ic
        )}</i></span>
        <span>${escapeHtml(c.name)}</span>
        <span class="ds-class-id-badge" translate="no">#${c.id}</span>
      </span>`;
    })
    .join("");
}

function findNextFreeCustomClassId(draftSelected = []) {
  const used = new Set();
  for (const it of state.globalLabelCatalog || []) used.add(Number(it.class_id));
  for (const it of draftSelected || []) used.add(Number(it.id));
  for (let cid = 200; cid <= 254; cid += 1) {
    if (!used.has(cid)) return cid;
  }
  for (let cid = 1; cid <= 254; cid += 1) {
    if (!used.has(cid)) return cid;
  }
  return 200;
}

const NF_BROWSER_PAGE_SIZE = 140;

// 中文遥感/地物/通用语义词 -> Nerd Font 英文图标关键词扩展，支持直接用中文搜出全部 10,390 个图标中的对应字形
const ZH_TO_NF_KEYWORDS = [
  ["卫星", ["satellite", "orbit", "space", "dish", "antenna"]],
  ["雷达", ["radar", "antenna", "radio", "signal", "broadcast"]],
  ["地球", ["earth", "globe", "world", "planet"]],
  ["地图", ["map", "compass", "marker", "location", "pin"]],
  ["树", ["tree", "pine", "sprout", "forest"]],
  ["林", ["pine", "tree", "forest", "leaf"]],
  ["叶", ["leaf", "maple", "clover", "sprout"]],
  ["草", ["grass", "sprout", "clover", "seed"]],
  ["花", ["flower", "tulip", "rose", "blossom"]],
  ["农", ["tractor", "barley", "rice", "corn", "greenhouse", "sprout", "barn", "silo"]],
  ["田", ["rice", "barley", "grid", "sprout", "corn"]],
  ["稻", ["rice", "sprout"]],
  ["麦", ["barley", "grain"]],
  ["棚", ["greenhouse", "barn", "tent", "warehouse"]],
  ["水", ["water", "waves", "swim", "drop", "fountain", "dam"]],
  ["河", ["waves", "water", "bridge"]],
  ["海", ["waves", "sail", "ship", "anchor", "ferry", "island"]],
  ["鱼", ["fish", "shark", "dolphin"]],
  ["船", ["ship", "ferry", "sail", "boat", "anchor"]],
  ["港", ["anchor", "pier", "crane", "ferry", "ship"]],
  ["房", ["house", "home", "cabin", "cottage", "hut"]],
  ["楼", ["building", "office", "city", "apartment", "skyscraper", "domain"]],
  ["建筑", ["building", "city", "house", "home", "domain", "warehouse"]],
  ["城", ["city", "castle", "wall", "town", "building"]],
  ["厂", ["factory", "industry", "warehouse", "robot", "cog"]],
  ["仓", ["warehouse", "package", "box", "barn", "silo"]],
  ["医", ["hospital", "medical", "ambulance", "cross", "clinic"]],
  ["校", ["school", "graduation", "book", "library"]],
  ["体", ["stadium", "soccer", "basketball", "tennis", "run"]],
  ["光", ["solar", "sun", "sunny", "brightness", "flash"]],
  ["电", ["flash", "bolt", "lightning", "power", "transmission", "solar", "battery", "plug"]],
  ["风", ["wind", "turbine", "fan", "weather-windy", "tornado"]],
  ["油", ["oil", "gas", "fuel", "barrel", "tank"]],
  ["矿", ["mine", "pickaxe", "diamond", "shovel", "excavator", "dump_truck"]],
  ["塔", ["tower", "transmission", "lighthouse", "antenna", "castle"]],
  ["路", ["road", "highway", "sign", "routes", "lanes"]],
  ["桥", ["bridge", "arch"]],
  ["铁", ["train", "subway", "tram", "rail", "track"]],
  ["车", ["car", "truck", "bus", "van", "tractor", "taxi", "train", "bicycle"]],
  ["卡", ["truck", "dump_truck", "van"]],
  ["机", ["airplane", "plane", "airport", "helicopter", "drone", "robot"]],
  ["飞", ["airplane", "plane", "helicopter", "rocket", "parachute"]],
  ["停", ["parking", "garage", "car"]],
  ["吊", ["crane", "hook"]],
  ["山", ["mountain", "terrain", "image_filter_hdr", "volcano"]],
  ["雪", ["snow", "snowflake", "hail", "glacier"]],
  ["云", ["cloud", "cloudy", "fog", "weather"]],
  ["雨", ["rain", "pouring", "umbrella", "lightning"]],
  ["火", ["fire", "flame", "campfire", "fire_truck"]],
  ["警", ["alert", "warning", "bell", "shield", "siren"]],
  ["挖", ["excavator", "shovel", "pickaxe", "bulldozer"]],
  ["框", ["square", "rectangle", "polygon", "shape", "selection", "crop"]],
  ["多边", ["polygon", "vector", "shape"]],
  ["网", ["grid", "matrix", "mesh", "table"]],
  ["标", ["tag", "label", "flag", "bookmark", "target", "crosshairs"]],
];

async function ensureFullNerdGlyphCatalogLoaded() {
  if (Array.isArray(state.nerdGlyphCatalog) && state.nerdGlyphCatalog.length > 0) {
    return state.nerdGlyphCatalog;
  }
  if (state.nerdGlyphLoadingPromise) {
    return state.nerdGlyphLoadingPromise;
  }
  state.nerdGlyphLoadingPromise = (async () => {
    try {
      const resp = await fetch("/ui/fonts/nerd-glyphs.json");
      const arr = await resp.json();
      if (resp.ok && Array.isArray(arr)) {
        const nameMap = new Map();
        const normalized = arr.map(([cp, name]) => {
          const numCp = Number(cp);
          const gname = String(name || "");
          nameMap.set(numCp, gname);
          const hex = numCp.toString(16).toUpperCase().padStart(4, "0");
          const prefix = gname.includes("-") ? gname.split("-", 1)[0] : "other";
          return { cp: numCp, name: gname, nameLower: gname.toLowerCase(), hex, prefix };
        });
        state.nerdGlyphCatalog = normalized;
        state.nerdGlyphNameMap = nameMap;
        return normalized;
      }
    } catch (_) {
      // ignore offline error
    } finally {
      state.nerdGlyphLoadingPromise = null;
    }
    return [];
  })();
  return state.nerdGlyphLoadingPromise;
}

function getNerdGlyphMetaLabel(charStr) {
  const chars = Array.from(String(charStr || ""));
  if (!chars.length) return "未选";
  const cp = chars[0].codePointAt(0);
  if (!Number.isFinite(cp)) return "未选";
  const hex = `U+${cp.toString(16).toUpperCase().padStart(4, "0")}`;
  const fullName = state.nerdGlyphNameMap?.get(cp);
  if (fullName) return `${fullName} · ${hex}`;
  const preset = NERD_FONT_PRESET_ICONS.find((p) => p.cp === cp);
  if (preset) {
    const m = preset.label.match(/\(([^)]+)\)/);
    return m ? `${m[1]} · ${hex}` : hex;
  }
  return hex;
}

function filterFullNerdGlyphList() {
  const setKey = state.nfBrowserSet || "all";
  const rawKw = String(state.nfBrowserQuery || "").trim().toLowerCase();

  let sourceList;
  if (setKey === "preset" || !Array.isArray(state.nerdGlyphCatalog) || !state.nerdGlyphCatalog.length) {
    sourceList = NERD_FONT_PRESET_ICONS.map((p) => {
      const hex = p.cp.toString(16).toUpperCase().padStart(4, "0");
      return {
        cp: p.cp,
        name: p.label,
        nameLower: p.label.toLowerCase(),
        hex,
        prefix: "preset",
      };
    });
  } else {
    sourceList = state.nerdGlyphCatalog.filter((it) => {
      if (setKey === "all") return true;
      if (setKey === "md") return it.prefix === "md";
      if (setKey === "fa") return it.prefix === "fa" || it.prefix === "fae";
      if (setKey === "weather") return it.prefix === "weather";
      if (setKey === "cod") return it.prefix === "cod";
      if (setKey === "oct") return it.prefix === "oct";
      if (setKey === "dev") {
        return !["md", "fa", "fae", "weather", "cod", "oct"].includes(it.prefix);
      }
      return true;
    });
  }

  if (!rawKw) return sourceList;

  const cleanHex = rawKw.replace(/^(?:u\+|0x)/, "");
  const expandedTerms = [rawKw];
  for (const [zhKey, enList] of ZH_TO_NF_KEYWORDS) {
    if (rawKw.includes(zhKey) || zhKey.includes(rawKw)) {
      expandedTerms.push(...enList);
    }
  }

  return sourceList.filter((it) => {
    if (it.hex.toLowerCase().includes(cleanHex)) return true;
    return expandedTerms.some((term) => it.nameLower.includes(term));
  });
}

function renderLabelCatalogNerdFontPicker() {
  const gridEl = $("sp-lc-nf-grid");
  const prevEl = $("sp-lc-nf-preview");
  const inpEl = $("inp-sp-lc-icon");
  const metaEl = $("sp-lc-nf-meta");
  const barEl = $("sp-lc-nf-browser-bar");
  const toggleBtn = $("btn-sp-nf-toggle-all");
  if (!gridEl) return;

  const curChar = parseNerdFontIconInput(inpEl?.value) || DEFAULT_NERD_ICON;
  if (prevEl) {
    prevEl.textContent = curChar;
    prevEl.style.color = $("inp-sp-lc-color")?.value || "var(--accent)";
  }
  if (metaEl) {
    metaEl.textContent = getNerdGlyphMetaLabel(curChar);
  }

  const expanded = Boolean(state.nfBrowserExpanded);
  barEl?.classList.toggle("hidden", !expanded);
  gridEl.classList.toggle("is-expanded", expanded);
  if (toggleBtn) {
    const totalCount = Array.isArray(state.nerdGlyphCatalog) && state.nerdGlyphCatalog.length > 0
      ? state.nerdGlyphCatalog.length.toLocaleString()
      : "10,390";
    toggleBtn.textContent = expanded ? "收起全量库 ▴" : `更多图标 (${totalCount}) ▾`;
  }

  if (!expanded) {
    gridEl.innerHTML = NERD_FONT_PRESET_ICONS.map((item) => {
      const ch = String.fromCodePoint(item.cp);
      const hex = item.cp.toString(16).toUpperCase().padStart(4, "0");
      const active = ch === curChar;
      return `<button type="button" class="sp-nf-btn nf-icon${
        active ? " active" : ""
      }" data-nf-cp="${item.cp}" title="${escapeHtml(`${item.label} [U+${hex}]`)}">${escapeHtml(
        ch
      )}</button>`;
    }).join("");
  } else {
    document.querySelectorAll("#sp-nf-set-tabs [data-nf-set]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.nfSet === (state.nfBrowserSet || "all"));
    });

    if (!Array.isArray(state.nerdGlyphCatalog) || state.nerdGlyphCatalog.length === 0) {
      gridEl.innerHTML = `<div class="empty-hint" style="grid-column: 1 / -1; padding: 14px">正在加载 10,390 个 Nerd Fonts 字形字典…</div>`;
      ensureFullNerdGlyphCatalogLoaded().then(() => renderLabelCatalogNerdFontPicker());
      return;
    }

    const matches = filterFullNerdGlyphList();
    const totalPages = Math.max(1, Math.ceil(matches.length / NF_BROWSER_PAGE_SIZE));
    const curPage = Math.min(totalPages, Math.max(1, Number(state.nfBrowserPage) || 1));
    state.nfBrowserPage = curPage;

    if ($("sp-nf-page-info")) {
      $("sp-nf-page-info").textContent = `${curPage}/${totalPages} (${matches.length})`;
    }
    if ($("btn-sp-nf-prev")) $("btn-sp-nf-prev").disabled = curPage <= 1;
    if ($("btn-sp-nf-next")) $("btn-sp-nf-next").disabled = curPage >= totalPages;

    if (matches.length === 0) {
      gridEl.innerHTML = `<div class="empty-hint" style="grid-column: 1 / -1; padding: 14px">无匹配图标，可尝试英文词根（如 tree / ship / solar / radar）或 16 进制码位</div>`;
      return;
    }

    const startIdx = (curPage - 1) * NF_BROWSER_PAGE_SIZE;
    const slice = matches.slice(startIdx, startIdx + NF_BROWSER_PAGE_SIZE);
    gridEl.innerHTML = slice
      .map((item) => {
        const ch = String.fromCodePoint(item.cp);
        const active = ch === curChar;
        return `<button type="button" class="sp-nf-btn nf-icon${
          active ? " active" : ""
        }" data-nf-cp="${item.cp}" title="${escapeHtml(
          `${item.name} [U+${item.hex}]`
        )}">${escapeHtml(ch)}</button>`;
      })
      .join("");
  }

  gridEl.querySelectorAll("[data-nf-cp]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const cp = Number(btn.dataset.nfCp);
      const ch = String.fromCodePoint(cp);
      if (inpEl) inpEl.value = ch;
      renderLabelCatalogNerdFontPicker();
    });
  });
}

function resetLabelCatalogCustomForm(prefillItem = null) {
  const st = state.lcModalState;
  const nextId = prefillItem
    ? Number(prefillItem.id ?? prefillItem.class_id)
    : findNextFreeCustomClassId(st?.selected || []);
  if ($("inp-sp-lc-id")) $("inp-sp-lc-id").value = String(nextId);
  if ($("inp-sp-lc-name")) $("inp-sp-lc-name").value = prefillItem ? prefillItem.name || "" : "";
  if ($("inp-sp-lc-key")) {
    $("inp-sp-lc-key").value = prefillItem ? prefillItem.key || prefillItem.class_key || "" : "";
  }
  if ($("sel-sp-lc-group")) {
    $("sel-sp-lc-group").value = prefillItem?.category_group || (nextId >= 200 ? "custom" : "agri_forest");
  }
  if ($("inp-sp-lc-color")) {
    $("inp-sp-lc-color").value = prefillItem?.color || "#ec4899";
  }
  if ($("inp-sp-lc-icon")) {
    $("inp-sp-lc-icon").value = prefillItem
      ? resolveClassNerdIcon(prefillItem)
      : String.fromCodePoint(0x0f02b);
  }
  const isGlobalOnly = st?.targetMode === "global-catalog";
  if ($("modal-sample-custom-class-title")) {
    $("modal-sample-custom-class-title").textContent = prefillItem
      ? `编辑样本类别 #${nextId}`
      : isGlobalOnly
        ? "新增全局预定义样本类别"
        : "自定义样本类别";
  }
  if ($("sp-lc-custom-form-title")) {
    $("sp-lc-custom-form-title").textContent = prefillItem
      ? `修改类别 #${nextId} 的中文名称、英文标识、渲染颜色与 Nerd Font 图标`
      : isGlobalOnly
        ? "支持 1~199 标准分段与 200~254 自定义扩展号段（0 保留为背景，255 保留为忽略区）"
        : "支持 1~254 任意非连续编号，推荐自定义类别使用 200~254 扩展号段（0 保留为背景，255 保留为忽略区）";
  }
  if ($("chk-sp-lc-save-global")) {
    if (isGlobalOnly) {
      $("chk-sp-lc-save-global").checked = true;
      $("chk-sp-lc-save-global").disabled = true;
    } else {
      const canGlobal = isAdminUser() || nextId >= 200;
      $("chk-sp-lc-save-global").disabled = !state.authenticated || !canGlobal;
      $("chk-sp-lc-save-global").checked = Boolean(state.authenticated && canGlobal && nextId >= 200);
    }
  }
  if ($("btn-sp-lc-upsert-item")) {
    $("btn-sp-lc-upsert-item").textContent = isGlobalOnly
      ? "保存到全局分类库"
      : prefillItem
        ? "保存修改"
        : "加入当前工程已选";
  }
  $("sp-lc-custom-error")?.classList.add("hidden");
  renderLabelCatalogNerdFontPicker();
}

function openSampleCustomClassModal(prefillItem = null) {
  resetLabelCatalogCustomForm(prefillItem);
  openModal("modal-sample-custom-class");
  setTimeout(() => {
    $("inp-sp-lc-name")?.focus();
  }, 40);
}

function renderSampleLabelCatalogModal() {
  const st = state.lcModalState;
  if (!st) return;
  const isGlobalOnly = st.targetMode === "global-catalog";

  $("sp-lc-selected-box")?.classList.toggle("hidden", isGlobalOnly);
  $("btn-sp-lc-apply")?.classList.toggle("hidden", isGlobalOnly);

  document.querySelectorAll("#sp-lc-group-tabs [data-lc-group]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.lcGroup === st.groupFilter);
  });

  if (!isGlobalOnly) {
    const selListEl = $("sp-lc-selected-list");
    const selSumEl = $("sp-lc-selected-summary");
    if (selSumEl) {
      selSumEl.textContent = `当前已选 ${st.selected.length} 个类别（编号无需连续；点击芯片可编辑图标/配色，点 × 移除）`;
    }
    if (selListEl) {
      if (st.selected.length === 0) {
        selListEl.innerHTML = `<span class="muted-text" style="font-size:12px">请从下方全局预定义分类库点选类别，或在下方自定义新类别</span>`;
      } else {
        selListEl.innerHTML = st.selected
          .map((c) => {
            const ic = resolveClassNerdIcon(c);
            const col = escapeHtml(c.color || "#2ecc71");
            return `<span class="sp-lc-sel-chip">
              <span class="ds-class-icon-badge" style="--cls-color:${col}"><i class="nf-icon" aria-hidden="true">${escapeHtml(
                ic
              )}</i></span>
              <span>${escapeHtml(c.name)}</span>
              <span class="ds-class-id-badge" translate="no">#${c.id}</span>
              <button type="button" class="sp-lc-sel-chip-btn" data-lc-edit-sel="${c.id}" title="弹出对话框编辑此类别">✎</button>
              <button type="button" class="sp-lc-sel-chip-btn is-remove" data-lc-rm-sel="${c.id}" title="从当前工程移除">×</button>
            </span>`;
          })
          .join("");
        selListEl.querySelectorAll("[data-lc-edit-sel]").forEach((btn) => {
          btn.addEventListener("click", () => {
            const cid = Number(btn.dataset.lcEditSel);
            const found = st.selected.find((x) => Number(x.id) === cid);
            if (found) openSampleCustomClassModal(found);
          });
        });
        selListEl.querySelectorAll("[data-lc-rm-sel]").forEach((btn) => {
          btn.addEventListener("click", () => {
            const cid = Number(btn.dataset.lcRmSel);
            st.selected = st.selected.filter((x) => Number(x.id) !== cid);
            renderSampleLabelCatalogModal();
          });
        });
      }
    }
  }

  const gridEl = $("sp-lc-catalog-grid");
  if (!gridEl) return;
  const kw = (st.query || "").trim().toLowerCase();
  const selMap = new Map((st.selected || []).map((c) => [Number(c.id), c]));
  const catalog = Array.isArray(state.globalLabelCatalog) ? state.globalLabelCatalog : [];
  const filtered = catalog.filter((item) => {
    if (st.groupFilter !== "all" && item.category_group !== st.groupFilter) {
      return false;
    }
    if (!kw) return true;
    return (
      String(item.class_id).includes(kw) ||
      `#${item.class_id}`.includes(kw) ||
      String(item.name || "").toLowerCase().includes(kw) ||
      String(item.class_key || "").toLowerCase().includes(kw) ||
      String(item.description || "").toLowerCase().includes(kw)
    );
  });

  if (filtered.length === 0) {
    gridEl.innerHTML = `<div class="empty-hint" style="grid-column: 1 / -1; padding: 24px 8px">该分组下暂无匹配预定义类别，可点击右上角「+ 自定义新类别」弹出对话框创建</div>`;
    return;
  }

  gridEl.innerHTML = filtered
    .map((item) => {
      const cid = Number(item.class_id);
      const picked = !isGlobalOnly && selMap.has(cid);
      const ic = resolveClassNerdIcon(item);
      const canDelGlobal =
        isGlobalOnly &&
        state.authenticated &&
        (isAdminUser() || (!item.is_builtin && cid >= 200));
      const actionHtml = isGlobalOnly
        ? `<div class="sp-lc-card-actions">
             <span class="ds-class-id-badge" translate="no">#${cid}</span>
             ${
               canDelGlobal
                 ? `<button type="button" class="sp-lc-sel-chip-btn is-remove" data-lc-del-global="${cid}" title="从全局分类库删除 #${cid}">×</button>`
                 : ""
             }
           </div>`
        : `<div class="sp-lc-card-actions">
             <span class="ds-class-id-badge" translate="no">#${cid}</span>
             <span style="font-size:12px;color:${picked ? "var(--accent)" : "var(--muted)"}">${
               picked ? "✓" : "+"
             }</span>
           </div>`;
      return `<div class="sp-lc-card${picked ? " is-picked" : ""}" data-lc-card-id="${cid}" title="${escapeHtml(
        item.description || `${item.name} (#${cid} · ${item.class_key})`
      )}">
        <div class="sp-lc-card-main">
          <span class="sp-lc-card-icon nf-icon" style="background:${escapeHtml(
            item.color
          )}22;color:${escapeHtml(item.color)}">${escapeHtml(ic)}</span>
          <div class="sp-lc-card-copy">
            <span class="sp-lc-card-title">${escapeHtml(item.name)}</span>
            <span class="sp-lc-card-sub" translate="no">${escapeHtml(item.class_key)}</span>
          </div>
        </div>
        ${actionHtml}
      </div>`;
    })
    .join("");

  gridEl.querySelectorAll("[data-lc-card-id]").forEach((card) => {
    card.addEventListener("click", (evt) => {
      if (evt.target.closest("[data-lc-del-global]")) return;
      const cid = Number(card.dataset.lcCardId);
      const item = catalog.find((it) => Number(it.class_id) === cid);
      if (!item) return;
      if (isGlobalOnly) {
        openSampleCustomClassModal(item);
        return;
      }
      const existingIdx = st.selected.findIndex((c) => Number(c.id) === cid);
      if (existingIdx >= 0) {
        st.selected.splice(existingIdx, 1);
      } else {
        st.selected.push(catalogItemToLabelClass(item));
      }
      renderSampleLabelCatalogModal();
    });
  });

  gridEl.querySelectorAll("[data-lc-del-global]").forEach((btn) => {
    btn.addEventListener("click", async (evt) => {
      evt.stopPropagation();
      const cid = Number(btn.dataset.lcDelGlobal);
      const item = catalog.find((it) => Number(it.class_id) === cid);
      const ok = await showConfirmDialog({
        title: "删除全局预定义类别",
        targetHtml: `<strong>#${cid} ${escapeHtml(item?.name || "")}</strong>`,
        message: "从全局分类库移除后，已引用该类别的既有样本工程不受影响。",
        confirmLabel: "确认删除",
        danger: true,
      });
      if (!ok) return;
      try {
        const resp = await fetch(`/api/v1/model/label-catalog/${cid}`, { method: "DELETE" });
        const data = await resp.json().catch(() => ({}));
        if (!resp.ok) {
          showToast(data.error || "删除全局类别失败");
          return;
        }
        await ensureGlobalLabelCatalogLoaded(true);
        renderSampleLabelCatalogModal();
        showToast(`已从全局分类库移除 #${cid}`);
      } catch (err) {
        showToast(`删除异常: ${err}`);
      }
    });
  });
}

async function openSampleLabelClassesModal({ targetMode = "active-project" } = {}) {
  await ensureGlobalLabelCatalogLoaded(true);
  $("sp-lc-error")?.classList.add("hidden");

  let initialSelected = [];
  let activeTask = getActiveSampleTaskType();
  if (targetMode === "sp-modal" && state.spModalState) {
    initialSelected = (state.spModalState.labelClasses || []).map((c) => ({ ...c }));
    activeTask = state.spModalState.taskType || "segmentation";
  } else if (targetMode === "active-project") {
    initialSelected = (state.dsLabelClasses || []).map((c) => ({ ...c }));
  }

  state.lcModalState = {
    targetMode,
    taskType: activeTask,
    selected: initialSelected,
    groupFilter: "all",
    query: "",
  };

  if ($("modal-sample-label-classes-title")) {
    $("modal-sample-label-classes-title").textContent =
      targetMode === "global-catalog"
        ? "全局样本分类库（1~254 非连续标准编码 & Nerd Fonts 图标）"
        : "配置工程样本类别（从全局 1~254 分类库选择或自定义）";
  }
  if ($("inp-sp-lc-search")) $("inp-sp-lc-search").value = "";

  resetLabelCatalogCustomForm(null);
  renderSampleLabelCatalogModal();
  openModal("modal-sample-label-classes");
}

function bindSampleLabelCatalogModalEvents() {
  document.querySelectorAll("#sp-lc-group-tabs [data-lc-group]").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (!state.lcModalState) return;
      state.lcModalState.groupFilter = btn.dataset.lcGroup || "all";
      renderSampleLabelCatalogModal();
    });
  });

  $("inp-sp-lc-search")?.addEventListener("input", (e) => {
    if (!state.lcModalState) return;
    state.lcModalState.query = e.target.value || "";
    renderSampleLabelCatalogModal();
  });

  $("btn-sp-lc-open-custom")?.addEventListener("click", () => {
    openSampleCustomClassModal(null);
  });

  $("modal-sample-custom-class")?.addEventListener("click", (e) => {
    if (e.target === $("modal-sample-custom-class")) {
      closeModal("modal-sample-custom-class");
    }
  });
  $("modal-sample-label-classes")?.addEventListener("click", (e) => {
    if (e.target === $("modal-sample-label-classes")) {
      closeModal("modal-sample-label-classes");
    }
  });

  $("inp-sp-lc-id")?.addEventListener("input", () => {
    const cid = Number($("inp-sp-lc-id")?.value) || 200;
    const isGlobalOnly = state.lcModalState?.targetMode === "global-catalog";
    if (!isGlobalOnly && $("chk-sp-lc-save-global")) {
      const canGlobal = state.authenticated && (isAdminUser() || cid >= 200);
      $("chk-sp-lc-save-global").disabled = !canGlobal;
      if (!canGlobal) $("chk-sp-lc-save-global").checked = false;
    }
  });

  $("inp-sp-lc-icon")?.addEventListener("input", () => {
    renderLabelCatalogNerdFontPicker();
  });
  $("inp-sp-lc-color")?.addEventListener("input", () => {
    renderLabelCatalogNerdFontPicker();
  });

  $("btn-sp-nf-toggle-all")?.addEventListener("click", async () => {
    state.nfBrowserExpanded = !state.nfBrowserExpanded;
    if (state.nfBrowserExpanded) {
      if (!state.nfBrowserSet) state.nfBrowserSet = "all";
      if (!state.nfBrowserPage) state.nfBrowserPage = 1;
      await ensureFullNerdGlyphCatalogLoaded();
    }
    renderLabelCatalogNerdFontPicker();
    if (state.nfBrowserExpanded) {
      $("inp-sp-nf-search")?.focus();
    }
  });

  $("inp-sp-nf-search")?.addEventListener("input", (e) => {
    state.nfBrowserQuery = e.target.value || "";
    state.nfBrowserPage = 1;
    renderLabelCatalogNerdFontPicker();
  });

  document.querySelectorAll("#sp-nf-set-tabs [data-nf-set]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.nfBrowserSet = btn.dataset.nfSet || "all";
      state.nfBrowserPage = 1;
      renderLabelCatalogNerdFontPicker();
    });
  });

  $("btn-sp-nf-prev")?.addEventListener("click", () => {
    state.nfBrowserPage = Math.max(1, (Number(state.nfBrowserPage) || 1) - 1);
    renderLabelCatalogNerdFontPicker();
  });

  $("btn-sp-nf-next")?.addEventListener("click", () => {
    state.nfBrowserPage = (Number(state.nfBrowserPage) || 1) + 1;
    renderLabelCatalogNerdFontPicker();
  });

  $("btn-sp-lc-recommend")?.addEventListener("click", () => {
    if (!state.lcModalState) return;
    state.lcModalState.selected = getRecommendedClassesForTaskClient(state.lcModalState.taskType);
    renderSampleLabelCatalogModal();
  });

  $("btn-sp-lc-clear-sel")?.addEventListener("click", () => {
    if (!state.lcModalState) return;
    state.lcModalState.selected = [];
    renderSampleLabelCatalogModal();
  });

  $("btn-sp-lc-upsert-item")?.addEventListener("click", async () => {
    const st = state.lcModalState;
    if (!st) return;
    const errEl = $("sp-lc-custom-error") || $("sp-lc-error");
    errEl?.classList.add("hidden");

    const cid = Math.trunc(Number($("inp-sp-lc-id")?.value));
    const name = ($("inp-sp-lc-name")?.value || "").trim();
    const rawKey = ($("inp-sp-lc-key")?.value || "").trim();
    const group = $("sel-sp-lc-group")?.value || "custom";
    const color = $("inp-sp-lc-color")?.value || "#ec4899";
    const icon = parseNerdFontIconInput($("inp-sp-lc-icon")?.value) || DEFAULT_NERD_ICON;
    const saveGlobal =
      st.targetMode === "global-catalog" || Boolean($("chk-sp-lc-save-global")?.checked);

    if (!Number.isFinite(cid) || cid < 1 || cid > 254) {
      if (errEl) {
        errEl.textContent = "类别 ID 必须是 1 ~ 254 之间的整数（0 保留为背景，255 保留为忽略区）";
        errEl.classList.remove("hidden");
      }
      return;
    }
    if (!name) {
      if (errEl) {
        errEl.textContent = "请输入类别中文名称";
        errEl.classList.remove("hidden");
      }
      $("inp-sp-lc-name")?.focus();
      return;
    }

    let finalKey =
      rawKey
        .replace(/[^a-zA-Z0-9_-]/g, "_")
        .toLowerCase()
        .slice(0, 48) || `class_${cid}`;

    if (saveGlobal) {
      try {
        const resp = await fetch("/api/v1/model/label-catalog", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            class_id: cid,
            class_key: finalKey,
            name,
            category_group: group,
            color,
            icon,
          }),
        });
        const saved = await resp.json().catch(() => ({}));
        if (!resp.ok) {
          if (errEl) {
            errEl.textContent = saved.error || "保存到全局分类库失败";
            errEl.classList.remove("hidden");
          }
          return;
        }
        finalKey = saved.class_key || finalKey;
        await ensureGlobalLabelCatalogLoaded(true);
      } catch (err) {
        if (errEl) {
          errEl.textContent = `保存到全局分类库异常: ${err}`;
          errEl.classList.remove("hidden");
        }
        return;
      }
    }

    if (st.targetMode !== "global-catalog") {
      const clsObj = {
        id: cid,
        key: finalKey,
        name,
        color,
        icon,
        category_group: group,
      };
      const idx = st.selected.findIndex((x) => Number(x.id) === cid);
      if (idx >= 0) {
        st.selected[idx] = clsObj;
      } else {
        st.selected.push(clsObj);
      }
      showToast(`已将 #${cid}「${name}」加入已选列表`);
    } else {
      showToast(`已保存全局预定义类别 #${cid}「${name}」`);
    }

    closeModal("modal-sample-custom-class");
    renderSampleLabelCatalogModal();
  });

  $("btn-sp-lc-apply")?.addEventListener("click", async () => {
    const st = state.lcModalState;
    if (!st || st.targetMode === "global-catalog") {
      closeModal("modal-sample-label-classes");
      return;
    }
    const errEl = $("sp-lc-error");
    errEl?.classList.add("hidden");
    if (!Array.isArray(st.selected) || st.selected.length === 0) {
      if (errEl) {
        errEl.textContent = "请至少保留 1 个样本类别";
        errEl.classList.remove("hidden");
      }
      return;
    }

    if (st.targetMode === "sp-modal" && state.spModalState) {
      state.spModalState.labelClasses = st.selected.map((c) => ({ ...c }));
      state.spModalState.classesCustomized = true;
      renderSampleProjectModalClassesPreview();
      closeModal("modal-sample-label-classes");
      showToast(`已为工程选定 ${st.selected.length} 个类别`);
      return;
    }

    const code = state.activeMosaicDatasetCode;
    if (!code) {
      closeModal("modal-sample-label-classes");
      return;
    }
    const btn = $("btn-sp-lc-apply");
    if (btn) btn.disabled = true;
    try {
      const resp = await fetch(
        withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/classes`),
        {
          method: "PUT",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            classes: st.selected,
          }),
        }
      );
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        if (errEl) {
          errEl.textContent = data.error || "应用工程类别字典失败";
          errEl.classList.remove("hidden");
        }
        return;
      }
      state.dsLabelClasses = data.labelClasses || st.selected;
      if (state.activeSampleProject) {
        state.activeSampleProject.label_classes = state.dsLabelClasses;
      }
      if (!state.dsLabelClasses.some((c) => c.id === state.dsActiveClassId)) {
        const firstPos = state.dsLabelClasses.find((c) => c.id > 0) || state.dsLabelClasses[0];
        state.dsActiveClassId = firstPos ? firstPos.id : 1;
      }
      closeModal("modal-sample-label-classes");
      renderDatasetInspectorSamplesPane();
      if (state.spInspectorTab === "info") {
        renderSampleProjectInfoPane();
      }
      syncEarthVectorScene();
      refreshActiveDatasetLogsQuiet();
      showToast(`已更新工程类别体系（共 ${state.dsLabelClasses.length} 类）`);
    } catch (err) {
      if (errEl) {
        errEl.textContent = `保存异常: ${err}`;
        errEl.classList.remove("hidden");
      }
    } finally {
      if (btn) btn.disabled = false;
    }
  });
}

// ---------------- 管理员专属「系统日志」（五大模块 + 服务端分页） ----------------

const SYSLOG_MODULE_LABELS = {
  auth: "认证与账号",
  ingest: "数据入库",
  dataset: "影像数据集",
  sample: "样本工程",
  system: "系统与运维",
};

function formatSystemLogTime(isoStr) {
  if (!isoStr) return "--";
  const d = new Date(isoStr);
  if (Number.isNaN(d.getTime())) return String(isoStr);
  const pad = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(
    d.getHours()
  )}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function openSystemLogsModal() {
  if (!isAdminUser()) {
    showToast("仅系统管理员可查阅全局系统日志");
    return;
  }
  if (!state.sysLogState) {
    state.sysLogState = {
      module: "all",
      level: "",
      q: "",
      page: 1,
      pageSize: 20,
      expandedIds: new Set(),
      searchTimer: null,
    };
  } else {
    state.sysLogState.page = 1;
  }
  if ($("inp-syslog-query")) $("inp-syslog-query").value = state.sysLogState.q || "";
  if ($("sel-syslog-level")) $("sel-syslog-level").value = state.sysLogState.level || "";
  if ($("sel-syslog-page-size")) {
    $("sel-syslog-page-size").value = String(state.sysLogState.pageSize || 20);
  }
  syncSystemLogModuleTabsUi();
  openModal("modal-system-logs");
  fetchAndRenderSystemLogs();
}

function syncSystemLogModuleTabsUi(counts = null) {
  const curMod = state.sysLogState?.module || "all";
  document.querySelectorAll("#syslog-module-tabs [data-syslog-mod]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.syslogMod === curMod);
  });
  if (counts && typeof counts === "object") {
    for (const key of ["all", "auth", "ingest", "dataset", "sample", "system"]) {
      const el = $(`syslog-cnt-${key}`);
      if (el) el.textContent = String(Number(counts[key]) || 0);
    }
  }
}

async function fetchAndRenderSystemLogs() {
  const wrapEl = $("syslog-list-wrap");
  const infoEl = $("syslog-page-info");
  const ctrlEl = $("syslog-page-controls");
  if (!wrapEl) return;

  const st = state.sysLogState || {
    module: "all",
    level: "",
    q: "",
    page: 1,
    pageSize: 20,
    expandedIds: new Set(),
  };

  const qs = new URLSearchParams({
    page: String(st.page || 1),
    page_size: String(st.pageSize || 20),
  });
  if (st.module && st.module !== "all") qs.set("module", st.module);
  if (st.level) qs.set("level", st.level);
  if (st.q && st.q.trim()) qs.set("q", st.q.trim());

  try {
    const resp = await fetch(`/api/v1/admin/system-logs?${qs.toString()}`);
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      wrapEl.innerHTML = `<div class="empty-hint" style="padding:28px">${escapeHtml(
        data.error || "读取系统日志失败"
      )}</div>`;
      return;
    }

    syncSystemLogModuleTabsUi(data.module_counts || {});
    const items = Array.isArray(data.items) ? data.items : [];
    const total = Number(data.total) || 0;
    const page = Number(data.page) || 1;
    const totalPages = Math.max(1, Number(data.total_pages) || 1);
    st.page = page;

    if (infoEl) {
      const modName =
        st.module && st.module !== "all"
          ? `${SYSLOG_MODULE_LABELS[st.module] || st.module} · `
          : "";
      infoEl.textContent = `${modName}共 ${total} 条重要日志 · 第 ${page} / ${totalPages} 页`;
    }

    if (items.length === 0) {
      wrapEl.innerHTML = `<div class="empty-hint" style="padding:36px 12px">当前模块与筛选条件下暂无系统日志记录</div>`;
    } else {
      wrapEl.innerHTML = items
        .map((item) => {
          const modKey = String(item.module || "system");
          const modLabel = SYSLOG_MODULE_LABELS[modKey] || modKey;
          const lvl = String(item.level || "INFO").toUpperCase();
          const hasDetails =
            item.details &&
            typeof item.details === "object" &&
            Object.keys(item.details).length > 0;
          const isExp = st.expandedIds?.has(item.log_id);
          const targetHtml = item.target_id
            ? `<span class="syslog-target-code" translate="no">${escapeHtml(
                item.target_id
              )}</span>`
            : "";
          const detailPreHtml =
            hasDetails && isExp
              ? `<pre class="syslog-detail-pre" translate="no">${escapeHtml(
                  JSON.stringify(
                    { action: item.action, target_id: item.target_id, ...item.details },
                    null,
                    2
                  )
                )}</pre>`
              : "";
          return `<div class="syslog-row">
            <div class="syslog-row-main">
              <span class="syslog-time" translate="no">${escapeHtml(
                formatSystemLogTime(item.created_at)
              )}</span>
              <span class="syslog-mod-badge mod-${escapeHtml(modKey)}">${escapeHtml(
                modLabel
              )}</span>
              <span class="syslog-lvl-badge lvl-${escapeHtml(lvl)}" translate="no">${escapeHtml(
                lvl
              )}</span>
              <div class="syslog-summary" title="动作编码: ${escapeHtml(item.action || "")}">
                ${escapeHtml(item.summary || "")}${targetHtml}
              </div>
              <div class="syslog-meta-right">
                <span class="syslog-actor" translate="no">@${escapeHtml(
                  item.actor || "system"
                )}</span>
                ${
                  hasDetails
                    ? `<button type="button" class="btn btn-xs" data-syslog-toggle-detail="${
                        item.log_id
                      }">${isExp ? "收起" : "详情"}</button>`
                    : ""
                }
              </div>
            </div>
            ${detailPreHtml}
          </div>`;
        })
        .join("");

      wrapEl.querySelectorAll("[data-syslog-toggle-detail]").forEach((btn) => {
        btn.addEventListener("click", () => {
          const lid = Number(btn.dataset.syslogToggleDetail);
          if (!st.expandedIds) st.expandedIds = new Set();
          if (st.expandedIds.has(lid)) st.expandedIds.delete(lid);
          else st.expandedIds.add(lid);
          fetchAndRenderSystemLogs();
        });
      });
    }

    if (ctrlEl) {
      const btns = [];
      btns.push(
        `<button type="button" class="ds-page-btn" data-syslog-page="${page - 1}" ${
          page <= 1 ? "disabled" : ""
        }>‹ 上一页</button>`
      );
      const windowRadius = 2;
      let startP = Math.max(1, page - windowRadius);
      let endP = Math.min(totalPages, page + windowRadius);
      if (startP > 1) {
        btns.push(`<button type="button" class="ds-page-btn" data-syslog-page="1">1</button>`);
        if (startP > 2) btns.push(`<span class="ds-page-info" style="padding:0 3px">…</span>`);
      }
      for (let p = startP; p <= endP; p += 1) {
        btns.push(
          `<button type="button" class="ds-page-btn${
            p === page ? " active" : ""
          }" data-syslog-page="${p}">${p}</button>`
        );
      }
      if (endP < totalPages) {
        if (endP < totalPages - 1) {
          btns.push(`<span class="ds-page-info" style="padding:0 3px">…</span>`);
        }
        btns.push(
          `<button type="button" class="ds-page-btn" data-syslog-page="${totalPages}">${totalPages}</button>`
        );
      }
      btns.push(
        `<button type="button" class="ds-page-btn" data-syslog-page="${page + 1}" ${
          page >= totalPages ? "disabled" : ""
        }>下一页 ›</button>`
      );
      ctrlEl.innerHTML = btns.join("");
      ctrlEl.querySelectorAll("[data-syslog-page]").forEach((b) => {
        b.addEventListener("click", () => {
          const targetP = Number(b.dataset.syslogPage);
          if (!Number.isFinite(targetP) || targetP < 1 || targetP > totalPages || targetP === page) {
            return;
          }
          st.page = targetP;
          fetchAndRenderSystemLogs();
        });
      });
    }
  } catch (err) {
    wrapEl.innerHTML = `<div class="empty-hint" style="padding:28px">请求系统日志异常: ${escapeHtml(
      String(err)
    )}</div>`;
  }
}

function bindSystemLogsModalEvents() {
  document.querySelectorAll("#syslog-module-tabs [data-syslog-mod]").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (!state.sysLogState) return;
      state.sysLogState.module = btn.dataset.syslogMod || "all";
      state.sysLogState.page = 1;
      syncSystemLogModuleTabsUi();
      fetchAndRenderSystemLogs();
    });
  });

  $("sel-syslog-level")?.addEventListener("change", (e) => {
    if (!state.sysLogState) return;
    state.sysLogState.level = e.target.value || "";
    state.sysLogState.page = 1;
    fetchAndRenderSystemLogs();
  });

  $("sel-syslog-page-size")?.addEventListener("change", (e) => {
    if (!state.sysLogState) return;
    state.sysLogState.pageSize = Number(e.target.value) || 20;
    state.sysLogState.page = 1;
    fetchAndRenderSystemLogs();
  });

  $("inp-syslog-query")?.addEventListener("input", (e) => {
    if (!state.sysLogState) return;
    state.sysLogState.q = e.target.value || "";
    state.sysLogState.page = 1;
    if (state.sysLogState.searchTimer) clearTimeout(state.sysLogState.searchTimer);
    state.sysLogState.searchTimer = setTimeout(() => {
      fetchAndRenderSystemLogs();
    }, 200);
  });

  $("btn-syslog-refresh")?.addEventListener("click", () => {
    fetchAndRenderSystemLogs();
  });

  $("modal-system-logs")?.addEventListener("click", (e) => {
    if (e.target === $("modal-system-logs")) {
      closeModal("modal-system-logs");
    }
  });
}

// ================ 遥感影像定量统计与探查套件 (Phase 1 直方图/DRA · Phase 2 探针/罗盘 · Phase 3 空间剖面线) ================

const HIST_BAND_COLORS = ["#ef4444", "#22c55e", "#3b82f6", "#a855f7", "#eab308", "#06b6d4"];
let histApplyTimer = null;
let itemAnalyticsSeq = 0;
let datasetAnalyticsSeq = 0;

function formatHistNum(val, isLog) {
  const n = Number(val);
  if (!Number.isFinite(n)) return "--";
  if (Math.abs(n) >= 100) return String(Math.round(n));
  if (Math.abs(n) >= 10) return n.toFixed(1);
  if (isLog && Math.abs(n) < 1) return n.toFixed(4);
  return n.toFixed(2);
}

function applyCustomStretchToHud(mode, minVal, maxVal, gammaVal) {
  const safeMin = Math.max(mode === "logminmax" ? 1e-6 : -1e9, Number(minVal) || 0);
  const safeMax = Math.max(
    mode === "logminmax" ? safeMin * 1.02 : safeMin + 0.01,
    Number(maxVal) || safeMin + 1
  );
  const safeGamma = Math.min(3.8, Math.max(0.25, Number(gammaVal) || 1.0));
  const valStr =
    mode === "logminmax"
      ? `logminmax:${safeMin.toFixed(4)},${safeMax.toFixed(4)},${safeGamma.toFixed(2)}`
      : `minmax:${safeMin.toFixed(2)},${safeMax.toFixed(2)},${safeGamma.toFixed(2)}`;

  const sel = $("sel-stretch-preset");
  const customOpt = $("opt-stretch-custom");
  if (sel && customOpt) {
    customOpt.value = valStr;
    customOpt.hidden = false;
    customOpt.textContent = mode === "logminmax" ? "直方图对数调光" : "直方图自定义调光";
    sel.value = valStr;
  }
  if (histApplyTimer) clearTimeout(histApplyTimer);
  histApplyTimer = setTimeout(() => {
    applyHudRasterStyleChange();
  }, 110);
}

function resetHudStretchToDefault() {
  const sel = $("sel-stretch-preset");
  if (sel) {
    sel.value = "";
  }
  applyHudRasterStyleChange();
}

function mountInteractiveAnalyticsWidget(container, report, { onRequestDra, onRequestReset }) {
  if (!container || !report || !Array.isArray(report.bands) || report.bands.length === 0) {
    return;
  }
  container.classList.remove("hidden");
  const bands = report.bands;
  const st = report.structure || {};
  const isDra = report.scope === "viewport";
  const primary = bands[0];
  const isLog = Boolean(primary.is_log_domain);

  let domMin = Math.min(...bands.map((b) => Number(b.hist_min) || 0));
  let domMax = Math.max(...bands.map((b) => Number(b.hist_max) || 255));
  if (isLog) {
    domMin = Math.max(1e-6, domMin);
    domMax = Math.max(domMin * 1.05, domMax);
  } else if (domMax <= domMin + 1e-6) {
    domMax = domMin + 1;
  }

  const valToU = (v) => {
    const cv = Math.min(domMax, Math.max(domMin, Number(v) || domMin));
    if (isLog) {
      const l0 = Math.log(domMin);
      const l1 = Math.log(domMax);
      return (Math.log(Math.max(1e-7, cv)) - l0) / Math.max(1e-6, l1 - l0);
    }
    return (cv - domMin) / Math.max(1e-6, domMax - domMin);
  };
  const uToVal = (u) => {
    const cu = Math.min(1, Math.max(0, u));
    if (isLog) {
      const l0 = Math.log(domMin);
      const l1 = Math.log(domMax);
      return Math.exp(l0 + cu * (l1 - l0));
    }
    return domMin + cu * (domMax - domMin);
  };

  let curMin = Math.min(
    ...bands.map((b) => Number(b.recommended_min) || domMin)
  );
  let curMax = Math.max(
    ...bands.map((b) => Number(b.recommended_max) || domMax)
  );
  if (curMax <= curMin) {
    curMin = domMin;
    curMax = domMax;
  }
  let curGamma = Number(primary.recommended_gamma) || 1.12;
  const visibleSet = new Set(bands.map((b) => b.band));

  const ovCount = Array.isArray(st.overviews) ? st.overviews.length : 0;
  const blockText =
    Array.isArray(st.block_size) && st.block_size.length === 2
      ? `${st.block_size[0]}×${st.block_size[1]}`
      : "-";
  const compText = st.compression && st.compression !== "NONE" ? st.compression : "未压缩";

  container.innerHTML = `
    <div class="hist-head-row">
      <div class="hist-head-left">
        <span class="hist-head-title">辐射直方图${isLog ? " (对数域)" : ""}</span>
        <span class="hist-scope-badge ${isDra ? "is-dra" : ""}">${isDra ? "当前视野 DRA" : "整景统计"}</span>
      </div>
      <div class="hist-head-actions">
        <button type="button" class="hist-mini-btn is-dra-btn" data-role="hist-dra" title="仅统计当前屏幕视野内的有效像元分布并自动提亮局部细节">视野拉伸 (DRA)</button>
        <button type="button" class="hist-mini-btn" data-role="hist-reset" title="恢复整景默认自动亮度">重置</button>
      </div>
    </div>
    ${
      bands.length > 1
        ? `<div class="hist-band-chips" data-role="band-chips">
            ${bands
              .map((b, idx) => {
                const col = HIST_BAND_COLORS[idx % HIST_BAND_COLORS.length];
                const shortName = String(b.name || `B${b.band}`).replace(/\s*\(.*\)/, "");
                return `<button type="button" class="hist-band-chip" data-band="${b.band}" title="${escapeHtml(
                  `${b.name} · 均值 ${formatHistNum(b.mean, isLog)} ± ${formatHistNum(b.stddev, isLog)}`
                )}"><i class="hist-band-dot" style="background:${col}"></i><span>${escapeHtml(shortName)}</span></button>`;
              })
              .join("")}
          </div>`
        : ""
    }
    <div class="hist-stage">
      <canvas class="hist-canvas" data-role="hist-canvas"></canvas>
    </div>
    <div class="hist-slider-track" data-role="slider-track" title="拖动左右滑块截断黑白场，拖动中间金色圆点调节 Gamma 中灰明暗">
      <div class="hist-slider-rail"></div>
      <div class="hist-slider-fill" data-role="slider-fill"></div>
      <div class="hist-handle is-min" data-handle="min" title="黑场起点 (Min)"></div>
      <div class="hist-handle is-gamma" data-handle="gamma" title="中灰伽马 (Gamma)"></div>
      <div class="hist-handle is-max" data-handle="max" title="白场终点 (Max)"></div>
    </div>
    <div class="hist-readout-row" translate="no">
      <span data-role="readout-range"></span>
      <span data-role="readout-stats">μ=${escapeHtml(formatHistNum(primary.mean, isLog))} · σ=${escapeHtml(
        formatHistNum(primary.stddev, isLog)
      )}</span>
    </div>
    <div class="cog-profile-strip" translate="no">
      <span class="cog-profile-tag" title="原始栅格位深与有效颜色波段数">${escapeHtml(
        `${st.data_type || "-"} · ${st.usable_color_bands || bands.length}B`
      )}</span>
      <span class="cog-profile-tag" title="矩阵像素尺寸">${escapeHtml(
        `${st.width || "-"}×${st.height || "-"}`
      )}</span>
      <span class="cog-profile-tag" title="剔除四周 NoData 空白角后的真实有效像元占比">有效 ${escapeHtml(
        st.valid_pixel_pct != null ? `${Number(st.valid_pixel_pct).toFixed(1)}%` : "-"
      )}</span>
      <span class="cog-profile-tag" title="COG 内部分块尺寸与无损压缩编码">${escapeHtml(
        `${blockText} ${compText}`
      )}</span>
      <span class="cog-profile-tag" title="内置多分辨率金字塔概览层级数">金字塔 ${escapeHtml(
        `${ovCount}层`
      )}</span>
    </div>
  `;

  const canvas = container.querySelector('[data-role="hist-canvas"]');
  const track = container.querySelector('[data-role="slider-track"]');
  const fillEl = container.querySelector('[data-role="slider-fill"]');
  const hMin = container.querySelector('[data-handle="min"]');
  const hGamma = container.querySelector('[data-handle="gamma"]');
  const hMax = container.querySelector('[data-handle="max"]');
  const rangeEl = container.querySelector('[data-role="readout-range"]');

  const gammaToMidRatio = (g) => Math.pow(0.5, Math.min(3.8, Math.max(0.25, g)));
  const midRatioToGamma = (r) => {
    const cr = Math.min(0.88, Math.max(0.12, r));
    return Math.min(3.6, Math.max(0.32, Math.log(cr) / Math.log(0.5)));
  };

  const syncVisuals = () => {
    const uMin = Math.min(0.97, Math.max(0, valToU(curMin)));
    const uMax = Math.min(1, Math.max(uMin + 0.02, valToU(curMax)));
    const uGam = uMin + (uMax - uMin) * gammaToMidRatio(curGamma);

    hMin.style.left = `${(uMin * 100).toFixed(2)}%`;
    hMax.style.left = `${(uMax * 100).toFixed(2)}%`;
    hGamma.style.left = `${(uGam * 100).toFixed(2)}%`;
    fillEl.style.left = `${(uMin * 100).toFixed(2)}%`;
    fillEl.style.width = `${((uMax - uMin) * 100).toFixed(2)}%`;
    if (rangeEl) {
      rangeEl.textContent = `${formatHistNum(curMin, isLog)} ~ ${formatHistNum(curMax, isLog)} · γ=${curGamma.toFixed(2)}`;
    }
    drawCanvas(uMin, uMax, uGam);
  };

  const drawCanvas = (uMin, uMax, uGam) => {
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    const rect = canvas.getBoundingClientRect();
    const cssW = Math.max(180, Math.round(rect.width || 276));
    const cssH = Math.max(64, Math.round(rect.height || 86));
    if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
      canvas.width = Math.round(cssW * dpr);
      canvas.height = Math.round(cssH * dpr);
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, cssW, cssH);

    // 暗部/高光截断区遮罩
    ctx.fillStyle = "rgba(128, 138, 152, 0.11)";
    ctx.fillRect(0, 0, uMin * cssW, cssH);
    ctx.fillRect(uMax * cssW, 0, (1 - uMax) * cssW, cssH);

    let peak = 1;
    for (const b of bands) {
      if (!visibleSet.has(b.band) || !Array.isArray(b.bins)) continue;
      // 忽略首尾单桶极端毛刺以保证主体波形饱满
      for (let i = 1; i < b.bins.length - 1; i += 1) {
        if (b.bins[i] > peak) peak = b.bins[i];
      }
    }
    const logPeak = Math.log1p(peak);

    bands.forEach((b, idx) => {
      if (!visibleSet.has(b.band) || !Array.isArray(b.bins) || b.bins.length === 0) return;
      const color =
        bands.length === 1
          ? "#38bdf8"
          : HIST_BAND_COLORS[idx % HIST_BAND_COLORS.length];
      const bMin = Math.max(isLog ? 1e-7 : -1e9, Number(b.hist_min) || domMin);
      const bMax = Math.max(isLog ? bMin * 1.01 : bMin + 1e-6, Number(b.hist_max) || domMax);
      const binValAt = (k) => {
        const t = (k + 0.5) / b.bins.length;
        if (isLog) {
          return Math.exp(Math.log(bMin) + t * (Math.log(bMax) - Math.log(bMin)));
        }
        return bMin + t * (bMax - bMin);
      };

      ctx.beginPath();
      let started = false;
      for (let k = 0; k < b.bins.length; k += 1) {
        const x = valToU(binValAt(k)) * cssW;
        const normH = Math.sqrt(Math.log1p(b.bins[k]) / Math.max(1e-6, logPeak));
        const y = cssH - 2 - normH * (cssH - 8);
        if (!started) {
          ctx.moveTo(x, cssH - 1);
          ctx.lineTo(x, y);
          started = true;
        } else {
          ctx.lineTo(x, y);
        }
      }
      ctx.lineTo(valToU(binValAt(b.bins.length - 1)) * cssW, cssH - 1);
      ctx.closePath();
      ctx.fillStyle = bands.length === 1 ? "rgba(56, 189, 248, 0.24)" : `${color}26`;
      ctx.fill();
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.25;
      ctx.stroke();
    });

    // 绘制传输曲线 (Transfer Curve: Min -> Gamma -> Max)
    ctx.beginPath();
    const steps = 36;
    for (let s = 0; s <= steps; s += 1) {
      const t = s / steps;
      const x = (uMin + t * (uMax - uMin)) * cssW;
      const outY = Math.pow(t, 1 / Math.max(0.2, curGamma));
      const y = cssH - 3 - outY * (cssH - 8);
      if (s === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = "rgba(242, 204, 96, 0.85)";
    ctx.setLineDash([3, 2]);
    ctx.lineWidth = 1.2;
    ctx.stroke();
    ctx.setLineDash([]);

    // 边界竖线
    for (const [ux, col] of [
      [uMin, "#2f81f7"],
      [uGam, "#d29922"],
      [uMax, "#2f81f7"],
    ]) {
      ctx.beginPath();
      ctx.moveTo(ux * cssW, 0);
      ctx.lineTo(ux * cssW, cssH);
      ctx.strokeStyle = col;
      ctx.lineWidth = 1;
      ctx.stroke();
    }
    ctx.restore();
  };

  let activeHandle = null;
  track?.addEventListener("pointerdown", (e) => {
    const h = e.target.closest("[data-handle]");
    if (!h) return;
    e.preventDefault();
    activeHandle = h.dataset.handle;
    h.classList.add("is-dragging");
    track.setPointerCapture?.(e.pointerId);
  });
  track?.addEventListener("pointermove", (e) => {
    if (!activeHandle) return;
    const rect = track.getBoundingClientRect();
    if (!rect.width) return;
    const u = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    const uMinCur = valToU(curMin);
    const uMaxCur = valToU(curMax);
    if (activeHandle === "min") {
      const nextU = Math.min(uMaxCur - 0.03, u);
      curMin = uToVal(Math.max(0, nextU));
    } else if (activeHandle === "max") {
      const nextU = Math.max(uMinCur + 0.03, u);
      curMax = uToVal(Math.min(1, nextU));
    } else if (activeHandle === "gamma") {
      const ratio = (u - uMinCur) / Math.max(0.03, uMaxCur - uMinCur);
      curGamma = midRatioToGamma(ratio);
    }
    syncVisuals();
    applyCustomStretchToHud(isLog ? "logminmax" : "minmax", curMin, curMax, curGamma);
  });
  const finishDrag = () => {
    if (!activeHandle) return;
    activeHandle = null;
    container
      .querySelectorAll(".hist-handle.is-dragging")
      .forEach((el) => el.classList.remove("is-dragging"));
  };
  track?.addEventListener("pointerup", finishDrag);
  track?.addEventListener("pointercancel", finishDrag);

  container.querySelectorAll(".hist-band-chip").forEach((chip) => {
    chip.addEventListener("click", () => {
      const bNo = Number(chip.dataset.band);
      if (visibleSet.has(bNo) && visibleSet.size > 1) {
        visibleSet.delete(bNo);
        chip.classList.add("is-off");
      } else {
        visibleSet.add(bNo);
        chip.classList.remove("is-off");
      }
      syncVisuals();
    });
  });

  container.querySelector('[data-role="hist-dra"]')?.addEventListener("click", () => {
    onRequestDra?.();
  });
  container.querySelector('[data-role="hist-reset"]')?.addEventListener("click", () => {
    onRequestReset?.();
  });

  requestAnimationFrame(syncVisuals);
}

async function loadItemAnalyticsPanel(item, { viewportBbox = null, autoApplyStretch = false } = {}) {
  const mount = $("insp-analytics-mount");
  if (!mount || !item?.id) return;
  const seq = (itemAnalyticsSeq += 1);
  if (!mount.innerHTML) {
    mount.classList.remove("hidden");
    mount.innerHTML = `<div class="insp-dim" style="font-size:11.5px;">正在读取 COG 波段直方图…</div>`;
  }
  const qs = viewportBbox ? `?bbox=${encodeURIComponent(viewportBbox.join(","))}` : "";
  try {
    const resp = await fetch(`/api/v1/items/${encodeURIComponent(item.id)}/stats${qs}`, {
      credentials: "same-origin",
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const report = await resp.json();
    if (seq !== itemAnalyticsSeq || state.activeItemId !== item.id) return;

    mountInteractiveAnalyticsWidget(mount, report, {
      onRequestDra: () => {
        const scope = getCurrentMapViewportSpatialScope();
        const box = scope?.bbox || item.bbox;
        if (!Array.isArray(box) || box.length !== 4) {
          showToast("请先缩放地球至影像局部区域后再执行视野拉伸");
          return;
        }
        loadItemAnalyticsPanel(item, { viewportBbox: box, autoApplyStretch: true });
      },
      onRequestReset: () => {
        resetHudStretchToDefault();
        loadItemAnalyticsPanel(item, { viewportBbox: null, autoApplyStretch: false });
      },
    });

    if (autoApplyStretch && Array.isArray(report.bands) && report.bands.length > 0) {
      const p = report.bands[0];
      const lo = Math.min(...report.bands.map((b) => Number(b.recommended_min) || 0));
      const hi = Math.max(...report.bands.map((b) => Number(b.recommended_max) || 255));
      applyCustomStretchToHud(
        p.is_log_domain ? "logminmax" : "minmax",
        lo,
        hi,
        Number(p.recommended_gamma) || 1.15
      );
      showToast("已按当前屏幕视野动态优化色阶对比度 (DRA)");
    }
  } catch (err) {
    if (seq !== itemAnalyticsSeq) return;
    mount.innerHTML = `<div class="insp-dim" style="font-size:11.5px;">直方图暂不可用: ${escapeHtml(String(err.message || err))}</div>`;
  }
}

async function loadDatasetAnalyticsPanel(datasetCode, { viewportBbox = null, autoApplyStretch = false } = {}) {
  const mount = $("ds-analytics-mount");
  if (!mount || !datasetCode) return;
  const seq = (datasetAnalyticsSeq += 1);
  mount.innerHTML = `<div class="insp-dim" style="font-size:11.5px;padding:8px 4px;">正在统计数据集波段直方图…</div>`;
  const params = new URLSearchParams();
  if (viewportBbox) params.set("bbox", viewportBbox.join(","));
  if (state.activeDatasetShareToken) params.set("access_token", state.activeDatasetShareToken);
  const qs = params.toString() ? `?${params.toString()}` : "";
  try {
    const resp = await fetch(
      `/api/v1/model/datasets/${encodeURIComponent(datasetCode)}/stats${qs}`,
      { credentials: "same-origin" }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) throw new Error(data.error || `HTTP ${resp.status}`);
    if (seq !== datasetAnalyticsSeq || state.activeMosaicDatasetCode !== datasetCode) return;

    mountInteractiveAnalyticsWidget(mount, data, {
      onRequestDra: () => {
        const scope = getCurrentMapViewportSpatialScope();
        if (!Array.isArray(scope?.bbox) || scope.bbox.length !== 4) {
          showToast("请先放大至数据集局部视野后再执行视野拉伸");
          return;
        }
        loadDatasetAnalyticsPanel(datasetCode, {
          viewportBbox: scope.bbox,
          autoApplyStretch: true,
        });
      },
      onRequestReset: () => {
        resetHudStretchToDefault();
        loadDatasetAnalyticsPanel(datasetCode, {
          viewportBbox: null,
          autoApplyStretch: false,
        });
      },
    });

    if (autoApplyStretch && Array.isArray(data.bands) && data.bands.length > 0) {
      const p = data.bands[0];
      const lo = Math.min(...data.bands.map((b) => Number(b.recommended_min) || 0));
      const hi = Math.max(...data.bands.map((b) => Number(b.recommended_max) || 255));
      applyCustomStretchToHud(
        p.is_log_domain ? "logminmax" : "minmax",
        lo,
        hi,
        Number(p.recommended_gamma) || 1.15
      );
      showToast("已按当前视野动态优化数据集镶嵌色阶 (DRA)");
    }
  } catch (err) {
    if (seq !== datasetAnalyticsSeq) return;
    mount.innerHTML = `<div class="insp-dim" style="font-size:11.5px;padding:8px 4px;">${escapeHtml(
      String(err.message || err)
    )}</div>`;
  }
}

// ---------------- 第二期：成像观测几何极坐标罗盘 & 原生 16-bit 像元探针 ----------------

function renderObservationGeometryRose(item) {
  const el = $("insp-geom-rose");
  if (!el) return;
  const p = item?.properties || {};
  const isSar = item?.sensor_type === "SAR";

  const polarPt = (cx, cy, r, azDeg) => {
    const rad = ((Number(azDeg) - 90) * Math.PI) / 180;
    return [cx + r * Math.cos(rad), cy + r * Math.sin(rad)];
  };

  if (isSar) {
    const orbitRaw = String(p["sat:orbit_state"] || "").toLowerCase();
    const lookDir = String(p["sar:observation_direction"] || "right").toLowerCase();
    const inc =
      item?.incidence_angle ??
      p["view:incidence_angle"] ??
      p["sar:incidence_angle"] ??
      null;
    const viewAz = Number(p["view:azimuth"]);
    const hasOrbit = orbitRaw.includes("asc") || orbitRaw.includes("desc");
    if (!hasOrbit && !Number.isFinite(viewAz) && inc == null) {
      el.classList.add("hidden");
      el.innerHTML = "";
      return;
    }
    const isAsc = !orbitRaw.includes("desc");
    // 极轨卫星升轨约 348° (北偏西 12°)，降轨约 192° (南偏西 12°)
    const trackAz = hasOrbit ? (isAsc ? 348 : 192) : Number.isFinite(viewAz) ? (viewAz - 90 + 360) % 360 : 348;
    const beamAz = Number.isFinite(viewAz)
      ? (viewAz + 180) % 360
      : (trackAz + (lookDir.includes("left") ? -90 : 90) + 360) % 360;

    const [tx0, ty0] = polarPt(29, 29, -18, trackAz);
    const [tx1, ty1] = polarPt(29, 29, 19, trackAz);
    const [bx1, by1] = polarPt(29, 29, 18, beamAz);
    const incStr = inc != null ? `入射 ${Number(inc).toFixed(1)}°` : "SAR 侧视";
    const orbitLabel = hasOrbit ? (isAsc ? "升轨" : "降轨") : "侧视";
    const lookLabel = lookDir.includes("left") ? "左侧视" : "右侧视";

    el.classList.remove("hidden");
    el.title = `SAR 成像几何：${orbitLabel} · ${lookLabel}（琥珀色箭头为雷达波照射/阴影投射方向，建筑叠掩向反方向倾倒）`;
    el.innerHTML = `
      <svg viewBox="0 0 58 58" width="56" height="56" aria-hidden="true">
        <circle cx="29" cy="29" r="22" fill="none" stroke="currentColor" stroke-opacity="0.22" stroke-width="1" />
        <circle cx="29" cy="29" r="11" fill="none" stroke="currentColor" stroke-opacity="0.14" stroke-dasharray="2 2" stroke-width="0.9" />
        <text x="29" y="6.2" text-anchor="middle" font-size="6.5" fill="currentColor" opacity="0.65">N</text>
        <line x1="${tx0.toFixed(1)}" y1="${ty0.toFixed(1)}" x2="${tx1.toFixed(1)}" y2="${ty1.toFixed(1)}" stroke="#38bdf8" stroke-width="1.5" />
        <circle cx="${tx1.toFixed(1)}" cy="${ty1.toFixed(1)}" r="2" fill="#38bdf8" />
        <line x1="29" y1="29" x2="${bx1.toFixed(1)}" y2="${by1.toFixed(1)}" stroke="#f59e0b" stroke-width="1.7" />
        <circle cx="${bx1.toFixed(1)}" cy="${by1.toFixed(1)}" r="2.2" fill="#f59e0b" />
      </svg>
      <div class="insp-geom-rose-cap">${escapeHtml(`${orbitLabel}·${lookLabel}`)}<br/>${escapeHtml(incStr)}</div>
    `;
    return;
  }

  const sunAz = Number(p["view:sun_azimuth"]);
  const sunEl = Number(item?.sun_elevation ?? p["view:sun_elevation"]);
  if (!Number.isFinite(sunAz)) {
    el.classList.add("hidden");
    el.innerHTML = "";
    return;
  }
  const elevClamped = Number.isFinite(sunEl) ? Math.min(90, Math.max(0, sunEl)) : 45;
  const sunR = 6 + ((90 - elevClamped) / 90) * 15;
  const [sx, sy] = polarPt(29, 29, sunR, sunAz);
  const [shx, shy] = polarPt(29, 29, 19, (sunAz + 180) % 360);

  el.classList.remove("hidden");
  el.title = `太阳方位角 ${sunAz.toFixed(1)}°${Number.isFinite(sunEl) ? ` · 太阳高度角 ${sunEl.toFixed(1)}°` : ""}（虚线指示地物阴影投射方向）`;
  el.innerHTML = `
    <svg viewBox="0 0 58 58" width="56" height="56" aria-hidden="true">
      <circle cx="29" cy="29" r="22" fill="none" stroke="currentColor" stroke-opacity="0.22" stroke-width="1" />
      <circle cx="29" cy="29" r="11" fill="none" stroke="currentColor" stroke-opacity="0.14" stroke-dasharray="2 2" stroke-width="0.9" />
      <text x="29" y="6.2" text-anchor="middle" font-size="6.5" fill="currentColor" opacity="0.65">N</text>
      <line x1="29" y1="29" x2="${shx.toFixed(1)}" y2="${shy.toFixed(1)}" stroke="currentColor" stroke-opacity="0.45" stroke-dasharray="2.2 1.8" stroke-width="1.2" />
      <line x1="29" y1="29" x2="${sx.toFixed(1)}" y2="${sy.toFixed(1)}" stroke="#f59e0b" stroke-width="1.5" />
      <circle cx="${sx.toFixed(1)}" cy="${sy.toFixed(1)}" r="3.1" fill="#fbbf24" />
    </svg>
    <div class="insp-geom-rose-cap">太阳 ${sunAz.toFixed(0)}°<br/>${
      Number.isFinite(sunEl) ? `高度 ${sunEl.toFixed(0)}°` : "阴影朝向"
    }</div>
  `;
}

function setPixelProbeMode(active) {
  const next = Boolean(active);
  if (next) {
    if (state.transectActive) {
      setSpatialTransectMode(false);
      clearSpatialTransectState();
    }
    if (state.drawAoiActive) setDrawAoiMode(false);
  }
  state.pixelProbeActive = next;
  setHudIconTogglePressed("btn-layer-probe", next);
  const btn = $("btn-layer-probe");
  if (btn) {
    btn.title = next
      ? "像元探针（已开启 · 点击影像任意位置读取原生 16-bit 数值、光谱曲线或 SAR dB，按 Esc 退出）"
      : "像元探针（未按下 · 点击开启后点选影像任意位置读取原生 16-bit 波段值、光谱折线与 SAR dB）";
  }
  if (next) {
    showToast("像元探针已开启：点击地球上任意已入库影像即可读取原生波段值");
  }
}

function findBestLocalSceneAtLonLat(lon, lat, preferredItemId = null) {
  if (preferredItemId) {
    const hit = state.searchHits.find((h) => h?.item?.id === preferredItemId);
    if (hit?.item?.availability_status === "LOCAL_ARCHIVE") return preferredItemId;
  }
  if (state.activeItemId && state.activeItemHasLocalCog) {
    const b = state.activeItemBbox;
    if (!Array.isArray(b) || (lon >= b[0] - 0.02 && lon <= b[2] + 0.02 && lat >= b[1] - 0.02 && lat <= b[3] + 0.02)) {
      return state.activeItemId;
    }
  }
  for (const h of state.searchHits) {
    const it = h?.item;
    if (!it || it.availability_status !== "LOCAL_ARCHIVE" || !Array.isArray(it.bbox)) continue;
    const [w, s, e, n] = it.bbox;
    if (lon >= w && lon <= e && lat >= s && lat <= n) {
      return it.id;
    }
  }
  return state.activeItemId || null;
}

function buildMiniSpectrumSvg(bands) {
  if (!Array.isArray(bands) || bands.length < 3) return "";
  const vals = bands.map((b) => Number(b.center_value) || 0);
  const minV = Math.min(0, ...vals);
  const maxV = Math.max(minV + 1, ...vals);
  const W = 276;
  const H = 64;
  const padX = 24;
  const padY = 12;
  const pts = vals.map((v, idx) => {
    const x = padX + (idx / Math.max(1, vals.length - 1)) * (W - padX * 2);
    const y = H - padY - ((v - minV) / (maxV - minV)) * (H - padY * 2 - 4);
    return [x, y, bands[idx]];
  });
  const poly = pts.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
  return `
    <svg class="probe-spectrum-svg" viewBox="0 0 ${W} ${H}" aria-label="像元多光谱曲线">
      <polyline points="${poly}" fill="none" stroke="#2f81f7" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
      ${pts
        .map(([x, y, b], idx) => {
          const col = HIST_BAND_COLORS[idx % HIST_BAND_COLORS.length];
          const lbl = b.wavelength_nm ? `${Math.round(b.wavelength_nm)}nm` : `B${b.band}`;
          return `
            <circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="3.2" fill="${col}" />
            <text x="${x.toFixed(1)}" y="${H - 2}" text-anchor="middle" font-size="8.5" fill="currentColor" opacity="0.7">${escapeHtml(lbl)}</text>
          `;
        })
        .join("")}
    </svg>
  `;
}

async function runMapPixelProbeAt(lon, lat, preferredItemId = null) {
  state.probePinCoords = [lon, lat];
  syncEarthVectorScene();

  const card = $("map-probe-card");
  const coordsEl = $("map-probe-coords");
  const bodyEl = $("map-probe-body");
  if (!card || !bodyEl) return;
  card.classList.remove("hidden");
  if (coordsEl) coordsEl.textContent = `${lon.toFixed(5)}°, ${lat.toFixed(5)}°`;
  bodyEl.innerHTML = `<div class="insp-dim">正在读取原生 16-bit 像元值…</div>`;

  try {
    if (state.activeMosaicDatasetCode && !state.activeItemId) {
      const params = new URLSearchParams({
        lon: String(lon),
        lat: String(lat),
      });
      if (state.activeDatasetShareToken) {
        params.set("access_token", state.activeDatasetShareToken);
      }
      const resp = await fetch(
        `/api/v1/model/datasets/${encodeURIComponent(state.activeMosaicDatasetCode)}/probe?${params}`,
        { credentials: "same-origin" }
      );
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) throw new Error(data.error || `HTTP ${resp.status}`);
      if (!data.hit || !data.primary_hit?.probe) {
        bodyEl.innerHTML = `<div class="insp-dim">该位置位于数据集本地 COG 有效像素之外（NoData 或未拉取原图）。</div>`;
        return;
      }
      renderProbeCardContent(bodyEl, data.primary_hit, data.scene_hits || []);
      return;
    }

    const targetId = findBestLocalSceneAtLonLat(lon, lat, preferredItemId);
    if (!targetId) {
      bodyEl.innerHTML = `<div class="insp-dim">请先选中一景本地已归档（LOCAL_ARCHIVE）影像或打开数据集后再点击探查。</div>`;
      return;
    }
    const resp = await fetch(
      `/api/v1/items/${encodeURIComponent(targetId)}/probe?lon=${encodeURIComponent(lon)}&lat=${encodeURIComponent(lat)}`,
      { credentials: "same-origin" }
    );
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) throw new Error(data.error || `HTTP ${resp.status}`);
    if (!data.hit || !data.probe) {
      bodyEl.innerHTML = `<div class="insp-dim">点击位置处于该影像倾斜条带外部透明填充区（NoData）。</div>`;
      return;
    }
    renderProbeCardContent(bodyEl, data, []);
  } catch (err) {
    bodyEl.innerHTML = `<div class="insp-dim">${escapeHtml(String(err.message || err))}</div>`;
  }
}

function renderProbeCardContent(bodyEl, hitObj, multiSceneHits) {
  const pr = hitObj.probe;
  const pills = [];
  if (pr.sar_db != null) {
    const unit = pr.sar_db_unit || "dB";
    pills.push(
      `<span class="probe-metric-pill is-highlight">中心 ${escapeHtml(String(pr.sar_db))} ${escapeHtml(unit)}</span>`
    );
    if (pr.sar_db_3x3 != null) {
      pills.push(
        `<span class="probe-metric-pill" title="3×3 邻域均值（抑制单像素相干斑噪声）">3×3均值 ${escapeHtml(String(pr.sar_db_3x3))} dB</span>`
      );
    }
  }
  if (pr.ndvi != null) {
    pills.push(`<span class="probe-metric-pill is-highlight">NDVI ${Number(pr.ndvi).toFixed(3)}</span>`);
  }
  if (pr.ndwi != null) {
    pills.push(`<span class="probe-metric-pill">NDWI ${Number(pr.ndwi).toFixed(3)}</span>`);
  }
  pills.push(
    `<span class="probe-metric-pill">${escapeHtml(pr.data_type)} · 行列 (${Math.round(pr.pixel_col)}, ${Math.round(pr.pixel_row)})</span>`
  );

  const multiHtml =
    Array.isArray(multiSceneHits) && multiSceneHits.length > 1
      ? `<div style="margin-top:4px;border-top:1px dashed var(--line);padding-top:5px;">
          <div class="insp-dim" style="margin-bottom:3px;">多时相 / 重叠景穿透比对 (${multiSceneHits.length} 景)：</div>
          <table class="probe-band-table" translate="no">
            <thead><tr><th>采集日期 / 卫星</th><th class="is-num">主值</th><th class="is-num">${
              pr.sar_db != null ? "dB(3×3)" : pr.ndvi != null ? "NDVI" : "B2/均值"
            }</th></tr></thead>
            <tbody>
              ${multiSceneHits
                .map((sh) => {
                  const sp = sh.probe;
                  const dt = String(sh.acquisition_time || "").slice(0, 10);
                  const b0 = sp?.bands?.[0]?.center_value ?? "--";
                  const sec =
                    sp?.sar_db_3x3 != null
                      ? `${sp.sar_db_3x3} dB`
                      : sp?.ndvi != null
                        ? Number(sp.ndvi).toFixed(3)
                        : sp?.bands?.[1]?.center_value ?? sp?.bands?.[0]?.mean_3x3 ?? "--";
                  return `<tr><td title="${escapeHtml(sh.stac_id || "")}">${escapeHtml(
                    `${dt} ${sh.satellite_id || ""}`
                  )}</td><td class="is-num">${escapeHtml(String(b0))}</td><td class="is-num">${escapeHtml(
                    String(sec)
                  )}</td></tr>`;
                })
                .join("")}
            </tbody>
          </table>
        </div>`
      : "";

  bodyEl.innerHTML = `
    <div class="insp-dim" translate="no" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${escapeHtml(
      hitObj.stac_id || ""
    )}">${escapeHtml(hitObj.stac_id || "")}</div>
    <div class="probe-badges-row" translate="no">${pills.join("")}</div>
    ${buildMiniSpectrumSvg(pr.bands)}
    <table class="probe-band-table" translate="no">
      <thead>
        <tr><th>波段</th><th class="is-num">中心原始值</th><th class="is-num">3×3 邻域均值</th></tr>
      </thead>
      <tbody>
        ${(pr.bands || [])
          .map(
            (b) => `
          <tr>
            <td>${escapeHtml(b.name)}</td>
            <td class="is-num">${escapeHtml(String(b.center_value))}</td>
            <td class="is-num">${escapeHtml(String(b.mean_3x3))}</td>
          </tr>`
          )
          .join("")}
      </tbody>
    </table>
    ${multiHtml}
  `;
}

// ---------------- 第三期：空间剖面线 (Spatial Transect) 采样与三维地球联动断面图 ----------------

function setSpatialTransectMode(active) {
  const next = Boolean(active);
  if (next) {
    if (state.pixelProbeActive || state.probePinCoords) {
      setPixelProbeMode(false);
      state.probePinCoords = null;
      $("map-probe-card")?.classList.add("hidden");
    }
    if (state.drawAoiActive) setDrawAoiMode(false);
  }
  state.transectActive = next;
  state.transectStartPt = null;
  setHudIconTogglePressed("btn-layer-transect", next);
  const btn = $("btn-layer-transect");
  if (btn) {
    btn.title = next
      ? "空间剖面线（已开启 · 在影像上点击起点 A 与终点 B 生成辐射/NDVI/SAR dB 空间断面图，按 Esc 退出）"
      : "空间剖面线（未按下 · 点击开启后在影像上点选起止点 A→B 绘制辐射/NDVI/SAR dB 空间断面图）";
  }
  if (next) {
    $("map-transect-card")?.classList.remove("hidden");
    if (!state.transectReport && $("map-transect-summary")) {
      $("map-transect-summary").textContent = "请在影像上依次点击起点 A 与终点 B";
      renderTransectChart();
    }
    showToast("空间剖面线已开启：请在影像上点击起点 A 与终点 B");
  }
}

function clearSpatialTransectState() {
  state.transectStartPt = null;
  state.transectCoords = null;
  state.transectReport = null;
  state.transectHoverPt = null;
  $("map-transect-card")?.classList.add("hidden");
  syncEarthVectorScene();
}

function formatDistanceLabel(meters) {
  const m = Number(meters) || 0;
  return m >= 1000 ? `${(m / 1000).toFixed(2)} km` : `${Math.round(m)} m`;
}

async function handleMapTransectClickAt(lon, lat) {
  $("map-transect-card")?.classList.remove("hidden");
  if (!state.transectStartPt) {
    state.transectStartPt = [lon, lat];
    state.transectCoords = [[lon, lat]];
    state.transectHoverPt = null;
    if ($("map-transect-summary")) {
      $("map-transect-summary").textContent = `已定起点 A (${lon.toFixed(4)}°, ${lat.toFixed(4)}°)，请点击终点 B`;
    }
    syncEarthVectorScene();
    return;
  }

  const ptA = state.transectStartPt;
  const ptB = [lon, lat];
  state.transectStartPt = null;
  state.transectCoords = [ptA, ptB];
  state.transectHoverPt = null;
  syncEarthVectorScene();

  const summaryEl = $("map-transect-summary");
  if (summaryEl) summaryEl.textContent = "正在沿测地剖面线等距采样 96 点…";

  try {
    let url = "";
    const payload = { coordinates: [ptA, ptB], steps: 96 };
    if (state.activeMosaicDatasetCode && !state.activeItemId) {
      if (state.activeDatasetShareToken) {
        payload.access_token = state.activeDatasetShareToken;
      }
      url = `/api/v1/model/datasets/${encodeURIComponent(state.activeMosaicDatasetCode)}/transect`;
    } else {
      const targetId =
        findBestLocalSceneAtLonLat(ptA[0], ptA[1]) ||
        findBestLocalSceneAtLonLat(ptB[0], ptB[1]);
      if (!targetId) {
        if (summaryEl) {
          summaryEl.textContent = "未命中本地已归档 COG 影像，请先选中本地影像或打开数据集";
        }
        return;
      }
      url = `/api/v1/items/${encodeURIComponent(targetId)}/transect`;
    }

    const resp = await fetch(url, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const report = await resp.json().catch(() => ({}));
    if (!resp.ok) throw new Error(report.error || `HTTP ${resp.status}`);

    state.transectReport = report;
    populateTransectMetricSelect(report);
    renderTransectChart();
  } catch (err) {
    if (summaryEl) {
      summaryEl.textContent = `采样失败: ${String(err.message || err)}`;
    }
  }
}

function populateTransectMetricSelect(report) {
  const sel = $("sel-transect-metric");
  if (!sel || !report) return;
  const prev = sel.value;
  const opts = [];
  if (report.has_sar_db) {
    opts.push(["sar_db", `SAR 后向散射 (${report.sar_db_unit || "dB"})`]);
  }
  if ((report.band_names || []).length >= 3) {
    opts.push(["rgb", "多波段辐射曲线 (RGB/NIR)"]);
  }
  (report.band_names || []).forEach((name, idx) => {
    opts.push([`band:${idx}`, name]);
  });
  if (report.has_ndvi) opts.push(["ndvi", "NDVI 植被指数"]);
  if (report.has_ndwi) opts.push(["ndwi", "NDWI 水体指数"]);

  sel.innerHTML = opts
    .map(([v, label]) => `<option value="${escapeHtml(v)}">${escapeHtml(label)}</option>`)
    .join("");
  if (opts.some(([v]) => v === prev)) {
    sel.value = prev;
  } else if (opts.length > 0) {
    sel.value = opts[0][0];
  }
}

function renderTransectChart(hoverIdx = null) {
  const canvas = $("transect-chart-canvas");
  const readout = $("transect-hover-readout");
  const summaryEl = $("map-transect-summary");
  if (!canvas) return;

  const dpr = window.devicePixelRatio || 1;
  const rect = canvas.getBoundingClientRect();
  const cssW = Math.max(300, Math.round(rect.width || 520));
  const cssH = Math.max(96, Math.round(rect.height || 124));
  if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
    canvas.width = Math.round(cssW * dpr);
    canvas.height = Math.round(cssH * dpr);
  }
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.save();
  ctx.scale(dpr, dpr);
  ctx.clearRect(0, 0, cssW, cssH);

  const report = state.transectReport;
  if (!report || !Array.isArray(report.points) || report.valid_count === 0) {
    ctx.fillStyle = "#8b949e";
    ctx.font = "12px sans-serif";
    ctx.fillText(
      report && report.valid_count === 0
        ? "剖面线经过区域无有效本地像元 (NoData)"
        : "点击地图上任意两点 A → B 生成定量空间断面曲线",
      16,
      cssH / 2
    );
    ctx.restore();
    readout?.classList.add("hidden");
    return;
  }

  const metric = $("sel-transect-metric")?.value || "band:0";
  const pts = report.points;
  const seriesList = [];
  if (metric === "rgb") {
    const count = Math.min(4, (report.band_names || []).length);
    for (let bi = 0; bi < count; bi += 1) {
      seriesList.push({
        label: report.band_names[bi] || `B${bi + 1}`,
        color: HIST_BAND_COLORS[bi % HIST_BAND_COLORS.length],
        getter: (p) => (p.valid && Array.isArray(p.bands) ? p.bands[bi] : null),
      });
    }
  } else if (metric === "sar_db") {
    seriesList.push({
      label: report.sar_db_unit || "dB",
      color: "#38bdf8",
      getter: (p) => (p.valid ? p.sar_db : null),
    });
  } else if (metric === "ndvi") {
    seriesList.push({
      label: "NDVI",
      color: "#22c55e",
      getter: (p) => (p.valid ? p.ndvi : null),
    });
  } else if (metric === "ndwi") {
    seriesList.push({
      label: "NDWI",
      color: "#06b6d4",
      getter: (p) => (p.valid ? p.ndwi : null),
    });
  } else {
    const bi = Number(metric.split(":")[1]) || 0;
    seriesList.push({
      label: report.band_names?.[bi] || `B${bi + 1}`,
      color: "#2f81f7",
      getter: (p) => (p.valid && Array.isArray(p.bands) ? p.bands[bi] : null),
    });
  }

  let minV = Infinity;
  let maxV = -Infinity;
  for (const s of seriesList) {
    for (const p of pts) {
      const v = s.getter(p);
      if (v != null && Number.isFinite(v)) {
        if (v < minV) minV = v;
        if (v > maxV) maxV = v;
      }
    }
  }
  if (!Number.isFinite(minV) || !Number.isFinite(maxV)) {
    minV = 0;
    maxV = 1;
  }
  if (Math.abs(maxV - minV) < 1e-6) {
    maxV = minV + 1;
  }

  if (summaryEl) {
    summaryEl.textContent = `总长 ${formatDistanceLabel(report.total_length_m)} · 有效 ${report.valid_count}/${report.step_count} 点 · 范围 ${formatHistNum(minV, false)} ~ ${formatHistNum(maxV, false)}`;
  }

  const padL = 44;
  const padR = 12;
  const padT = 10;
  const padB = 20;
  const plotW = cssW - padL - padR;
  const plotH = cssH - padT - padB;

  // 水平参考网格线
  ctx.strokeStyle = "rgba(128, 138, 152, 0.18)";
  ctx.fillStyle = "#8b949e";
  ctx.font = "10px monospace";
  ctx.lineWidth = 1;
  for (let g = 0; g <= 2; g += 1) {
    const ratio = g / 2;
    const gy = padT + ratio * plotH;
    const gv = maxV - ratio * (maxV - minV);
    ctx.beginPath();
    ctx.moveTo(padL, gy);
    ctx.lineTo(padL + plotW, gy);
    ctx.stroke();
    ctx.fillText(formatHistNum(gv, false), 4, gy + 3);
  }
  ctx.fillText("0 m", padL, cssH - 4);
  const endLbl = formatDistanceLabel(report.total_length_m);
  ctx.fillText(endLbl, padL + plotW - ctx.measureText(endLbl).width, cssH - 4);

  // 曲线绘制
  seriesList.forEach((s) => {
    ctx.beginPath();
    let penDown = false;
    let firstX = padL;
    let lastX = padL;
    pts.forEach((p, idx) => {
      const v = s.getter(p);
      if (v == null || !Number.isFinite(v)) {
        penDown = false;
        return;
      }
      const x = padL + (idx / Math.max(1, pts.length - 1)) * plotW;
      const y = padT + ((maxV - v) / (maxV - minV)) * plotH;
      if (!penDown) {
        ctx.moveTo(x, y);
        firstX = x;
        penDown = true;
      } else {
        ctx.lineTo(x, y);
      }
      lastX = x;
    });
    ctx.strokeStyle = s.color;
    ctx.lineWidth = 1.65;
    ctx.stroke();
    if (seriesList.length === 1 && lastX > firstX) {
      ctx.lineTo(lastX, padT + plotH);
      ctx.lineTo(firstX, padT + plotH);
      ctx.closePath();
      ctx.fillStyle = "rgba(56, 189, 248, 0.14)";
      ctx.fill();
    }
  });

  if (hoverIdx != null && hoverIdx >= 0 && hoverIdx < pts.length) {
    const hp = pts[hoverIdx];
    const hx = padL + (hoverIdx / Math.max(1, pts.length - 1)) * plotW;
    ctx.beginPath();
    ctx.moveTo(hx, padT);
    ctx.lineTo(hx, padT + plotH);
    ctx.strokeStyle = "#f2cc60";
    ctx.lineWidth = 1.2;
    ctx.stroke();

    const valParts = seriesList
      .map((s) => {
        const v = s.getter(hp);
        return v != null ? `${s.label}: ${formatHistNum(v, false)}` : null;
      })
      .filter(Boolean);
    if (readout) {
      readout.classList.remove("hidden");
      readout.textContent = `${formatDistanceLabel(hp.distance_m)} · ${
        valParts.length ? valParts.join(" | ") : "NoData"
      }`;
    }
  } else {
    readout?.classList.add("hidden");
  }

  ctx.restore();

  if (!canvas.__transectHoverBound) {
    canvas.__transectHoverBound = true;
    canvas.addEventListener("pointermove", (e) => {
      const rep = state.transectReport;
      if (!rep?.points?.length) return;
      const r = canvas.getBoundingClientRect();
      const xLocal = e.clientX - r.left - 44;
      const wPlot = Math.max(1, r.width - 56);
      const u = Math.min(1, Math.max(0, xLocal / wPlot));
      const idx = Math.round(u * (rep.points.length - 1));
      const pt = rep.points[idx];
      if (pt) {
        state.transectHoverPt = [pt.lon, pt.lat];
        syncEarthVectorScene();
      }
      renderTransectChart(idx);
    });
    canvas.addEventListener("pointerleave", () => {
      state.transectHoverPt = null;
      syncEarthVectorScene();
      renderTransectChart(null);
    });
  }
}

function buildMicroCrosshairFeatures(coords, armMetersHint = null) {
  if (!Array.isArray(coords) || coords.length !== 2) return [];
  const [lon, lat] = coords;
  const camHeight = getEarth()?.getView()?.height || 4_000;
  const armM = armMetersHint != null ? armMetersHint : Math.max(1.2, camHeight * 0.008);
  const armLat = Math.min(0.8, armM / 111_320);
  const cosLat = Math.max(0.2, Math.cos((lat * Math.PI) / 180));
  const armLon = armLat / cosLat;
  return [
    {
      type: "Feature",
      properties: { kind: "micro-point" },
      geometry: { type: "Point", coordinates: [lon, lat] },
    },
    {
      type: "Feature",
      properties: { kind: "micro-cross" },
      geometry: {
        type: "MultiLineString",
        coordinates: [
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

function buildProbeAndTransectVectorLayers() {
  const out = [];
  if (Array.isArray(state.probePinCoords) && state.probePinCoords.length === 2) {
    out.push({
      path: "pixel-probe-pin",
      visible: true,
      style: {
        strokeColor: "#38bdf8",
        strokeOpacity: 0.98,
        fillColor: "#38bdf8",
        fillOpacity: 0.95,
      },
      data: {
        type: "FeatureCollection",
        features: buildMicroCrosshairFeatures(state.probePinCoords),
      },
    });
  }

  if (Array.isArray(state.transectCoords) && state.transectCoords.length >= 1) {
    const feats = [];
    if (state.transectCoords.length >= 2) {
      feats.push({
        type: "Feature",
        properties: { id: "transect:line" },
        geometry: {
          type: "LineString",
          coordinates: state.transectCoords,
        },
      });
    }
    state.transectCoords.forEach((pt, idx) => {
      feats.push({
        type: "Feature",
        properties: { id: `transect:pt:${idx}` },
        geometry: {
          type: "Point",
          coordinates: pt,
        },
      });
    });
    out.push({
      path: "spatial-transect-line",
      visible: true,
      style: {
        strokeColor: "#06b6d4",
        strokeOpacity: 0.98,
        fillColor: "#06b6d4",
        fillOpacity: 1.0,
      },
      data: {
        type: "FeatureCollection",
        features: feats,
      },
    });
  }

  if (Array.isArray(state.transectHoverPt) && state.transectHoverPt.length === 2) {
    const lineLenM = Number(state.transectReport?.total_length_m) || 200;
    const tickArmM = Math.max(1.0, Math.min(2500, lineLenM * 0.018));
    out.push({
      path: "spatial-transect-cursor",
      visible: true,
      style: {
        strokeColor: "#f2cc60",
        strokeOpacity: 1.0,
        fillColor: "#f2cc60",
        fillOpacity: 1.0,
      },
      data: {
        type: "FeatureCollection",
        features: buildMicroCrosshairFeatures(state.transectHoverPt, tickArmM),
      },
    });
  }
  return out;
}

// ---------------- 启动入口 ----------------

initMap();
bindEvents();
ensureGlobalLabelCatalogLoaded();
consumeOidcCallbackQueryNotice();
renderLiveIngestPipelineTopology(null);
refreshHealthAndAuth();
loadDictionary();
syncIngestPollingMode();
runSearch({ isInitialLoad: true });
