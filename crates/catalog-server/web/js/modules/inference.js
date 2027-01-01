// =============================================================================
// ImageBot 独立一级模块：「AI 解译」任务工作台、Anatomy 流水线与在线图斑修编
// (js/modules/inference.js)
// =============================================================================

import {
  $,
  escapeHtml,
  formatBytes,
  parseFlexibleDateTimeParts,
} from "../core/utils.js";
import { updateInlineClearVisibility } from "./date_picker.js";

export function initInferenceModule(ctx) {
  const {
    state,
    getIcons,
    openModal,
    closeModal,
    showToast,
    showConfirmDialog,
    switchTab,
    activateDatasetMosaic,
    applyActiveRasterLayers,
    buildCompactPaginationHtml,
    fetchViewportInferenceAssetFeatures,
    flyEarthToBbox,
    formatCompactAreaKm2,
    formatSceneAcqDateTitle,
    openStandaloneCreateDatasetModal,
    renderDatasetInspectorInferencesPane,
    setDrawAoiMode,
    syncEarthVectorScene,
    toggleDatasetAssetOverlay,
  } = ctx;

  const DS_EYE_ON_ICON = getIcons().on;
  const DS_EYE_OFF_ICON = getIcons().off;

// 独立一级模块：「AI 解译」项目工作台与 PostGIS 在线图斑修编
// ============================================================================

async function apiJson(url, { method = "GET", body = undefined, headers = {} } = {}) {
  const init = {
    method,
    credentials: "same-origin",
    headers: { ...headers },
  };
  if (body !== undefined) {
    init.headers["Content-Type"] = "application/json";
    init.body = typeof body === "string" ? body : JSON.stringify(body);
  }
  const resp = await fetch(url, init);
  const text = await resp.text();
  let data = {};
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      data = { error: text };
    }
  }
  if (!resp.ok) {
    throw new Error(data.error || data.message || `HTTP ${resp.status}`);
  }
  return data;
}

function infBboxIntersects(a, b) {
  if (!Array.isArray(a) || a.length !== 4 || !Array.isArray(b) || b.length !== 4) return false;
  return !(a[2] < b[0] || a[0] > b[2] || a[3] < b[1] || a[1] > b[3]);
}

function getInferenceClassCandidates(assetId, currentClassName = "") {
  const set = new Set();
  if (currentClassName) set.add(String(currentClassName));
  const cache = state.dsAssetVectorCache?.get?.(assetId);
  const feats = Array.isArray(cache?.geojson?.features) ? cache.geojson.features : [];
  for (const f of feats) {
    const cn = f?.properties?.class_name || f?.properties?.label;
    if (cn) set.add(String(cn));
    if (set.size >= 24) break;
  }
  for (const def of ["耕地", "建筑物", "道路", "水体", "林地", "草地", "大棚", "变化区域", "farmland"]) {
    set.add(def);
  }
  return Array.from(set);
}

async function ensureInfModelsLoaded() {
  if (Array.isArray(state.infModelsCache) && state.infModelsCache.length > 0) {
    return state.infModelsCache;
  }
  try {
    const data = await apiJson("/api/v1/ai-models");
    const active = (Array.isArray(data.models) ? data.models : []).filter(
      (m) => !m.status || m.status === "ACTIVE"
    );
    active.sort(
      (a, b) => (a.source_kind === "TRAINED" ? -1 : 1) - (b.source_kind === "TRAINED" ? -1 : 1)
    );
    state.infModelsCache = active;
  } catch {}
  return state.infModelsCache || [];
}

function resolveInfModelCategoryLabel(taskTypeRaw, modelId, modelCode, modelName) {
  let tt = String(taskTypeRaw || "").trim().toLowerCase();
  if (!tt && Array.isArray(state.infModelsCache)) {
    const m = state.infModelsCache.find(
      (x) =>
        (modelId && x.model_id === modelId) ||
        (modelCode && x.code === modelCode) ||
        (modelName && x.name === modelName)
    );
    if (m?.task_type) tt = String(m.task_type).trim().toLowerCase();
  }
  if (!tt) {
    const hay = `${modelCode || ""} ${modelName || ""}`.toLowerCase();
    if (/变化|change|bi-?temporal|cd\b/.test(hay)) tt = "change_detection";
    else if (/检测|yolo|obb|detect/.test(hay)) tt = "detection";
    else if (/分类|classif|eurosat|scene/.test(hay)) tt = "classification";
    else if (/分割|seg|ftw|sam|unet|deeplab|upernet/.test(hay)) tt = "segmentation";
  }
  const map = {
    segmentation: "地物分割",
    detection: "目标检测",
    change_detection: "变化检测",
    classification: "场景分类",
  };
  return map[tt] || (tt ? tt : "AI 解译");
}

function formatInfMmDd(isoOrDate) {
  const dt = isoOrDate ? new Date(isoOrDate) : new Date();
  if (Number.isNaN(dt.getTime())) return "";
  const mm = String(dt.getMonth() + 1).padStart(2, "0");
  const dd = String(dt.getDate()).padStart(2, "0");
  return `${mm}-${dd}`;
}

function formatInfJobDisplayTitle(job, { draft = null, dsNameFallback = "" } = {}) {
  const isDraft = !job && Boolean(draft);
  const mmdd = formatInfMmDd(isDraft ? new Date() : job?.created_at || job?.finished_at);
  const d1Code = isDraft ? draft.d1Code || "" : job?.dataset_code || "";
  const dsMeta = d1Code ? resolveInfDatasetMeta(d1Code) : null;
  const dsName = isDraft
    ? draft.d1Name || dsMeta?.name || dsNameFallback || d1Code || ""
    : dsMeta?.name || dsNameFallback || d1Code || "";
  const catLabel = resolveInfModelCategoryLabel(
    isDraft ? draft.taskType : job?.task_type || job?.params?.task_type,
    isDraft ? draft.modelId : job?.model_id,
    isDraft ? "" : job?.model_code,
    isDraft ? draft.modelName : job?.model_name
  );
  const parts = [mmdd, dsName, catLabel].filter(Boolean);
  return parts.length > 0 ? parts.join(" ") : "AI 解译流水线";
}

async function loadLinkedInferenceProjectsForDataset(datasetCode) {
  if (!datasetCode || !state.authenticated) {
    state.dsLinkedInfProjects = [];
    state.dsLinkedInfAssets = [];
    return;
  }
  try {
    const [data] = await Promise.all([
      apiJson(`/api/v1/ai-inference/jobs?dataset_code=${encodeURIComponent(datasetCode)}&limit=200`),
      ensureInfModelsLoaded(),
    ]);
    if (state.activeMosaicDatasetCode !== datasetCode) return;
    state.dsLinkedInfProjects = Array.isArray(data.jobs) ? data.jobs : [];
    state.dsLinkedInfAssets = Array.isArray(data.assets) ? data.assets : [];
    state.dsLinkedInfProjectsCode = datasetCode;
    state.dsLinkedInfPage = 1;
    updateDatasetSampleAndInferenceTabCounts();
    renderDatasetInspectorInferencesPane();
  } catch (err) {
    console.warn("[loadLinkedInferenceProjectsForDataset]", err);
  }
}

function bindDatasetLinkedInfProjClicks(listEl, datasetCode) {
  if (!listEl) return;
  listEl.querySelector("#btn-ds-create-linked-inf-proj")?.addEventListener("click", async (e) => {
    e.stopPropagation();
    if (!state.authenticated) {
      showToast("请先登录账号以进入 AI 解译工作台");
      openModal("modal-login");
      return;
    }
    switchTab("inference");
    await ensureInfDatasetsLoaded();
    openInfPipelineWindow({ draft: createInfDraftFromBase({ d1Code: datasetCode }) });
  });
  listEl.querySelectorAll("[data-jump-inf-job]").forEach((row) => {
    row.addEventListener("click", async () => {
      const jid = row.dataset.jumpInfJob;
      if (!jid) return;
      if (!state.authenticated) {
        state.pendingTabAfterLogin = "inference";
        showToast("请先登录账号以进入 AI 解译工作台");
        openModal("modal-login");
        return;
      }
      switchTab("inference");
      await loadInferenceWorkbenchJobs();
      await openInferenceJobCard(jid, { focusMap: true });
    });
  });
}

async function loadInferenceWorkbenchJobs({ autoShowAssetId = null } = {}) {
  if (!state.authenticated) return;
  try {
    await Promise.all([ensureInfDatasetsLoaded(), ensureInfModelsLoaded()]);
    const data = await apiJson("/api/v1/ai-inference/jobs?limit=100");
    state.activeInferenceProjectJobs = Array.isArray(data.jobs) ? data.jobs : [];
    state.activeInferenceProjectAssets = Array.isArray(data.assets) ? data.assets : [];
    state.dsAssets = state.activeInferenceProjectAssets.slice();
    if (autoShowAssetId) {
      const a = state.activeInferenceProjectAssets.find((x) => x.asset_id === autoShowAssetId);
      const j = state.activeInferenceProjectJobs.find((x) => x.result_asset_id === autoShowAssetId);
      if (j?.dataset_code && state.activeMosaicDatasetCode !== j.dataset_code) {
        await activateDatasetMosaic(j.dataset_code, {
          preserveCamera: false,
          silent: false,
          forInferenceProject: true,
        });
        state.dsAssets = state.activeInferenceProjectAssets.slice();
      }
      if (a) {
        await toggleDatasetAssetOverlay(a.asset_id, { forceOn: true, silent: true });
      }
    }
    renderInferenceProjectPipelineList();
    if (!$("modal-inf-pipeline")?.classList.contains("hidden")) {
      renderInfPipelineWindow();
    }
    applyActiveRasterLayers();
    syncEarthVectorScene();
  } catch (err) {
    console.warn("[loadInferenceWorkbenchJobs]", err);
  }
}

async function refreshActiveInferenceProject({ autoShowAssetId = null } = {}) {
  return loadInferenceWorkbenchJobs({ autoShowAssetId });
}

function handleActiveInferenceProjectRealtimeEvent(p) {
  const jobs = Array.isArray(state.activeInferenceProjectJobs)
    ? state.activeInferenceProjectJobs.slice()
    : [];
  const idx = jobs.findIndex((j) => j.job_id === p.job_id);
  const patch = {
    job_id: p.job_id,
    dataset_code: p.dataset_code || jobs[idx]?.dataset_code || "",
    compare_dataset_code: p.compare_dataset_code || jobs[idx]?.compare_dataset_code || null,
    model_id: p.model_id || jobs[idx]?.model_id || "",
    model_name: p.model_name || jobs[idx]?.model_name || "AI 模型",
    params: p.params || jobs[idx]?.params || {},
    status: p.status || jobs[idx]?.status || "RUNNING",
    progress_pct: p.progress_pct != null ? Number(p.progress_pct) : jobs[idx]?.progress_pct || 0,
    processed_tiles: p.processed_tiles != null ? Number(p.processed_tiles) : jobs[idx]?.processed_tiles || 0,
    total_tiles: p.total_tiles != null ? Number(p.total_tiles) : jobs[idx]?.total_tiles || 0,
    detected_count: p.detected_count != null ? Number(p.detected_count) : jobs[idx]?.detected_count || 0,
    error_message: p.error_message || null,
    created_at: jobs[idx]?.created_at || new Date().toISOString(),
  };
  if (idx >= 0) {
    jobs[idx] = { ...jobs[idx], ...patch };
  } else {
    jobs.unshift(patch);
  }
  state.activeInferenceProjectJobs = jobs;
  renderInferenceProjectJobsBox();
  if (p.status === "COMPLETED") {
    loadInferenceWorkbenchJobs({ autoShowAssetId: p.asset_id || null });
  }
}

function renderInferenceProjectJobsBox() {
  renderInferenceProjectPipelineList();
  if (!$("modal-inf-pipeline")?.classList.contains("hidden")) {
    renderInfPipelineWindow();
  }
}

function resolveInfDatasetMeta(code) {
  if (!code) return null;
  const all = Array.isArray(state.datasetsAll) ? state.datasetsAll : [];
  return all.find((d) => d && d.code === code) || null;
}

function formatInfGsdShort(gsd) {
  const n = Number(gsd);
  if (!Number.isFinite(n) || n <= 0) return "";
  return n >= 10 ? `${n.toFixed(0)}m` : n >= 1 ? `${Number(n.toFixed(1))}m` : `${n.toFixed(2)}m`;
}

function createInfDraftFromBase(base = {}) {
  const proj = state.activeInferenceProject;
  const d1Code = base.d1Code || proj?.dataset_code || state.activeMosaicDatasetCode || "";
  const d1Meta = resolveInfDatasetMeta(d1Code);
  const d2Code = base.d2Code != null ? base.d2Code : proj?.compare_dataset_code || "";
  const d2Meta = resolveInfDatasetMeta(d2Code);
  const d1ActiveInfo =
    d1Code && state.activeMosaicDatasetCode === d1Code ? state.activeMosaicInfo : null;
  const d1AoiGeom = d1Meta?.aoi_geojson || d1ActiveInfo?.aoiGeojson || null;
  const hasD1Region = Boolean(
    computeInfGeoJsonBbox(d1AoiGeom) || d1Meta?.region_name || d1ActiveInfo?.regionName
  );
  return {
    d1Code,
    d1Name:
      base.d1Name ||
      d1Meta?.name ||
      d1ActiveInfo?.name ||
      (d1Code === proj?.dataset_code ? proj?.dataset_name : "") ||
      d1Code ||
      "",
    d1Gsd: base.d1Gsd || formatInfGsdShort(d1Meta?.gsd_min_m || d1Meta?.gsd_m),
    d2Code: d2Code || "",
    d2Name:
      base.d2Name ||
      d2Meta?.name ||
      (d2Code && d2Code === proj?.compare_dataset_code ? proj?.compare_dataset_name : "") ||
      d2Code ||
      "",
    d2Gsd: base.d2Gsd || formatInfGsdShort(d2Meta?.gsd_min_m || d2Meta?.gsd_m),
    aoiMode: base.aoiMode || (!d1Code || hasD1Region ? "dataset_region" : "viewport"),
    aoiBbox: Array.isArray(base.aoiBbox) && base.aoiBbox.length === 4 ? base.aoiBbox : null,
    modelId: base.modelId || proj?.default_model_id || "",
    modelName: base.modelName || proj?.default_model_name || "",
    gsdMode: base.gsdMode || "model_gsd",
    patchSize: Number(base.patchSize) || 512,
    overlapPx: base.overlapPx != null ? Number(base.overlapPx) : 64,
    threshold: base.threshold != null ? Number(base.threshold) : 0.45,
    title: base.title || "",
    submitting: false,
  };
}

function getInfAoiLabel(aoiMode) {
  if (aoiMode === "custom_bbox") return "框选 AOI";
  if (aoiMode === "dataset_region") return "行政区划";
  if (aoiMode === "full_dataset") return "全幅面";
  return "当前视野";
}

function computeInfGeoJsonBbox(geom) {
  if (!geom) return null;
  let minLon = Infinity;
  let minLat = Infinity;
  let maxLon = -Infinity;
  let maxLat = -Infinity;
  const walk = (node) => {
    if (!node) return;
    if (Array.isArray(node)) {
      if (node.length >= 2 && typeof node[0] === "number" && typeof node[1] === "number") {
        if (node[0] < minLon) minLon = node[0];
        if (node[0] > maxLon) maxLon = node[0];
        if (node[1] < minLat) minLat = node[1];
        if (node[1] > maxLat) maxLat = node[1];
        return;
      }
      for (const item of node) walk(item);
      return;
    }
    if (typeof node === "object") {
      if (node.coordinates) walk(node.coordinates);
      if (node.geometry) walk(node.geometry);
      if (Array.isArray(node.features)) walk(node.features);
      if (Array.isArray(node.geometries)) walk(node.geometries);
    }
  };
  walk(geom);
  if (!Number.isFinite(minLon) || !Number.isFinite(maxLon) || maxLon <= minLon || maxLat <= minLat) {
    return null;
  }
  return [minLon, minLat, maxLon, maxLat];
}

function buildInfPipeArrowsSvg() {
  return `<svg class="inf-pipe-arrows-svg" viewBox="0 0 24 92" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M1 14 C11 14, 12 36, 22 41" />
    <path d="M1 46 L22 46" />
    <path d="M1 78 C11 78, 12 56, 22 51" />
    <path d="M18.5 37.5 L22.5 41 L18.2 43.2" />
    <path d="M18.8 43.4 L22.5 46 L18.8 48.6" />
    <path d="M18.2 48.8 L22.5 51 L18.5 54.5" />
  </svg>`;
}

function renderInferenceProjectPipelineList() {
  const listEl = $("inf-proj-pipeline-list");
  if (!listEl) return;

  const allJobs = Array.isArray(state.activeInferenceProjectJobs) ? state.activeInferenceProjectJobs : [];
  const assets = Array.isArray(state.activeInferenceProjectAssets) ? state.activeInferenceProjectAssets : [];
  const assetById = new Map(assets.map((a) => [a.asset_id, a]));

  const q = String($("inf-jobs-query")?.value || "").trim().toLowerCase();
  const sf = state.infJobStatusFilter || "all";
  const jobs = allJobs.filter((j) => {
    if (sf === "running" && j.status !== "RUNNING" && j.status !== "QUEUED") return false;
    if (sf === "done" && j.status !== "COMPLETED") return false;
    if (!q) return true;
    const asset = j.result_asset_id ? assetById.get(j.result_asset_id) : null;
    const dsMeta = resolveInfDatasetMeta(j.dataset_code);
    const dispTitle = formatInfJobDisplayTitle(j);
    return `${dispTitle} ${j.model_name || ""} ${j.dataset_code || ""} ${dsMeta?.name || ""} ${asset?.title || ""}`
      .toLowerCase()
      .includes(q);
  });

  const pagWrap = $("inf-jobs-pagination");
  const pageInfoEl = $("inf-jobs-page-info");
  const pageCtrlEl = $("inf-jobs-page-controls");

  if (jobs.length === 0) {
    listEl.innerHTML = `<div class="ds-empty-note">${
      allJobs.length === 0
        ? "暂无解译任务，点击标题右侧「+ 新建解译任务」打开可拖动 AI 解译流水线窗口即可开始提取。"
        : "没有匹配当前过滤条件的解译任务。"
    }</div>`;
    pagWrap?.classList.add("hidden");
    return;
  }

  const pageSize = state.infJobsPageSize || 6;
  const totalPages = Math.max(1, Math.ceil(jobs.length / pageSize));
  if (!Number.isFinite(state.infJobsPage) || state.infJobsPage < 1) state.infJobsPage = 1;
  if (state.infJobsPage > totalPages) state.infJobsPage = totalPages;
  const startIdx = (state.infJobsPage - 1) * pageSize;
  const pageSlice = jobs.slice(startIdx, startIdx + pageSize);

  listEl.innerHTML = pageSlice
    .map((j) => {
      const asset = j.result_asset_id ? assetById.get(j.result_asset_id) || null : null;
      const isDone = j.status === "COMPLETED";
      const isRun = j.status === "RUNNING" || j.status === "QUEUED";
      const pct = isDone ? 100 : Math.max(0, Math.min(100, Math.round(Number(j.progress_pct || 0))));
      const featCount =
        asset && asset.feature_count != null ? Number(asset.feature_count) : Number(j.detected_count || 0);
      const isOn = Boolean(asset && state.dsVisibleAssetIds.has(asset.asset_id));
      const isEditing = Boolean(asset && state.infEditMode && state.infEditAssetId === asset.asset_id);
      const pipeWinOpen = !$("modal-inf-pipeline")?.classList.contains("hidden");
      const isPipeActive = Boolean(pipeWinOpen && state.infPipelineModalJobId === j.job_id);
      const d1Code = j.dataset_code || "";
      const d2Code = j.compare_dataset_code || j.params?.compare_dataset_code || "";
      const dsMeta = resolveInfDatasetMeta(d1Code);
      const dsLabel = dsMeta?.name || d1Code || "";
      const d2Meta = d2Code ? resolveInfDatasetMeta(d2Code) : null;
      const d2Label = d2Meta?.name || d2Code || "";
      const isD1Active = Boolean(d1Code && state.activeMosaicDatasetCode === d1Code);
      const isD2Active = Boolean(d2Code && state.activeMosaicDatasetCode === d2Code);
      const statusBadge = isDone
        ? `<span class="ds-badge-mini" style="color:var(--ok,#1a7f37)">完成 100%</span>`
        : isRun
          ? `<span class="ds-badge-mini is-model">${j.status === "QUEUED" ? "排队中" : `进行中 ${pct}%`}</span>`
          : `<span class="ds-badge-mini" style="color:var(--danger)">${j.status === "CANCELLED" ? "已取消" : "失败"}</span>`;
      const detailParts = [
        `${featCount} 目标`,
        asset?.area_km2 ? formatCompactAreaKm2(asset.area_km2) : null,
        formatSceneAcqDateTitle(j.finished_at || j.created_at),
      ].filter(Boolean);
      const exportCode = j.dataset_code || state.activeMosaicDatasetCode || "";
      const jobDisplayTitle = formatInfJobDisplayTitle(j);
      const isSelected = Boolean(state.infSelectedJobId && state.infSelectedJobId === j.job_id);

      return `<div class="ds-infer-row${isOn ? " is-visible-layer" : ""}${
        isSelected ? " is-selected" : ""
      }" data-inf-job-focus="${escapeHtml(
        j.job_id
      )}" style="cursor:pointer" title="点击切换到该任务的影像数据集并定位至对应行政区划位置">
        ${
          asset
            ? `<button type="button" class="ds-eye-btn${isOn ? " is-on" : ""}" data-inf-asset-toggle="${escapeHtml(
                asset.asset_id
              )}" data-inf-job-ds="${escapeHtml(j.dataset_code || "")}" title="${
                isOn ? "隐藏叠加图层" : "在三维地球上叠加预览"
              }">${isOn ? DS_EYE_ON_ICON : DS_EYE_OFF_ICON}</button>`
            : ""
        }
        <div class="ds-infer-main">
          <div class="ds-infer-head">
            <span class="ds-infer-title" title="${escapeHtml(jobDisplayTitle)}">${escapeHtml(
              jobDisplayTitle
            )}</span>
            <div class="ds-row-actions">
              <button type="button" class="ds-sort-pill${
                isPipeActive ? " is-accent-pill" : ""
              }" data-toggle-inf-pipe-job="${escapeHtml(
                j.job_id
              )}" title="${isPipeActive ? "再次点击隐藏解译流水线窗口" : "显示该任务的解译流水线窗口"}">流水线</button>
              ${
                asset && asset.data_format === "VECTOR"
                  ? `<button type="button" class="ds-sort-pill${
                      isEditing ? " is-accent-pill" : ""
                    }" data-inf-asset-edit="${escapeHtml(asset.asset_id)}" data-inf-job-ds="${escapeHtml(
                      j.dataset_code || ""
                    )}">${isEditing ? "修编中" : "修编"}</button>`
                  : ""
              }
              ${
                asset && asset.data_format === "VECTOR" && exportCode
                  ? `<a class="ds-sort-pill" href="/api/v1/model/datasets/${encodeURIComponent(
                      exportCode
                    )}/assets/${encodeURIComponent(asset.asset_id)}/export?format=gpkg" download title="导出矢量成果 (GPKG)">导出</a>`
                  : ""
              }
              <button type="button" class="insp-icon-btn danger" data-inf-del-job="${escapeHtml(
                j.job_id
              )}" data-inf-del-asset="${escapeHtml(asset?.asset_id || "")}" data-inf-del-ds="${escapeHtml(
                exportCode
              )}" title="删除任务" aria-label="删除任务"><svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 4.2h11"/><path d="M6 4.2V2.8a.8.8 0 0 1 .8-.8h2.4a.8.8 0 0 1 .8.8v1.4"/><path d="M4.2 4.2l.7 9a1 1 0 0 0 1 .9h4.2a1 1 0 0 0 1-.9l.7-9"/><path d="M6.6 7v4.2M9.4 7v4.2"/></svg></button>
            </div>
          </div>
          <div class="ds-infer-tags">
            ${statusBadge}
            ${
              d1Code
                ? `<button type="button" class="ds-sort-pill${
                    isD1Active ? " is-accent-pill" : ""
                  }" data-inf-switch-ds="${escapeHtml(d1Code)}" data-inf-job-id="${escapeHtml(
                    j.job_id
                  )}" title="${
                    isD1Active
                      ? `地图当前正在显示 D1：${escapeHtml(dsLabel)}`
                      : `切换地图底图显示 D1：${escapeHtml(dsLabel)}`
                  }">D1 · ${escapeHtml(dsLabel)}</button>`
                : ""
            }
            ${
              d2Code
                ? `<button type="button" class="ds-sort-pill${
                    isD2Active ? " is-accent-pill" : ""
                  }" data-inf-switch-ds="${escapeHtml(d2Code)}" data-inf-job-id="${escapeHtml(
                    j.job_id
                  )}" title="${
                    isD2Active
                      ? `地图当前正在显示 D2：${escapeHtml(d2Label)}`
                      : `切换地图底图显示 D2：${escapeHtml(d2Label)}`
                  }">D2 · ${escapeHtml(d2Label)}</button>`
                : ""
            }
            ${j.model_name ? `<span class="ds-badge-mini is-model">${escapeHtml(j.model_name)}</span>` : ""}
          </div>
          <div class="ds-infer-sub-line">${escapeHtml(detailParts.join(" · "))}</div>
        </div>
      </div>`;
    })
    .join("");

  listEl.querySelectorAll("[data-inf-job-focus]").forEach((row) => {
    row.addEventListener("click", async (e) => {
      if (e.target.closest("button, a, input, select")) return;
      const jid = row.dataset.infJobFocus;
      if (!jid) return;
      await openInferenceJobCard(jid, { focusMap: true });
    });
  });
  listEl.querySelectorAll("[data-inf-switch-ds]").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const targetCode = btn.dataset.infSwitchDs;
      const jid = btn.dataset.infJobId;
      if (!targetCode) return;
      if (jid) {
        state.infSelectedJobId = jid;
        if (!$("modal-inf-pipeline")?.classList.contains("hidden")) {
          state.infPipelineModalJobId = jid;
        }
      }
      const job = allJobs.find((x) => x.job_id === jid);
      const jobD1 = job?.dataset_code || "";
      const jobD2 = job?.compare_dataset_code || job?.params?.compare_dataset_code || "";
      const samePair =
        state.activeMosaicDatasetCode === jobD1 ||
        (jobD2 && state.activeMosaicDatasetCode === jobD2);
      const savedAssets = Array.isArray(state.activeInferenceProjectAssets)
        ? state.activeInferenceProjectAssets.slice()
        : null;
      if (state.activeMosaicDatasetCode !== targetCode) {
        await activateDatasetMosaic(targetCode, {
          preserveCamera: Boolean(samePair),
          silent: false,
          forInferenceProject: true,
          preserveVectorAssets: true,
        });
        if (savedAssets && savedAssets.length > 0) {
          state.dsAssets = savedAssets;
        }
      }
      renderInferenceProjectPipelineList();
      if (!$("modal-inf-pipeline")?.classList.contains("hidden")) {
        renderInfPipelineWindow();
      }
      const meta = resolveInfDatasetMeta(targetCode);
      showToast(`已切换地图底图：${meta?.name || targetCode}`);
    });
  });
  listEl.querySelectorAll("[data-toggle-inf-pipe-job]").forEach((el) => {
    el.addEventListener("click", (e) => {
      e.stopPropagation();
      const jid = el.dataset.toggleInfPipeJob;
      state.infSelectedJobId = jid;
      const win = $("modal-inf-pipeline");
      const isOpenSame = Boolean(
        win && !win.classList.contains("hidden") && state.infPipelineModalJobId === jid
      );
      if (isOpenSame) {
        closeModal("modal-inf-pipeline");
      } else {
        openInfPipelineWindow({ jobId: jid });
        renderInferenceProjectPipelineList();
      }
    });
  });

  if (pagWrap && pageInfoEl && pageCtrlEl) {
    pagWrap.classList.remove("hidden");
    pageInfoEl.textContent =
      q || sf !== "all"
        ? `匹配 ${jobs.length} 个 · 第 ${state.infJobsPage}/${totalPages} 页`
        : `共 ${jobs.length} 个 · 第 ${state.infJobsPage}/${totalPages} 页`;
    pageCtrlEl.innerHTML = buildCompactPaginationHtml(
      state.infJobsPage,
      totalPages,
      "data-inf-jobs-page"
    );
    pageCtrlEl.querySelectorAll(".ds-page-btn").forEach((b) => {
      b.addEventListener("click", () => {
        const p = Number(b.dataset.infJobsPage);
        if (Number.isFinite(p) && p >= 1 && p <= totalPages) {
          state.infJobsPage = p;
          renderInferenceProjectPipelineList();
          const scroller = listEl.closest(".inspector-scroll");
          if (scroller) scroller.scrollTop = 0;
        }
      });
    });
  }
  listEl.querySelectorAll("[data-inf-asset-toggle]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const aid = btn.dataset.infAssetToggle;
      const dsCode = btn.dataset.infJobDs;
      const job = allJobs.find((x) => x.result_asset_id === aid);
      const jobD2 = job?.compare_dataset_code || job?.params?.compare_dataset_code || "";
      const alreadyOnJobBase = Boolean(
        (dsCode && state.activeMosaicDatasetCode === dsCode) ||
        (jobD2 && state.activeMosaicDatasetCode === jobD2)
      );
      if (dsCode && !alreadyOnJobBase) {
        await activateDatasetMosaic(dsCode, {
          preserveCamera: false,
          silent: false,
          forInferenceProject: true,
          preserveVectorAssets: true,
        });
        state.dsAssets = state.activeInferenceProjectAssets.slice();
      }
      await toggleDatasetAssetOverlay(aid);
      renderInferenceProjectPipelineList();
      if (!$("modal-inf-pipeline")?.classList.contains("hidden")) renderInfPipelineWindow();
    });
  });
  listEl.querySelectorAll("[data-inf-asset-edit]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const aid = btn.dataset.infAssetEdit;
      const dsCode = btn.dataset.infJobDs;
      const job = allJobs.find((x) => x.result_asset_id === aid);
      const jobD2 = job?.compare_dataset_code || job?.params?.compare_dataset_code || "";
      const alreadyOnJobBase = Boolean(
        (dsCode && state.activeMosaicDatasetCode === dsCode) ||
        (jobD2 && state.activeMosaicDatasetCode === jobD2)
      );
      if (dsCode && !alreadyOnJobBase) {
        await activateDatasetMosaic(dsCode, {
          preserveCamera: false,
          silent: false,
          forInferenceProject: true,
          preserveVectorAssets: true,
        });
        state.dsAssets = state.activeInferenceProjectAssets.slice();
      }
      if (state.infEditMode && state.infEditAssetId === aid) exitInfEditMode();
      else await enterInfEditMode(aid);
    });
  });
  listEl.querySelectorAll("[data-inf-del-job]").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.stopPropagation();
      const jid = btn.dataset.infDelJob;
      const aid = btn.dataset.infDelAsset;
      const delDs = btn.dataset.infDelDs;
      const job = allJobs.find((x) => x.job_id === jid);
      const asset = aid ? assetById.get(aid) : null;
      const dsMeta = resolveInfDatasetMeta(delDs);
      const jobTitle = asset?.title || job?.model_name || "AI 解译任务";
      const ok = await showConfirmDialog({
        title: "删除解译任务",
        targetHtml: `<strong>${escapeHtml(jobTitle)}</strong>${
          dsMeta?.name ? ` · ${escapeHtml(dsMeta.name)}` : ""
        }`,
        message:
          "确认删除该次解译任务记录、提取的全部矢量图斑及成果文件吗？此操作不可撤销（原始影像数据集与已采纳样本不受影响）。",
        confirmLabel: "确认删除",
        cancelLabel: "取消",
        danger: true,
      });
      if (!ok) return;
      try {
        await apiJson(`/api/v1/ai-inference/jobs/${encodeURIComponent(jid)}`, { method: "DELETE" });
        if (aid && delDs) {
          try {
            await apiJson(
              `/api/v1/model/datasets/${encodeURIComponent(delDs)}/assets/${encodeURIComponent(aid)}`,
              { method: "DELETE" }
            );
          } catch {}
          if (state.infEditAssetId === aid) exitInfEditMode({ silent: true });
          state.dsVisibleAssetIds.delete(aid);
        }
        if (state.infPipelineModalJobId === jid) $("modal-inf-pipeline")?.classList.add("hidden");
        if (state.infSelectedJobId === jid) {
          state.infSelectedJobId = null;
          $("inference-project-card")?.classList.add("hidden");
        }
        await loadInferenceWorkbenchJobs();
        showToast("已删除该解译任务");
      } catch (err) {
        showToast(`删除失败: ${err.message}`);
      }
    });
  });
  renderActiveInferenceJobCard();
}

function openInfJobPickerModal() {
  openModal("modal-inf-job-picker");
  loadInferenceWorkbenchJobs();
  setTimeout(() => $("inf-jobs-query")?.focus(), 40);
}

async function openInferenceJobCard(jid, { focusMap = true } = {}) {
  const allJobs = state.activeInferenceProjectJobs || [];
  const job = allJobs.find((x) => x.job_id === jid);
  if (!job) return;
  state.infSelectedJobId = jid;
  closeModal("modal-inf-job-picker");
  $("inference-project-card")?.classList.remove("hidden");
  const pipeOpen = !$("modal-inf-pipeline")?.classList.contains("hidden");
  if (pipeOpen) {
    state.infPipelineModalJobId = jid;
    renderInfPipelineWindow();
  }
  renderActiveInferenceJobCard();
  if (focusMap) {
    const dsCode = job.dataset_code || "";
    const d2Code = job.compare_dataset_code || job.params?.compare_dataset_code || "";
    const dsMeta = resolveInfDatasetMeta(dsCode);
    const savedAssets = Array.isArray(state.activeInferenceProjectAssets)
      ? state.activeInferenceProjectAssets.slice()
      : null;
    const alreadyOnJobBase = Boolean(
      (dsCode && state.activeMosaicDatasetCode === dsCode) ||
      (d2Code && state.activeMosaicDatasetCode === d2Code)
    );
    if (dsCode && !alreadyOnJobBase) {
      await activateDatasetMosaic(dsCode, {
        preserveCamera: false,
        silent: false,
        forInferenceProject: true,
        preserveVectorAssets: true,
      });
      if (savedAssets && savedAssets.length > 0) {
        state.dsAssets = savedAssets;
      }
    }
    const targetBbox =
      (dsCode && state.activeMosaicDatasetCode === dsCode ? state.activeMosaicInfo?.regionBbox : null) ||
      computeInfGeoJsonBbox(dsMeta?.aoi_geojson) ||
      (Array.isArray(job.params?.aoi_bbox) && job.params.aoi_bbox.length === 4 ? job.params.aoi_bbox : null) ||
      (dsCode && state.activeMosaicDatasetCode === dsCode ? state.activeMosaicDatasetBbox : null) ||
      (Array.isArray(dsMeta?.bbox) && dsMeta.bbox.length === 4 ? dsMeta.bbox : null);
    if (targetBbox) {
      flyEarthToBbox(targetBbox, { padFactor: 1.45 });
    }
    if (job.result_asset_id && !state.dsVisibleAssetIds.has(job.result_asset_id)) {
      await toggleDatasetAssetOverlay(job.result_asset_id, { forceOn: true, silent: true });
    }
    renderActiveInferenceJobCard();
    if (!$("modal-inf-pipeline")?.classList.contains("hidden")) {
      renderInfPipelineWindow();
    }
  }
}

function renderActiveInferenceJobCard() {
  const card = $("inference-project-card");
  const bodyEl = $("inf-job-card-body");
  if (!card || !bodyEl) return;
  const allJobs = state.activeInferenceProjectJobs || [];
  const job = state.infSelectedJobId ? allJobs.find((x) => x.job_id === state.infSelectedJobId) : null;
  if (!job) {
    bodyEl.innerHTML = `<div class="empty-hint">请点击顶部「打开解译任务」选择任务</div>`;
    return;
  }
  const assets = state.activeInferenceProjectAssets || [];
  const asset = job.result_asset_id ? assets.find((a) => a.asset_id === job.result_asset_id) || null : null;
  const isDone = job.status === "COMPLETED";
  const isRun = job.status === "RUNNING" || job.status === "QUEUED";
  const pct = isDone ? 100 : Math.max(0, Math.min(100, Math.round(Number(job.progress_pct || 0))));
  const featCount =
    asset && asset.feature_count != null ? Number(asset.feature_count) : Number(job.detected_count || 0);
  const isOn = Boolean(asset && state.dsVisibleAssetIds.has(asset.asset_id));
  const isEditing = Boolean(asset && state.infEditMode && state.infEditAssetId === asset.asset_id);
  const pipeWinOpen = !$("modal-inf-pipeline")?.classList.contains("hidden");
  const isPipeActive = Boolean(pipeWinOpen && state.infPipelineModalJobId === job.job_id);
  const d1Code = job.dataset_code || "";
  const d2Code = job.compare_dataset_code || job.params?.compare_dataset_code || "";
  const dsMeta = resolveInfDatasetMeta(d1Code);
  const dsLabel = dsMeta?.name || d1Code || "—";
  const d2Meta = d2Code ? resolveInfDatasetMeta(d2Code) : null;
  const d2Label = d2Meta?.name || d2Code || "";
  const isD1Active = Boolean(d1Code && state.activeMosaicDatasetCode === d1Code);
  const isD2Active = Boolean(d2Code && state.activeMosaicDatasetCode === d2Code);
  const p = job.params || {};
  const exportCode = job.dataset_code || state.activeMosaicDatasetCode || "";
  const jobDisplayTitle = formatInfJobDisplayTitle(job);
  const catLabel = resolveInfModelCategoryLabel(
    job.task_type || p.task_type,
    job.model_id,
    job.model_code,
    job.model_name
  );
  const ttRaw = String(job.task_type || p.task_type || "segmentation").toLowerCase();
  const badgeEl = $("inf-job-card-type-badge");
  if (badgeEl) {
    badgeEl.textContent = catLabel;
    badgeEl.className = `ds-proj-task-badge is-${
      ["segmentation", "detection", "change_detection", "classification"].includes(ttRaw)
        ? ttRaw
        : "segmentation"
    }`;
  }
  if ($("inf-proj-card-title")) {
    $("inf-proj-card-title").textContent = jobDisplayTitle;
    $("inf-proj-card-title").title = jobDisplayTitle;
  }

  const statusBadge = isDone
    ? `<span class="ds-badge-mini" style="color:var(--ok,#1a7f37)">完成 100%</span>`
    : isRun
      ? `<span class="ds-badge-mini is-model">${job.status === "QUEUED" ? "排队中" : `进行中 ${pct}%`}</span>`
      : `<span class="ds-badge-mini" style="color:var(--danger)">${job.status === "CANCELLED" ? "已取消" : "失败"}</span>`;
  const timeText = formatSceneAcqDateTitle(job.finished_at || job.created_at) || "—";
  const areaText = asset?.area_km2 ? formatCompactAreaKm2(asset.area_km2) : "—";
  const paramSummary = [
    `切片 ${p.patch_size || 1024}px`,
    `重叠 ${p.overlap_px || 128}px`,
    `阈值 ${p.threshold != null ? p.threshold : 0.45}`,
  ].join(" · ");

  bodyEl.innerHTML = `
    <div class="inf-job-card-actions">
      ${
        asset
          ? `<button type="button" class="btn${isOn ? " primary" : ""}" id="btn-inf-card-toggle-overlay" title="${
              isOn ? "隐藏叠加矢量结果" : "在三维地球上叠加预览结果"
            }">${isOn ? DS_EYE_ON_ICON : DS_EYE_OFF_ICON}<span>${isOn ? "已叠加" : "预览结果"}</span></button>`
          : ""
      }
      <button type="button" class="btn${isPipeActive ? " primary" : ""}" id="btn-inf-card-toggle-pipe" title="${
        isPipeActive ? "隐藏解译流水线窗口" : "打开该任务的解译流水线窗口"
      }">流水线</button>
      ${
        asset && asset.data_format === "VECTOR"
          ? `<button type="button" class="btn${isEditing ? " primary" : ""}" id="btn-inf-card-edit">${
              isEditing ? "退出修编" : "修编"
            }</button>`
          : ""
      }
      ${
        asset && asset.data_format === "VECTOR" && exportCode
          ? `<a class="btn" href="/api/v1/model/datasets/${encodeURIComponent(
              exportCode
            )}/assets/${encodeURIComponent(asset.asset_id)}/export?format=gpkg" download title="导出矢量成果 (GPKG)">导出</a>`
          : ""
      }
      <button type="button" class="insp-icon-btn danger" id="btn-inf-card-delete" title="删除任务" aria-label="删除任务"><svg viewBox="0 0 16 16" width="13.5" height="13.5" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 4.2h11"/><path d="M6 4.2V2.8a.8.8 0 0 1 .8-.8h2.4a.8.8 0 0 1 .8.8v1.4"/><path d="M4.2 4.2l.7 9a1 1 0 0 0 1 .9h4.2a1 1 0 0 0 1-.9l.7-9"/><path d="M6.6 7v4.2M9.4 7v4.2"/></svg></button>
    </div>
    ${
      isRun
        ? `<div class="inf-job-card-progress">
            <div class="inf-job-card-progress-track"><div class="inf-job-card-progress-fill" style="width:${pct}%"></div></div>
            <div class="muted-text" style="font-size:11px;display:flex;justify-content:space-between">
              <span>${escapeHtml(job.message || "正在推理计算…")}</span>
              <span>${job.processed_tiles || 0} / ${job.total_tiles || "?"} 切片</span>
            </div>
          </div>`
        : ""
    }
    <div class="inf-job-card-section is-first">
      <span class="inf-job-card-section-label">关联影像底图</span>
      <div class="ds-infer-tags">
        ${
          d1Code
            ? `<button type="button" class="ds-sort-pill${
                isD1Active ? " is-accent-pill" : ""
              }" data-inf-card-switch-ds="${escapeHtml(d1Code)}" title="切换地图底图显示 D1：${escapeHtml(
                dsLabel
              )}">D1 · ${escapeHtml(dsLabel)}</button>`
            : ""
        }
        ${
          d2Code
            ? `<button type="button" class="ds-sort-pill${
                isD2Active ? " is-accent-pill" : ""
              }" data-inf-card-switch-ds="${escapeHtml(d2Code)}" title="切换地图底图显示 D2：${escapeHtml(
                d2Label
              )}">D2 · ${escapeHtml(d2Label)}</button>`
            : ""
        }
      </div>
    </div>
    <div class="inf-job-card-section">
      <div class="inf-job-kv-grid">
        <div class="inf-job-kv-item is-full">
          <span class="inf-job-kv-k">解译模型</span>
          <span class="inf-job-kv-v" title="${escapeHtml(job.model_name || "")}">${escapeHtml(
            job.model_name || "—"
          )}</span>
        </div>
        <div class="inf-job-kv-item">
          <span class="inf-job-kv-k">提取目标</span>
          <span class="inf-job-kv-v">${escapeHtml(String(featCount))} 个</span>
        </div>
        <div class="inf-job-kv-item">
          <span class="inf-job-kv-k">覆盖面积</span>
          <span class="inf-job-kv-v">${escapeHtml(areaText)}</span>
        </div>
        <div class="inf-job-kv-item is-full">
          <span class="inf-job-kv-k">推理参数</span>
          <span class="inf-job-kv-v" title="${escapeHtml(paramSummary)}">${escapeHtml(paramSummary)}</span>
        </div>
      </div>
    </div>
    <div class="inf-job-card-status-row">
      <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">${statusBadge}${
        job.worker_id ? `<span class="ds-badge-mini">${escapeHtml(job.worker_id)}</span>` : ""
      }</div>
      <span class="muted-text" style="font-size:11.5px">${escapeHtml(timeText)}</span>
    </div>
  `;

  bodyEl.querySelectorAll("[data-inf-card-switch-ds]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const targetCode = btn.dataset.infCardSwitchDs;
      if (!targetCode) return;
      const samePair =
        state.activeMosaicDatasetCode === d1Code ||
        (d2Code && state.activeMosaicDatasetCode === d2Code);
      const savedAssets = Array.isArray(state.activeInferenceProjectAssets)
        ? state.activeInferenceProjectAssets.slice()
        : null;
      if (state.activeMosaicDatasetCode !== targetCode) {
        await activateDatasetMosaic(targetCode, {
          preserveCamera: Boolean(samePair),
          silent: false,
          forInferenceProject: true,
          preserveVectorAssets: true,
        });
        if (savedAssets && savedAssets.length > 0) {
          state.dsAssets = savedAssets;
        }
      }
      renderActiveInferenceJobCard();
      if (!$("modal-inf-pipeline")?.classList.contains("hidden")) renderInfPipelineWindow();
      const meta = resolveInfDatasetMeta(targetCode);
      showToast(`已切换地图底图：${meta?.name || targetCode}`);
    });
  });

  bodyEl.querySelector("#btn-inf-card-toggle-overlay")?.addEventListener("click", async () => {
    if (!asset) return;
    await toggleDatasetAssetOverlay(asset.asset_id);
    renderActiveInferenceJobCard();
    if (!$("modal-inf-pipeline")?.classList.contains("hidden")) renderInfPipelineWindow();
  });

  bodyEl.querySelector("#btn-inf-card-toggle-pipe")?.addEventListener("click", () => {
    const win = $("modal-inf-pipeline");
    const isOpenSame = Boolean(
      win && !win.classList.contains("hidden") && state.infPipelineModalJobId === job.job_id
    );
    if (isOpenSame) {
      closeModal("modal-inf-pipeline");
      syncInfCardAndPipelineGeometry();
    } else {
      openInfPipelineWindow({ jobId: job.job_id });
    }
    renderActiveInferenceJobCard();
  });

  bodyEl.querySelector("#btn-inf-card-edit")?.addEventListener("click", async () => {
    if (!asset) return;
    if (state.infEditMode && state.infEditAssetId === asset.asset_id) {
      exitInfEditMode();
    } else {
      await enterInfEditMode(asset.asset_id);
    }
    renderActiveInferenceJobCard();
  });

  bodyEl.querySelector("#btn-inf-card-delete")?.addEventListener("click", async () => {
    const ok = await showConfirmDialog({
      title: "删除解译任务",
      targetHtml: `<strong>${escapeHtml(jobDisplayTitle)}</strong>${
        dsMeta?.name ? ` · ${escapeHtml(dsMeta.name)}` : ""
      }`,
      message:
        "确认删除该次解译任务记录、提取的全部矢量图斑及成果文件吗？此操作不可撤销（原始影像数据集与已采纳样本不受影响）。",
      confirmLabel: "确认删除",
      cancelLabel: "取消",
      danger: true,
    });
    if (!ok) return;
    try {
      await apiJson(`/api/v1/ai-inference/jobs/${encodeURIComponent(job.job_id)}`, { method: "DELETE" });
      if (asset?.asset_id && exportCode) {
        try {
          await apiJson(
            `/api/v1/model/datasets/${encodeURIComponent(exportCode)}/assets/${encodeURIComponent(asset.asset_id)}`,
            { method: "DELETE" }
          );
        } catch {}
        if (state.infEditAssetId === asset.asset_id) exitInfEditMode({ silent: true });
        state.dsVisibleAssetIds.delete(asset.asset_id);
      }
      if (state.infPipelineModalJobId === job.job_id) $("modal-inf-pipeline")?.classList.add("hidden");
      state.infSelectedJobId = null;
      $("inference-project-card")?.classList.add("hidden");
      await loadInferenceWorkbenchJobs();
      showToast("已删除该解译任务");
    } catch (err) {
      showToast(`删除失败: ${err.message}`);
    }
  });
  syncInfCardAndPipelineGeometry();
}

function syncInfCardAndPipelineGeometry() {
  const card = $("inference-project-card");
  const win = $("modal-inf-pipeline");
  const cardVisible = Boolean(card && !card.classList.contains("hidden"));
  const winVisible = Boolean(win && !win.classList.contains("hidden"));
  if (!winVisible) {
    if (card) card.style.height = "";
    if (win) win.style.height = "";
    return;
  }
  requestAnimationFrame(() => {
    if (!win || win.classList.contains("hidden")) {
      if (card) card.style.height = "";
      if (win) win.style.height = "";
      return;
    }
    if (card) card.style.height = "";
    win.style.height = "";
    if (!win.dataset.dragged) {
      const cardRect = cardVisible ? card.getBoundingClientRect() : null;
      const mapEl = document.querySelector(".map-wrap") || document.querySelector(".map-stage");
      const mapTop = mapEl ? Math.round(mapEl.getBoundingClientRect().top + 12) : 98;
      const targetTop = cardRect && cardRect.height > 0 ? Math.round(cardRect.top) : mapTop;
      const w = win.offsetWidth || 960;
      const defaultLeft = cardRect
        ? Math.min(window.innerWidth - w - 12, Math.round(cardRect.right + 12))
        : Math.max(422, Math.min(window.innerWidth - w - 12, Math.round((window.innerWidth - w) / 2)));
      win.style.top = `${Math.max(12, targetTop)}px`;
      win.style.left = `${Math.max(12, defaultLeft)}px`;
    }
    if (cardVisible) {
      const cardH = Math.ceil(card.getBoundingClientRect().height);
      const pipeH = Math.ceil(win.getBoundingClientRect().height);
      const targetH = Math.max(cardH, pipeH);
      if (targetH > 120) {
        card.style.height = `${targetH}px`;
        win.style.height = `${targetH}px`;
      }
    }
  });
}

function openInfPipelineWindow({ jobId = null, draft = null } = {}) {
  if (jobId) {
    state.infPipelineModalJobId = jobId;
  } else {
    state.infPipelineModalJobId = null;
    state.infDraftRun = draft || state.infDraftRun || createInfDraftFromBase();
  }
  const win = $("modal-inf-pipeline");
  if (win) {
    win.classList.remove("hidden");
  }
  renderInfPipelineWindow();
  syncInfCardAndPipelineGeometry();
}

function initInfPipelineWindowDrag() {
  const win = $("modal-inf-pipeline");
  const handle = $("inf-pipe-win-drag-handle");
  if (!win || !handle || handle.dataset.dragBound) return;
  handle.dataset.dragBound = "1";
  let dragging = false;
  let startX = 0;
  let startY = 0;
  let origLeft = 0;
  let origTop = 0;
  handle.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    if (e.target.closest("button, a, input, select")) return;
    dragging = true;
    const rect = win.getBoundingClientRect();
    startX = e.clientX;
    startY = e.clientY;
    origLeft = rect.left;
    origTop = rect.top;
    win.style.left = `${rect.left}px`;
    win.style.top = `${rect.top}px`;
    win.dataset.dragged = "1";
    handle.setPointerCapture?.(e.pointerId);
    e.preventDefault();
  });
  handle.addEventListener("pointermove", (e) => {
    if (!dragging) return;
    const dx = e.clientX - startX;
    const dy = e.clientY - startY;
    const maxL = Math.max(12, window.innerWidth - Math.min(win.offsetWidth || 760, window.innerWidth) - 12);
    const maxT = Math.max(56, window.innerHeight - 120);
    const nextL = Math.max(12, Math.min(maxL, origLeft + dx));
    const nextT = Math.max(56, Math.min(maxT, origTop + dy));
    win.style.left = `${nextL}px`;
    win.style.top = `${nextT}px`;
  });
  const endDrag = () => {
    dragging = false;
  };
  handle.addEventListener("pointerup", endDrag);
  handle.addEventListener("pointercancel", endDrag);
}

function renderInfPipelineWindow() {
  const stage = $("inf-pipeline-plate-stage");
  if (!stage) return;

  const jobs = Array.isArray(state.activeInferenceProjectJobs) ? state.activeInferenceProjectJobs : [];
  const assets = Array.isArray(state.activeInferenceProjectAssets) ? state.activeInferenceProjectAssets : [];
  const job = state.infPipelineModalJobId
    ? jobs.find((j) => j.job_id === state.infPipelineModalJobId) || null
    : null;
  const isDraft = !job;
  const d = isDraft ? state.infDraftRun || (state.infDraftRun = createInfDraftFromBase()) : null;
  const asset = job?.result_asset_id ? assets.find((a) => a.asset_id === job.result_asset_id) || null : null;

  const params = job?.params || {};
  const d1Code = isDraft ? d.d1Code : job.dataset_code || "";
  const d1Meta = resolveInfDatasetMeta(d1Code);
  const d1Name = isDraft
    ? d.d1Name || d1Code || "点击选择主数据集"
    : d1Meta?.name || d1Code || "未选择";
  const d1Gsd = formatInfGsdShort(d1Meta?.gsd_min_m || d1Meta?.gsd_m);
  const d1Sub = d1Code
    ? `${d1Meta?.item_count != null ? `${d1Meta.item_count} 景` : d1Code}${d1Gsd ? ` · ${d1Gsd}` : ""}`
    : "必选 · 点击打开选择框";

  const d2Code = isDraft ? d.d2Code : job.compare_dataset_code || params.compare_dataset_code || "";
  const d2Meta = resolveInfDatasetMeta(d2Code);
  const d2Name = d2Code
    ? (isDraft ? d.d2Name : d2Meta?.name) || d2Code
    : "未选择（单时相）";
  const d2Gsd = formatInfGsdShort(d2Meta?.gsd_min_m || d2Meta?.gsd_m);
  const d2Sub = d2Code
    ? `双时相${d2Gsd ? ` · ${d2Gsd}` : ""}`
    : "可选 · 双时相 FTW / 变化检测";

  const aoiMode = isDraft ? d.aoiMode : params.aoi_mode || "viewport";
  const aoiLabel = getInfAoiLabel(aoiMode);
  const aoiSub =
    aoiMode === "custom_bbox"
      ? "三维地球自定义拉框"
      : aoiMode === "dataset_region"
        ? d1Meta?.region_name ||
          (d1Code && state.activeMosaicDatasetCode === d1Code ? state.activeMosaicInfo?.regionName : "") ||
          (d1Code ? "主数据集关联行政区划" : "选定 D1 后自动绑定其行政区划")
        : aoiMode === "full_dataset"
          ? "主数据集完整空间范围"
          : "当前地球可视区域交集";

  const modelName = isDraft ? d.modelName || "点击选择 AI 模型" : job.model_name || "AI 模型";
  const modelReady = isDraft ? Boolean(d.modelId) : true;
  const gsdMode = isDraft ? d.gsdMode : params.gsd_mode || "model_gsd";
  const patchSize = isDraft ? d.patchSize : params.patch_size || 512;
  const overlapPx = isDraft ? d.overlapPx : params.overlap_px ?? 64;
  const threshold = isDraft ? Number(d.threshold ?? 0.45) : Number(params.threshold ?? 0.45);
  const paramSummary = `${patchSize}px · 重叠 ${overlapPx}px · 阈值 ${threshold.toFixed(2)}`;
  const paramMeta = gsdMode === "native_imagery" ? "按影像原生 GSD (1:1)" : "按模型训练 GSD 对齐";

  const isDone = Boolean(job && job.status === "COMPLETED");
  const isRunning = Boolean(job && (job.status === "RUNNING" || job.status === "QUEUED"));
  const isFailed = Boolean(job && (job.status === "FAILED" || job.status === "CANCELLED"));
  const pct = isDraft
    ? 0
    : isDone
      ? 100
      : Math.max(0, Math.min(100, Math.round(Number(job.progress_pct || 0))));
  const featCount = isDraft
    ? null
    : asset && asset.feature_count != null
      ? Number(asset.feature_count)
      : Number(job.detected_count || 0);
  const isOverlayOn = Boolean(asset && state.dsVisibleAssetIds.has(asset.asset_id));

  // 更新窗口顶栏标题、按钮与状态
  const pipeTitleEl = $("modal-inf-pipeline-title");
  if (pipeTitleEl) {
    const winTitle = isDraft
      ? d1Code || d.modelId
        ? formatInfJobDisplayTitle(null, { draft: d })
        : "AI 解译流水线"
      : formatInfJobDisplayTitle(job);
    pipeTitleEl.textContent = winTitle;
    pipeTitleEl.title = winTitle;
  }
  if ($("inf-pipe-win-run-tag")) {
    $("inf-pipe-win-run-tag").textContent = isDraft
      ? "新建任务"
      : job.run_number
        ? `Run #${job.run_number}`
        : "解译任务";
  }
  if ($("inf-pipe-win-proj-code")) {
    $("inf-pipe-win-proj-code").textContent = d1Code ? `数据集：${d1Name}` : "待选数据集";
  }
  const radarEl = $("inf-pipe-win-radar");
  if (radarEl) {
    radarEl.classList.toggle("is-watching", isRunning || isDone);
  }
  $("btn-inf-pipe-win-run")?.classList.toggle("hidden", !isDraft);
  if ($("btn-inf-pipe-win-run")) {
    $("btn-inf-pipe-win-run").disabled = Boolean(d?.submitting);
    $("btn-inf-pipe-win-run").textContent = d?.submitting ? "提交中…" : "开始解译";
  }
  $("btn-inf-pipe-win-stop")?.classList.toggle("hidden", !isRunning);
  $("btn-inf-pipe-win-clone")?.classList.toggle("hidden", isDraft);

  // 阶段 03 四步子芯片状态
  const stepState = (idx) => {
    if (isDone) return "is-done";
    if (!isRunning) return "";
    if (job.status === "QUEUED") return idx === 0 ? "is-active" : "";
    if (pct < 20) return idx === 0 ? "is-active" : "";
    if (pct < 82) return idx === 0 ? "is-done" : idx === 1 ? "is-active" : "";
    if (pct < 95) return idx <= 1 ? "is-done" : idx === 2 ? "is-active" : "";
    return idx <= 2 ? "is-done" : "is-active";
  };

  const hintText = isDraft
    ? !d1Code
      ? "提示：请点击「主数据集 D1」选择目标影像数据集"
      : !modelReady
        ? "提示：请点击「当前模型」选择解译 AI 模型"
        : "提示：输入与参数已就绪，点击右上角「开始解译」启动提取"
    : isDone
      ? `已完成 · 共提取 ${featCount} 个目标 · ${formatSceneAcqDateTitle(job.finished_at || job.created_at)}`
      : isRunning
        ? job.status === "QUEUED"
          ? "提示：任务已入队，等待 GPU 算力节点认领…"
          : `提取中 ${pct}% · 已处理 ${job.processed_tiles || 0}/${job.total_tiles || 0} 块 · 检出 ${featCount} 个`
        : `失败：${job.error_message || "任务已中止"}`;

  const resultBadge = isDraft
    ? `<span class="inf-anat-badge">待运行</span>`
    : isDone
      ? `<span class="inf-anat-badge is-ok">完成</span>`
      : isRunning
        ? `<span class="inf-anat-badge is-run">提取中</span>`
        : `<span class="inf-anat-badge is-err">${job.status === "CANCELLED" ? "已取消" : "失败"}</span>`;

  const clickAttr = (node) =>
    isDraft ? `data-anat-node="${node}"` : `data-anat-clone="${node}"`;
  const isD1Showing = Boolean(d1Code && state.activeMosaicDatasetCode === d1Code);
  const isD2Showing = Boolean(d2Code && state.activeMosaicDatasetCode === d2Code);
  const d1MapTag = d1Code
    ? isD1Showing
      ? `<span class="inf-anat-badge is-ok" style="margin-left:auto" title="当前三维地球底图正在显示 D1 影像">显示中</span>`
      : `<button type="button" class="inf-anat-badge is-pick-btn" style="margin-left:auto" data-anat-show-ds="${escapeHtml(d1Code)}" title="切换三维地球底图显示 D1 影像">切底图</button>`
    : "";
  const d2MapTag = d2Code
    ? isD2Showing
      ? `<span class="inf-anat-badge is-ok" style="margin-left:auto" title="当前三维地球底图正在显示 D2 影像">显示中</span>`
      : `<button type="button" class="inf-anat-badge is-pick-btn" style="margin-left:auto" data-anat-show-ds="${escapeHtml(d2Code)}" title="切换三维地球底图显示 D2 影像">切底图</button>`
    : "";

  const connLeftSvg = `<svg class="inf-anat-conn-svg" viewBox="0 0 28 196" fill="none" stroke="currentColor" stroke-width="1.2" aria-hidden="true">
    <path d="M2 30 C14 30, 14 90, 26 90" />
    <path d="M2 98 L26 98" />
    <path d="M2 166 C14 166, 14 106, 26 106" />
    <circle cx="2" cy="30" r="2.2" fill="var(--bg)" />
    <circle cx="2" cy="98" r="2.2" fill="var(--bg)" />
    <circle cx="2" cy="166" r="2.2" fill="var(--bg)" />
    <circle cx="26" cy="98" r="2.2" fill="var(--bg)" />
  </svg>`;

  const connMidSvg = `<svg class="inf-anat-conn-svg" viewBox="0 0 22 196" fill="none" stroke="currentColor" stroke-width="1.2" aria-hidden="true">
    <path d="M2 98 L20 98" />
    <circle cx="2" cy="98" r="2.2" fill="var(--bg)" />
    <circle cx="20" cy="98" r="2.2" fill="var(--bg)" />
  </svg>`;

  stage.innerHTML = `
    <div class="inf-anat-ruler" aria-hidden="true">
      <div class="inf-anat-ruler-item">01 · 输入数据源</div>
      <div></div>
      <div class="inf-anat-ruler-item">02 · 解译模型</div>
      <div></div>
      <div class="inf-anat-ruler-item">03 · 推理引擎</div>
      <div></div>
      <div class="inf-anat-ruler-item">04 · 解译成果</div>
    </div>
    <div class="inf-anat-grid">
      <!-- 01 · 输入数据源 -->
      <div class="inf-anat-col-stack">
        <div class="inf-anat-node" title="${d1Code ? "点击标题预览并添加影像，点击 D1 更换数据集" : "点击选择主解译数据集 (D1)"}">
          <div class="inf-anat-node-head">
            <span class="inf-anat-node-title inf-anat-title-link" ${
              d1Code ? `data-anat-ds-preview="${escapeHtml(d1Code)}"` : clickAttr("d1")
            } title="${d1Code ? "点击打开数据集预览与影像检索添加对话框" : "点击选择主解译数据集 (D1)"}">
              <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4"><path d="M8 2 14 5.2 8 8.4 2 5.2 8 2Z"/><path d="M2 8.4 8 11.6 14 8.4"/></svg>
              <span>${escapeHtml(d1Name)}</span>
            </span>
            <button type="button" class="inf-anat-badge is-pick-btn" ${clickAttr("d1")} title="点击打开数据集选择框选择或更换 D1">D1</button>
          </div>
          <div class="inf-anat-node-sub"><span class="inf-anat-dot ${d1Code ? "is-ok" : ""}"></span><span>${escapeHtml(d1Sub)}</span>${d1MapTag}</div>
        </div>

        <div class="inf-anat-node" title="${d2Code ? "点击标题预览并添加影像，点击 D2 更换数据集" : "点击选择对比数据集 (D2 · 双时相可选)"}">
          <div class="inf-anat-node-head">
            <span class="inf-anat-node-title inf-anat-title-link" ${
              d2Code ? `data-anat-ds-preview="${escapeHtml(d2Code)}"` : clickAttr("d2")
            } title="${d2Code ? "点击打开数据集预览与影像检索添加对话框" : "点击选择对比数据集 (D2)"}">
              <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4"><rect x="2" y="3" width="8.5" height="8.5"/><path d="M5.5 13H14V5.5"/></svg>
              <span>${escapeHtml(d2Name)}</span>
            </span>
            <button type="button" class="inf-anat-badge is-pick-btn" ${clickAttr("d2")} title="点击打开数据集选择框选择或更换 D2">D2</button>
          </div>
          <div class="inf-anat-node-sub"><span class="inf-anat-dot ${d2Code ? "is-ok" : ""}"></span><span>${escapeHtml(d2Sub)}</span>${d2MapTag}</div>
        </div>

        <div class="inf-anat-node is-clickable" ${clickAttr("aoi")} title="点击选择解译空间范围">
          <div class="inf-anat-node-head">
            <span class="inf-anat-node-title">
              <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4"><rect x="2.2" y="2.2" width="11.6" height="11.6" stroke-dasharray="2.5 1.8"/></svg>
              <span>${escapeHtml(aoiLabel)}</span>
            </span>
            <span class="inf-anat-badge">范围</span>
          </div>
          <div class="inf-anat-node-sub"><span class="inf-anat-dot is-ok"></span><span>${escapeHtml(aoiSub)}</span></div>
        </div>
      </div>

      ${connLeftSvg}

      <!-- 02 · 解译模型与参数 -->
      <div class="inf-anat-node">
        <div class="inf-anat-node-head">
          <span class="inf-anat-node-title">
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4"><rect x="3.5" y="3.5" width="9" height="9"/><path d="M6 1.5v2M10 1.5v2M6 12.5v2M10 12.5v2M1.5 6h2M1.5 10h2M12.5 6h2M12.5 10h2"/></svg>
            <span>解译模型</span>
          </span>
        </div>
        <button type="button" class="inf-anat-inset" ${clickAttr("model")} title="点击打开模型选择框">
          <span class="inf-anat-inset-k">当前模型</span>
          <span class="inf-anat-inset-v">${escapeHtml(modelName)}</span>
          <span class="inf-anat-inset-meta">${modelReady ? "点击更换模型" : "必选 · 点击选择"}</span>
        </button>
        <button type="button" class="inf-anat-inset" ${clickAttr("params")} title="点击打开模型参数配置框">
          <span class="inf-anat-inset-k">推理参数</span>
          <span class="inf-anat-inset-v" style="font-size:12px">${escapeHtml(paramSummary)}</span>
          <span class="inf-anat-inset-meta">${escapeHtml(paramMeta)}</span>
        </button>
      </div>

      ${connMidSvg}

      <!-- 03 · 推理执行引擎 -->
      <div class="inf-anat-node ${!isDraft ? "is-clickable" : ""}" ${
        !isDraft ? `data-anat-job-log="${escapeHtml(job.job_id)}"` : ""
      } title="${!isDraft ? "点击查看 GPU 算力解译详细日志与错误诊断信息" : "运行任务后可点击查看实时解译日志"}">
        <div class="inf-anat-node-head">
          <span class="inf-anat-node-title">
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4"><rect x="2" y="3" width="12" height="8.5"/><path d="M5.5 13.8h5M8 11.5v2.3"/></svg>
            <span>GPU 算力解译</span>
          </span>
          <span style="display:inline-flex;align-items:center;gap:5px">
            ${!isDraft ? `<button type="button" class="inf-anat-badge is-pick-btn" data-anat-job-log="${escapeHtml(job.job_id)}" title="查看详细日志与报错信息">日志</button>` : ""}
            <span class="inf-anat-badge ${isDone ? "is-ok" : isRunning ? "is-run" : isFailed ? "is-err" : ""}">${
              isDone ? "100% 完成" : isRunning ? `运行中 ${pct}%` : isFailed ? "异常" : "本机待命"
            }</span>
          </span>
        </div>
        <div class="inf-anat-step-chips">
          <span class="inf-anat-step-chip ${stepState(0)}">影像切片</span>
          <span class="inf-anat-step-chip ${stepState(1)}">模型推理</span>
          <span class="inf-anat-step-chip ${stepState(2)}">边缘融合</span>
          <span class="inf-anat-step-chip ${stepState(3)}">矢量入库</span>
        </div>
        <div class="inf-anat-prog-row">
          <div class="inf-anat-prog-bar">
            <div class="inf-anat-prog-fill ${isDone ? "is-done" : isFailed ? "is-err" : ""}" style="width:${pct}%"></div>
          </div>
          <span class="inf-anat-prog-pct">${pct}%</span>
        </div>
        <div class="inf-anat-hint-line ${isFailed ? "is-err" : ""}" title="${escapeHtml(hintText)}">${escapeHtml(
          hintText
        )}</div>
      </div>

      ${connMidSvg}

      <!-- 04 · 解译成果输出 -->
      <div class="inf-anat-node">
        <div class="inf-anat-node-head">
          <span class="inf-anat-node-title">
            <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4"><path d="M3.5 11.5A3.2 3.2 0 0 1 4.2 5.2a4.3 4.3 0 0 1 8.1 1.1A2.7 2.7 0 0 1 12.2 11.5H3.5Z"/></svg>
            <span>解译成果</span>
          </span>
          ${resultBadge}
        </div>
        <button type="button" class="inf-anat-inset${isOverlayOn ? " is-active" : ""}" ${
          asset ? `data-anat-preview="${escapeHtml(asset.asset_id)}"` : "disabled"
        } title="${asset ? "点击在三维地球上预览/隐藏提取目标" : "解译完成后可点击预览提取目标"}">
          <span class="inf-anat-inset-k">提取目标个数</span>
          <span class="inf-anat-inset-v is-lg">${featCount != null ? `${featCount} 个` : "--"}</span>
          <span class="inf-anat-inset-meta">${asset ? (isOverlayOn ? "地图叠加预览中" : "点击预览目标") : "等待提取完成"}</span>
        </button>
        <div class="inf-anat-inset">
          <span class="inf-anat-inset-k">覆盖面积 / 存储</span>
          <span class="inf-anat-inset-v" style="font-size:13px">${
            asset?.area_km2 && Number(asset.area_km2) > 0
              ? formatCompactAreaKm2(asset.area_km2)
              : isDone
                ? "矢量成果"
                : "--"
          }</span>
          <span class="inf-anat-inset-meta">${
            asset?.file_size_bytes ? formatBytes(asset.file_size_bytes) : "矢量空间库"
          }</span>
        </div>
      </div>
    </div>
  `;

  // 底部状态读数条
  if ($("inf-pipe-win-hint")) {
    $("inf-pipe-win-hint").textContent = `${d2Code ? "双时相" : "单时相"} · 切片 ${patchSize}px · 重叠 ${overlapPx}px · 阈值 ${threshold.toFixed(
      2
    )} · 范围: ${aoiLabel}`;
  }
  const readoutEl = $("inf-pipe-win-readout");
  if (readoutEl) {
    if (asset && asset.data_format === "VECTOR") {
      const exportCode = d1Code || state.activeMosaicDatasetCode || "";
      readoutEl.innerHTML = `<span class="inf-anat-readout-actions">
        <button type="button" class="ds-sort-pill${isOverlayOn ? " is-accent-pill" : ""}" data-anat-preview="${escapeHtml(
        asset.asset_id
      )}">${isOverlayOn ? "隐藏预览" : "地图预览"}</button>
        <button type="button" class="ds-sort-pill" data-anat-edit="${escapeHtml(asset.asset_id)}">在线修编</button>
        ${
          exportCode
            ? `<a class="ds-sort-pill" href="/api/v1/model/datasets/${encodeURIComponent(
                exportCode
              )}/assets/${encodeURIComponent(asset.asset_id)}/export?format=gpkg" download>导出 GPKG</a>`
            : ""
        }
      </span>`;
      readoutEl.querySelector("[data-anat-preview]")?.addEventListener("click", async () => {
        await toggleDatasetAssetOverlay(asset.asset_id);
        renderInferenceProjectPipelineList();
        renderInfPipelineWindow();
      });
      readoutEl.querySelector("[data-anat-edit]")?.addEventListener("click", async () => {
        closeModal("modal-inf-pipeline");
        await enterInfEditMode(asset.asset_id);
      });
    } else {
      readoutEl.textContent = isRunning
        ? `01 GPU 引擎 · 正在执行 (${pct}%)`
        : isDone
          ? `01 GPU 引擎 · 已完成 · 目标 ${featCount ?? 0} 个`
          : "01 GPU 引擎 · 本地待命";
    }
  }

  // 绑定节点点击事件
  stage.querySelectorAll("[data-anat-show-ds]").forEach((el) => {
    el.addEventListener("click", async (e) => {
      e.stopPropagation();
      const code = el.dataset.anatShowDs;
      if (!code || state.activeMosaicDatasetCode === code) return;
      const savedAssets = Array.isArray(state.activeInferenceProjectAssets)
        ? state.activeInferenceProjectAssets.slice()
        : null;
      await activateDatasetMosaic(code, {
        preserveCamera: true,
        silent: false,
        forInferenceProject: true,
        preserveVectorAssets: true,
      });
      if (savedAssets && savedAssets.length > 0) {
        state.dsAssets = savedAssets;
      }
      renderInfPipelineWindow();
      const dsMeta = resolveInfDatasetMeta(code);
      showToast(`已切换地图底图：${dsMeta?.name || code}`);
    });
  });
  stage.querySelectorAll("[data-anat-job-log]").forEach((el) => {
    el.addEventListener("click", (e) => {
      e.stopPropagation();
      const jid = el.dataset.anatJobLog;
      if (jid) openInfJobLogModal(jid);
    });
  });
  stage.querySelectorAll("[data-anat-ds-preview]").forEach((el) => {
    el.addEventListener("click", (e) => {
      e.stopPropagation();
      const code = el.dataset.anatDsPreview;
      if (code) openInfDatasetPreviewModal(code);
    });
  });
  stage.querySelectorAll("[data-anat-node]").forEach((el) => {
    el.addEventListener("click", () => {
      const n = el.dataset.anatNode;
      if (n === "d1" || n === "d2") openInfPickDatasetModal(n);
      else if (n === "aoi") openInfPickAoiModal();
      else if (n === "model") openInfPickModelModal();
      else if (n === "params") openInfPickParamsModal();
    });
  });
  stage.querySelectorAll("[data-anat-clone]").forEach((el) => {
    el.addEventListener("click", () => {
      const n = el.dataset.anatClone;
      state.infDraftRun = createInfDraftFromBase({
        d1Code,
        d2Code,
        aoiMode,
        aoiBbox: params.aoi_bbox || null,
        modelId: job?.model_id || "",
        modelName: job?.model_name || "",
        gsdMode,
        patchSize,
        overlapPx,
        threshold,
      });
      state.infPipelineModalJobId = null;
      renderInfPipelineWindow();
      if (n === "d1" || n === "d2") openInfPickDatasetModal(n);
      else if (n === "aoi") openInfPickAoiModal();
      else if (n === "model") openInfPickModelModal();
      else if (n === "params") openInfPickParamsModal();
    });
  });
  stage.querySelector("[data-anat-preview]")?.addEventListener("click", async (e) => {
    const aid = e.currentTarget.dataset.anatPreview;
    if (!aid) return;
    await toggleDatasetAssetOverlay(aid);
    renderInferenceProjectPipelineList();
    renderInfPipelineWindow();
  });
}

function renderInferenceProjectCard() {
  renderInferenceProjectPipelineList();
  if (!$("modal-inf-pipeline")?.classList.contains("hidden")) {
    renderInfPipelineWindow();
  }
}

async function ensureInfDatasetsLoaded() {
  if (Array.isArray(state.datasetsAll) && state.datasetsAll.length > 0) return state.datasetsAll;
  try {
    const raw = await apiJson("/api/v1/model/datasets?limit=200");
    state.datasetsAll = Array.isArray(raw) ? raw : Array.isArray(raw?.datasets) ? raw.datasets : [];
  } catch {}
  return state.datasetsAll || [];
}

function openInfJobLogModal(jobId) {
  state.infLogModalJobId = jobId;
  renderInfJobLogModal();
  openModal("modal-inf-job-log");
}

function renderInfJobLogModal() {
  const jid = state.infLogModalJobId;
  if (!jid) return;
  const jobs = Array.isArray(state.activeInferenceProjectJobs) ? state.activeInferenceProjectJobs : [];
  const job = jobs.find((j) => j.job_id === jid);
  if (!job) return;

  const isDone = job.status === "COMPLETED";
  const isRun = job.status === "RUNNING" || job.status === "QUEUED";
  const isErr = job.status === "FAILED" || job.status === "CANCELLED";
  const badge = $("inf-job-log-status-badge");
  if (badge) {
    badge.className = `inf-anat-badge ${isDone ? "is-ok" : isRun ? "is-run" : isErr ? "is-err" : ""}`;
    badge.textContent = isDone
      ? "完成 (100%)"
      : isRun
        ? `${job.status === "QUEUED" ? "排队中" : "运行中"} (${Math.round(Number(job.progress_pct || 0))}%)`
        : job.status === "CANCELLED"
          ? "已取消"
          : "失败";
  }

  const errBox = $("inf-job-log-error-box");
  if (errBox) {
    if (job.error_message) {
      errBox.textContent = `错误原因：${job.error_message}`;
      errBox.classList.remove("hidden");
    } else {
      errBox.classList.add("hidden");
    }
  }

  const p = job.params || {};
  const metaEl = $("inf-job-log-meta-grid");
  if (metaEl) {
    const kvs = [
      ["任务 ID", job.job_id],
      ["执行算力节点", job.worker_id || "未分配 / 本地 GPU"],
      ["主数据集 (D1)", job.dataset_code || "-"],
      ["对比数据集 (D2)", job.compare_dataset_code || p.compare_dataset_code || "单时相"],
      ["解译模型", `${job.model_name || "-"} ${job.model_version || ""}`.trim()],
      ["分块进度", `${job.processed_tiles || 0} / ${job.total_tiles || 0} 块（${Number(job.progress_pct || 0).toFixed(1)}%）`],
      ["检出目标数", `${job.detected_count || 0} 个`],
      ["推理参数", `GSD=${p.gsd_mode || "model_gsd"} · 切片=${p.patch_size || 512}px · 重叠=${p.overlap_px ?? 64}px · 阈值=${p.threshold ?? 0.45}`],
      ["创建时间", job.created_at ? formatSceneAcqDateTitle(job.created_at) : "-"],
      ["结束时间", job.finished_at ? formatSceneAcqDateTitle(job.finished_at) : isRun ? "执行中…" : "-"],
    ];
    metaEl.innerHTML = kvs
      .map(
        ([k, v]) =>
          `<div class="inf-log-kv"><span class="inf-log-k">${escapeHtml(k)}:</span><span class="inf-log-v" title="${escapeHtml(
            String(v)
          )}">${escapeHtml(String(v))}</span></div>`
      )
      .join("");
  }

  const term = $("inf-job-log-terminal");
  if (term) {
    const lines = [
      `[JOB] id=${job.job_id}`,
      `[JOB] status=${job.status}  progress=${Number(job.progress_pct || 0).toFixed(1)}%  tiles=${job.processed_tiles || 0}/${job.total_tiles || 0}  detected=${job.detected_count || 0}`,
      `[INPUT] D1=${job.dataset_code || "-"}  D2=${job.compare_dataset_code || p.compare_dataset_code || "none"}  aoi_mode=${p.aoi_mode || "viewport"}`,
      `[AOI] bbox=${Array.isArray(p.aoi_bbox) ? JSON.stringify(p.aoi_bbox.map((x) => Number(Number(x).toFixed(5)))) : "dataset_full"}`,
      `[MODEL] ${job.model_name || "-"} (${job.model_code || job.model_id || "-"})`,
      `[PARAMS] ${JSON.stringify(p, null, 2)}`,
    ];
    if (job.error_message) {
      lines.push("", "[ERROR] --------------------------------------------------", job.error_message);
      if (String(job.error_message).includes("心跳租约超时")) {
        lines.push(
          "[HINT] 该任务已完成全部或大部分 GPU 分块推理，但在最终矢量边缘融合/矢量入库阶段耗时超过了租约窗口；系统现已将租约延长至 10 分钟，可直接点击「复用配置」重新运行。"
        );
      }
    } else if (isDone) {
      lines.push("", `[DONE] 解译成果资产 ID: ${job.result_asset_id || "-"}`);
    } else if (isRun) {
      lines.push("", "[RUNNING] 正在通过 WebSocket 实时接收 GPU 算力节点回传进度…");
    }
    term.textContent = lines.join("\n");
  }
}

async function openInfDatasetPreviewModal(dsCode) {
  if (!dsCode) return;
  state.infDspCode = dsCode;
  state.infDspInfo = null;
  state.infDspSearchHits = [];
  state.infDspCheckedIds = new Set();
  const srcConst = $("f-constellation");
  const dstConst = $("sel-inf-dsp-constellation");
  if (srcConst && dstConst) {
    dstConst.innerHTML = srcConst.innerHTML;
    dstConst.value = "";
  }
  if ($("sel-inf-dsp-sensor")) $("sel-inf-dsp-sensor").value = "";
  if ($("inp-inf-dsp-gsd")) $("inp-inf-dsp-gsd").value = "12";
  if ($("inp-inf-dsp-cloud")) $("inp-inf-dsp-cloud").value = "20";
  if ($("inp-inf-dsp-limit")) $("inp-inf-dsp-limit").value = "50";
  if ($("chk-inf-dsp-local")) $("chk-inf-dsp-local").checked = false;
  if ($("chk-inf-dsp-online")) $("chk-inf-dsp-online").checked = true;
  if ($("inp-inf-dsp-start") && !$("inp-inf-dsp-start").value.trim()) {
    const now = new Date();
    const s = new Date(now.getTime() - 30 * 86400 * 1000);
    $("inp-inf-dsp-start").value = `${s.toISOString().slice(0, 10)} 00:00`;
    if ($("inp-inf-dsp-end")) $("inp-inf-dsp-end").value = `${now.toISOString().slice(0, 10)} 23:59`;
  }
  updateInlineClearVisibility("infDsp");
  if ($("inf-dsp-existing-list")) $("inf-dsp-existing-list").innerHTML = `<div class="empty-hint">加载数据集影像…</div>`;
  if ($("inf-dsp-search-list")) $("inf-dsp-search-list").innerHTML = `<div class="empty-hint">检索匹配影像中…</div>`;
  openModal("modal-inf-dataset-preview");
  await loadInfDatasetPreviewInfo();
  await searchInfDatasetPreviewCandidates();
}

async function loadInfDatasetPreviewInfo() {
  const code = state.infDspCode;
  if (!code) return;
  try {
    const info = await apiJson(`/api/v1/model/datasets/${encodeURIComponent(code)}/mosaic-info`);
    if (state.infDspCode !== code) return;
    state.infDspInfo = info;
    const dsMeta = resolveInfDatasetMeta(code);
    const regionName = info.region_name || dsMeta?.region_name || "";
    if ($("modal-inf-dsp-title")) $("modal-inf-dsp-title").textContent = info.name || dsMeta?.name || code;
    if ($("inf-dsp-code")) $("inf-dsp-code").textContent = code;
    if ($("inf-dsp-region")) {
      $("inf-dsp-region").textContent = regionName;
      $("inf-dsp-region").classList.toggle("hidden", !regionName);
    }
    if ($("inf-dsp-scope-tag")) {
      $("inf-dsp-scope-tag").textContent = regionName ? `空间范围：${regionName}` : "空间范围：全库检索";
    }
    renderInfDspExistingList();
  } catch (err) {
    if ($("inf-dsp-existing-list")) {
      $("inf-dsp-existing-list").innerHTML = `<div class="empty-hint">加载失败: ${escapeHtml(err.message)}</div>`;
    }
  }
}

function renderInfDspExistingList() {
  const listEl = $("inf-dsp-existing-list");
  const titleEl = $("inf-dsp-existing-title");
  if (!listEl) return;
  const scenes = Array.isArray(state.infDspInfo?.scenes) ? state.infDspInfo.scenes : [];
  if (titleEl) titleEl.textContent = `数据集已有影像 (${scenes.length} 景)`;
  if (scenes.length === 0) {
    listEl.innerHTML = `<div class="empty-hint">当前数据集暂无影像，请在右侧按时间或关键词检索并一键添加。</div>`;
    return;
  }
  listEl.innerHTML = scenes
    .map((s) => {
      const id = s.id || s.item_id;
      const stacId = s.stac_id || s.title || id;
      const acq = formatSceneAcqDateTitle(s.acquisition_time);
      const gsd = s.gsd ? `${Number(s.gsd).toFixed(1)}m` : "";
      const cloud = s.cloud_cover != null ? `云 ${Number(s.cloud_cover).toFixed(0)}%` : "";
      const meta = [s.satellite_name || s.constellation || null, acq, gsd, cloud].filter(Boolean).join(" · ");
      const satShort = String(s.satellite_name || s.constellation || s.stac_id || "IMG").slice(0, 4).toUpperCase();
      const thumb = s.has_quicklook
        ? `<img class="inf-dsp-thumb" src="/api/v1/items/${encodeURIComponent(id)}/quicklook.webp" loading="lazy" alt="" onerror="this.outerHTML='<div class=\\'inf-dsp-thumb\\'>${escapeHtml(satShort)}</div>'" />`
        : `<div class="inf-dsp-thumb">${escapeHtml(satShort)}</div>`;
      return `<div class="inf-dsp-item">
        ${thumb}
        <div class="inf-dsp-item-main">
          <div class="inf-dsp-item-title" title="${escapeHtml(stacId)}">${escapeHtml(stacId)}</div>
          <div class="inf-dsp-item-meta">${escapeHtml(meta)}</div>
        </div>
        <button type="button" class="btn btn-xs danger-outline" data-dsp-remove="${escapeHtml(id)}" title="从数据集中移除此影像">移除</button>
      </div>`;
    })
    .join("");
  listEl.querySelectorAll("[data-dsp-remove]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const itemId = btn.dataset.dspRemove;
      if (!itemId || !state.infDspCode) return;
      btn.disabled = true;
      try {
        await apiJson(`/api/v1/model/datasets/${encodeURIComponent(state.infDspCode)}`, {
          method: "PATCH",
          body: { remove_item_ids: [itemId], is_frozen: false },
        });
        await syncAfterInfDspChanged();
        showToast("已从数据集中移除该景影像");
      } catch (err) {
        showToast(`移除失败: ${err.message}`);
        btn.disabled = false;
      }
    });
  });
}

async function searchInfDatasetPreviewCandidates() {
  const listEl = $("inf-dsp-search-list");
  if (!listEl) return;
  listEl.innerHTML = `<div class="empty-hint">正在查询影像目录…</div>`;
  const code = state.infDspCode;
  const dsMeta = resolveInfDatasetMeta(code);
  const info = state.infDspInfo;
  const limitVal = Math.max(1, Math.min(200, Number($("inp-inf-dsp-limit")?.value) || 50));
  const payload = { limit: limitVal };

  const aoiGeom = info?.aoi_geojson || dsMeta?.aoi_geojson || null;
  const dsBox =
    (Array.isArray(info?.regionBbox) && info.regionBbox.length === 4 ? info.regionBbox : null) ||
    (Array.isArray(dsMeta?.bbox) && dsMeta.bbox.length === 4 ? dsMeta.bbox : null);
  if (aoiGeom) payload.intersects = aoiGeom;
  else if (dsBox) payload.bbox = dsBox;

  const constellation = $("sel-inf-dsp-constellation")?.value || "";
  if (constellation) payload.constellation = constellation;
  const sensor = $("sel-inf-dsp-sensor")?.value || "";
  if (sensor) payload.sensor_type = sensor;
  const gsdRaw = $("inp-inf-dsp-gsd")?.value;
  if (gsdRaw !== "" && gsdRaw != null && Number.isFinite(Number(gsdRaw))) {
    payload.max_gsd = Number(gsdRaw);
  }
  const cloudRaw = $("inp-inf-dsp-cloud")?.value;
  if (cloudRaw !== "" && cloudRaw != null && Number.isFinite(Number(cloudRaw))) {
    payload.max_cloud_cover = Number(cloudRaw);
  }
  if ($("chk-inf-dsp-local")?.checked) {
    payload.availability_status = "LOCAL_ARCHIVE";
  }
  if ($("chk-inf-dsp-online")?.checked) {
    payload.auto_online_search = true;
  }
  const startRaw = String($("inp-inf-dsp-start")?.value || "").trim();
  const endRaw = String($("inp-inf-dsp-end")?.value || "").trim();
  try {
    if (startRaw) payload.start_time = parseFlexibleDateTimeParts(startRaw, false).isoUtc;
    if (endRaw) payload.end_time = parseFlexibleDateTimeParts(endRaw, true).isoUtc;
  } catch (err) {
    listEl.innerHTML = `<div class="empty-hint">${escapeHtml(err.message)}</div>`;
    return;
  }

  try {
    const resp = await fetch("/api/v1/items/search", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const hits = await resp.json();
    if (!resp.ok || !Array.isArray(hits)) {
      throw new Error(hits?.error || "检索影像失败");
    }
    const list = hits
      .filter((h) => h && h.item)
      .sort(
        (a, b) =>
          (Date.parse(b.item.acquisition_time || "") || 0) -
          (Date.parse(a.item.acquisition_time || "") || 0)
      );
    state.infDspSearchHits = list;
    state.infDspCheckedIds = new Set();
    renderInfDspSearchList();
  } catch (err) {
    listEl.innerHTML = `<div class="empty-hint">检索失败: ${escapeHtml(err.message)}</div>`;
  }
}

function renderInfDspSearchList() {
  const listEl = $("inf-dsp-search-list");
  const cntEl = $("inf-dsp-search-count");
  if (!listEl) return;
  const existingIds = new Set(
    (state.infDspInfo?.scenes || []).map((s) => String(s.id || s.item_id))
  );
  const hits = Array.isArray(state.infDspSearchHits) ? state.infDspSearchHits : [];
  if (cntEl) cntEl.textContent = `命中 ${hits.length} 景`;
  if (hits.length === 0) {
    listEl.innerHTML = `<div class="empty-hint">未检索到符合条件的影像，可放宽时间/云量条件重试。</div>`;
    updateInfDspCheckedUi();
    return;
  }
  listEl.innerHTML = hits
    .map((h) => {
      const it = h.item;
      const id = String(it.id);
      const alreadyIn = existingIds.has(id);
      const checked = state.infDspCheckedIds.has(id);
      const stacId = it.stac_id || id;
      const acq = formatSceneAcqDateTitle(it.acquisition_time);
      const gsd = it.gsd ? `${Number(it.gsd).toFixed(1)}m` : "";
      const cloud = it.cloud_cover != null ? `云 ${Number(it.cloud_cover).toFixed(0)}%` : "";
      const locTag = it.availability_status === "LOCAL_ARCHIVE" ? "本地" : "远程";
      const meta = [it.satellite_name || it.constellation || null, acq, gsd, cloud, locTag]
        .filter(Boolean)
        .join(" · ");
      const satShort = String(it.satellite_name || it.constellation || it.stac_id || "IMG").slice(0, 4).toUpperCase();
      const thumb = it.has_quicklook
        ? `<img class="inf-dsp-thumb" src="/api/v1/items/${encodeURIComponent(id)}/quicklook.webp" loading="lazy" alt="" onerror="this.outerHTML='<div class=\\'inf-dsp-thumb\\'>${escapeHtml(satShort)}</div>'" />`
        : `<div class="inf-dsp-thumb">${escapeHtml(satShort)}</div>`;
      return `<div class="inf-dsp-item">
        <input type="checkbox" data-dsp-chk="${escapeHtml(id)}" ${checked ? "checked" : ""} ${
        alreadyIn ? "disabled" : ""
      } />
        ${thumb}
        <div class="inf-dsp-item-main">
          <div class="inf-dsp-item-title" title="${escapeHtml(stacId)}">${escapeHtml(stacId)}</div>
          <div class="inf-dsp-item-meta">${escapeHtml(meta)}</div>
        </div>
        ${
          alreadyIn
            ? `<span class="ds-badge-mini">已添加</span>`
            : `<button type="button" class="btn btn-xs" data-dsp-add-one="${escapeHtml(id)}">+ 添加</button>`
        }
      </div>`;
    })
    .join("");

  listEl.querySelectorAll("[data-dsp-chk]").forEach((chk) => {
    chk.addEventListener("change", () => {
      const id = chk.dataset.dspChk;
      if (chk.checked) state.infDspCheckedIds.add(id);
      else state.infDspCheckedIds.delete(id);
      updateInfDspCheckedUi();
    });
  });
  listEl.querySelectorAll("[data-dsp-add-one]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const id = btn.dataset.dspAddOne;
      btn.disabled = true;
      await addItemsToInfDspDataset([id]);
    });
  });
  updateInfDspCheckedUi();
}

function updateInfDspCheckedUi() {
  const n = state.infDspCheckedIds?.size || 0;
  if ($("inf-dsp-checked-info")) $("inf-dsp-checked-info").textContent = `已勾选 ${n} 景`;
  if ($("btn-inf-dsp-batch-add")) $("btn-inf-dsp-batch-add").disabled = n === 0;
}

async function addItemsToInfDspDataset(itemIds) {
  if (!state.infDspCode || !Array.isArray(itemIds) || itemIds.length === 0) return;
  try {
    await apiJson(`/api/v1/model/datasets/${encodeURIComponent(state.infDspCode)}`, {
      method: "PATCH",
      body: { add_item_ids: itemIds, is_frozen: false },
    });
    state.infDspCheckedIds.clear();
    await syncAfterInfDspChanged();
    showToast(`已成功添加 ${itemIds.length} 景影像至数据集`);
  } catch (err) {
    showToast(`添加影像失败: ${err.message}`);
  }
}

async function syncAfterInfDspChanged() {
  const code = state.infDspCode;
  state.datasetsAll = [];
  await ensureInfDatasetsLoaded();
  await loadInfDatasetPreviewInfo();
  renderInfDspSearchList();
  renderInfPipelineWindow();
  if (code && state.activeMosaicDatasetCode === code) {
    await activateDatasetMosaic(code, {
      preserveCamera: true,
      silent: true,
      forInferenceProject: true,
    });
  }
}

async function openInfPickDatasetModal(role = "d1") {
  state.infPickDatasetRole = role === "d2" ? "d2" : "d1";
  state.infPickDsPage = 1;
  if ($("modal-inf-pick-dataset-title")) {
    $("modal-inf-pick-dataset-title").textContent =
      state.infPickDatasetRole === "d2"
        ? "选择对比数据集 (D2 · 可选双时相)"
        : "选择主解译数据集 (D1)";
  }
  $("btn-inf-pick-ds-clear-d2")?.classList.toggle("hidden", state.infPickDatasetRole !== "d2");
  if ($("inf-pick-ds-query")) $("inf-pick-ds-query").value = "";
  openModal("modal-inf-pick-dataset");
  if ($("inf-pick-ds-list")) $("inf-pick-ds-list").innerHTML = `<div class="empty-hint">加载数据集中…</div>`;
  await ensureInfDatasetsLoaded();
  renderInfPickDatasetList();
}

function renderInfPickDatasetList() {
  const listEl = $("inf-pick-ds-list");
  if (!listEl) return;
  const q = String($("inf-pick-ds-query")?.value || "").trim().toLowerCase();
  const role = state.infPickDatasetRole;
  const d1Code = state.infDraftRun?.d1Code || "";
  const d1Meta = resolveInfDatasetMeta(d1Code);
  const d1Box = Array.isArray(d1Meta?.bbox) && d1Meta.bbox.length === 4 ? d1Meta.bbox : null;
  let items = (state.datasetsAll || []).slice();
  if (q) {
    items = items.filter((d) =>
      `${d.name || ""} ${d.code || ""} ${d.region_name || ""} ${d.purpose || ""}`
        .toLowerCase()
        .includes(q)
    );
  }
  if (role === "d2" && (d1Box || d1Meta?.region_code)) {
    items = items.slice().sort((a, b) => {
      const aIsD1 = a.code === d1Code ? 2 : 0;
      const bIsD1 = b.code === d1Code ? 2 : 0;
      if (aIsD1 !== bIsD1) return bIsD1 - aIsD1;
      const aSameReg = d1Meta?.region_code && a.region_code === d1Meta.region_code ? 1 : 0;
      const bSameReg = d1Meta?.region_code && b.region_code === d1Meta.region_code ? 1 : 0;
      if (aSameReg !== bSameReg) return bSameReg - aSameReg;
      const oa = d1Box && infBboxIntersects(d1Box, a.bbox) ? 1 : 0;
      const ob = d1Box && infBboxIntersects(d1Box, b.bbox) ? 1 : 0;
      return ob - oa;
    });
  }
  const pageSize = state.infPickDsPageSize || 6;
  const totalPages = Math.max(1, Math.ceil(items.length / pageSize));
  if (state.infPickDsPage > totalPages) state.infPickDsPage = totalPages;
  if (state.infPickDsPage < 1) state.infPickDsPage = 1;
  const start = (state.infPickDsPage - 1) * pageSize;
  const pageItems = items.slice(start, start + pageSize);

  const infoEl = $("inf-pick-ds-page-info");
  const ctrlEl = $("inf-pick-ds-page-controls");
  if (infoEl) {
    infoEl.textContent = q
      ? `匹配 ${items.length} 个 · 第 ${state.infPickDsPage}/${totalPages} 页`
      : `共 ${items.length} 个 · 第 ${state.infPickDsPage}/${totalPages} 页`;
  }
  if (ctrlEl) {
    ctrlEl.innerHTML = buildCompactPaginationHtml(
      state.infPickDsPage,
      totalPages,
      "data-inf-ds-page"
    );
    ctrlEl.querySelectorAll(".ds-page-btn").forEach((b) => {
      b.addEventListener("click", () => {
        const nextP = Number(b.dataset.infDsPage);
        if (
          Number.isFinite(nextP) &&
          nextP >= 1 &&
          nextP <= totalPages &&
          nextP !== state.infPickDsPage
        ) {
          state.infPickDsPage = nextP;
          renderInfPickDatasetList();
          listEl.scrollTop = 0;
        }
      });
    });
  }

  if (pageItems.length === 0) {
    listEl.innerHTML = `<div class="empty-hint">未找到匹配的数据集</div>`;
    return;
  }
  const curSel = role === "d2" ? state.infDraftRun?.d2Code : state.infDraftRun?.d1Code;
  listEl.innerHTML = pageItems
    .map((d) => {
      const isD1InD2 = role === "d2" && d1Code && d.code === d1Code;
      const isSameReg =
        role === "d2" &&
        !isD1InD2 &&
        ((d1Meta?.region_code && d.region_code === d1Meta.region_code) ||
          (d1Box && infBboxIntersects(d1Box, d.bbox)));
      const gsd = formatInfGsdShort(d.gsd_min_m || d.gsd_m);
      const metaParts = [
        d.code,
        d.region_name || null,
        d.item_count != null ? `${d.item_count} 景` : null,
        gsd ? `GSD ${gsd}` : null,
        isD1InD2 ? "当前主时相 D1" : isSameReg ? "同区域推荐配对" : null,
      ].filter(Boolean);
      const hasRegion = Boolean(d.region_name);
      return `<div class="inf-picker-card${curSel === d.code ? " is-selected" : ""}" data-pick-inf-ds="${escapeHtml(
        d.code
      )}" data-is-d1="${isD1InD2 ? "1" : "0"}">
        <div class="inf-picker-card-main">
          <div class="inf-picker-card-title">
            <span>${escapeHtml(d.name || d.code)}</span>
            ${isD1InD2 ? `<span class="ds-badge-mini is-model">当前 D1</span>` : ""}
          </div>
          <div class="inf-picker-card-meta">${escapeHtml(metaParts.join(" · "))}</div>
        </div>
        ${
          hasRegion
            ? `<div class="inf-picker-card-actions">
                <button type="button" class="btn btn-xs" data-create-mt-ds="${escapeHtml(
                  d.code
                )}" title="基于相同行政区划（${escapeHtml(d.region_name)}）创建多时相对比数据集">创建多时相</button>
              </div>`
            : ""
        }
      </div>`;
    })
    .join("");
  listEl.querySelectorAll("[data-create-mt-ds]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const baseCode = btn.dataset.createMtDs;
      const baseDs = resolveInfDatasetMeta(baseCode);
      if (!baseDs || !baseDs.region_name) return;
      if (!state.infDraftRun) state.infDraftRun = createInfDraftFromBase();
      if (!state.infDraftRun.d1Code) {
        state.infDraftRun.d1Code = baseDs.code;
        state.infDraftRun.d1Name = baseDs.name || baseDs.code;
        state.infDraftRun.d1Gsd = formatInfGsdShort(baseDs.gsd_min_m || baseDs.gsd_m);
      }
      state.infCreateDatasetReturnRole = "d2";
      closeModal("modal-inf-pick-dataset");
      openStandaloneCreateDatasetModal({
        title: "创建多时相数据集",
        prefillRegion: {
          region_code: baseDs.region_code || null,
          region_name: baseDs.region_name,
          aoi_geojson: baseDs.aoi_geojson || null,
        },
      });
    });
  });
  listEl.querySelectorAll("[data-pick-inf-ds]").forEach((row) => {
    row.addEventListener("click", async () => {
      const code = row.dataset.pickInfDs;
      if (role === "d2" && row.dataset.isD1 === "1") {
        showToast("该数据集已作为主时相 D1，请选择其他时相数据集或点击右侧「创建多时相」");
        return;
      }
      const ds = resolveInfDatasetMeta(code);
      if (!state.infDraftRun) state.infDraftRun = createInfDraftFromBase();
      if (role === "d2") {
        state.infDraftRun.d2Code = code;
        state.infDraftRun.d2Name = ds?.name || code;
        state.infDraftRun.d2Gsd = formatInfGsdShort(ds?.gsd_min_m || ds?.gsd_m);
      } else {
        state.infDraftRun.d1Code = code;
        state.infDraftRun.d1Name = ds?.name || code;
        state.infDraftRun.d1Gsd = formatInfGsdShort(ds?.gsd_min_m || ds?.gsd_m);
        if (state.infDraftRun.d2Code === code) {
          state.infDraftRun.d2Code = "";
          state.infDraftRun.d2Name = "";
          state.infDraftRun.d2Gsd = "";
        }
        if (computeInfGeoJsonBbox(ds?.aoi_geojson) || ds?.region_name) {
          if (state.infDraftRun.aoiMode !== "custom_bbox") {
            state.infDraftRun.aoiMode = "dataset_region";
          }
        } else if (state.infDraftRun.aoiMode === "dataset_region") {
          state.infDraftRun.aoiMode = "viewport";
        }
        if (state.activeMosaicDatasetCode !== code) {
          await activateDatasetMosaic(code, {
            preserveCamera: false,
            silent: false,
            forInferenceProject: true,
          });
        }
      }
      closeModal("modal-inf-pick-dataset");
      renderInfPipelineWindow();
    });
  });
}

function openInfPickAoiModal() {
  if (!state.infDraftRun) state.infDraftRun = createInfDraftFromBase();
  state.infPendingAoiMode = state.infDraftRun.aoiMode || "viewport";
  const sub = $("inf-pick-aoi-bbox-sub");
  if (sub) {
    sub.textContent =
      Array.isArray(state.infDraftRun.aoiBbox) && state.infDraftRun.aoiBbox.length === 4
        ? `已框选：${state.infDraftRun.aoiBbox.map((v) => Number(v).toFixed(4)).join(", ")}`
        : "在三维地球上拉框指定精确解译区域";
  }
  const regSub = $("inf-pick-aoi-region-sub");
  const regBtn = document.querySelector('[data-inf-pipe-aoi="dataset_region"]');
  const d1Meta = resolveInfDatasetMeta(state.infDraftRun.d1Code);
  const regBox = computeInfGeoJsonBbox(d1Meta?.aoi_geojson);
  if (regSub) {
    if (d1Meta?.region_name && regBox) {
      regSub.textContent = `${d1Meta.region_name}（${regBox.map((v) => Number(v).toFixed(4)).join(", ")}）`;
    } else if (d1Meta?.region_name) {
      regSub.textContent = `${d1Meta.region_name}（无边界几何，将回退至数据集范围）`;
    } else {
      regSub.textContent = "当前主数据集 D1 未关联行政区划（请先选择带行政区划的数据集）";
    }
  }
  if (regBtn) {
    regBtn.disabled = !regBox;
  }
  document.querySelectorAll("[data-inf-pipe-aoi]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.infPipeAoi === state.infPendingAoiMode);
  });
  openModal("modal-inf-pick-aoi");
}

async function openInfPickModelModal() {
  if ($("inf-pick-model-query")) $("inf-pick-model-query").value = "";
  openModal("modal-inf-pick-model");
  if ($("inf-pick-model-list")) $("inf-pick-model-list").innerHTML = `<div class="empty-hint">加载可用 AI 模型…</div>`;
  try {
    const data = await apiJson("/api/v1/ai-models");
    const active = (Array.isArray(data.models) ? data.models : []).filter((m) => m.status === "ACTIVE");
    active.sort((a, b) => (a.source_kind === "TRAINED" ? -1 : 1) - (b.source_kind === "TRAINED" ? -1 : 1));
    state.infModelsCache = active;
  } catch {}
  renderInfPickModelList();
}

function renderInfPickModelList() {
  const listEl = $("inf-pick-model-list");
  if (!listEl) return;
  const q = String($("inf-pick-model-query")?.value || "").trim().toLowerCase();
  const items = (state.infModelsCache || []).filter((m) =>
    !q || `${m.name || ""} ${m.code || ""} ${m.architecture || ""} ${m.task_type || ""}`.toLowerCase().includes(q)
  );
  if (items.length === 0) {
    listEl.innerHTML = `<div class="empty-hint">暂无匹配的可用 AI 模型</div>`;
    return;
  }
  const curId = state.infDraftRun?.modelId || "";
  listEl.innerHTML = items
    .map((m) => {
      const kind = m.source_kind === "TRAINED" ? "训练发布" : "预置基座";
      const gsd = m.input_spec?.target_gsd_m ? ` · ${m.input_spec.target_gsd_m}m` : "";
      const bt = m.input_spec?.supports_bitemporal || m.task_type === "change_detection" ? " · 支持双时相" : "";
      return `<div class="inf-picker-card${curId === m.model_id ? " is-selected" : ""}" data-pick-inf-model="${escapeHtml(
        m.model_id
      )}">
        <div class="inf-picker-card-main">
          <div class="inf-picker-card-title">
            <span>${escapeHtml(m.name)}</span>
            <code translate="no">${escapeHtml(m.version || "")}</code>
          </div>
          <div class="inf-picker-card-meta">${escapeHtml(`[${kind}] ${m.architecture || m.task_type || ""}${gsd}${bt}`)}</div>
        </div>
      </div>`;
    })
    .join("");
  listEl.querySelectorAll("[data-pick-inf-model]").forEach((row) => {
    row.addEventListener("click", () => {
      const mid = row.dataset.pickInfModel;
      const m = (state.infModelsCache || []).find((x) => x.model_id === mid);
      if (!m) return;
      if (!state.infDraftRun) state.infDraftRun = createInfDraftFromBase();
      state.infDraftRun.modelId = m.model_id;
      state.infDraftRun.modelName = m.name;
      state.infDraftRun.taskType = m.task_type || "";
      const mp = Number(m.input_spec?.patch_size);
      if (Number.isFinite(mp) && mp > 0) {
        state.infDraftRun.patchSize = [256, 512, 1024, 2048].reduce((best, v) =>
          Math.abs(v - mp) < Math.abs(best - mp) ? v : best
        );
      }
      const dt = Number(m.input_spec?.default_threshold);
      if (Number.isFinite(dt) && dt >= 0.1 && dt <= 0.9) {
        state.infDraftRun.threshold = Number(dt.toFixed(2));
      }
      closeModal("modal-inf-pick-model");
      renderInfPipelineWindow();
    });
  });
}

function openInfPickParamsModal() {
  if (!state.infDraftRun) state.infDraftRun = createInfDraftFromBase();
  const d = state.infDraftRun;
  if ($("sel-inf-param-gsd")) $("sel-inf-param-gsd").value = d.gsdMode || "model_gsd";
  if ($("sel-inf-param-patch")) $("sel-inf-param-patch").value = String(d.patchSize || 512);
  if ($("sel-inf-param-overlap")) $("sel-inf-param-overlap").value = String(d.overlapPx ?? 64);
  if ($("inp-inf-param-thresh")) $("inp-inf-param-thresh").value = Number(d.threshold ?? 0.45).toFixed(2);
  if ($("inf-param-thresh-val")) $("inf-param-thresh-val").textContent = Number(d.threshold ?? 0.45).toFixed(2);
  if ($("inp-inf-param-title")) $("inp-inf-param-title").value = d.title || "";
  openModal("modal-inf-pick-params");
}

function resolveInfDraftEffectiveBbox(d) {
  const dsMeta = resolveInfDatasetMeta(d.d1Code);
  const dsBox =
    (Array.isArray(dsMeta?.bbox) && dsMeta.bbox.length === 4 ? dsMeta.bbox : null) ||
    (Array.isArray(state.activeMosaicDatasetBbox) && state.activeMosaicDatasetBbox.length === 4
      ? state.activeMosaicDatasetBbox
      : null);
  if (d.aoiMode === "custom_bbox" && Array.isArray(d.aoiBbox) && d.aoiBbox.length === 4) {
    return d.aoiBbox;
  }
  if (d.aoiMode === "dataset_region") {
    const activeInfo =
      d.d1Code && state.activeMosaicDatasetCode === d.d1Code ? state.activeMosaicInfo : null;
    const regBox = computeInfGeoJsonBbox(dsMeta?.aoi_geojson || activeInfo?.aoiGeojson);
    if (regBox) return regBox;
    return dsBox;
  }
  if (d.aoiMode === "full_dataset") {
    return dsBox;
  }
  // viewport mode: intersect current Earth view bbox with dsBox if possible
  const viewBox = typeof getCurrentEarthViewBbox === "function" ? getCurrentEarthViewBbox() : null;
  if (viewBox && dsBox) {
    const w = Math.max(viewBox[0], dsBox[0]);
    const s = Math.max(viewBox[1], dsBox[1]);
    const e = Math.min(viewBox[2], dsBox[2]);
    const n = Math.min(viewBox[3], dsBox[3]);
    if (e > w && n > s) return [w, s, e, n];
  }
  return dsBox || viewBox;
}

async function submitInfDraftRun() {
  const d = state.infDraftRun;
  if (!d || d.submitting) return;
  if (!d.d1Code) {
    showToast("请先点击「主数据集 D1」选择目标数据集");
    openInfPickDatasetModal("d1");
    return;
  }
  if (!d.modelId) {
    showToast("请先点击「当前模型」选择解译 AI 模型");
    openInfPickModelModal();
    return;
  }
  const effBbox = resolveInfDraftEffectiveBbox(d);
  if (!effBbox) {
    showToast("当前解译范围无效，请调整视野或点击「范围」重新选择");
    return;
  }
  d.submitting = true;
  renderInfPipelineWindow();
  try {
    const res = await apiJson(
      `/api/v1/model/datasets/${encodeURIComponent(d.d1Code)}/ai-infer`,
      {
        method: "POST",
        body: {
          model_id: d.modelId,
          compare_dataset_code: d.d2Code || undefined,
          aoi_mode: d.aoiMode || "viewport",
          aoi_bbox: effBbox,
          gsd_mode: d.gsdMode || "model_gsd",
          patch_size: Number(d.patchSize) || 512,
          overlap_px: Number(d.overlapPx ?? 64),
          threshold: Number(d.threshold ?? 0.45),
          merge_seam_polygons: true,
          title: d.title ? d.title.trim() : undefined,
        },
      }
    );
    state.infDraftRun = null;
    if (res.job) {
      state.infPipelineModalJobId = res.job.job_id;
      handleActiveInferenceProjectRealtimeEvent({
        job_id: res.job.job_id,
        dataset_code: d.d1Code,
        compare_dataset_code: d.d2Code || null,
        model_id: d.modelId,
        model_name: res.job.model_name || d.modelName,
        params: res.job.params || {
          aoi_mode: d.aoiMode,
          aoi_bbox: effBbox,
          gsd_mode: d.gsdMode,
          patch_size: d.patchSize,
          overlap_px: d.overlapPx,
          threshold: d.threshold,
        },
        status: res.job.status || "QUEUED",
        progress_pct: 0,
        processed_tiles: 0,
        total_tiles: res.job.params?.estimated_tiles || 0,
        detected_count: 0,
      });
      state.infSelectedJobId = res.job.job_id;
      $("inference-project-card")?.classList.remove("hidden");
      renderActiveInferenceJobCard();
    } else {
      await loadInferenceWorkbenchJobs();
    }
    showToast("已提交 AI 解译任务，算力节点正在实时回传进度");
  } catch (err) {
    d.submitting = false;
    renderInfPipelineWindow();
    showToast(`提交解译任务失败: ${err.message}`);
  }
}

async function enterInfEditMode(assetId) {
  const asset = (state.activeInferenceProjectAssets || state.dsAssets || []).find(
    (a) => a.asset_id === assetId
  );
  if (!asset) return;
  if (!state.dsVisibleAssetIds.has(assetId)) {
    await toggleDatasetAssetOverlay(assetId, { forceOn: true, silent: true });
  }
  state.infEditMode = true;
  state.infEditAssetId = assetId;
  state.infEditTool = "pick";
  state.infEditDrawPts = [];
  const dl = $("dl-inf-edit-classes");
  if (dl) {
    const cands = getInferenceClassCandidates(assetId);
    dl.innerHTML = cands.map((c) => `<option value="${escapeHtml(c)}"></option>`).join("");
    if ($("inp-inf-edit-class") && cands[0]) {
      $("inp-inf-edit-class").value = cands[0];
    }
  }
  if ($("inf-edit-asset-label")) {
    $("inf-edit-asset-label").textContent = asset.title || "矢量成果";
    $("inf-edit-asset-label").title = asset.title || "";
  }
  $("inf-edit-dock")?.classList.remove("hidden");
  updateInfEditDockUi();
  renderInferenceProjectCard();
  showToast("已进入在线修编模式：点击图斑可改类或删除，切换「补画多边形」可手绘补漏");
}

function exitInfEditMode({ silent = false } = {}) {
  const wasOn = state.infEditMode;
  state.infEditMode = false;
  state.infEditAssetId = null;
  state.infEditTool = "pick";
  state.infEditDrawPts = [];
  $("inf-edit-dock")?.classList.add("hidden");
  if (wasOn) {
    syncEarthVectorScene();
    renderInferenceProjectCard();
    if (!silent) showToast("已退出在线修编模式");
  }
}

function setInfEditTool(tool) {
  state.infEditTool = tool === "draw-poly" ? "draw-poly" : "pick";
  state.infEditDrawPts = [];
  updateInfEditDockUi();
  syncEarthVectorScene();
}

function updateInfEditDockUi() {
  document.querySelectorAll("[data-inf-edit-tool]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.infEditTool === state.infEditTool);
  });
  const isDraw = state.infEditTool === "draw-poly";
  $("inf-edit-draw-controls")?.classList.toggle("hidden", !isDraw);
  const n = state.infEditDrawPts.length;
  if ($("inf-edit-draw-pts-cnt")) $("inf-edit-draw-pts-cnt").textContent = `${n} 点`;
  if ($("btn-inf-edit-draw-finish")) $("btn-inf-edit-draw-finish").disabled = n < 3;
  if ($("btn-inf-edit-draw-undo")) $("btn-inf-edit-draw-undo").disabled = n === 0;
}

function addInfEditDrawVertex(lon, lat) {
  state.infEditDrawPts.push([Number(lon), Number(lat)]);
  updateInfEditDockUi();
  syncEarthVectorScene();
}

async function finishInfEditDrawPolygon() {
  if (!state.infEditMode || !state.infEditAssetId || state.infEditDrawPts.length < 3) return;
  const dsCode = state.activeInferenceProject?.dataset_code || state.activeMosaicDatasetCode;
  if (!dsCode) return;
  const ring = [...state.infEditDrawPts, state.infEditDrawPts[0]];
  const className = String($("inp-inf-edit-class")?.value || "耕地").trim() || "耕地";
  const btn = $("btn-inf-edit-draw-finish");
  if (btn) btn.disabled = true;
  try {
    const resp = await apiJson(
      `/api/v1/model/datasets/${encodeURIComponent(dsCode)}/assets/${encodeURIComponent(
        state.infEditAssetId
      )}/features`,
      {
        method: "POST",
        body: {
          class_name: className,
          confidence: 1.0,
          geometry: {
            type: "Polygon",
            coordinates: [ring],
          },
        },
      }
    );
    state.infEditDrawPts = [];
    updateInfEditDockUi();
    if (resp.total_count != null) {
      const a1 = (state.activeInferenceProjectAssets || []).find(
        (a) => a.asset_id === state.infEditAssetId
      );
      if (a1) a1.feature_count = Number(resp.total_count);
      const a2 = (state.dsAssets || []).find((a) => a.asset_id === state.infEditAssetId);
      if (a2) a2.feature_count = Number(resp.total_count);
    }
    await fetchViewportInferenceAssetFeatures(state.infEditAssetId, { silent: true, force: true });
    renderInferenceProjectCard();
    syncEarthVectorScene();
    showToast(`已新增「${className}」图斑并持久化至矢量库`);
  } catch (err) {
    showToast(`保存补画多边形失败: ${err.message}`);
  } finally {
    updateInfEditDockUi();
  }
}

window.__onInferenceProjectJobSubmitted = async function (projectId, job, datasetCode) {
  if (!state.activeInferenceProject || state.activeInferenceProject.project_id !== projectId) return;
  if (datasetCode && state.activeInferenceProject.dataset_code !== datasetCode) {
    await activateInferenceProject(projectId, { preserveCamera: false });
    return;
  }
  if (job) {
    handleActiveInferenceProjectRealtimeEvent({
      job_id: job.job_id,
      project_id: projectId,
      dataset_code: datasetCode || state.activeInferenceProject.dataset_code,
      model_name: job.model_name,
      status: job.status || "QUEUED",
      progress_pct: 0,
      processed_tiles: 0,
      total_tiles: job.params?.estimated_tiles || 0,
      detected_count: 0,
      run_number: job.run_number || null,
    });
  }
};

window.__activateDatasetMosaicForInfer = async function (dsCode) {
  if (!dsCode || state.activeMosaicDatasetCode === dsCode) return;
  await activateDatasetMosaic(dsCode, {
    preserveCamera: false,
    silent: false,
    forInferenceProject: Boolean(state.activeInferenceProject),
  });
};

function bindInferenceProjectEvents() {
  initInfPipelineWindowDrag();
  $("btn-inf-wb-refresh")?.addEventListener("click", () => loadInferenceWorkbenchJobs());
  $("btn-inf-card-refresh")?.addEventListener("click", () => loadInferenceWorkbenchJobs());
  $("btn-inf-wb-close")?.addEventListener("click", () => {
    state.infSelectedJobId = null;
    $("inference-project-card")?.classList.add("hidden");
    $("modal-inf-pipeline")?.classList.add("hidden");
    if (state.infEditMode) exitInfEditMode({ silent: true });
  });
  $("btn-inf-browse-jobs")?.addEventListener("click", () => {
    openInfJobPickerModal();
  });
  $("btn-inf-create-job")?.addEventListener("click", async () => {
    await ensureInfDatasetsLoaded();
    openInfPipelineWindow({ draft: createInfDraftFromBase() });
  });
  $("inf-jobs-query")?.addEventListener("input", () => {
    state.infJobsPage = 1;
    renderInferenceProjectPipelineList();
  });
  document.querySelectorAll(".inf-job-filter-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.dataset.infJobFilter || "all";
      if (state.infJobStatusFilter === next) return;
      state.infJobStatusFilter = next;
      state.infJobsPage = 1;
      document.querySelectorAll(".inf-job-filter-btn").forEach((b) => {
        b.classList.toggle("active", (b.dataset.infJobFilter || "all") === next);
      });
      renderInferenceProjectPipelineList();
    });
  });
  $("btn-inf-proj-run-new")?.addEventListener("click", async () => {
    await ensureInfDatasetsLoaded();
    openInfPipelineWindow({ draft: createInfDraftFromBase() });
  });
  $("btn-inf-pipe-win-close")?.addEventListener("click", () => {
    setTimeout(() => {
      syncInfCardAndPipelineGeometry();
      renderActiveInferenceJobCard();
    }, 0);
  });
  $("btn-inf-pipe-win-run")?.addEventListener("click", submitInfDraftRun);
  $("btn-inf-pipe-win-stop")?.addEventListener("click", async () => {
    const jid = state.infPipelineModalJobId;
    if (!jid) return;
    try {
      await apiJson(`/api/v1/ai-inference/jobs/${encodeURIComponent(jid)}/cancel`, { method: "POST" });
      showToast("已请求停止该解译任务");
      await refreshActiveInferenceProject();
    } catch (err) {
      showToast(`停止失败: ${err.message}`);
    }
  });
  $("btn-inf-pipe-win-clone")?.addEventListener("click", () => {
    const jobs = state.activeInferenceProjectJobs || [];
    const job = jobs.find((j) => j.job_id === state.infPipelineModalJobId);
    if (!job) return;
    const p = job.params || {};
    state.infDraftRun = createInfDraftFromBase({
      d1Code: job.dataset_code || state.activeInferenceProject?.dataset_code || "",
      d2Code: job.compare_dataset_code || p.compare_dataset_code || "",
      aoiMode: p.aoi_mode || "viewport",
      aoiBbox: p.aoi_bbox || null,
      modelId: job.model_id || "",
      modelName: job.model_name || "",
      gsdMode: p.gsd_mode || "model_gsd",
      patchSize: p.patch_size || 512,
      overlapPx: p.overlap_px != null ? p.overlap_px : 64,
      threshold: p.threshold != null ? p.threshold : 0.45,
    });
    state.infPipelineModalJobId = null;
    renderInfPipelineWindow();
    showToast("已复用该任务配置为新草稿，可直接调整节点并开始解译");
  });

  // 4 个流水线节点弹窗事件绑定
  $("btn-inf-job-log-copy")?.addEventListener("click", async () => {
    const txt = $("inf-job-log-terminal")?.textContent || "";
    try {
      await navigator.clipboard.writeText(txt);
      showToast("已复制解译日志至剪贴板");
    } catch {
      showToast("复制失败，请手动选中复制");
    }
  });
  $("btn-inf-job-log-refresh")?.addEventListener("click", async () => {
    await loadInferenceWorkbenchJobs();
    renderInfJobLogModal();
    showToast("已刷新任务状态与日志");
  });
  $("form-inf-dsp-search")?.addEventListener("submit", (e) => {
    e.preventDefault();
    searchInfDatasetPreviewCandidates();
  });
  document.querySelectorAll(".inf-dsp-days-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const days = Number(btn.dataset.dspDays || 0);
      document.querySelectorAll(".inf-dsp-days-btn").forEach((b) => {
        b.classList.toggle("active", b === btn);
      });
      if (days <= 0) {
        if ($("inp-inf-dsp-start")) $("inp-inf-dsp-start").value = "";
        if ($("inp-inf-dsp-end")) $("inp-inf-dsp-end").value = "";
      } else {
        const now = new Date();
        const start = new Date(now.getTime() - days * 86400 * 1000);
        if ($("inp-inf-dsp-start")) $("inp-inf-dsp-start").value = start.toISOString().slice(0, 10);
        if ($("inp-inf-dsp-end")) $("inp-inf-dsp-end").value = now.toISOString().slice(0, 10);
      }
      searchInfDatasetPreviewCandidates();
    });
  });
  $("btn-inf-dsp-batch-add")?.addEventListener("click", async () => {
    const ids = Array.from(state.infDspCheckedIds || []);
    if (ids.length === 0) return;
    $("btn-inf-dsp-batch-add").disabled = true;
    await addItemsToInfDspDataset(ids);
  });
  $("inf-pick-ds-query")?.addEventListener("input", () => {
    state.infPickDsPage = 1;
    renderInfPickDatasetList();
  });
  $("btn-inf-pick-ds-create")?.addEventListener("click", () => {
    state.infCreateDatasetReturnRole = state.infPickDatasetRole || "d1";
    closeModal("modal-inf-pick-dataset");
    openStandaloneCreateDatasetModal();
  });
  $("btn-inf-pick-ds-clear-d2")?.addEventListener("click", () => {
    if (state.infDraftRun) {
      state.infDraftRun.d2Code = "";
      state.infDraftRun.d2Name = "";
      state.infDraftRun.d2Gsd = "";
    }
    closeModal("modal-inf-pick-dataset");
    renderInfPipelineWindow();
  });

  document.querySelectorAll("[data-inf-pipe-aoi]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.infPendingAoiMode = btn.dataset.infPipeAoi || "viewport";
      document.querySelectorAll("[data-inf-pipe-aoi]").forEach((b) => {
        b.classList.toggle("active", b.dataset.infPipeAoi === state.infPendingAoiMode);
      });
    });
  });
  $("btn-inf-pick-aoi-draw")?.addEventListener("click", () => {
    closeModal("modal-inf-pick-aoi");
    closeModal("modal-inf-pipeline");
    state.drawAoiReturnToInfPipeAoi = true;
    setDrawAoiMode(true);
    showToast("请在三维地球上按住鼠标左键拖动框选解译范围");
  });
  $("btn-inf-pick-aoi-ok")?.addEventListener("click", () => {
    if (!state.infDraftRun) state.infDraftRun = createInfDraftFromBase();
    if (
      state.infPendingAoiMode === "custom_bbox" &&
      !(Array.isArray(state.infDraftRun.aoiBbox) && state.infDraftRun.aoiBbox.length === 4)
    ) {
      closeModal("modal-inf-pick-aoi");
      closeModal("modal-inf-pipeline");
      state.drawAoiReturnToInfPipeAoi = true;
      setDrawAoiMode(true);
      showToast("请在三维地球上拖动框选解译 AOI 范围");
      return;
    }
    state.infDraftRun.aoiMode = state.infPendingAoiMode;
    closeModal("modal-inf-pick-aoi");
    renderInfPipelineWindow();
  });

  $("inf-pick-model-query")?.addEventListener("input", () => renderInfPickModelList());

  $("inp-inf-param-thresh")?.addEventListener("input", (e) => {
    if ($("inf-param-thresh-val")) {
      $("inf-param-thresh-val").textContent = Number(e.target.value || 0.45).toFixed(2);
    }
  });
  $("form-inf-pick-params")?.addEventListener("submit", (e) => {
    e.preventDefault();
    if (!state.infDraftRun) state.infDraftRun = createInfDraftFromBase();
    state.infDraftRun.gsdMode = $("sel-inf-param-gsd")?.value || "model_gsd";
    state.infDraftRun.patchSize = Number($("sel-inf-param-patch")?.value) || 512;
    state.infDraftRun.overlapPx = Number($("sel-inf-param-overlap")?.value ?? 64);
    state.infDraftRun.threshold = Number($("inp-inf-param-thresh")?.value ?? 0.45);
    state.infDraftRun.title = String($("inp-inf-param-title")?.value || "").trim();
    closeModal("modal-inf-pick-params");
    renderInfPipelineWindow();
  });

  document.querySelectorAll("[data-inf-edit-tool]").forEach((btn) => {
    btn.addEventListener("click", () => setInfEditTool(btn.dataset.infEditTool));
  });
  $("btn-inf-edit-draw-finish")?.addEventListener("click", finishInfEditDrawPolygon);
  $("btn-inf-edit-draw-undo")?.addEventListener("click", () => {
    state.infEditDrawPts.pop();
    updateInfEditDockUi();
    syncEarthVectorScene();
  });
  $("btn-inf-edit-draw-cancel")?.addEventListener("click", () => {
    state.infEditDrawPts = [];
    updateInfEditDockUi();
    syncEarthVectorScene();
  });
  $("btn-inf-edit-exit")?.addEventListener("click", () => exitInfEditMode());

  document.addEventListener("keydown", (ev) => {
    if (!state.infEditMode) return;
    const tag = String(ev.target?.tagName || "").toUpperCase();
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (state.infEditTool === "draw-poly" && (ev.key === "Enter" || ev.key === " ")) {
      if (state.infEditDrawPts.length >= 3) {
        ev.preventDefault();
        finishInfEditDrawPolygon();
      }
      return;
    }
    if (
      (ev.key === "Delete" || ev.key === "Backspace" || ev.key === "x" || ev.key === "X") &&
      state.dsPickedInferFeature?.featureId
    ) {
      ev.preventDefault();
      $("btn-infer-pick-delete")?.click();
    }
  });
}


  return {
    apiJson,
    loadInferenceWorkbenchJobs,
    openInfJobPickerModal,
    openInferenceJobCard,
    loadLinkedInferenceProjectsForDataset,
    bindDatasetLinkedInfProjClicks,
    renderInferenceProjectCard,
    renderInferenceProjectPipelineList,
    openInfPipelineWindow,
    renderInfPipelineWindow,
    createInfDraftFromBase,
    resolveInfDatasetMeta,
    formatInfJobDisplayTitle,
    formatInfGsdShort,
    ensureInfDatasetsLoaded,
    getInferenceClassCandidates,
    addInfEditDrawVertex,
    updateInfEditDockUi,
    exitInfEditMode,
    handleActiveInferenceProjectRealtimeEvent,
    bindInferenceProjectEvents,
  };
}
