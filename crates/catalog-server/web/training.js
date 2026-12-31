// =============================================================================
// ImageBot 遥感 AI 模型训练工作台与 AI 模型检视中心 (training.js v2)
// =============================================================================

import {
  buildArchitectureTopologyBlueprint,
  renderTopologySvgMarkup,
} from "./arch_topology.js";
import { createTaskParadigmDropdown } from "./js/core/task_paradigm_select.js";

const TASK_LABELS = {
  segmentation: "地物分割",
  detection: "目标检测",
  change_detection: "变化检测",
  classification: "场景分类",
  foundation: "通用基座",
};

const RUN_STATUS_LABELS = {
  QUEUED: "排队等待",
  RUNNING: "训练中",
  STOPPING: "正在停止",
  STOPPED: "已停止",
  COMPLETED: "已完成",
  FAILED: "失败",
};

const COMPARE_COLORS = ["#a371f7", "#f778ba", "#39c5cf"];

function $(id) {
  return document.getElementById(id);
}

export function initModelTrainingModule(ctx) {
  const {
    state,
    openModal,
    closeModal,
    showToast,
    showConfirmDialog,
    escapeHtml,
    formatBytes,
    switchTab,
    reloadActiveDatasetAssets,
    getCurrentMapViewportSpatialScope,
    startDatasetAiInferDrawAoi,
    switchDatasetInspectorTab,
  } = ctx;

  let trTaskParadigmDropdown = null;

  const trState = {
    initialized: false,
    sideSubtab: "projects", // "projects" | "models" | "workers"
    runSubView: "metrics", // "metrics" | "previews" | "logs"
    architectures: [],
    sharedAiDir: "",
    pluginDir: "",
    workers: [],
    selectedWorkerId: null,
    projects: [],
    sampleSets: [],
    aiModels: [],
    activeProjectId: null,
    activeProjectDetail: null, // { project, sample_set, runs, published_models }
    selectedRunId: null,
    compareRunIds: [], // 最多勾选 3 个历史 Run 叠加对比曲线
    hoverEpochLoss: null,
    hoverEpochMetric: null,
    selectedModelId: null,
    selectedArchId: null,
    launchStep: 1,
    archPickerSelectedId: null,
    cloningFromRun: null,
    editingProject: null,
    ssPickerTarget: "active-project", // "active-project" | "project-form"
    ssPickerTaskFilter: "",
    activeGrantSampleSet: null,
    activeSampleSetGrants: [],
    userSuggestItems: [],
    userSuggestIndex: -1,
    userSuggestTimer: null,
    pollTimer: null,
    wsConnected: false,
    wsCoalesceTimer: null,
    wsRefreshQueued: false,
    refreshInFlight: false,
    loadedForUser: null,
    projectScope: "mine", // "mine" (当前登录用户专属) | "all" (仅管理员可切换查看全部用户)
    projectsSidebarCollapsed: false,
    pvZoom: 1,
    pvPanX: 0,
    pvPanY: 0,
    topoArchSpec: null,
    topoCallerMode: null, // null | "arch-picker" | "launch-run" | "project"
    topoDefaultSpec: {
      inChannels: 3,
      imgSize: 512,
      numFgClasses: 4,
      sourceLabel: "架构推荐规格",
      sourceTaskType: null,
      bitDepthLabel: "",
    },
    topoLiveSpec: { inChannels: 3, imgSize: 512, numFgClasses: 4, bitDepthLabel: "", customized: false },
    topoBlueprint: null,
    topoSelectedNodeId: null,
    topoZoom: 1,
    topoPanX: 0,
    topoPanY: 0,
    inferModels: [],
    inferAoiMode: "viewport", // "viewport" | "custom_bbox" | "full_dataset"
    inferCustomBbox: null,
    inferJobsByDs: new Map(),
  };

  function resetTrainingWorkspaceState() {
    if (trState.pollTimer) {
      clearInterval(trState.pollTimer);
      trState.pollTimer = null;
    }
    if (trState.wsCoalesceTimer) {
      clearTimeout(trState.wsCoalesceTimer);
      trState.wsCoalesceTimer = null;
    }
    trState.wsRefreshQueued = false;
    trState.projects = [];
    trState.sampleSets = [];
    trState.aiModels = [];
    trState.workers = [];
    trState.selectedWorkerId = null;
    trState.activeProjectId = null;
    trState.activeProjectDetail = null;
    trState.selectedRunId = null;
    trState.compareRunIds = [];
    trState.hoverEpochLoss = null;
    trState.hoverEpochMetric = null;
    trState.selectedModelId = null;
    trState.editingProject = null;
    trState.cloningFromRun = null;
    trState.activeSampleSetGrants = [];
    trState.userSuggestItems = [];
    trState.userSuggestIndex = -1;
    trState.loadedForUser = null;
    trState.projectScope = "mine";
    trState.projectsSidebarCollapsed = false;
    document.querySelectorAll(".tr-scope-btn").forEach((b) => {
      b.classList.toggle("active", b.dataset.trScope === "mine");
    });
    updateTopNavBadge();
    renderProjectsList();
    renderAiModelsList();
    renderWorkersList();
    syncTrainingSidebarCollapseState();
    syncRightMainStageVisibility();
  }

  function requireLogin() {
    if (!state.authenticated) {
      openModal("modal-login");
      return false;
    }
    return true;
  }

  function taskBadgeHtml(taskType) {
    const t = String(taskType || "segmentation").toLowerCase();
    return `<span class="ds-proj-task-badge is-${escapeHtml(t)}">${escapeHtml(
      TASK_LABELS[t] || t
    )}</span>`;
  }

  function runStatusBadgeHtml(status) {
    const st = String(status || "QUEUED").toUpperCase();
    const cls =
      st === "COMPLETED"
        ? "is-ok"
        : st === "RUNNING" || st === "QUEUED"
          ? "is-running"
          : st === "FAILED"
            ? "is-err"
            : "is-warn";
    return `<span class="tr-badge ${cls}">${escapeHtml(RUN_STATUS_LABELS[st] || st)}</span>`;
  }

  async function apiJson(url, opts = {}) {
    const headers = { ...(opts.headers || {}) };
    if (opts.body && typeof opts.body === "object" && !(opts.body instanceof FormData)) {
      headers["Content-Type"] = "application/json";
      opts.body = JSON.stringify(opts.body);
    }
    const resp = await fetch(url, { ...opts, headers });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      throw new Error(data.error || `请求失败 (HTTP ${resp.status})`);
    }
    return data;
  }

  // 暴露给全局「浏览样本集」对话框复用的钩子（统一收口样本集管理入口）
  window.trCreateProjectFromSampleSet = (ss) => {
    if (!ss) return;
    closeModal("modal-sample-set-browser");
    switchSideSubtab("projects");
    openTrainingProjectModal("create", null, ss);
  };

  window.trOpenSampleSetGrants = (ss) => {
    if (!ss) return;
    openSampleSetGrantsModal(ss);
  };

  window.trDeleteSampleSet = async (ss) => {
    if (!ss || !requireLogin()) return false;
    const ok = await showConfirmDialog({
      title: "删除样本集",
      targetHtml: `<strong>${escapeHtml(ss.name)}</strong> <code translate="no">${escapeHtml(
        ss.code
      )}_v${ss.version || 1}</code>`,
      message: "将同时清理服务器共享目录下的样本切片文件与所有关联授权记录，不影响原样本工程图斑。",
      confirmLabel: "确认删除",
      danger: true,
    });
    if (!ok) return false;
    try {
      await apiJson(`/api/v1/model/sample-sets/${encodeURIComponent(ss.sample_set_id)}`, {
        method: "DELETE",
      });
      showToast("已删除样本集");
      await refreshTrainingWorkspace({ silent: true });
      return true;
    } catch (err) {
      showToast(err.message);
      return false;
    }
  };

  // ---------------------------------------------------------------------------
  // 1. 数据加载与定时轮询
  // ---------------------------------------------------------------------------

  async function loadArchitectures() {
    try {
      const data = await apiJson("/api/v1/training/architectures");
      trState.architectures = Array.isArray(data.architectures) ? data.architectures : [];
      if (typeof data.shared_ai_dir === "string" && data.shared_ai_dir.trim()) {
        trState.sharedAiDir = data.shared_ai_dir.trim();
      }
      if (typeof data.plugin_dir === "string" && data.plugin_dir.trim()) {
        trState.pluginDir = data.plugin_dir.trim();
      }
    } catch {
      // ignore offline startup
    }
  }

  async function refreshTrainingWorkspace({ silent = false } = {}) {
    if (!state.authenticated) {
      resetTrainingWorkspaceState();
      return;
    }
    if (trState.refreshInFlight) {
      trState.wsRefreshQueued = true;
      return;
    }
    trState.refreshInFlight = true;
    try {
      await loadArchitectures();
      const effectiveScope =
        state.role === "admin" && trState.projectScope === "all" ? "all" : "mine";
      const [projData, ssData, modelData, workerData] = await Promise.all([
        apiJson(`/api/v1/training/projects?scope=${encodeURIComponent(effectiveScope)}`).catch(
          () => ({ projects: [] })
        ),
        apiJson("/api/v1/model/sample-sets").catch(() => ({ sample_sets: [] })),
        apiJson("/api/v1/ai-models?include_archived=true").catch(() => ({ models: [] })),
        apiJson("/api/v1/training/workers").catch(() => ({ workers: [] })),
      ]);

      trState.projects = Array.isArray(projData.projects) ? projData.projects : [];
      trState.sampleSets = Array.isArray(ssData.sample_sets) ? ssData.sample_sets : [];
      trState.aiModels = Array.isArray(modelData.models) ? modelData.models : [];
      trState.workers = Array.isArray(workerData.workers) ? workerData.workers : [];

      if (
        (!trState.selectedModelId ||
          !trState.aiModels.some((m) => m.model_id === trState.selectedModelId)) &&
        trState.aiModels.length > 0
      ) {
        const firstTrained =
          trState.aiModels.find((m) => m.source_kind === "TRAINED") || trState.aiModels[0];
        trState.selectedModelId = firstTrained.model_id;
      }

      if (
        (!trState.selectedWorkerId ||
          !trState.workers.some((w) => w.worker_id === trState.selectedWorkerId)) &&
        trState.workers.length > 0
      ) {
        const firstOnline = trState.workers.find((w) => w.is_online) || trState.workers[0];
        trState.selectedWorkerId = firstOnline.worker_id;
      }

      updateTopNavBadge();
      renderProjectsList();
      renderAiModelsList();
      renderWorkersList();
      syncLaunchModalWorkerHint();

      if (
        trState.activeProjectId &&
        !trState.projects.some((p) => p.training_project_id === trState.activeProjectId)
      ) {
        trState.activeProjectId = null;
        trState.activeProjectDetail = null;
        trState.selectedRunId = null;
      }

      if (!trState.activeProjectId && trState.projects.length > 0 && !silent) {
        await selectTrainingProject(trState.projects[0].training_project_id, { silent: true });
      } else if (trState.activeProjectId) {
        await selectTrainingProject(trState.activeProjectId, { silent: true });
      } else {
        syncRightMainStageVisibility();
      }
      if (trState.sideSubtab === "models") {
        renderAiModelInspectorStage();
      } else if (trState.sideSubtab === "workers") {
        renderWorkerInspectorStage();
      }
    } catch (err) {
      if (!silent) showToast(`刷新模型训练工作台失败: ${err.message}`);
    } finally {
      trState.refreshInFlight = false;
      if (trState.wsRefreshQueued) {
        trState.wsRefreshQueued = false;
        scheduleCoalescedRefresh(140);
      }
    }
  }

  function scheduleCoalescedRefresh(delayMs = 180) {
    if (!state.authenticated) return;
    if (trState.wsCoalesceTimer) return;
    trState.wsCoalesceTimer = setTimeout(() => {
      trState.wsCoalesceTimer = null;
      refreshTrainingWorkspace({ silent: true });
    }, delayMs);
  }

  function syncLaunchModalWorkerHint() {
    const hintEl = $("tr-launch-worker-hint");
    if (!hintEl) return;
    const onlineCnt = trState.workers.filter((w) => w.is_online).length;
    hintEl.textContent =
      onlineCnt > 0
        ? `🟢 ${onlineCnt} 个算力节点在线，提交后立即启动训练`
        : "⚪ 当前无在线算力容器，提交后进入队列（启动 ib-modules 后自动认领）";
  }

  function updateTopNavBadge() {
    const activeCnt = trState.projects.filter((p) => {
      const st = p.active_run_status || p.latest_run_status;
      return st === "RUNNING" || st === "QUEUED";
    }).length;
    const badge = $("nav-active-train-badge");
    if (badge) {
      badge.textContent = String(activeCnt);
      badge.classList.toggle("hidden", activeCnt === 0);
    }
  }

  function syncTrainingPolling(isTrainingTabActive) {
    if (trState.pollTimer) {
      clearInterval(trState.pollTimer);
      trState.pollTimer = null;
    }
    if (isTrainingTabActive) {
      refreshTrainingWorkspace({ silent: false });
      // 主消息流由 /api/v1/ws/events WebSocket 实时推送，仅当 WS 临时中断时每 8s 兜底刷新
      trState.pollTimer = setInterval(() => {
        if (!trState.wsConnected) {
          refreshTrainingWorkspace({ silent: true });
        }
      }, 8000);
    }
  }

  function handleRealtimeEvent(msg) {
    if (!state.authenticated || !msg || typeof msg.topic !== "string") return;
    const topic = msg.topic;
    const p = msg.payload || {};

    if (topic === "system.resync") {
      scheduleCoalescedRefresh(80);
      return;
    }

    if (topic === "training.worker_status" && p.worker_id) {
      const idx = trState.workers.findIndex((w) => w.worker_id === p.worker_id);
      const wasOnline = idx >= 0 ? Boolean(trState.workers[idx].is_online) : false;
      const isOnline = Boolean(p.is_online);
      const nextNode = {
        ...(idx >= 0 ? trState.workers[idx] : {}),
        worker_id: p.worker_id,
        hostname: p.hostname ?? trState.workers[idx]?.hostname ?? null,
        capabilities: Array.isArray(p.capabilities)
          ? p.capabilities
          : trState.workers[idx]?.capabilities || ["train", "infer"],
        device_kind: p.device_kind || trState.workers[idx]?.device_kind || "CUDA",
        gpu_name: p.gpu_name ?? trState.workers[idx]?.gpu_name ?? null,
        vram_total_mb: p.vram_total_mb ?? trState.workers[idx]?.vram_total_mb ?? null,
        vram_free_mb: p.vram_free_mb ?? trState.workers[idx]?.vram_free_mb ?? null,
        supported_archs: Array.isArray(p.supported_archs)
          ? p.supported_archs
          : trState.workers[idx]?.supported_archs || [],
        active_run_id: p.active_run_id ?? null,
        status: isOnline ? "ONLINE" : "OFFLINE",
        version: p.version ?? trState.workers[idx]?.version ?? null,
        last_heartbeat_at:
          p.last_heartbeat_at || trState.workers[idx]?.last_heartbeat_at || new Date().toISOString(),
        is_online: isOnline,
      };
      if (idx >= 0) {
        trState.workers[idx] = nextNode;
      } else {
        trState.workers.unshift(nextNode);
      }
      if (!trState.selectedWorkerId && isOnline) {
        trState.selectedWorkerId = p.worker_id;
      }
      renderWorkersList();
      syncLaunchModalWorkerHint();
      if (trState.sideSubtab === "workers") {
        renderWorkerInspectorStage();
      }
      const inTrainingTab = document.querySelector(".tab.active")?.dataset.tab === "training";
      if (inTrainingTab) {
        if (!wasOnline && isOnline) {
          showToast(
            `算力节点 ${p.worker_id} 已上线 (${p.gpu_name || p.device_kind || "Ready"})`
          );
        } else if (wasOnline && !isOnline) {
          showToast(`算力节点 ${p.worker_id} 已离线`);
        }
      }
      return;
    }

    if (topic === "training.architectures_updated") {
      loadArchitectures().then(() => {
        if (trState.sideSubtab === "workers") {
          renderWorkerInspectorStage();
        }
        if (!$("modal-tr-launch-run")?.classList.contains("hidden")) {
          renderLaunchArchCards();
        }
        if (!$("modal-tr-arch-picker")?.classList.contains("hidden")) {
          renderProjectArchPickerCards();
        }
      });
      return;
    }

    if (topic === "training.run_updated" || topic === "training.sample_set_updated") {
      scheduleCoalescedRefresh(180);
      return;
    }

    if (topic === "training.ai_model_updated") {
      scheduleCoalescedRefresh(180);
      refreshPublishedModelsInSampleExtractSelect();
    }
    if (topic === "dataset.ai_inference_updated") {
      handleDatasetInferRealtimeEvent(p);
    }
  }

  // ---------------------------------------------------------------------------
  // 2. 左侧栏与右侧主舞台严格双向联动（训练项目 | AI 模型库 | 算力资源）
  // ---------------------------------------------------------------------------

  function syncTrainingSidebarCollapseState() {
    const shell = $("app-shell");
    const isTrainingMode = Boolean(shell?.classList.contains("mode-training"));
    const collapsed =
      isTrainingMode &&
      trState.sideSubtab === "projects" &&
      Boolean(trState.projectsSidebarCollapsed);
    shell?.classList.toggle("tr-projects-collapsed", collapsed);

    const btn = $("btn-tr-toggle-projects-sidebar");
    const chev = $("tr-collapse-chevron-path");
    if (btn) {
      const isCollapsedPref = Boolean(trState.projectsSidebarCollapsed);
      btn.classList.toggle("is-collapsed", isCollapsedPref);
      btn.setAttribute("aria-expanded", isCollapsedPref ? "false" : "true");
      btn.setAttribute(
        "aria-label",
        isCollapsedPref ? "展开左侧训练项目列表" : "收起左侧训练项目列表"
      );
      btn.title = isCollapsedPref ? "展开左侧训练项目列表" : "收起左侧训练项目列表";
      if (chev) {
        chev.setAttribute(
          "d",
          isCollapsedPref ? "M8.75 6 11 8l-2.25 2" : "M10.75 6 8.5 8l2.25 2"
        );
      }
    }
  }

  function redrawActiveProjectCharts() {
    const detail = trState.activeProjectDetail;
    if (!detail || !Array.isArray(detail.runs) || detail.runs.length === 0) return;
    const run =
      detail.runs.find((r) => r.run_id === trState.selectedRunId) || detail.runs[0];
    if (!run) return;
    const hist = Array.isArray(run.metrics_history) ? run.metrics_history : [];
    const compareRuns = buildOverlayCompareRuns(run, detail.runs);
    drawInteractiveLossCanvas($("tr-canvas-loss"), run, hist, compareRuns);
    drawInteractiveMetricCanvas($("tr-canvas-metric"), run, hist, compareRuns);
  }

  function switchSideSubtab(subtab) {
    const next =
      subtab === "models" ? "models" : subtab === "workers" ? "workers" : "projects";
    trState.sideSubtab = next;
    document.querySelectorAll("[data-tr-subtab]").forEach((btn) => {
      const on = btn.dataset.trSubtab === next;
      btn.classList.toggle("active", on);
      btn.setAttribute("aria-selected", on ? "true" : "false");
    });
    $("tr-subtab-group-projects")?.classList.toggle("active", next === "projects");
    if ($("tr-side-pane-projects")) $("tr-side-pane-projects").hidden = next !== "projects";
    if ($("tr-side-pane-models")) $("tr-side-pane-models").hidden = next !== "models";
    if ($("tr-side-pane-workers")) $("tr-side-pane-workers").hidden = next !== "workers";
    syncTrainingSidebarCollapseState();
    syncRightMainStageVisibility();
    if (next === "projects") {
      requestAnimationFrame(() => redrawActiveProjectCharts());
    }
  }

  function syncRightMainStageVisibility() {
    const welcome = $("tr-empty-welcome");
    const projWs = $("tr-project-workspace");
    const modelWs = $("tr-model-workspace");
    const workerWs = $("tr-worker-workspace");
    if (trState.sideSubtab === "models") {
      welcome?.classList.add("hidden");
      projWs?.classList.add("hidden");
      workerWs?.classList.add("hidden");
      modelWs?.classList.remove("hidden");
      renderAiModelInspectorStage();
      return;
    }
    if (trState.sideSubtab === "workers") {
      welcome?.classList.add("hidden");
      projWs?.classList.add("hidden");
      modelWs?.classList.add("hidden");
      workerWs?.classList.remove("hidden");
      renderWorkerInspectorStage();
      return;
    }
    modelWs?.classList.add("hidden");
    workerWs?.classList.add("hidden");
    const hasProj = Boolean(trState.activeProjectDetail?.project);
    welcome?.classList.toggle("hidden", hasProj);
    projWs?.classList.toggle("hidden", !hasProj);
  }

  function renderWorkersList() {
    const onlineCnt = trState.workers.filter((w) => w.is_online).length;
    const countEl = $("tr-count-workers");
    if (countEl) {
      countEl.textContent =
        trState.workers.length > 0 ? `${onlineCnt}/${trState.workers.length}` : "0";
    }
    const listEl = $("tr-workers-list");
    if (!listEl) return;

    const q = ($("inp-tr-worker-search")?.value || "").trim().toLowerCase();
    const sf = $("sel-tr-worker-status")?.value || "";
    const filtered = trState.workers.filter((w) => {
      if (sf === "online" && !w.is_online) return false;
      if (sf === "offline" && w.is_online) return false;
      if (
        q &&
        !`${w.worker_id} ${w.hostname || ""} ${w.gpu_name || ""} ${w.device_kind || ""}`
          .toLowerCase()
          .includes(q)
      ) {
        return false;
      }
      return true;
    });

    if (trState.workers.length === 0) {
      listEl.innerHTML = `
        <div class="tr-side-item active">
          <div class="tr-side-item-head">
            <span class="tr-badge is-warn">待接入</span>
            <span class="tr-side-item-title">尚无注册的算力节点</span>
          </div>
          <div class="tr-side-item-meta">
            <span>可在右侧查看 ib-modules GPU 容器启动命令；无在线节点时仍可先行提交训练任务排队</span>
          </div>
        </div>
      `;
      return;
    }

    if (filtered.length === 0) {
      listEl.innerHTML = `<div class="empty-hint" style="padding:18px 14px">没有符合筛选条件的算力节点。</div>`;
      return;
    }

    listEl.innerHTML = filtered
      .map((w) => {
        const isAct = w.worker_id === trState.selectedWorkerId;
        const stBadge = w.is_online
          ? w.active_run_id
            ? `<span class="tr-badge is-running">训练中</span>`
            : `<span class="tr-badge is-ok">在线空闲</span>`
          : `<span class="tr-badge">离线</span>`;
        const vramTxt =
          w.vram_total_mb != null
            ? `显存 ${((w.vram_free_mb ?? w.vram_total_mb) / 1024).toFixed(1)}/${(
                w.vram_total_mb / 1024
              ).toFixed(1)} GB`
            : "共享内存";
        return `
          <div class="tr-side-item ${isAct ? "active" : ""}" data-worker-id="${escapeHtml(
            w.worker_id
          )}">
            <div class="tr-side-item-head">
              ${stBadge}
              <span class="tr-side-item-title mono-text" title="${escapeHtml(
                w.worker_id
              )}">${escapeHtml(w.worker_id)}</span>
            </div>
            <div class="tr-side-item-meta">
              <span>${escapeHtml(w.gpu_name || w.device_kind || "GPU Node")}</span>
              <span>·</span>
              <span class="mono-text">${escapeHtml(vramTxt)}</span>
            </div>
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll("[data-worker-id]").forEach((row) => {
      row.addEventListener("click", () => {
        trState.selectedWorkerId = row.dataset.workerId;
        renderWorkersList();
        renderWorkerInspectorStage();
      });
    });
  }

  function renderWorkerInspectorStage() {
    const ws = $("tr-worker-workspace");
    if (!ws || trState.sideSubtab !== "workers") return;

    const online = trState.workers.filter((w) => w.is_online);
    const busy = online.filter((w) => w.active_run_id);
    const queuedProjs = trState.projects.filter(
      (p) => (p.active_run_status || p.latest_run_status) === "QUEUED"
    ).length;
    const sharedDir = trState.sharedAiDir || "<CATALOG_SHARED_AI_DIR>";
    const pluginDir = trState.pluginDir || `${sharedDir}/model-plugins`;
    const pluginArchCnt = trState.architectures.filter(
      (a) => a.source_kind === "PLUGIN" || a.source_kind === "WORKER"
    ).length;
    const cliCmd = `ib-modules all --catalog-url ${window.location.origin} --shared-dir "${sharedDir}"`;
    const dockerCmd = `docker run -d --name ib-modules-worker --gpus all --network host \\\n  -v "${sharedDir}:${sharedDir}" \\\n  -e CATALOG_AUTH_TOKEN="<CATALOG_AUTH_TOKEN>" \\\n  imagebot/ib-modules:latest all --catalog-url ${window.location.origin} --shared-dir "${sharedDir}"`;

    const sel =
      trState.workers.find((w) => w.worker_id === trState.selectedWorkerId) ||
      trState.workers[0] ||
      null;

    let nodeDetailHtml = "";
    if (sel) {
      const totalMb = Number(sel.vram_total_mb) || 0;
      const freeMb = sel.vram_free_mb != null ? Number(sel.vram_free_mb) : totalMb;
      const usedMb = Math.max(0, totalMb - freeMb);
      const usedPct = totalMb > 0 ? Math.min(100, (usedMb / totalMb) * 100) : 0;
      const hbStr = sel.last_heartbeat_at
        ? new Date(sel.last_heartbeat_at).toLocaleString("zh-CN", { hour12: false })
        : "--";
      const caps = Array.isArray(sel.capabilities) && sel.capabilities.length > 0
        ? sel.capabilities.join(" / ")
        : "train / infer";
      const archs = Array.isArray(sel.supported_archs) && sel.supported_archs.length > 0
        ? sel.supported_archs.map((a) => `<code class="tr-hp-chip" translate="no">${escapeHtml(a)}</code>`).join(" ")
        : `<span class="muted-text">支持平台全部内置遥感训练与推理架构</span>`;

      nodeDetailHtml = `
        <div class="tr-card">
          <div class="tr-card-head">
            <strong>选中算力节点详情 · <code class="mono-text" translate="no">${escapeHtml(
              sel.worker_id
            )}</code></strong>
            <span class="tr-badge ${
              sel.is_online ? (sel.active_run_id ? "is-running" : "is-ok") : ""
            }">${sel.is_online ? (sel.active_run_id ? "正在执行训练" : "在线空闲") : "已离线"}</span>
          </div>
          <div class="tr-spec-kv">
            <span class="tr-spec-k">计算设备 / GPU</span>
            <span class="tr-spec-v">${escapeHtml(
              sel.gpu_name || sel.device_kind || "CUDA / CPU Worker"
            )}</span>
            <span class="tr-spec-k">所在主机与版本</span>
            <span class="tr-spec-v">${escapeHtml(sel.hostname || "--")} · v${escapeHtml(
              sel.version || "1.0"
            )}</span>
            <span class="tr-spec-k">显存实时占用</span>
            <span class="tr-spec-v">
              ${
                totalMb > 0
                  ? `<div style="display:flex;flex-direction:column;gap:5px;max-width:360px">
                       <span>已用 ${(usedMb / 1024).toFixed(2)} GB / 总计 ${(
                         totalMb / 1024
                       ).toFixed(2)} GB（空闲 ${(freeMb / 1024).toFixed(2)} GB）</span>
                       <div class="tr-vram-bar"><div class="tr-vram-fill" style="width:${usedPct.toFixed(
                         1
                       )}%"></div></div>
                     </div>`
                  : "未上报独立显存容量"
              }
            </span>
            <span class="tr-spec-k">节点服务职责</span>
            <span class="tr-spec-v">${escapeHtml(caps)}</span>
            <span class="tr-spec-k">当前执行任务</span>
            <span class="tr-spec-v">${
              sel.active_run_id
                ? `<code translate="no">${escapeHtml(sel.active_run_id)}</code>`
                : "空闲待命（随时认领新训练队列）"
            }</span>
            <span class="tr-spec-k">最近心跳时间</span>
            <span class="tr-spec-v">${escapeHtml(hbStr)}</span>
            <span class="tr-spec-k">支持模型架构</span>
            <span class="tr-spec-v" style="display:flex;flex-wrap:wrap;gap:5px">${archs}</span>
          </div>
        </div>
      `;
    }

    ws.innerHTML = `
      <div class="tr-proj-header">
        <div class="tr-proj-header-main">
          <div class="tr-proj-title-line">
            <span class="tr-badge ${online.length > 0 ? "is-ok" : "is-warn"}">${
              online.length > 0 ? `算力集群在线 (${online.length})` : "暂无在线算力节点"
            }</span>
            <h2>训练与推理解译算力资源 (ib-modules)</h2>
          </div>
          <div class="tr-proj-desc">独立 GPU 容器通过租约拉取训练队列、共享目录零拷贝读取样本集切片，并实时回传 Epoch 指标、验证集预测对比图与最优模型权重。</div>
        </div>
        <div class="tr-proj-header-actions">
          <button type="button" id="btn-tr-worker-stage-refresh" class="btn">刷新节点状态</button>
        </div>
      </div>

      <div class="tr-model-body">
        <div class="tr-kpi-strip" style="grid-template-columns: repeat(4, minmax(0, 1fr))">
          <div class="tr-kpi-cell">
            <span class="tr-kpi-label">在线节点 / 已注册</span>
            <strong class="tr-kpi-highlight">${online.length} / ${trState.workers.length}</strong>
            <small>${online.length > 0 ? "心跳正常 (≤ 45s)" : "等待算力容器接入"}</small>
          </div>
          <div class="tr-kpi-cell">
            <span class="tr-kpi-label">正在执行训练</span>
            <strong class="mono-text">${busy.length} 节点</strong>
            <small>${online.length - busy.length} 个空闲可用节点</small>
          </div>
          <div class="tr-kpi-cell">
            <span class="tr-kpi-label">我的排队待认领项目</span>
            <strong class="mono-text">${queuedProjs}</strong>
            <small>节点上线后自动按序认领</small>
          </div>
          <div class="tr-kpi-cell">
            <span class="tr-kpi-label">AI 共享存储目录</span>
            <strong class="mono-text" title="${escapeHtml(sharedDir)}" translate="no">${escapeHtml(
              sharedDir
            )}</strong>
            <small>样本集与权重共享挂载根路径</small>
          </div>
        </div>

        ${nodeDetailHtml}

        <div class="tr-card">
          <div class="tr-card-head">
            <strong>接入新 GPU 算力节点（支持本机或远程 Docker 容器横向扩容）</strong>
            <div style="display:flex;gap:6px">
              <button type="button" id="btn-tr-copy-cli-cmd" class="btn btn-xs">复制本地启动命令</button>
              <button type="button" id="btn-tr-copy-docker-cmd" class="btn btn-xs">复制 Docker 容器命令</button>
            </div>
          </div>
          <div style="padding:12px 14px;display:flex;flex-direction:column;gap:10px">
            <div>
              <div class="muted-text" style="font-size:11.5px;margin-bottom:4px">方式一：本地 Python / Conda GPU 环境直接启动 Worker + 推理服务</div>
              <pre class="tr-worker-cmd-pre" translate="no">${escapeHtml(cliCmd)}</pre>
            </div>
            <div>
              <div class="muted-text" style="font-size:11.5px;margin-bottom:4px">方式二：Docker GPU 容器化守护启动（挂载共享目录）</div>
              <pre class="tr-worker-cmd-pre" translate="no">${escapeHtml(dockerCmd)}</pre>
            </div>
          </div>
        </div>

        <div class="tr-card">
          <div class="tr-card-head">
            <strong>动态模型架构插件目录（免重编译热扩展 · 当前内置 ${
              trState.architectures.length - pluginArchCnt
            } 款 / 插件扩展 ${pluginArchCnt} 款）</strong>
            <button type="button" id="btn-tr-copy-plugin-dir" class="btn btn-xs">复制插件目录路径</button>
          </div>
          <div style="padding:12px 14px;display:flex;flex-direction:column;gap:8px;font-size:12.5px">
            <div>插件挂载路径：<code class="mono-text" translate="no">${escapeHtml(pluginDir)}</code></div>
            <div class="muted-text" style="line-height:1.6">
              1. <strong>零代码声明扩展</strong>：在目录中新建 <code translate="no">models.yaml</code> 或 <code translate="no">*.arch.json</code>（可复制同目录 <code translate="no">models.yaml.example</code>），即可直接扩展任意 Ultralytics（如 YOLO26l-OBB + <code translate="no">weights/*.pt</code>）、SMP 分割组合或 timm 分类骨干。<br/>
              2. <strong>自定义 PyTorch 网络</strong>：放入带 <code translate="no">@register_model(...)</code> 装饰器的 <code translate="no">*.py</code> 模块（可参考 <code translate="no">custom_rs_net.py.example</code>），算力节点心跳时自动上报注册并按 <code translate="no">supported_archs</code> 能力精准认领训练任务。
            </div>
          </div>
        </div>
      </div>
    `;

    $("btn-tr-worker-stage-refresh")?.addEventListener("click", () => {
      refreshTrainingWorkspace({ silent: false });
    });
    $("btn-tr-copy-plugin-dir")?.addEventListener("click", async () => {
      await navigator.clipboard?.writeText(pluginDir);
      showToast("已复制动态模型插件目录路径");
    });
    $("btn-tr-copy-cli-cmd")?.addEventListener("click", async () => {
      await navigator.clipboard?.writeText(cliCmd);
      showToast("已复制 ib-modules 本地算力启动命令");
    });
    $("btn-tr-copy-docker-cmd")?.addEventListener("click", async () => {
      await navigator.clipboard?.writeText(dockerCmd);
      showToast("已复制 ib-modules Docker GPU 容器启动命令");
    });
  }

  function renderProjectsList() {
    const countEl = $("tr-count-projects");
    if (countEl) countEl.textContent = String(trState.projects.length);
    const listEl = $("tr-projects-list");
    if (!listEl) return;

    const q = ($("inp-tr-proj-search")?.value || "").trim().toLowerCase();
    const tf = $("sel-tr-proj-task")?.value || "";
    const filtered = trState.projects.filter((p) => {
      if (tf && p.task_type !== tf) return false;
      if (
        q &&
        !`${p.name} ${p.code} ${p.created_by || ""} ${p.description || ""}`
          .toLowerCase()
          .includes(q)
      ) {
        return false;
      }
      return true;
    });

    if (filtered.length === 0) {
      listEl.innerHTML = `<div class="empty-hint" style="padding:18px 14px">${
        trState.projects.length === 0
          ? "暂无模型训练项目，点击上方「+ 新建」或从「样本集」创建。"
          : "没有符合筛选条件的训练项目。"
      }</div>`;
      return;
    }

    listEl.innerHTML = filtered
      .map((p) => {
        const isActive = p.training_project_id === trState.activeProjectId;
        const runSt = p.active_run_status || p.latest_run_status;
        const stStr =
          runSt === "RUNNING" || runSt === "QUEUED" ? runStatusBadgeHtml(runSt) : "";
        const creator = p.created_by ? `@${p.created_by}` : "";
        let createdDate = "";
        if (p.created_at) {
          const dt = new Date(p.created_at);
          if (!Number.isNaN(dt.getTime())) {
            const yyyy = dt.getFullYear();
            const mm = String(dt.getMonth() + 1).padStart(2, "0");
            const dd = String(dt.getDate()).padStart(2, "0");
            createdDate = `${yyyy}-${mm}-${dd}`;
          }
        }
        const summaryParts = [];
        if (creator) summaryParts.push(`<span class="tr-meta-item">${escapeHtml(creator)}</span>`);
        if (createdDate) {
          summaryParts.push(`<span class="tr-meta-item">${escapeHtml(createdDate)}</span>`);
        }
        summaryParts.push(`<span class="tr-meta-item">实验 ${p.run_count || 0} 次</span>`);

        return `
          <div class="tr-side-item ${isActive ? "active" : ""}" data-proj-id="${escapeHtml(
            p.training_project_id
          )}">
            <div class="tr-side-item-head">
              ${taskBadgeHtml(p.task_type)}
              <span class="tr-side-item-title" title="${escapeHtml(p.name)}">${escapeHtml(
                p.name
              )}</span>
              ${stStr}
            </div>
            <div class="tr-side-item-meta">
              ${summaryParts.join('<i class="tr-meta-sep" aria-hidden="true"></i>')}
            </div>
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll("[data-proj-id]").forEach((row) => {
      row.addEventListener("click", () => {
        if (trState.sideSubtab !== "projects") {
          switchSideSubtab("projects");
        }
        selectTrainingProject(row.dataset.projId, { silent: false });
      });
    });
  }

  function renderAiModelsList() {
    const countEl = $("tr-count-models");
    if (countEl) countEl.textContent = String(trState.aiModels.length);
    const listEl = $("tr-models-list");
    if (!listEl) return;

    const q = ($("inp-tr-model-search")?.value || "").trim().toLowerCase();
    const tf = $("sel-tr-model-task")?.value || "";
    const filtered = trState.aiModels.filter((m) => {
      if (tf && m.task_type !== tf) return false;
      if (q && !`${m.name} ${m.code} ${m.arch_id}`.toLowerCase().includes(q)) return false;
      return true;
    });

    if (filtered.length === 0) {
      listEl.innerHTML = `<div class="empty-hint" style="padding:18px 14px">暂无匹配的 AI 模型。</div>`;
      return;
    }

    listEl.innerHTML = filtered
      .map((m) => {
        const isAct = m.model_id === trState.selectedModelId;
        const srcBadge =
          m.source_kind === "BUILTIN"
            ? `<span class="tr-badge">预置基座</span>`
            : `<span class="tr-badge is-running">训练发布</span>`;
        const stBadge =
          m.status === "ACTIVE"
            ? `<span class="tr-badge is-ok">启用</span>`
            : `<span class="tr-badge is-warn">归档</span>`;
        const bestVal = m.metrics_summary?.best_metric_value;
        const metricHtml =
          bestVal != null
            ? `<span class="tr-badge is-ok">${Number(bestVal).toFixed(1)}%</span>`
            : "";

        return `
          <div class="tr-side-item ${isAct ? "active" : ""}" data-aim-id="${escapeHtml(
            m.model_id
          )}">
            <div class="tr-side-item-head">
              ${taskBadgeHtml(m.task_type)}
              <span class="tr-side-item-title" title="${escapeHtml(m.name)}">${escapeHtml(
                m.name
              )}</span>
              <code class="mono-text" style="font-size:11px;color:var(--muted)" translate="no">${escapeHtml(
                m.version
              )}</code>
            </div>
            <div class="tr-side-item-meta">
              ${srcBadge}
              ${stBadge}
              ${metricHtml}
              <code class="mono-text" translate="no">${escapeHtml(m.arch_id)}</code>
            </div>
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll("[data-aim-id]").forEach((row) => {
      row.addEventListener("click", () => {
        trState.selectedModelId = row.dataset.aimId;
        if (trState.sideSubtab !== "models") {
          switchSideSubtab("models");
        } else {
          renderAiModelsList();
          renderAiModelInspectorStage();
        }
      });
    });
  }

  // ---------------------------------------------------------------------------
  // 3. 视图 A：训练项目实验工作台（项目头 + 左实验对比列 + 右单次训练详情台）
  // ---------------------------------------------------------------------------

  async function selectTrainingProject(projectId, { silent = false, preferRunId = null } = {}) {
    const switchingProject = trState.activeProjectId !== projectId;
    trState.activeProjectId = projectId;
    if (switchingProject) {
      trState.compareRunIds = [];
      trState.hoverEpochLoss = null;
      trState.hoverEpochMetric = null;
    }
    try {
      const detail = await apiJson(`/api/v1/training/projects/${encodeURIComponent(projectId)}`);
      trState.activeProjectDetail = detail;
      const runs = Array.isArray(detail.runs) ? detail.runs : [];
      if (preferRunId && runs.some((r) => r.run_id === preferRunId)) {
        trState.selectedRunId = preferRunId;
      } else if (!trState.selectedRunId || !runs.some((r) => r.run_id === trState.selectedRunId)) {
        trState.selectedRunId = runs.length > 0 ? runs[0].run_id : null;
      }
      trState.compareRunIds = trState.compareRunIds.filter((id) =>
        runs.some((r) => r.run_id === id)
      );
      renderProjectsList();
      renderProjectMainStage();
    } catch (err) {
      if (!silent) showToast(`加载训练项目详情失败: ${err.message}`);
    }
  }

  function getSelectedRun() {
    const runs = trState.activeProjectDetail?.runs || [];
    return runs.find((r) => r.run_id === trState.selectedRunId) || runs[0] || null;
  }

  function extractCustomRunNote(run) {
    let s = String(run?.run_name || "").trim();
    if (!s) return "";
    s = s.replace(new RegExp(`^run\\s*#?${run.run_number}\\s*[·\\-:|]?\\s*`, "i"), "").trim();
    if (!s || s.toLowerCase() === String(run?.arch_id || "").toLowerCase()) {
      return "";
    }
    return s;
  }

  function buildOverlayCompareRuns(primaryRun, runs) {
    if (!primaryRun || !Array.isArray(runs)) return [];
    const others = trState.compareRunIds.filter((id) => id !== primaryRun.run_id);
    return others
      .map((id, idx) => {
        const r = runs.find((x) => x.run_id === id);
        return r
          ? {
              run: r,
              color: COMPARE_COLORS[idx % COMPARE_COLORS.length],
              history: Array.isArray(r.metrics_history) ? r.metrics_history : [],
            }
          : null;
      })
      .filter(Boolean);
  }

  function renderProjectMainStage() {
    syncRightMainStageVisibility();
    if (trState.sideSubtab !== "projects") return;

    const detail = trState.activeProjectDetail;
    if (!detail || !detail.project) return;

    const proj = detail.project;
    const ss = detail.sample_set;
    const runs = Array.isArray(detail.runs) ? detail.runs : [];
    const pubModels = Array.isArray(detail.published_models) ? detail.published_models : [];

    const badge = $("tr-proj-task-badge");
    if (badge) {
      badge.className = `ds-proj-task-badge is-${proj.task_type}`;
      badge.textContent = TASK_LABELS[proj.task_type] || proj.task_type;
    }
    const titleEl = $("tr-proj-title");
    if (titleEl) {
      titleEl.textContent = proj.name;
      titleEl.title = proj.description || proj.name;
    }
    if ($("tr-proj-code")) {
      $("tr-proj-code").textContent = proj.code;
      $("tr-proj-code").title = proj.description || proj.code;
    }
    const canEditProj = proj.can_edit !== false;
    $("btn-tr-edit-project")?.classList.toggle("hidden", !canEditProj);
    $("btn-tr-bind-sample-set")?.classList.toggle("hidden", !canEditProj);
    $("btn-tr-change-arch")?.classList.toggle("hidden", !canEditProj);
    $("btn-tr-open-launch-modal")?.classList.toggle("hidden", !canEditProj);

    const archInfoEl = $("tr-bound-arch-info");
    if (archInfoEl) {
      const archSpec = trState.architectures.find((a) => a.arch_id === proj.default_arch_id);
      const archTxt = archSpec
        ? `${archSpec.name} (${proj.default_arch_id})`
        : proj.default_arch_id || "--";
      archInfoEl.textContent = archTxt;
      archInfoEl.title = archTxt;
    }

    const ssInfo = $("tr-bound-ss-info");
    const previewBtn = $("btn-tr-preview-bound-ss");
    if (ss) {
      const ch =
        ss.channel_mode === "multiband_16bit"
          ? `${ss.band_count || 4}B 16-bit`
          : "RGB 8-bit";
      const gsd =
        Number.isFinite(Number(ss.target_gsd_m)) && Number(ss.target_gsd_m) > 0
          ? ` · ${Number(ss.target_gsd_m).toFixed(2)}m`
          : "";
      if (ssInfo) {
        const ssTxt = `${ss.name} (v${ss.version || 1} · ${ss.patch_count}张 · ${
          ss.patch_size || 512
        }px${gsd} · ${ch})`;
        ssInfo.textContent = ssTxt;
        ssInfo.title = ssTxt;
      }
      previewBtn?.classList.remove("hidden");
    } else {
      if (ssInfo) ssInfo.textContent = "未绑定样本集（请点击右上角「更换样本集」）";
      previewBtn?.classList.add("hidden");
    }

    const emptyStage = $("tr-runs-empty-stage");
    const studio = $("tr-runs-studio");
    if (runs.length === 0) {
      emptyStage?.classList.remove("hidden");
      studio?.classList.add("hidden");
      $("btn-tr-empty-pick-ss")?.classList.toggle("hidden", Boolean(ss));
      return;
    }
    emptyStage?.classList.add("hidden");
    studio?.classList.remove("hidden");

    renderRunsComparisonColumn(proj, runs, pubModels);
    renderSelectedRunInspector(proj, runs, pubModels);
  }

  function renderRunsComparisonColumn(proj, runs, pubModels) {
    const countEl = $("tr-runs-col-count");
    if (countEl) countEl.textContent = `训练记录 (${runs.length})`;
    const cmpCnt = trState.compareRunIds.length;
    const hasCompare = cmpCnt > 0;
    const clearBtn = $("btn-tr-clear-compare");
    if (clearBtn) {
      clearBtn.textContent = cmpCnt > 0 ? `清除对比 (${cmpCnt})` : "清除对比";
      clearBtn.classList.toggle("hidden", !hasCompare);
    }
    $("tr-runs-compare-hint")?.classList.toggle("hidden", hasCompare);

    const listEl = $("tr-runs-list");
    if (!listEl) return;

    const pubByRunId = new Map();
    for (const m of pubModels) {
      if (m.training_run_id) pubByRunId.set(m.training_run_id, m);
    }

    const primaryRun = getSelectedRun();
    const overlayList = buildOverlayCompareRuns(primaryRun, runs);
    const overlayColorByRunId = new Map(overlayList.map((c) => [c.run.run_id, c.color]));

    listEl.innerHTML = runs
      .map((r) => {
        const isSel = r.run_id === trState.selectedRunId;
        const isCmp = trState.compareRunIds.includes(r.run_id);
        const cmpColor = isCmp
          ? isSel
            ? overlayList.length > 0
              ? "#2da44e"
              : null
            : overlayColorByRunId.get(r.run_id) || COMPARE_COLORS[0]
          : null;
        const isBest = proj.best_run_id && r.run_id === proj.best_run_id;
        const pubModel = pubByRunId.get(r.run_id);
        const hp = r.hyperparams || {};
        const epTxt = hp.epochs ? `${hp.epochs}轮` : `${r.total_epochs || "--"}轮`;
        const bsTxt = hp.batch_size ? `bs=${hp.batch_size}` : "";
        const lrTxt = hp.lr != null ? `lr=${hp.lr}` : "";
        const szTxt = hp.img_size ? `${hp.img_size}px` : "";
        const ssVer = r.sample_set_code_ver
          ? r.sample_set_code_ver.replace(/^.*_v/, "v")
          : "";
        const metricTxt =
          r.best_metric_value != null ? `${Number(r.best_metric_value).toFixed(1)}%` : "--";
        const customNote = extractCustomRunNote(r);
        const noteTxt = customNote ? ` · ${customNote}` : "";

        return `
          <div class="tr-run-row ${isSel ? "is-selected" : ""}" data-select-run="${escapeHtml(
            r.run_id
          )}">
            <div class="tr-run-row-top">
              <label class="tr-run-check-hit" title="勾选多条训练记录叠加对比收敛曲线">
                <input
                  type="checkbox"
                  class="chk-tr-run-compare"
                  data-cmp-run="${escapeHtml(r.run_id)}"
                  ${isCmp ? "checked" : ""}
                />
              </label>
              ${
                cmpColor
                  ? `<i class="tr-compare-swatch" style="background:${cmpColor}" title="对比曲线颜色"></i>`
                  : ""
              }
              <span class="tr-run-num">Run #${r.run_number}</span>
              ${isBest ? `<span class="tr-run-best-star">★最佳</span>` : ""}
              <span style="margin-left:auto">${runStatusBadgeHtml(r.status)}</span>
            </div>
            <div class="tr-run-row-mid">
              <span class="tr-run-arch-text" title="${escapeHtml(
                `${r.arch_id}${noteTxt}`
              )}">${escapeHtml(r.arch_id)}${escapeHtml(noteTxt)}</span>
              <span class="tr-run-metric-val">${escapeHtml(metricTxt)}</span>
            </div>
            <div class="tr-run-row-sub">
              ${ssVer ? `<span>${escapeHtml(ssVer)}</span>` : ""}
              <span>${escapeHtml(epTxt)}</span>
              ${bsTxt ? `<span>${escapeHtml(bsTxt)}</span>` : ""}
              ${lrTxt ? `<span>${escapeHtml(lrTxt)}</span>` : ""}
              ${szTxt ? `<span>${escapeHtml(szTxt)}</span>` : ""}
              ${
                pubModel
                  ? `<span class="tr-badge is-running" style="height:15px;font-size:9.5px">已发布 ${escapeHtml(
                      pubModel.version
                    )}</span>`
                  : ""
              }
            </div>
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll(".tr-run-check-hit").forEach((lbl) => {
      lbl.addEventListener("click", (e) => e.stopPropagation());
    });

    listEl.querySelectorAll("[data-select-run]").forEach((row) => {
      row.addEventListener("click", (e) => {
        if (e.target.closest(".tr-run-check-hit") || e.target.closest(".chk-tr-run-compare")) {
          return;
        }
        const rid = row.dataset.selectRun;
        if (!rid || rid === trState.selectedRunId) return;
        trState.selectedRunId = rid;
        trState.hoverEpochLoss = null;
        trState.hoverEpochMetric = null;
        renderProjectMainStage();
      });
    });

    listEl.querySelectorAll(".chk-tr-run-compare").forEach((chk) => {
      chk.addEventListener("change", (e) => {
        e.stopPropagation();
        const rid = chk.dataset.cmpRun;
        if (!rid) return;
        if (chk.checked) {
          if (trState.compareRunIds.length >= 4) {
            chk.checked = false;
            showToast("最多可同时勾选 4 条训练记录叠加对比曲线");
            return;
          }
          if (!trState.compareRunIds.includes(rid)) {
            trState.compareRunIds.push(rid);
          }
          if (trState.runSubView !== "metrics" && (trState.compareRunIds.length >= 2 || rid !== trState.selectedRunId)) {
            trState.runSubView = "metrics";
          }
        } else {
          trState.compareRunIds = trState.compareRunIds.filter((x) => x !== rid);
        }
        renderProjectMainStage();
      });
    });
  }

  function renderSelectedRunInspector(proj, runs, pubModels) {
    const run = getSelectedRun();
    if (!run) return;

    const isBest = Boolean(proj.best_run_id && run.run_id === proj.best_run_id);
    const pubFromThisRun = pubModels.filter((m) => m.training_run_id === run.run_id);
    const customNote = extractCustomRunNote(run);

    if ($("tr-run-heading")) {
      const headingTxt = customNote
        ? `Run #${run.run_number} · ${customNote}`
        : `Run #${run.run_number}`;
      $("tr-run-heading").textContent = headingTxt;
      $("tr-run-heading").title = headingTxt;
    }
    if ($("tr-run-arch-badge")) $("tr-run-arch-badge").textContent = run.arch_id;
    if ($("tr-run-status-wrap")) $("tr-run-status-wrap").innerHTML = runStatusBadgeHtml(run.status);
    $("tr-run-best-flag")?.classList.toggle("hidden", !isBest);

    const pubFlag = $("tr-run-pub-flag");
    if (pubFlag) {
      if (pubFromThisRun.length > 0) {
        pubFlag.textContent = `已发布为模型 ${pubFromThisRun.map((m) => m.version).join(", ")}`;
        pubFlag.classList.remove("hidden");
      } else {
        pubFlag.classList.add("hidden");
      }
    }

    const hp = run.hyperparams || {};
    const hpChips = [];
    if (run.sample_set_code_ver) hpChips.push(`样本集 ${run.sample_set_code_ver}`);
    hpChips.push(`Epochs ${hp.epochs || run.total_epochs || "--"}`);
    if (hp.batch_size) hpChips.push(`Batch ${hp.batch_size}`);
    if (hp.lr != null) hpChips.push(`LR ${hp.lr}`);
    if (hp.img_size) hpChips.push(`${hp.img_size}px`);
    if (hp.optimizer) hpChips.push(String(hp.optimizer).toUpperCase());
    if (hp.amp != null) hpChips.push(hp.amp ? "FP16" : "FP32");
    if ($("tr-run-hparams-line")) {
      $("tr-run-hparams-line").innerHTML = hpChips
        .map((c) => `<span class="tr-hp-chip">${escapeHtml(c)}</span>`)
        .join("");
    }

    const isRunning =
      run.status === "RUNNING" || run.status === "QUEUED" || run.status === "STOPPING";
    $("btn-tr-stop-run")?.classList.toggle("hidden", !isRunning);
    if ($("btn-tr-stop-run")) {
      $("btn-tr-stop-run").disabled = run.status === "STOPPING";
    }
    if ($("btn-tr-open-publish")) {
      const canPub = Boolean(run.best_checkpoint_path || run.last_checkpoint_path);
      $("btn-tr-open-publish").disabled = !canPub;
    }

    const pct = Math.max(0, Math.min(100, Number(run.progress_pct) || 0));

    $("tr-kpi-epoch") &&
      ($("tr-kpi-epoch").textContent = `${run.current_epoch} / ${run.total_epochs} 轮`);

    let etaText = "--";
    if (run.status === "QUEUED") etaText = "排队等待 ib-modules 认领…";
    else if (run.status === "RUNNING" && run.eta_seconds != null) {
      const m = Math.floor(run.eta_seconds / 60);
      const s = run.eta_seconds % 60;
      etaText = `预计剩余 ${m > 0 ? `${m}分` : ""}${s}秒`;
    } else if (run.status === "COMPLETED") etaText = "训练已完成，最优权重已保存";
    else if (run.status === "STOPPED") etaText = "已手动停止";
    else if (run.status === "FAILED") etaText = "运行异常中止";
    $("tr-kpi-eta") && ($("tr-kpi-eta").textContent = etaText);

    $("tr-kpi-metric-label") &&
      ($("tr-kpi-metric-label").textContent = `最佳验证精度 (${run.primary_metric_name})`);
    $("tr-kpi-metric") &&
      ($("tr-kpi-metric").textContent =
        run.best_metric_value != null ? `${Number(run.best_metric_value).toFixed(2)}%` : "--");
    $("tr-kpi-best-ep") &&
      ($("tr-kpi-best-ep").textContent = run.best_epoch ? `第 ${run.best_epoch} 轮取得` : "--");

    const tl = run.latest_train_loss != null ? Number(run.latest_train_loss).toFixed(4) : "--";
    const vl = run.latest_val_loss != null ? Number(run.latest_val_loss).toFixed(4) : "--";
    $("tr-kpi-loss") && ($("tr-kpi-loss").textContent = `${tl} / ${vl}`);
    $("tr-kpi-progress-pct") && ($("tr-kpi-progress-pct").textContent = `总进度 ${pct.toFixed(1)}%`);

    const hist = Array.isArray(run.metrics_history) ? run.metrics_history : [];
    const lastLr = hist.length > 0 ? hist[hist.length - 1].lr : hp.lr;
    $("tr-kpi-lr") && ($("tr-kpi-lr").textContent = lastLr != null ? String(lastLr) : "--");
    $("tr-kpi-opt") &&
      ($("tr-kpi-opt").textContent = `${String(hp.optimizer || "adamw").toUpperCase()} · ${
        hp.augment_preset === "none" ? "无增强" : "遥感增强"
      }`);

    $("tr-kpi-worker") && ($("tr-kpi-worker").textContent = run.worker_id || "待分配容器");
    const vramTxt = run.vram_used_mb ? `峰值显存 ${run.vram_used_mb} MiB` : run.gpu_info || "--";
    $("tr-kpi-vram") && ($("tr-kpi-vram").textContent = vramTxt);

    const errBanner = $("tr-run-error-banner");
    if (errBanner) {
      if (run.error_message) {
        errBanner.textContent = `训练异常: ${run.error_message}`;
        errBanner.classList.remove("hidden");
      } else {
        errBanner.classList.add("hidden");
      }
    }

    // 准备对比实验数据并绘制双交互图表
    const compareRuns = buildOverlayCompareRuns(run, runs);

    const cmpLegendHtml = compareRuns
      .map(
        (c) =>
          `<span style="display:inline-flex;align-items:center"><i style="background:${
            c.color
          }"></i>对比 #${c.run.run_number}</span>`
      )
      .join(" ");

    if ($("tr-legend-loss")) {
      $("tr-legend-loss").innerHTML =
        `<i class="lg-train"></i>训练 <i class="lg-val"></i>验证` +
        (cmpLegendHtml ? ` ${cmpLegendHtml}` : "");
    }
    if ($("tr-chart-metric-title")) {
      $("tr-chart-metric-title").textContent = `验证集 ${run.primary_metric_name} 收敛曲线`;
    }
    if ($("tr-chart-metric-legend")) {
      $("tr-chart-metric-legend").innerHTML =
        `<i class="lg-metric"></i>#${run.run_number} ${escapeHtml(run.primary_metric_name)}` +
        (cmpLegendHtml ? ` ${cmpLegendHtml}` : "");
    }

    syncRunSubViewPanes();
    drawInteractiveLossCanvas($("tr-canvas-loss"), run, hist, compareRuns);
    drawInteractiveMetricCanvas($("tr-canvas-metric"), run, hist, compareRuns);
    renderSelectedRunEvalTable(run);

    // 验证集预测对比图（包含最佳权重 best.webp 与各轮中间测试对比 epoch_XXX.webp，支持滚轮缩放平移）
    const rawFiles = Array.isArray(run.preview_images) ? [...run.preview_images] : [];
    rawFiles.sort((a, b) => {
      if (a === "best.webp") return -1;
      if (b === "best.webp") return 1;
      return String(a).localeCompare(String(b));
    });
    if ($("tr-run-previews-count")) {
      $("tr-run-previews-count").textContent = String(rawFiles.length);
    }
    const gal = $("tr-previews-gallery");
    if (gal) {
      if (rawFiles.length === 0) {
        gal.innerHTML = `<div class="muted-text" style="padding: 14px 4px">等待验证轮次完成后生成中间测试与最佳权重对比预览图…</div>`;
      } else {
        const cacheKey = run.current_epoch || 0;
        gal.innerHTML = rawFiles
          .map((fn) => {
            const url = `/api/v1/training/runs/${encodeURIComponent(
              run.run_id
            )}/previews/${encodeURIComponent(fn)}?ep=${cacheKey}`;
            const epMatch = /^epoch_0*(\d+)\./i.exec(fn);
            const tag =
              fn === "best.webp"
                ? "★ 最佳权重预测对比 (best.webp)"
                : epMatch
                  ? `第 ${epMatch[1]} 轮中间验证对比 (${fn})`
                  : fn;
            return `
              <div class="tr-preview-item" data-zoom-url="${escapeHtml(url)}" data-zoom-title="${escapeHtml(
                `Run #${run.run_number} · ${tag}`
              )}">
                <img src="${escapeHtml(url)}" alt="${escapeHtml(tag)}" loading="lazy" />
                <div class="tr-preview-caption">
                  <span>${escapeHtml(tag)}</span>
                  <span>滚轮缩放检视 ↗</span>
                </div>
              </div>
            `;
          })
          .join("");
        gal.querySelectorAll(".tr-preview-item").forEach((card) => {
          card.addEventListener("click", () => {
            openPreviewZoomModal(card.dataset.zoomUrl, card.dataset.zoomTitle);
          });
        });
      }
    }

    // 训练容器实时日志面板
    const logMeta = $("tr-log-meta");
    const logEl = $("tr-log-terminal");
    const rawLog = run.log_tail || "";
    const lineCnt = rawLog ? rawLog.trim().split("\n").length : 0;
    if ($("tr-run-logs-count")) {
      $("tr-run-logs-count").textContent = lineCnt > 0 ? `${lineCnt}行` : "0";
    }
    if (logMeta) {
      logMeta.textContent = lineCnt > 0 ? `共 ${lineCnt} 行输出` : "等待容器日志流输出";
    }
    if (logEl) {
      logEl.textContent = rawLog || "等待训练容器输出日志…";
      if (
        trState.runSubView === "logs" &&
        (run.status === "RUNNING" || run.status === "QUEUED")
      ) {
        const sc = $("tr-run-tab-scroll");
        if (sc) sc.scrollTop = sc.scrollHeight;
      }
    }
  }

  function syncRunSubViewPanes() {
    const cur =
      trState.runSubView === "previews" || trState.runSubView === "logs"
        ? trState.runSubView
        : "metrics";
    document.querySelectorAll("[data-run-view]").forEach((btn) => {
      const on = btn.dataset.runView === cur;
      btn.classList.toggle("active", on);
      btn.setAttribute("aria-selected", on ? "true" : "false");
    });
    $("tr-run-pane-metrics")?.classList.toggle("hidden", cur !== "metrics");
    $("tr-run-pane-previews")?.classList.toggle("hidden", cur !== "previews");
    $("tr-run-pane-logs")?.classList.toggle("hidden", cur !== "logs");
  }

  function switchRunSubView(view) {
    trState.runSubView =
      view === "previews" || view === "logs" ? view : "metrics";
    syncRunSubViewPanes();
    const sc = $("tr-run-tab-scroll");
    if (trState.runSubView === "metrics") {
      if (sc) sc.scrollTop = 0;
      requestAnimationFrame(() => renderProjectMainStage());
    } else if (trState.runSubView === "previews") {
      if (sc) sc.scrollTop = 0;
    } else if (trState.runSubView === "logs") {
      if (sc) sc.scrollTop = sc.scrollHeight;
    }
  }

  // ---------------------------------------------------------------------------
  // 4. 交互式悬停读数 + 多实验叠加对比 Canvas 曲线
  // ---------------------------------------------------------------------------

  function computeChartMaxEpoch(run, history, compareRuns) {
    let m = Math.max(run.total_epochs || 1, 2);
    if (history.length > 0) {
      m = Math.max(m, history[history.length - 1].epoch || 1);
    }
    for (const c of compareRuns) {
      if (c.history.length > 0) {
        m = Math.max(m, c.history[c.history.length - 1].epoch || 1);
      }
    }
    return m;
  }

  function drawInteractiveLossCanvas(canvas, run, history, compareRuns) {
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth || 500;
    const h = canvas.clientHeight || 175;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    const g = canvas.getContext("2d");
    g.scale(dpr, dpr);
    g.clearRect(0, 0, w, h);

    const isLight = document.documentElement.getAttribute("data-theme") === "light";
    const gridCol = isLight ? "rgba(31, 35, 40, 0.1)" : "rgba(240, 246, 252, 0.1)";
    const txtCol = isLight ? "#59636e" : "#8b949e";
    const crossCol = isLight ? "rgba(9, 105, 218, 0.45)" : "rgba(88, 166, 255, 0.5)";

    const padL = 42;
    const padR = 14;
    const padT = 12;
    const padB = 22;
    const pw = Math.max(20, w - padL - padR);
    const ph = Math.max(20, h - padT - padB);

    const hasAny =
      (history && history.length > 0) || compareRuns.some((c) => c.history.length > 0);
    if (!hasAny) {
      g.fillStyle = txtCol;
      g.font = '12px "ImageBotIosevka", "Iosevka Term", "PingFang SC", sans-serif';
      g.fillText("等待首个 Epoch 完成后绘制收敛曲线…", padL + 16, padT + ph / 2);
      return;
    }

    const vals = [];
    const pushLossVals = (arr) =>
      arr.forEach((pt) => {
        if (Number.isFinite(pt.train_loss)) vals.push(pt.train_loss);
        if (Number.isFinite(pt.val_loss)) vals.push(pt.val_loss);
      });
    pushLossVals(history);
    compareRuns.forEach((c) => pushLossVals(c.history));

    const maxV = Math.max(0.08, ...(vals.length ? vals : [1.0])) * 1.12;
    const maxEp = computeChartMaxEpoch(run, history, compareRuns);
    canvas._chartGeom = { padL, pw, maxEp };

    g.strokeStyle = gridCol;
    g.lineWidth = 1;
    g.font = '10px "ImageBotIosevka", "Iosevka Term", ui-monospace, monospace';
    g.fillStyle = txtCol;
    for (let i = 0; i <= 4; i++) {
      const y = padT + (ph * i) / 4;
      g.beginPath();
      g.moveTo(padL, y);
      g.lineTo(padL + pw, y);
      g.stroke();
      g.fillText((maxV * (1 - i / 4)).toFixed(2), 4, y + 3.5);
    }
    g.fillText("Ep 1", padL, h - 5);
    g.fillText(`Ep ${maxEp}`, padL + pw - 34, h - 5);

    const epToX = (ep) => padL + ((ep - 1) / Math.max(1, maxEp - 1)) * pw;
    const valToY = (v) => padT + ph - (Math.min(maxV, Math.max(0, v)) / maxV) * ph;

    const plotSeries = (arr, key, color, dashed = false) => {
      if (!arr || arr.length === 0) return;
      g.save();
      if (dashed) g.setLineDash([4, 3]);
      g.strokeStyle = color;
      g.lineWidth = dashed ? 1.5 : 2;
      g.beginPath();
      let started = false;
      arr.forEach((pt) => {
        const val = Number(pt[key]);
        if (!Number.isFinite(val)) return;
        const x = epToX(pt.epoch);
        const y = valToY(val);
        if (!started) {
          g.moveTo(x, y);
          started = true;
        } else {
          g.lineTo(x, y);
        }
      });
      g.stroke();
      g.restore();
      if (!dashed) {
        g.fillStyle = color;
        arr.forEach((pt) => {
          const val = Number(pt[key]);
          if (!Number.isFinite(val)) return;
          g.fillRect(epToX(pt.epoch) - 2, valToY(val) - 2, 4, 4);
        });
      }
    };

    for (const c of compareRuns) {
      plotSeries(c.history, "val_loss", c.color, true);
    }
    plotSeries(history, "train_loss", "#2f81f7", false);
    plotSeries(history, "val_loss", "#d29922", false);

    if (trState.hoverEpochLoss != null) {
      const hx = epToX(trState.hoverEpochLoss);
      g.save();
      g.strokeStyle = crossCol;
      g.setLineDash([3, 3]);
      g.beginPath();
      g.moveTo(hx, padT);
      g.lineTo(hx, padT + ph);
      g.stroke();
      g.restore();
    }
  }

  function drawInteractiveMetricCanvas(canvas, run, history, compareRuns) {
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth || 500;
    const h = canvas.clientHeight || 175;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    const g = canvas.getContext("2d");
    g.scale(dpr, dpr);
    g.clearRect(0, 0, w, h);

    const isLight = document.documentElement.getAttribute("data-theme") === "light";
    const gridCol = isLight ? "rgba(31, 35, 40, 0.1)" : "rgba(240, 246, 252, 0.1)";
    const txtCol = isLight ? "#59636e" : "#8b949e";
    const crossCol = isLight ? "rgba(26, 127, 55, 0.45)" : "rgba(45, 164, 78, 0.55)";

    const padL = 42;
    const padR = 14;
    const padT = 12;
    const padB = 22;
    const pw = Math.max(20, w - padL - padR);
    const ph = Math.max(20, h - padT - padB);

    const hasAny =
      (history && history.length > 0) || compareRuns.some((c) => c.history.length > 0);
    if (!hasAny) {
      g.fillStyle = txtCol;
      g.font = '12px "ImageBotIosevka", "Iosevka Term", "PingFang SC", sans-serif';
      g.fillText(`等待首个 Epoch 评估 ${run.primary_metric_name || "精度"}…`, padL + 16, padT + ph / 2);
      return;
    }

    const maxEp = computeChartMaxEpoch(run, history, compareRuns);
    canvas._chartGeom = { padL, pw, maxEp };

    g.strokeStyle = gridCol;
    g.lineWidth = 1;
    g.font = '10px "ImageBotIosevka", "Iosevka Term", ui-monospace, monospace';
    g.fillStyle = txtCol;
    for (let i = 0; i <= 4; i++) {
      const y = padT + (ph * i) / 4;
      g.beginPath();
      g.moveTo(padL, y);
      g.lineTo(padL + pw, y);
      g.stroke();
      g.fillText(`${100 - i * 25}%`, 4, y + 3.5);
    }
    g.fillText("Ep 1", padL, h - 5);
    g.fillText(`Ep ${maxEp}`, padL + pw - 34, h - 5);

    const epToX = (ep) => padL + ((ep - 1) / Math.max(1, maxEp - 1)) * pw;
    const valToY = (v) => padT + ph - (Math.min(100, Math.max(0, v)) / 100) * ph;

    const plotMetric = (arr, color, dashed = false) => {
      if (!arr || arr.length === 0) return;
      g.save();
      if (dashed) g.setLineDash([4, 3]);
      g.strokeStyle = color;
      g.lineWidth = dashed ? 1.6 : 2.2;
      g.beginPath();
      let started = false;
      arr.forEach((pt) => {
        const val = Number(pt.metric);
        if (!Number.isFinite(val)) return;
        const x = epToX(pt.epoch);
        const y = valToY(val);
        if (!started) {
          g.moveTo(x, y);
          started = true;
        } else {
          g.lineTo(x, y);
        }
      });
      g.stroke();
      g.restore();
      if (!dashed) {
        g.fillStyle = color;
        arr.forEach((pt) => {
          const val = Number(pt.metric);
          if (!Number.isFinite(val)) return;
          g.fillRect(epToX(pt.epoch) - 2.5, valToY(val) - 2.5, 5, 5);
        });
      }
    };

    for (const c of compareRuns) {
      plotMetric(c.history, c.color, true);
    }
    plotMetric(history, "#2da44e", false);

    if (trState.hoverEpochMetric != null) {
      const hx = epToX(trState.hoverEpochMetric);
      g.save();
      g.strokeStyle = crossCol;
      g.setLineDash([3, 3]);
      g.beginPath();
      g.moveTo(hx, padT);
      g.lineTo(hx, padT + ph);
      g.stroke();
      g.restore();
    }
  }

  function bindChartHoverInteraction(canvasId, kind) {
    const canvas = $(canvasId);
    if (!canvas) return;
    canvas.addEventListener("mousemove", (e) => {
      const geom = canvas._chartGeom;
      const run = getSelectedRun();
      if (!geom || !run) return;
      const rect = canvas.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const ratio = Math.max(0, Math.min(1, (mx - geom.padL) / Math.max(1, geom.pw)));
      const ep = Math.max(1, Math.min(geom.maxEp, Math.round(1 + ratio * (geom.maxEp - 1))));

      const hist = Array.isArray(run.metrics_history) ? run.metrics_history : [];
      const pt = hist.find((x) => x.epoch === ep);
      const runs = trState.activeProjectDetail?.runs || [];
      const compareRuns = buildOverlayCompareRuns(run, runs);

      if (kind === "loss") {
        trState.hoverEpochLoss = ep;
        const readout = $("tr-hover-loss");
        if (readout) {
          readout.textContent = pt
            ? `Ep ${ep}: Train ${Number(pt.train_loss ?? 0).toFixed(4)} / Val ${Number(
                pt.val_loss ?? 0
              ).toFixed(4)}`
            : `Ep ${ep}`;
        }
        drawInteractiveLossCanvas(canvas, run, hist, compareRuns);
      } else {
        trState.hoverEpochMetric = ep;
        const readout = $("tr-hover-metric");
        if (readout) {
          const cmpParts = compareRuns
            .map((c) => {
              const cp = c.history.find((x) => x.epoch === ep);
              return cp && Number.isFinite(Number(cp.metric))
                ? `#${c.run.run_number} ${Number(cp.metric).toFixed(1)}%`
                : null;
            })
            .filter(Boolean);
          const baseTxt =
            pt && Number.isFinite(Number(pt.metric))
              ? `Ep ${ep}: ${Number(pt.metric).toFixed(2)}%`
              : `Ep ${ep}`;
          readout.textContent =
            cmpParts.length > 0 ? `${baseTxt} (${cmpParts.join(" | ")})` : baseTxt;
        }
        drawInteractiveMetricCanvas(canvas, run, hist, compareRuns);
      }
    });

    canvas.addEventListener("mouseleave", () => {
      const run = getSelectedRun();
      if (!run) return;
      const hist = Array.isArray(run.metrics_history) ? run.metrics_history : [];
      const runs = trState.activeProjectDetail?.runs || [];
      const compareRuns = buildOverlayCompareRuns(run, runs);
      if (kind === "loss") {
        trState.hoverEpochLoss = null;
        if ($("tr-hover-loss")) $("tr-hover-loss").textContent = "";
        drawInteractiveLossCanvas(canvas, run, hist, compareRuns);
      } else {
        trState.hoverEpochMetric = null;
        if ($("tr-hover-metric")) $("tr-hover-metric").textContent = "";
        drawInteractiveMetricCanvas(canvas, run, hist, compareRuns);
      }
    });
  }

  function renderSelectedRunEvalTable(run) {
    const wrap = $("tr-eval-table-wrap");
    const sum = $("tr-eval-summary");
    if (!wrap) return;
    const rep = run?.eval_report;
    const rows = Array.isArray(rep?.per_class) ? rep.per_class : [];
    if (!run || rows.length === 0) {
      if (sum) sum.textContent = "";
      wrap.innerHTML = `<div class="empty-hint" style="padding:28px 14px">待本次训练产生最佳验证结果后展示逐类精度明细。</div>`;
      return;
    }
    if (sum) {
      sum.textContent = `${run.primary_metric_name} ${
        rep.primary_value ?? run.best_metric_value ?? "--"
      }%${rep.oa != null ? ` · OA ${rep.oa}%` : ""}`;
    }

    const isDet = run.task_type === "detection";
    const isCls = run.task_type === "classification";

    wrap.innerHTML = `
      <table class="tr-eval-table">
        <thead>
          <tr>
            <th>类别</th>
            <th>${isDet ? "AP50" : isCls ? "F1" : "IoU"}</th>
            <th>Prec</th>
            <th>Recall</th>
          </tr>
        </thead>
        <tbody>
          ${rows
            .map((r) => {
              const mainMetric = Number(isDet ? r.ap50 : isCls ? r.f1 : r.iou) || 0;
              const barPct = Math.max(0, Math.min(100, mainMetric));
              return `
                <tr>
                  <td>
                    <span class="tr-color-swatch" style="background:${escapeHtml(
                      r.color || "#1f6feb"
                    )}"></span><strong>${escapeHtml(r.name)}</strong>
                  </td>
                  <td class="mono-text">
                    <div class="tr-eval-bar-cell">
                      <div class="tr-eval-mini-bar"><div class="tr-eval-mini-fill" style="width:${barPct}%"></div></div>
                      <span>${mainMetric ? `${mainMetric.toFixed(1)}%` : "--"}</span>
                    </div>
                  </td>
                  <td class="mono-text">${r.precision != null ? `${r.precision}%` : "--"}</td>
                  <td class="mono-text">${r.recall != null ? `${r.recall}%` : "--"}</td>
                </tr>
              `;
            })
            .join("")}
        </tbody>
      </table>
    `;
  }

  // ---------------------------------------------------------------------------
  // 5. 视图 B：AI 模型库右侧规格与溯源检视台 (#tr-model-workspace)
  // ---------------------------------------------------------------------------

  function renderAiModelInspectorStage() {
    const ws = $("tr-model-workspace");
    if (!ws || trState.sideSubtab !== "models") return;

    const m =
      trState.aiModels.find((x) => x.model_id === trState.selectedModelId) ||
      trState.aiModels[0] ||
      null;
    if (!m) {
      ws.innerHTML = `<div class="tr-empty-welcome"><div class="empty-hint">暂无已发布 AI 模型。完成训练实验后点击「★ 发布本次为 AI 模型」即可上线。</div></div>`;
      return;
    }

    const spec = m.input_spec || {};
    const gsdVal = Number(spec.target_gsd_m ?? spec.gsd_m);
    const gsdStr =
      Number.isFinite(gsdVal) && gsdVal > 0
        ? `${gsdVal.toFixed(2)} m/px（建议使用相近分辨率影像解译）`
        : "自适应空间分辨率（预置通用基座）";
    const bandCnt = spec.band_count || 3;
    const bandNames = Array.isArray(spec.band_names) ? spec.band_names.join(" / ") : "R / G / B";
    const bitDepth =
      spec.channel_mode === "multiband_16bit" ? "16-bit 原始反射率 GeoTIFF" : "8-bit 标准拉伸 RGB";
    const patchSz = spec.patch_size || spec.img_size || 512;
    const thresh = spec.default_threshold ?? 0.5;
    const bestVal = m.metrics_summary?.best_metric_value;
    const bestName = m.metrics_summary?.primary_metric_name || "验证精度";
    const canManage =
      state.authenticated && (state.role === "admin" || m.published_by === state.username);
    const classes = Array.isArray(m.label_classes) ? m.label_classes.filter((c) => c.id > 0) : [];

    ws.innerHTML = `
      <div class="tr-proj-header">
        <div class="tr-proj-header-main">
          <div class="tr-proj-title-line">
            ${taskBadgeHtml(m.task_type)}
            <h2>${escapeHtml(m.name)}</h2>
            <code class="mono-text" translate="no">${escapeHtml(m.code)}:${escapeHtml(
              m.version
            )}</code>
            <span class="tr-badge ${m.source_kind === "BUILTIN" ? "" : "is-running"}">${
              m.source_kind === "BUILTIN" ? "预置基座模型" : "训练发布模型"
            }</span>
            <span class="tr-badge ${m.status === "ACTIVE" ? "is-ok" : "is-warn"}">${
              m.status === "ACTIVE" ? "在线启用中" : "已归档停用"
            }</span>
            ${
              bestVal != null
                ? `<span class="tr-metric-pill">★ ${escapeHtml(bestName)} ${Number(bestVal).toFixed(
                    2
                  )}%</span>`
                : ""
            }
          </div>
          ${
            m.description
              ? `<div class="tr-proj-desc">${escapeHtml(m.description)}</div>`
              : ""
          }
        </div>
        <div class="tr-proj-header-actions">
          <button type="button" id="btn-aim-view-arch-topo" class="btn" title="打开交互式网络结构拓扑图与输入输出张量流视图">查看网络结构</button>
          ${
            m.training_project_id
              ? `<button type="button" id="btn-aim-jump-source-run" class="btn" title="跳转回产出该模型的训练项目与对应实验记录">查看来源训练实验</button>`
              : ""
          }
          ${
            canManage
              ? `<button type="button" id="btn-aim-stage-toggle" class="btn">${
                  m.status === "ACTIVE" ? "停用归档" : "重新启用"
                }</button>`
              : ""
          }
          ${
            canManage && m.source_kind !== "BUILTIN"
              ? `<button type="button" id="btn-aim-stage-delete" class="btn danger-outline">删除模型</button>`
              : ""
          }
          ${
            m.status === "ACTIVE" && m.task_type !== "foundation"
              ? `<button type="button" id="btn-aim-goto-dataset-infer" class="btn primary">去数据集执行解译</button>`
              : ""
          }
        </div>
      </div>

      <div class="tr-model-body">
        <div class="tr-model-spec-grid">
          <div class="tr-card">
            <div class="tr-card-head">
              <strong>适用影像与推理输入契约</strong>
              <span class="muted-text">解译底图需与训练样本传感器/分辨率保持一致</span>
            </div>
            <div class="tr-spec-kv">
              <span class="tr-spec-k">建议影像分辨率</span>
              <span class="tr-spec-v">${escapeHtml(gsdStr)}</span>
              <span class="tr-spec-k">输入波段与位深</span>
              <span class="tr-spec-v">${bandCnt} 波段 (${escapeHtml(bandNames)}) · ${escapeHtml(
                bitDepth
              )}</span>
              <span class="tr-spec-k">推理滑窗尺寸</span>
              <span class="tr-spec-v">${patchSz} × ${patchSz} px</span>
              <span class="tr-spec-k">默认置信度阈值</span>
              <span class="tr-spec-v">${thresh}</span>
              <span class="tr-spec-k">深度学习架构</span>
              <span class="tr-spec-v" translate="no">${escapeHtml(m.arch_id)}</span>
            </div>
          </div>

          <div class="tr-card">
            <div class="tr-card-head">
              <strong>训练溯源与权重包信息</strong>
              <span class="muted-text">由 ib-modules 推理引擎按需热加载</span>
            </div>
            <div class="tr-spec-kv">
              <span class="tr-spec-k">来源训练项目</span>
              <span class="tr-spec-v">${escapeHtml(
                m.training_project_code || (m.source_kind === "BUILTIN" ? "系统内置预训练库" : "--")
              )}</span>
              <span class="tr-spec-k">来源训练实验</span>
              <span class="tr-spec-v">${
                m.training_run_number ? `Run #${m.training_run_number}` : "--"
              }</span>
              <span class="tr-spec-k">共享权重路径</span>
              <span class="tr-spec-v" translate="no">${escapeHtml(m.weights_path)}</span>
              <span class="tr-spec-k">权重 SHA256</span>
              <span class="tr-spec-v" translate="no">${escapeHtml(
                m.weights_sha256 ? `${m.weights_sha256.slice(0, 20)}…` : "--"
              )}</span>
              <span class="tr-spec-k">发布信息</span>
              <span class="tr-spec-v">@${escapeHtml(m.published_by || "system")} · ${new Date(
                m.published_at
              ).toLocaleString("zh-CN", { hour12: false })}</span>
            </div>
          </div>
        </div>

        <div class="tr-card">
          <div class="tr-card-head">
            <strong>输出解译类别体系 (${classes.length || "通用"} 类)</strong>
            <span class="muted-text">同时可供「样本工程 → ✨ AI 责任格提取」与「数据集 → 全图 AI 解译」直接调用</span>
          </div>
          <div class="tr-model-classes-wrap">
            ${
              classes.length > 0
                ? classes
                    .map(
                      (c) =>
                        `<span class="ds-cls-scene-tag" style="--scene-col:${escapeHtml(
                          c.color || "#38bdf8"
                        )};max-width:none;height:22px;padding:0 9px"><i class="ds-cls-scene-dot" aria-hidden="true"></i>#${
                          c.id
                        } ${escapeHtml(c.name)} <code class="mono-text" style="opacity:0.75" translate="no">(${escapeHtml(
                          c.key
                        )})</code></span>`
                    )
                    .join("")
                : `<span class="muted-text">通用开放类别提示（根据当前样本工程选中类别自适应提取）</span>`
            }
          </div>
        </div>
      </div>
    `;

    $("btn-aim-view-arch-topo")?.addEventListener("click", () => {
      const fgCnt = classes.length > 0 ? classes.length : 4;
      openArchitectureTopologyModal(m.arch_id, {
        fallbackSpec: {
          arch_id: m.arch_id,
          name: m.name,
          family: m.source_kind === "BUILTIN" ? "Foundation Model" : "Published Model",
          task_type: m.task_type || "segmentation",
          primary_metric: bestName,
          supports_multiband_16bit: spec.channel_mode === "multiband_16bit" || bandCnt > 3,
          supports_obb: String(m.arch_id || "").includes("obb"),
          recommended_patch_size: patchSz,
        },
        inChannels: bandCnt,
        imgSize: patchSz,
        numFgClasses: fgCnt,
        bitDepthLabel: `${bandCnt}B ${spec.channel_mode === "multiband_16bit" ? "16-bit" : "8-bit"}`,
        sourceLabel: `模型输入契约: ${m.name}`,
      });
    });

    $("btn-aim-jump-source-run")?.addEventListener("click", async () => {
      if (!m.training_project_id) return;
      switchSideSubtab("projects");
      await selectTrainingProject(m.training_project_id, {
        silent: false,
        preferRunId: m.training_run_id || null,
      });
    });

    $("btn-aim-stage-toggle")?.addEventListener("click", async () => {
      if (!requireLogin()) return;
      const nextStatus = m.status === "ACTIVE" ? "ARCHIVED" : "ACTIVE";
      try {
        await apiJson(`/api/v1/ai-models/${encodeURIComponent(m.model_id)}`, {
          method: "PATCH",
          body: { status: nextStatus },
        });
        showToast(nextStatus === "ACTIVE" ? "模型已重新启用" : "模型已归档停用");
        await refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        showToast(err.message);
      }
    });

    $("btn-aim-stage-delete")?.addEventListener("click", async () => {
      if (!requireLogin()) return;
      const ok = await showConfirmDialog({
        title: "删除已发布 AI 模型",
        targetHtml: `<strong>${escapeHtml(m.name)}</strong> <code translate="no">${escapeHtml(
          m.code
        )}:${escapeHtml(m.version)}</code>`,
        message: "删除后该模型权重包将从共享目录移除，无法再用于辅助标注与全图解译。",
        confirmLabel: "确认删除",
        danger: true,
      });
      if (!ok) return;
      try {
        await apiJson(`/api/v1/ai-models/${encodeURIComponent(m.model_id)}`, { method: "DELETE" });
        trState.selectedModelId = null;
        showToast("已删除 AI 模型");
        await refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        showToast(err.message);
      }
    });

    $("btn-aim-goto-dataset-infer")?.addEventListener("click", async () => {
      switchTab("datasets");
      if (state.activeMosaicDatasetCode) {
        await openDatasetAiInferModal(m.model_id);
      } else {
        openModal("modal-dataset-picker");
        showToast(`请先打开要使用「${m.name}」解译的目标数据集`);
      }
    });
  }

  // ---------------------------------------------------------------------------
  // 6. 发起新训练实验对话框（含「克隆调参重训」）与验证对比图滚轮缩放模态框
  // ---------------------------------------------------------------------------

  async function openLaunchRunModal({ cloneFromRun = null } = {}) {
    if (!requireLogin()) return;
    const proj = trState.activeProjectDetail?.project;
    const ss = trState.activeProjectDetail?.sample_set;
    if (!proj) return;
    if (!proj.sample_set_id || !ss) {
      showToast("请先为当前训练项目绑定一个已授权的样本集");
      openAuthorizedSampleSetPicker("active-project", proj.task_type);
      return;
    }
    if (trState.architectures.length === 0) {
      await loadArchitectures();
    }

    trState.cloningFromRun = cloneFromRun;
    const runs = trState.activeProjectDetail?.runs || [];
    const nextRunNum =
      runs.reduce((mx, r) => Math.max(mx, Number(r.run_number) || 0), 0) + 1;

    if ($("modal-tr-launch-title")) {
      $("modal-tr-launch-title").textContent = cloneFromRun
        ? `克隆 Run #${cloneFromRun.run_number} 调参发起第 ${nextRunNum} 次训练`
        : `发起第 ${nextRunNum} 次训练实验 (Run #${nextRunNum})`;
    }

    const ctxBox = $("tr-launch-context-box");
    if (ctxBox) {
      const ch =
        ss.channel_mode === "multiband_16bit"
          ? `${ss.band_count || 4}B 16-bit GeoTIFF`
          : "RGB 8-bit PNG";
      ctxBox.innerHTML =
        `<div>${taskBadgeHtml(proj.task_type)} <strong style="margin-left:6px">${escapeHtml(
          proj.name
        )}</strong>` +
        (cloneFromRun
          ? ` <span class="tr-badge is-running" style="margin-left:6px">克隆自 Run #${cloneFromRun.run_number} (${escapeHtml(
              cloneFromRun.arch_id
            )})</span>`
          : "") +
        `</div>` +
        `<div class="mono-text muted-text" style="margin-top:4px;font-size:11.5px">训练样本集：${escapeHtml(
          ss.name
        )} (v${ss.version || 1} · ${ss.patch_count} 切片 · ${escapeHtml(ch)})</div>`;
    }

    const matching = trState.architectures.filter((a) => a.task_type === proj.task_type);
    if (cloneFromRun && matching.some((a) => a.arch_id === cloneFromRun.arch_id)) {
      trState.selectedArchId = cloneFromRun.arch_id;
    } else if (!trState.selectedArchId || !matching.some((a) => a.arch_id === trState.selectedArchId)) {
      const defArch =
        matching.find((a) => a.arch_id === proj.default_arch_id) || matching[0] || null;
      trState.selectedArchId = defArch ? defArch.arch_id : null;
      if (defArch) applyArchRecommendedHyperparams(defArch);
    } else if (!cloneFromRun) {
      const curSpec = matching.find((a) => a.arch_id === trState.selectedArchId);
      if (curSpec) applyArchRecommendedHyperparams(curSpec);
    }

    if (cloneFromRun) {
      const hp = cloneFromRun.hyperparams || {};
      if ($("inp-tr-hp-epochs"))
        $("inp-tr-hp-epochs").value = String(hp.epochs || cloneFromRun.total_epochs || 30);
      if ($("inp-tr-hp-batch")) $("inp-tr-hp-batch").value = String(hp.batch_size || 8);
      if ($("inp-tr-hp-lr")) $("inp-tr-hp-lr").value = String(hp.lr ?? 0.0005);
      if ($("sel-tr-hp-imgsize") && hp.img_size) {
        $("sel-tr-hp-imgsize").value = String(hp.img_size);
      }
      if ($("sel-tr-hp-opt") && hp.optimizer) $("sel-tr-hp-opt").value = hp.optimizer;
      if ($("inp-tr-hp-patience") && hp.early_stop_patience) {
        $("inp-tr-hp-patience").value = String(hp.early_stop_patience);
      }
      if ($("sel-tr-hp-aug") && hp.augment_preset) $("sel-tr-hp-aug").value = hp.augment_preset;
      if ($("sel-tr-hp-amp") && hp.amp != null) {
        $("sel-tr-hp-amp").value = hp.amp ? "true" : "false";
      }
      if ($("inp-tr-run-note")) {
        $("inp-tr-run-note").value = `基于 Run #${cloneFromRun.run_number} 调参`;
      }
    } else if ($("inp-tr-run-note")) {
      $("inp-tr-run-note").value = "";
    }

    const onlineCnt = trState.workers.filter((w) => w.is_online).length;
    if ($("tr-launch-worker-hint")) {
      $("tr-launch-worker-hint").textContent =
        onlineCnt > 0
          ? `🟢 ${onlineCnt} 个算力节点在线，提交后立即启动训练`
          : "⚪ 当前无在线算力容器，提交后进入队列（启动 ib-modules 后自动认领）";
    }

    renderLaunchArchCards();
    setLaunchRunStep(1);
    openModal("modal-tr-launch-run");
  }

  function renderLaunchSelectedArchBar() {
    const spec = trState.architectures.find((a) => a.arch_id === trState.selectedArchId);
    if ($("tr-launch-selected-arch-name")) {
      $("tr-launch-selected-arch-name").textContent = spec ? spec.name : trState.selectedArchId || "-";
    }
    if ($("tr-launch-selected-arch-id")) {
      $("tr-launch-selected-arch-id").textContent = spec ? spec.arch_id : trState.selectedArchId || "-";
    }
    if ($("tr-launch-selected-arch-sub")) {
      $("tr-launch-selected-arch-sub").textContent = spec
        ? `显存 ≥ ${spec.min_vram_gb} GB · 主指标 ${spec.primary_metric} · 推荐 ${
            spec.recommended_patch_size || 512
          }px / ${spec.recommended_epochs || 30} 轮 / lr=${spec.recommended_lr || 0.0005}`
        : "";
    }
  }

  function setLaunchRunStep(step) {
    const nextStep = step === 2 ? 2 : 1;
    if (nextStep === 2 && !trState.selectedArchId) {
      showToast("请先选择一个遥感模型架构");
      return;
    }
    trState.launchStep = nextStep;
    const pane1 = $("tr-launch-step-1");
    const pane2 = $("tr-launch-step-2");
    if (pane1) pane1.classList.toggle("hidden", nextStep !== 1);
    if (pane2) pane2.classList.toggle("hidden", nextStep !== 2);

    document.querySelectorAll("#modal-tr-launch-run [data-tr-launch-step]").forEach((btn) => {
      const s = Number(btn.dataset.trLaunchStep);
      const isActive = s === nextStep;
      const isDone = s < nextStep;
      btn.classList.toggle("active", isActive);
      btn.classList.toggle("is-done", isDone);
      btn.setAttribute("aria-selected", isActive ? "true" : "false");
    });

    if ($("btn-tr-launch-prev")) $("btn-tr-launch-prev").classList.toggle("hidden", nextStep !== 2);
    if ($("btn-tr-launch-next")) $("btn-tr-launch-next").classList.toggle("hidden", nextStep !== 1);
    if ($("btn-tr-submit-run")) $("btn-tr-submit-run").classList.toggle("hidden", nextStep !== 2);

    if (nextStep === 2) {
      renderLaunchSelectedArchBar();
    }
    const body = document.querySelector("#modal-tr-launch-run .tr-launch-modal-body");
    if (body) body.scrollTop = 0;
  }

  function renderLaunchArchCards() {
    const proj = trState.activeProjectDetail?.project;
    const grid = $("tr-arch-cards-grid");
    if (!proj || !grid) return;

    const matching = trState.architectures.filter((a) => a.task_type === proj.task_type);
    if ($("tr-arch-match-hint")) {
      $("tr-arch-match-hint").textContent = `匹配「${
        TASK_LABELS[proj.task_type] || proj.task_type
      }」共 ${matching.length} 款模型架构`;
    }

    grid.innerHTML = matching
      .map((a) => {
        const sel = a.arch_id === trState.selectedArchId;
        const isPlugin = a.source_kind === "PLUGIN" || a.source_kind === "WORKER";
        const tags = (a.tags || [])
          .filter((t) => !(isPlugin && String(t).trim() === "插件扩展"))
          .map((t) => `<span class="tr-badge">${escapeHtml(t)}</span>`)
          .join("");
        return `
          <div class="tr-arch-card ${sel ? "selected" : ""}" data-arch-id="${escapeHtml(a.arch_id)}">
            <div class="tr-arch-card-head">
              <strong title="${escapeHtml(a.name)}">${escapeHtml(a.name)}</strong>
              <button type="button" class="btn btn-xs tr-arch-topo-link" data-topo-launch-arch="${escapeHtml(
                a.arch_id
              )}" title="查看该模型的分层网络结构拓扑图">结构图</button>
            </div>
            <div class="tr-arch-card-sub">
              <code class="tr-arch-id mono-text" translate="no">${escapeHtml(a.arch_id)}</code>
              ${isPlugin ? `<span class="tr-badge is-running">插件扩展</span>` : ""}
            </div>
            <p class="tr-arch-desc">${escapeHtml(a.summary)}</p>
            ${tags ? `<div class="tr-arch-tags">${tags}</div>` : ""}
            <div class="tr-arch-card-foot mono-text">
              <span>显存 ≥ ${a.min_vram_gb} GB</span>
              <span>指标 ${escapeHtml(a.primary_metric)}</span>
              <span>${a.recommended_patch_size || 512}px · ${a.recommended_epochs || 30} 轮 · lr=${
                a.recommended_lr || 0.0005
              }</span>
            </div>
          </div>
        `;
      })
      .join("");

    const byId = new Map(matching.map((a) => [a.arch_id, a]));
    grid.querySelectorAll("[data-topo-launch-arch]").forEach((btn) => {
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        openArchitectureTopologyForActiveProject(btn.dataset.topoLaunchArch, "launch-run");
      });
    });
    grid.querySelectorAll("[data-arch-id]").forEach((card) => {
      card.addEventListener("click", () => {
        const spec = byId.get(card.dataset.archId);
        if (!spec) return;
        trState.selectedArchId = spec.arch_id;
        applyArchRecommendedHyperparams(spec);
        renderLaunchArchCards();
      });
      card.addEventListener("dblclick", () => {
        const spec = byId.get(card.dataset.archId);
        if (!spec) return;
        trState.selectedArchId = spec.arch_id;
        applyArchRecommendedHyperparams(spec);
        renderLaunchArchCards();
        setLaunchRunStep(2);
      });
    });
  }

  function applyArchRecommendedHyperparams(spec) {
    if (!spec) return;
    if ($("inp-tr-hp-epochs")) $("inp-tr-hp-epochs").value = String(spec.recommended_epochs || 30);
    if ($("inp-tr-hp-batch")) $("inp-tr-hp-batch").value = String(spec.recommended_batch_size || 8);
    if ($("inp-tr-hp-lr")) $("inp-tr-hp-lr").value = String(spec.recommended_lr || 0.0005);
    const szSel = $("sel-tr-hp-imgsize");
    if (szSel) {
      const target = String(spec.recommended_patch_size || 512);
      if (Array.from(szSel.options).some((o) => o.value === target)) {
        szSel.value = target;
      }
    }
  }

  function applyPreviewZoomTransform() {
    const stage = $("tr-preview-zoom-stage");
    const content = $("tr-preview-zoom-content");
    if (!stage || !content) return;
    const z = Math.max(1, Math.min(10, Number(trState.pvZoom) || 1));
    const rect = stage.getBoundingClientRect();
    const w = rect.width || 900;
    const h = rect.height || 600;
    const tx = z <= 1.001 ? 0 : Math.min(0, Math.max(w * (1 - z), Number(trState.pvPanX) || 0));
    const ty = z <= 1.001 ? 0 : Math.min(0, Math.max(h * (1 - z), Number(trState.pvPanY) || 0));
    trState.pvZoom = z;
    trState.pvPanX = tx;
    trState.pvPanY = ty;
    content.style.transform = `translate3d(${tx.toFixed(1)}px, ${ty.toFixed(1)}px, 0) scale(${z.toFixed(
      4
    )})`;
    stage.classList.toggle("is-zoomed", z > 1.01);
    stage.classList.toggle("is-pixelated", z >= 2.4);
    if ($("btn-tr-pv-zoom-reset")) {
      $("btn-tr-pv-zoom-reset").textContent = `${Math.round(z * 100)}%`;
    }
  }

  function zoomPreviewModalAt(nextZoomRaw, anchorX = null, anchorY = null) {
    const stage = $("tr-preview-zoom-stage");
    if (!stage) return;
    const rect = stage.getBoundingClientRect();
    const w = rect.width || 900;
    const h = rect.height || 600;
    const prevZ = Math.max(1, Number(trState.pvZoom) || 1);
    let nextZ = Math.max(1, Math.min(10, nextZoomRaw));
    if (nextZ < 1.015) nextZ = 1;
    const mx = anchorX == null ? w * 0.5 : Math.max(0, Math.min(w, anchorX));
    const my = anchorY == null ? h * 0.5 : Math.max(0, Math.min(h, anchorY));
    const ix = (mx - (Number(trState.pvPanX) || 0)) / prevZ;
    const iy = (my - (Number(trState.pvPanY) || 0)) / prevZ;
    trState.pvZoom = nextZ;
    trState.pvPanX = nextZ <= 1 ? 0 : mx - ix * nextZ;
    trState.pvPanY = nextZ <= 1 ? 0 : my - iy * nextZ;
    applyPreviewZoomTransform();
  }

  function openPreviewZoomModal(url, title) {
    if ($("img-tr-preview-zoom")) $("img-tr-preview-zoom").src = url || "";
    if ($("modal-tr-preview-zoom-title")) {
      $("modal-tr-preview-zoom-title").textContent = `验证集预测对比 — ${title || ""}`;
    }
    trState.pvZoom = 1;
    trState.pvPanX = 0;
    trState.pvPanY = 0;
    openModal("modal-tr-preview-zoom");
    requestAnimationFrame(applyPreviewZoomTransform);
  }

  // ---------------------------------------------------------------------------
  // 7. 新建/编辑项目、样本集选择、样本集授权、发布模型、全图解译
  // ---------------------------------------------------------------------------

  function populateFormArchOptions(taskType, preferredArchId) {
    const sel = $("sel-tr-proj-form-arch");
    if (!sel) return;
    const list = trState.architectures.filter((a) => a.task_type === taskType);
    sel.innerHTML = list
      .map((a) => `<option value="${escapeHtml(a.arch_id)}">${escapeHtml(a.name)}</option>`)
      .join("");
    if (preferredArchId && list.some((a) => a.arch_id === preferredArchId)) {
      sel.value = preferredArchId;
    }
  }

  async function openTrainingProjectModal(mode, proj = null, prebindSampleSet = null) {
    if (!requireLogin()) return;
    if (trState.architectures.length === 0) await loadArchitectures();

    trState.editingProject = mode === "edit" ? proj : null;
    $("tr-proj-modal-err")?.classList.add("hidden");
    if ($("modal-tr-project-title")) {
      $("modal-tr-project-title").textContent =
        mode === "edit" ? "编辑模型训练项目" : "新建遥感模型训练项目";
    }
    const taskSel = $("sel-tr-proj-form-task");
    const codeInp = $("inp-tr-proj-code");

    if (mode === "edit" && proj) {
      $("inp-tr-proj-name").value = proj.name || "";
      codeInp.value = proj.code || "";
      codeInp.disabled = true;
      const editTask = proj.task_type || "segmentation";
      taskSel.value = editTask;
      trTaskParadigmDropdown?.setValue(editTask, { silent: true });
      trTaskParadigmDropdown?.setDisabled(true);
      populateFormArchOptions(editTask, proj.default_arch_id);
      $("inp-tr-proj-ss-id").value = proj.sample_set_id || "";
      $("inp-tr-proj-ss-display").value = proj.sample_set_name
        ? `${proj.sample_set_name} (v${proj.sample_set_version || 1})`
        : "";
      $("inp-tr-proj-desc").value = proj.description || "";
      $("btn-tr-proj-delete")?.classList.toggle(
        "hidden",
        !(state.role === "admin" || proj.created_by === state.username)
      );
    } else {
      const initTask = prebindSampleSet?.task_type || "segmentation";
      $("inp-tr-proj-name").value = prebindSampleSet ? `${prebindSampleSet.name} 训练项目` : "";
      codeInp.value = prebindSampleSet ? `${prebindSampleSet.code}-model` : "";
      codeInp.disabled = false;
      taskSel.value = initTask;
      trTaskParadigmDropdown?.setValue(initTask, { silent: true });
      trTaskParadigmDropdown?.setDisabled(false);
      populateFormArchOptions(initTask, null);
      $("inp-tr-proj-ss-id").value = prebindSampleSet ? prebindSampleSet.sample_set_id : "";
      $("inp-tr-proj-ss-display").value = prebindSampleSet
        ? `${prebindSampleSet.name} (${prebindSampleSet.code} · v${prebindSampleSet.version || 1})`
        : "";
      $("inp-tr-proj-desc").value = "";
      $("btn-tr-proj-delete")?.classList.add("hidden");
    }

    if (document.querySelector(".tab.active")?.dataset.tab !== "training") {
      switchTab("training");
    }
    switchSideSubtab("projects");
    openModal("modal-tr-project");
  }

  function openAuthorizedSampleSetPicker(targetMode, taskType) {
    trState.ssPickerTarget = targetMode;
    trState.ssPickerTaskFilter = taskType || "";
    if ($("inp-tr-ss-picker-query")) $("inp-tr-ss-picker-query").value = "";
    renderAuthorizedSampleSetPickerList();
    openModal("modal-tr-sample-set-picker");
  }

  function renderAuthorizedSampleSetPickerList() {
    const wrap = $("tr-ss-picker-list");
    if (!wrap) return;
    const q = ($("inp-tr-ss-picker-query")?.value || "").trim().toLowerCase();
    const tf = trState.ssPickerTaskFilter;
    const activeProjId = trState.activeProjectDetail?.project?.training_project_id;

    const candidates = trState.sampleSets.filter((s) => {
      if (s.status !== "READY") return false;
      if (tf && s.task_type !== tf) return false;
      if (
        q &&
        !`${s.name} ${s.code} ${s.storage_path} ${s.source_project_name || ""}`
          .toLowerCase()
          .includes(q)
      ) {
        return false;
      }
      return true;
    });

    if (candidates.length === 0) {
      wrap.innerHTML = `<div class="empty-hint">未找到匹配当前任务分类 (${
        TASK_LABELS[tf] || "全部"
      }) 的就绪样本集。请先在「样本工程 → 生成样本集」中创建。</div>`;
      return;
    }

    wrap.innerHTML = candidates
      .map((s) => {
        const authorized = Boolean(s.is_public || s.can_reference);
        const ch =
          s.channel_mode === "multiband_16bit"
            ? `16-bit ${s.band_count}波段 TIF`
            : "8-bit RGB PNG";
        const pTr = s.split_counts?.train ?? 0;
        const pVal = s.split_counts?.val ?? 0;
        const pTest = s.split_counts?.test ?? 0;
        const pickerSplitHtml =
          s.split_counts != null
            ? `<span class="ds-badge-mini is-split-train">训练 ${pTr}</span>` +
              `<span class="ds-badge-mini is-split-val">验证 ${pVal}</span>` +
              (pTest > 0 ? `<span class="ds-badge-mini is-split-test">测试 ${pTest}</span>` : "")
            : "";
        return `
          <div class="tr-side-item ${authorized ? "" : "is-disabled"}" data-pick-ss="${escapeHtml(
            s.sample_set_id
          )}" style="${authorized ? "" : "opacity: 0.6; cursor: not-allowed"}">
            <div class="tr-side-item-head">
              ${taskBadgeHtml(s.task_type)}
              <span class="tr-side-item-title">${escapeHtml(s.name)}</span>
              <code translate="no">${escapeHtml(s.code)} · v${s.version}</code>
              ${
                s.is_public
                  ? `<span class="tr-badge is-ok">公开可用</span>`
                  : authorized
                    ? `<span class="tr-badge is-running">已获授权</span>`
                    : `<span class="tr-badge is-warn">私有未授权</span>`
              }
            </div>
            <div class="tr-side-item-meta">
              <span>${escapeHtml(ch)}</span>
              <span>${s.patch_count} 切片</span>
              ${pickerSplitHtml}
              <span>${escapeHtml(formatBytes(s.total_size_bytes ?? s.total_bytes))}</span>
            </div>
          </div>
        `;
      })
      .join("");

    const byId = new Map(candidates.map((s) => [s.sample_set_id, s]));
    wrap.querySelectorAll("[data-pick-ss]").forEach((row) => {
      row.addEventListener("click", async () => {
        const ss = byId.get(row.dataset.pickSs);
        if (!ss) return;
        if (!ss.is_public && !ss.can_reference) {
          showToast(`样本集「${ss.name}」为私有，请联系创建人 (${ss.created_by}) 授予引用权限`);
          return;
        }
        closeModal("modal-tr-sample-set-picker");
        if (trState.ssPickerTarget === "project-form") {
          $("inp-tr-proj-ss-id").value = ss.sample_set_id;
          $("inp-tr-proj-ss-display").value = `${ss.name} (${ss.code} · v${ss.version} · ${ss.patch_count} 切片)`;
        } else if (activeProjId && requireLogin()) {
          try {
            await apiJson(`/api/v1/training/projects/${encodeURIComponent(activeProjId)}`, {
              method: "PATCH",
              body: { sample_set_id: ss.sample_set_id },
            });
            showToast(`已切换绑定样本集：${ss.name} (v${ss.version})`);
            await refreshTrainingWorkspace({ silent: true });
          } catch (err) {
            showToast(err.message);
          }
        }
      });
    });
  }

  async function openProjectArchPickerModal() {
    if (!requireLogin()) return;
    const proj = trState.activeProjectDetail?.project;
    if (!proj) return;
    if (trState.architectures.length === 0) {
      await loadArchitectures();
    }
    trState.archPickerSelectedId = proj.default_arch_id;
    const curSpec = trState.architectures.find((a) => a.arch_id === proj.default_arch_id);
    if ($("tr-arch-picker-summary")) {
      $("tr-arch-picker-summary").innerHTML =
        `<div>${taskBadgeHtml(proj.task_type)} <strong style="margin-left:6px">${escapeHtml(
          proj.name
        )}</strong></div>` +
        `<div class="mono-text muted-text" style="margin-top:4px;font-size:11.5px">当前默认网络模型：${escapeHtml(
          curSpec ? `${curSpec.name} (${proj.default_arch_id})` : proj.default_arch_id || "--"
        )}</div>`;
    }
    renderProjectArchPickerCards();
    openModal("modal-tr-arch-picker");
  }

  function renderProjectArchPickerCards() {
    const proj = trState.activeProjectDetail?.project;
    const grid = $("tr-arch-picker-grid");
    if (!proj || !grid) return;
    const matching = trState.architectures.filter((a) => a.task_type === proj.task_type);
    grid.innerHTML = matching
      .map((a) => {
        const sel = a.arch_id === trState.archPickerSelectedId;
        const isCurrent = a.arch_id === proj.default_arch_id;
        const isPlugin = a.source_kind === "PLUGIN" || a.source_kind === "WORKER";
        const tags = (a.tags || [])
          .filter((t) => !(isPlugin && String(t).trim() === "插件扩展"))
          .map((t) => `<span class="tr-badge">${escapeHtml(t)}</span>`)
          .join("");
        return `
          <div class="tr-arch-card ${sel ? "selected" : ""}" data-pick-arch="${escapeHtml(
            a.arch_id
          )}">
            <div class="tr-arch-card-head">
              <strong title="${escapeHtml(a.name)}">${escapeHtml(a.name)}</strong>
              <button type="button" class="btn btn-xs tr-arch-topo-link" data-topo-pick-arch="${escapeHtml(
                a.arch_id
              )}" title="查看该模型的分层网络结构拓扑图">结构图</button>
            </div>
            <div class="tr-arch-card-sub">
              <code class="tr-arch-id mono-text" translate="no">${escapeHtml(a.arch_id)}</code>
              ${isCurrent ? `<span class="tr-badge is-ok">当前默认</span>` : ""}
              ${isPlugin ? `<span class="tr-badge is-running">插件扩展</span>` : ""}
            </div>
            <p class="tr-arch-desc">${escapeHtml(a.summary)}</p>
            ${tags ? `<div class="tr-arch-tags">${tags}</div>` : ""}
            <div class="tr-arch-card-foot mono-text">
              <span>显存 ≥ ${a.min_vram_gb} GB</span>
              <span>指标 ${escapeHtml(a.primary_metric)}</span>
              <span>${a.recommended_patch_size || 512}px · ${a.recommended_epochs || 30} 轮 · lr=${
                a.recommended_lr || 0.0005
              }</span>
            </div>
          </div>
        `;
      })
      .join("");

    grid.querySelectorAll("[data-topo-pick-arch]").forEach((btn) => {
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        openArchitectureTopologyForActiveProject(btn.dataset.topoPickArch, "arch-picker");
      });
    });
    grid.querySelectorAll("[data-pick-arch]").forEach((card) => {
      card.addEventListener("click", () => {
        trState.archPickerSelectedId = card.dataset.pickArch;
        renderProjectArchPickerCards();
      });
    });
  }

  async function saveProjectDefaultArch() {
    if (!requireLogin()) return;
    const proj = trState.activeProjectDetail?.project;
    const chosen = trState.archPickerSelectedId;
    if (!proj || !chosen) return;
    if (chosen === proj.default_arch_id) {
      closeModal("modal-tr-arch-picker");
      return;
    }
    try {
      await apiJson(`/api/v1/training/projects/${encodeURIComponent(proj.training_project_id)}`, {
        method: "PATCH",
        body: { default_arch_id: chosen },
      });
      trState.selectedArchId = chosen;
      closeModal("modal-tr-arch-picker");
      const spec = trState.architectures.find((a) => a.arch_id === chosen);
      showToast(`已更换默认网络模型为：${spec ? spec.name : chosen}`);
      await refreshTrainingWorkspace({ silent: true });
    } catch (err) {
      showToast(`更换网络模型失败: ${err.message}`);
    }
  }

  function hideGrantUserSuggestions() {
    $("ss-grant-user-suggest")?.classList.add("hidden");
    trState.userSuggestItems = [];
    trState.userSuggestIndex = -1;
  }

  function selectGrantUserSuggestion(username) {
    if (!username) return;
    const inp = $("inp-ss-grant-user");
    if (inp) inp.value = username;
    hideGrantUserSuggestions();
  }

  function highlightGrantUserSuggestion() {
    const pop = $("ss-grant-user-suggest");
    if (!pop) return;
    pop.querySelectorAll("[data-sug-idx]").forEach((el) => {
      const on = Number(el.dataset.sugIdx) === trState.userSuggestIndex;
      el.classList.toggle("is-active", on);
      if (on) el.scrollIntoView({ block: "nearest" });
    });
  }

  async function fetchAndRenderGrantUserSuggestions(rawQuery) {
    const pop = $("ss-grant-user-suggest");
    const ss = trState.activeGrantSampleSet;
    if (!pop || !ss || $("ss-grant-user-wrap")?.classList.contains("hidden")) return;

    const q = String(rawQuery || "").trim();
    const url = q
      ? `/api/v1/users/directory?q=${encodeURIComponent(q)}`
      : "/api/v1/users/directory";
    try {
      const resp = await fetch(url);
      const list = resp.ok ? await resp.json() : [];
      const users = Array.isArray(list) ? list.slice(0, 15) : [];
      if (users.length === 0) {
        trState.userSuggestItems = [];
        trState.userSuggestIndex = -1;
        pop.innerHTML = `<div class="tr-user-suggest-empty">未匹配到平台用户</div>`;
        pop.classList.remove("hidden");
        return;
      }

      const grantedSet = new Set(
        (trState.activeSampleSetGrants || [])
          .filter((g) => (g.grant_type || g.grantee_type) === "USER")
          .map((g) => g.grantee_username || g.grantee_ref)
          .filter(Boolean)
      );

      const selectable = [];
      pop.innerHTML = users
        .map((u) => {
          const isOwner = u.username === ss.created_by;
          const isGranted = grantedSet.has(u.username);
          const disabled = isOwner || isGranted;
          let sugIdxAttr = "";
          if (!disabled) {
            const idx = selectable.length;
            selectable.push(u.username);
            sugIdxAttr = `data-sug-idx="${idx}" data-sug-user="${escapeHtml(u.username)}"`;
          }
          const titleLabel =
            u.display_name && u.display_name !== u.username
              ? `${escapeHtml(u.display_name)} <code class="mono-text" translate="no">@${escapeHtml(
                  u.username
                )}</code>`
              : `<strong class="mono-text" translate="no">@${escapeHtml(u.username)}</strong>`;
          const rightTag = isOwner
            ? `<span class="tr-badge">创建人</span>`
            : isGranted
              ? `<span class="tr-badge is-ok">已授权</span>`
              : u.email
                ? `<span class="muted-text mono-text" style="font-size:11px">${escapeHtml(
                    u.email
                  )}</span>`
                : "";
          return `
            <button type="button" class="tr-user-suggest-item ${
              disabled ? "is-disabled" : ""
            }" ${disabled ? "disabled" : ""} ${sugIdxAttr}>
              <span class="tr-user-suggest-main">${titleLabel}</span>
              ${rightTag}
            </button>
          `;
        })
        .join("");

      trState.userSuggestItems = selectable;
      trState.userSuggestIndex = selectable.length > 0 ? 0 : -1;
      pop.classList.remove("hidden");
      highlightGrantUserSuggestion();

      pop.querySelectorAll("[data-sug-user]").forEach((btn) => {
        btn.addEventListener("mousedown", (ev) => {
          ev.preventDefault();
          selectGrantUserSuggestion(btn.dataset.sugUser);
        });
      });
    } catch {
      hideGrantUserSuggestions();
    }
  }

  async function openSampleSetGrantsModal(ss) {
    if (!requireLogin()) return;
    trState.activeGrantSampleSet = ss;
    hideGrantUserSuggestions();
    if ($("inp-ss-grant-user")) $("inp-ss-grant-user").value = "";
    const isUserMode = $("sel-ss-grant-type")?.value === "USER";
    $("sel-ss-grant-project")?.classList.toggle("hidden", isUserMode);
    $("ss-grant-user-wrap")?.classList.toggle("hidden", !isUserMode);
    if ($("ss-grants-summary")) {
      $("ss-grants-summary").innerHTML =
        `<div>${taskBadgeHtml(ss.task_type)} <strong style="margin-left:6px">${escapeHtml(
          ss.name
        )}</strong> <code translate="no">${escapeHtml(ss.code)}_v${ss.version || 1}</code></div>` +
        `<div class="mono-text muted-text" style="margin-top:4px;font-size:11.5px">服务器共享存储路径: ${escapeHtml(
          ss.storage_path
        )} (${ss.patch_count} 切片 · ${escapeHtml(
          formatBytes(ss.total_size_bytes ?? ss.total_bytes)
        )})</div>`;
    }
    if ($("chk-ss-grant-public")) $("chk-ss-grant-public").checked = Boolean(ss.is_public);

    const projSel = $("sel-ss-grant-project");
    if (projSel) {
      const sameTaskProjs = trState.projects.filter((p) => p.task_type === ss.task_type);
      projSel.innerHTML =
        sameTaskProjs.length > 0
          ? sameTaskProjs
              .map(
                (p) =>
                  `<option value="${escapeHtml(p.training_project_id)}">${escapeHtml(
                    p.name
                  )} (${escapeHtml(p.code)})</option>`
              )
              .join("")
          : `<option value="">暂无同任务类型的模型训练项目</option>`;
    }

    await reloadSampleSetGrantsList(ss.sample_set_id);
    openModal("modal-sample-set-grants");
  }

  async function reloadSampleSetGrantsList(sampleSetId) {
    const wrap = $("ss-grants-list");
    if (!wrap) return;
    try {
      const data = await apiJson(
        `/api/v1/model/sample-sets/${encodeURIComponent(sampleSetId)}/grants`
      );
      const grants = Array.isArray(data.grants) ? data.grants : [];
      trState.activeSampleSetGrants = grants;
      if (grants.length === 0) {
        wrap.innerHTML = `<div class="empty-hint" style="padding:14px">暂无单独授权记录（仅创建人与管理员可直接引用）。</div>`;
        return;
      }
      wrap.innerHTML = grants
        .map((g) => {
          const gType = g.grant_type || g.grantee_type;
          const who =
            gType === "TRAINING_PROJECT"
              ? `训练项目：${escapeHtml(
                  g.grantee_project_name || g.grantee_project_code || g.grantee_project_id || ""
                )}`
              : `平台用户：${escapeHtml(g.grantee_username || g.grantee_ref || "")}`;
          return `
            <div class="tr-grant-row">
              <div>
                <strong>${who}</strong>
                <span class="muted-text" style="margin-left:8px">${
                  g.can_download ? "允许训练引用 + 下载 ZIP" : "仅限容器共享目录训练引用"
                }</span>
              </div>
              <button type="button" class="btn btn-xs danger-outline btn-revoke-ss-grant" data-gid="${escapeHtml(
                g.grant_id
              )}">撤销</button>
            </div>
          `;
        })
        .join("");

      wrap.querySelectorAll(".btn-revoke-ss-grant").forEach((b) => {
        b.addEventListener("click", async () => {
          try {
            await apiJson(
              `/api/v1/model/sample-sets/${encodeURIComponent(
                sampleSetId
              )}/grants/${encodeURIComponent(b.dataset.gid)}`,
              { method: "DELETE" }
            );
            showToast("已撤销样本集授权");
            await reloadSampleSetGrantsList(sampleSetId);
            refreshTrainingWorkspace({ silent: true });
          } catch (err) {
            showToast(err.message);
          }
        });
      });
    } catch (err) {
      wrap.innerHTML = `<div class="empty-hint">${escapeHtml(err.message)}</div>`;
    }
  }

  function openPublishRunModal() {
    if (!requireLogin()) return;
    const proj = trState.activeProjectDetail?.project;
    const run = getSelectedRun();
    if (!proj || !run) return;
    $("tr-pub-modal-err")?.classList.add("hidden");
    if ($("tr-publish-run-summary")) {
      $("tr-publish-run-summary").innerHTML =
        `<div>${taskBadgeHtml(run.task_type)} <strong style="margin-left:6px">${escapeHtml(
          proj.name
        )} · Run #${run.run_number}</strong></div>` +
        `<div class="mono-text muted-text" style="margin-top:4px;font-size:11.5px">架构: ${escapeHtml(
          run.arch_id
        )} · 最佳 ${escapeHtml(run.primary_metric_name)}: ${
          run.best_metric_value != null ? `${run.best_metric_value.toFixed(2)}%` : "--"
        } · 权重: ${escapeHtml(run.best_checkpoint_path || run.last_checkpoint_path || "")}</div>`;
    }
    $("inp-tr-pub-name").value = `${proj.name} (${run.arch_id})`;
    $("inp-tr-pub-code").value = proj.code;
    $("inp-tr-pub-version").value = `v1.${run.run_number}`;
    $("inp-tr-pub-thresh").value = "0.5";
    $("inp-tr-pub-desc").value = proj.description || "";
    $("chk-tr-pub-public").checked = true;
    openModal("modal-tr-publish-model");
  }

  async function generateSampleSetFromActiveSampleProject() {
    if (!requireLogin()) return;
    const proj = state.activeSampleProject;
    if (!proj) {
      showToast("请先在「样本工程」视图中打开一个样本工程后再生成持久样本集");
      return;
    }
    const btn = $("btn-ss-generate-confirm");
    const origLabel = btn?.textContent || "生成样本集";
    if (btn) {
      btn.disabled = true;
      btn.textContent = "正在切分落盘共享目录…";
    }
    try {
      const patchSize = Number($("sel-ds-export-patch-size")?.value) || 512;
      const overlap = Number($("sel-ds-export-overlap")?.value) || 0;
      const channelMode = $("sel-ss-channel-mode")?.value || "rgb_8bit";
      const remapContiguous = $("sel-ds-export-remap-mode")?.value !== "global";
      const includeBoundary = Boolean($("chk-ds-export-boundary")?.checked);
      const skipEmpty = Boolean($("chk-ds-export-skip-empty")?.checked);
      const decloud = Boolean($("chk-ds-export-decloud")?.checked);
      const isPublic = Boolean($("chk-ss-is-public")?.checked);
      const name = ($("inp-ss-create-name")?.value || "").trim() || `${proj.name} 样本集`;
      const code = ($("inp-ss-create-code")?.value || "").trim() || `${proj.code}-ss`;

      const res = await apiJson(
        `/api/v1/model/sample-projects/${encodeURIComponent(proj.code)}/sample-sets`,
        {
          method: "POST",
          body: {
            name,
            code,
            channel_mode: channelMode,
            patch_size: patchSize,
            overlap,
            include_boundary: includeBoundary,
            remap_contiguous: remapContiguous,
            skip_empty: skipEmpty,
            decloud,
            is_public: isPublic,
            auto_val_split: true,
          },
        }
      );

      closeModal("modal-export-sample-patches");
      const ss = res.sample_set;
      showToast(
        ss?.status === "READY"
          ? `样本集「${ss.name} (v${ss.version})」已生成，共 ${ss.patch_count} 张切片！`
          : `样本集「${name}」已提交后台切分生成`
      );
      await refreshTrainingWorkspace({ silent: true });
      if (ss?.sample_set_id && typeof window.openSampleSetBrowserModal === "function") {
        window.openSampleSetBrowserModal(ss.sample_set_id);
      }
    } catch (err) {
      showToast(`生成样本集失败: ${err.message}`);
    } finally {
      if (btn) {
        btn.disabled = false;
        btn.textContent = origLabel;
      }
    }
  }

  async function refreshPublishedModelsInSampleExtractSelect(taskType) {
    const sel = $("sel-sp-ai-model");
    if (!sel) return;
    const prevVal = sel.value || state.aiExtractPrefs?.model || "auto";
    try {
      const data = await apiJson("/api/v1/ai-models");
      const models = (Array.isArray(data.models) ? data.models : []).filter(
        (m) =>
          m.status === "ACTIVE" &&
          m.source_kind === "TRAINED" &&
          (!taskType || m.task_type === taskType)
      );
      sel.querySelectorAll("optgroup[data-dynamic-trained]").forEach((g) => g.remove());
      if (models.length > 0) {
        const grp = document.createElement("optgroup");
        grp.label = "已发布的自定义训练模型 (ib-modules 热加载)";
        grp.setAttribute("data-dynamic-trained", "1");
        models.forEach((m) => {
          const opt = document.createElement("option");
          opt.value = `model:${m.model_id}`;
          const mVal = m.metrics_summary?.best_metric_value;
          const mName = m.metrics_summary?.primary_metric_name || "";
          opt.textContent = `${m.name} (${m.version} · ${m.arch_id}${
            mVal != null ? ` · ${mName} ${Number(mVal).toFixed(1)}%` : ""
          })`;
          grp.appendChild(opt);
        });
        sel.appendChild(grp);
      }
      if (Array.from(sel.options).some((o) => o.value === prevVal)) {
        sel.value = prevVal;
      }
    } catch {
      // keep builtin options
    }
  }

  function intersectBbox(a, b) {
    if (!Array.isArray(a) || a.length < 4 || !Array.isArray(b) || b.length < 4) return null;
    const w = Math.max(Number(a[0]), Number(b[0]));
    const s = Math.max(Number(a[1]), Number(b[1]));
    const e = Math.min(Number(a[2]), Number(b[2]));
    const n = Math.min(Number(a[3]), Number(b[3]));
    if (!Number.isFinite(w) || !Number.isFinite(s) || !Number.isFinite(e) || !Number.isFinite(n)) {
      return null;
    }
    return w < e && s < n ? [w, s, e, n] : null;
  }

  function getActiveDatasetNativeGsd() {
    const scenes = Array.isArray(state.activeMosaicScenes) ? state.activeMosaicScenes : [];
    const gsds = scenes
      .map((s) => Number(s.gsd))
      .filter((g) => Number.isFinite(g) && g > 0)
      .sort((a, b) => a - b);
    return gsds.length > 0 ? gsds[Math.floor(gsds.length / 2)] : null;
  }

  function resolveInferEffectiveBbox() {
    const dsBbox = state.activeMosaicDatasetBbox;
    if (!Array.isArray(dsBbox) || dsBbox.length < 4) return null;
    if (trState.inferAoiMode === "full_dataset") return dsBbox;
    if (trState.inferAoiMode === "custom_bbox") {
      return trState.inferCustomBbox ? intersectBbox(dsBbox, trState.inferCustomBbox) : null;
    }
    const vp =
      typeof getCurrentMapViewportSpatialScope === "function"
        ? getCurrentMapViewportSpatialScope()
        : null;
    if (vp?.bbox) {
      return intersectBbox(dsBbox, vp.bbox);
    }
    return dsBbox;
  }

  function updateDatasetAiInferEstimate() {
    const bar = $("ds-ai-infer-gsd-bar");
    const submitBtn = $("btn-ds-ai-infer-submit");
    if (!bar) return;

    const sel = $("sel-ds-ai-infer-model");
    const model = trState.inferModels.find((m) => m.model_id === sel?.value) || null;
    const isCls = model?.task_type === "classification";
    const overlapSel = $("sel-ds-ai-infer-overlap");
    if (overlapSel) {
      overlapSel.disabled = isCls;
      if (isCls) overlapSel.value = "0";
    }
    const gsdMode = $("sel-ds-ai-infer-gsd-mode")?.value || "model_gsd";
    const overlapPx = isCls ? 0 : Number(overlapSel?.value ?? 64);
    const patchSel = $("sel-ds-ai-infer-patch-size");
    const patchPx = Math.max(
      128,
      Number(patchSel?.value) || Number(model?.input_spec?.patch_size) || 512
    );
    const modelGsd = Number(model?.input_spec?.target_gsd_m);
    const hasModelGsd = Number.isFinite(modelGsd) && modelGsd > 0;
    const nativeGsd = getActiveDatasetNativeGsd();
    const effGsd =
      gsdMode === "native_imagery"
        ? nativeGsd || (hasModelGsd ? modelGsd : 0.65)
        : (hasModelGsd ? modelGsd : nativeGsd) || 0.65;

    const effBbox = resolveInferEffectiveBbox();
    if (!effBbox) {
      bar.classList.add("is-warn");
      bar.innerHTML =
        trState.inferAoiMode === "custom_bbox"
          ? `<span class="ds-ai-infer-gsd-warn">尚未在三维地球上框选 AOI，请点击上方「在地球上框选 AOI」按钮画框</span>`
          : `<span class="ds-ai-infer-gsd-warn">当前地球视野与数据集无空间交集，请缩放定位到数据集区域或切换为「整个数据集全幅面」</span>`;
      if (submitBtn) submitBtn.disabled = true;
      return;
    }

    const [w, s, e, n] = effBbox;
    const midLat = 0.5 * (s + n);
    const cosLat = Math.max(0.15, Math.cos((midLat * Math.PI) / 180));
    const spanWm = Math.abs(e - w) * 111320 * cosLat;
    const spanHm = Math.abs(n - s) * 110540;
    const areaKm2 = (spanWm * spanHm) / 1e6;
    const pM = patchPx * effGsd;
    const strideM = Math.max(64, patchPx - overlapPx) * effGsd;
    const cols = spanWm <= pM ? 1 : 1 + Math.ceil((spanWm - pM) / strideM);
    const rows = spanHm <= pM ? 1 : 1 + Math.ceil((spanHm - pM) / strideM);
    const tiles = cols * rows;
    const estSec = Math.max(1, Math.round(tiles * 0.25));
    const estTxt = estSec >= 60 ? `约 ${(estSec / 60).toFixed(1)} 分钟` : `约 ${estSec} 秒`;

    const warns = [];
    if (hasModelGsd && nativeGsd) {
      const ratio = nativeGsd / modelGsd;
      if (ratio > 2.0) {
        warns.push(
          `尺度提醒：影像原生分辨率 (${nativeGsd.toFixed(2)}m) 明显粗于模型训练分辨率 (${modelGsd.toFixed(2)}m)，细小目标可能漏检`
        );
      } else if (ratio < 0.5) {
        warns.push(
          `尺度提醒：影像原生分辨率 (${nativeGsd.toFixed(2)}m) 远细于模型训练分辨率 (${modelGsd.toFixed(2)}m)，建议保持按模型 GSD 对齐`
        );
      }
    }
    if (tiles > 4096) {
      warns.push(
        `大范围后台任务提示：预计外接框 ${tiles.toLocaleString()} 块（空白区将自动剪枝），提交后将在后台异步执行并实时推送进度，可随时点击「停止」；适当增大「滑窗切片尺寸」（如 1024/2048px）可显著减少块数与耗时`
      );
    }

    bar.classList.toggle("is-warn", warns.length > 0);
    bar.innerHTML = `
      <div>
        采样分辨率 <strong class="mono-text">${effGsd.toFixed(2)}m</strong>
        （模型 ${hasModelGsd ? `${modelGsd.toFixed(2)}m` : "自适应"} / 影像 ${nativeGsd ? `${nativeGsd.toFixed(2)}m` : "--"}）
        · 切片 <span class="mono-text">${patchPx}px</span> · 步长 <span class="mono-text">${Math.max(64, patchPx - overlapPx)}px</span>
      </div>
      <div>
        覆盖面积 <span class="mono-text">${areaKm2 >= 1 ? `${areaKm2.toFixed(2)} km²` : `${Math.round(areaKm2 * 1e6)} m²`}</span>
        · 预计 <strong class="mono-text">${cols}×${rows} = ${tiles.toLocaleString()} 块</strong>（空白区自动剪枝 · ${estTxt}）
      </div>
      ${warns.map((msg) => `<div class="ds-ai-infer-gsd-warn">${escapeHtml(msg)}</div>`).join("")}
    `;
    if (submitBtn) submitBtn.disabled = false;
  }

  function setDatasetAiInferAoiMode(mode) {
    trState.inferAoiMode = mode;
    document.querySelectorAll("#ds-ai-infer-aoi-seg [data-infer-aoi]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.inferAoi === mode);
    });
    updateDatasetAiInferEstimate();
  }

  async function refreshDatasetAiInferJobs(dsCode) {
    if (!dsCode || !state.authenticated) return;
    try {
      const data = await apiJson(
        `/api/v1/model/datasets/${encodeURIComponent(dsCode)}/ai-infer/jobs`
      );
      trState.inferJobsByDs.set(dsCode, Array.isArray(data.jobs) ? data.jobs : []);
      if (state.activeMosaicDatasetCode === dsCode) {
        renderDatasetAiInferJobsBox(dsCode);
      }
    } catch {
      // ignore
    }
  }

  function handleDatasetInferRealtimeEvent(payload) {
    const dsCode = payload?.dataset_code;
    const jobId = payload?.job_id;
    if (!dsCode || !jobId) return;
    const list = [...(trState.inferJobsByDs.get(dsCode) || [])];
    const idx = list.findIndex((j) => j.job_id === jobId);
    const merged = {
      ...(idx >= 0 ? list[idx] : {}),
      job_id: jobId,
      dataset_code: dsCode,
      model_name: payload.model_name || (idx >= 0 ? list[idx].model_name : "AI 模型"),
      status: payload.status || (idx >= 0 ? list[idx].status : "RUNNING"),
      progress_pct: Number(payload.progress_pct ?? (idx >= 0 ? list[idx].progress_pct : 0)),
      processed_tiles: Number(payload.processed_tiles ?? (idx >= 0 ? list[idx].processed_tiles : 0)),
      total_tiles: Number(payload.total_tiles ?? (idx >= 0 ? list[idx].total_tiles : 0)),
      detected_count: Number(payload.detected_count ?? (idx >= 0 ? list[idx].detected_count : 0)),
      error_message: payload.error_message ?? (idx >= 0 ? list[idx].error_message : null),
    };
    if (idx >= 0) list[idx] = merged;
    else list.unshift(merged);
    trState.inferJobsByDs.set(dsCode, list.slice(0, 10));

    if (state.activeMosaicDatasetCode === dsCode) {
      renderDatasetAiInferJobsBox(dsCode);
      if (payload.status === "COMPLETED") {
        showToast(
          `原生分辨率 AI 解译完成，提取 ${payload.detected_count ?? 0} 个矢量图斑并已自动叠加！`
        );
      } else if (payload.status === "FAILED") {
        showToast(`AI 解译失败：${payload.error_message || "请检查算力节点日志"}`);
      } else if (payload.status === "STOPPED") {
        showToast("已中止当前 AI 解译任务");
      }
    }
  }

  function renderDatasetAiInferJobsBox(dsCode) {
    const box = $("ds-ai-infer-jobs-box");
    if (!box) return;
    const allJobs = trState.inferJobsByDs.get(dsCode) || [];
    const runningJobs = allJobs.filter((j) =>
      ["QUEUED", "RUNNING", "STOPPING"].includes(j.status)
    );
    const historyJobs = allJobs.filter(
      (j) => !["QUEUED", "RUNNING", "STOPPING"].includes(j.status)
    );
    if (runningJobs.length === 0 && historyJobs.length === 0) {
      box.classList.add("hidden");
      box.innerHTML = "";
      return;
    }
    box.classList.remove("hidden");

    const runningHtml = runningJobs
      .slice(0, 3)
      .map((j) => {
        const pct = Math.max(0, Math.min(100, Number(j.progress_pct) || 0));
        const stTxt =
          j.status === "QUEUED"
            ? "排队等待算力节点"
            : j.status === "STOPPING"
              ? "正在停止…"
              : `已完成 ${j.processed_tiles || 0} / ${j.total_tiles || "?"} 块 (${pct.toFixed(1)}%) · 提取 ${j.detected_count || 0} 个图斑`;
        return `
          <div class="ds-infer-job-card is-running" data-infer-job-id="${escapeHtml(j.job_id)}">
            <div class="ds-infer-job-top">
              <span class="ds-infer-job-title" title="${escapeHtml(j.model_name || "AI 解译任务")}">${escapeHtml(j.model_name || "AI 解译任务")}</span>
              <button type="button" class="btn btn-xs danger-outline btn-stop-infer-job" data-stop-infer-job="${escapeHtml(j.job_id)}">停止</button>
            </div>
            <div class="ds-infer-job-meta">
              <span>${escapeHtml(stTxt)}</span>
            </div>
            <div class="ds-infer-job-bar"><div class="ds-infer-job-fill" style="width:${pct.toFixed(1)}%"></div></div>
          </div>
        `;
      })
      .join("");

    const formatJobTime = (iso) => {
      if (!iso) return "";
      const d = new Date(iso);
      if (Number.isNaN(d.getTime())) return "";
      const mm = String(d.getMonth() + 1).padStart(2, "0");
      const dd = String(d.getDate()).padStart(2, "0");
      const hh = String(d.getHours()).padStart(2, "0");
      const mi = String(d.getMinutes()).padStart(2, "0");
      return `${mm}-${dd} ${hh}:${mi}`;
    };

    const statusMeta = (st) => {
      if (st === "COMPLETED") return { label: "已完成", cls: "is-ok" };
      if (st === "FAILED") return { label: "失败", cls: "is-err" };
      if (st === "STOPPED") return { label: "已停止", cls: "is-muted" };
      return { label: st || "未知", cls: "is-muted" };
    };

    const historyOpen = Boolean(trState.inferJobsHistoryOpen);
    const historyHtml =
      historyJobs.length > 0
        ? `
          <details class="ds-infer-jobs-history"${historyOpen ? " open" : ""}>
            <summary class="ds-infer-jobs-history-sum">
              <span>解译任务列表 (${historyJobs.length})</span>
              <span class="ds-infer-jobs-history-hint">点击展开 / 删除记录</span>
            </summary>
            <div class="ds-infer-jobs-history-list">
              ${historyJobs
                .slice(0, 12)
                .map((j) => {
                  const sm = statusMeta(j.status);
                  const subParts = [];
                  if (j.total_tiles) {
                    subParts.push(`${j.processed_tiles || 0}/${j.total_tiles} 块`);
                  }
                  if (j.status === "COMPLETED" || j.detected_count > 0) {
                    subParts.push(`${j.detected_count || 0} 图斑`);
                  }
                  const tStr = formatJobTime(j.finished_at || j.updated_at || j.created_at);
                  if (tStr) subParts.push(tStr);
                  const errLine =
                    j.status === "FAILED" && j.error_message
                      ? `<div class="ds-infer-job-hist-err" title="${escapeHtml(j.error_message)}">${escapeHtml(j.error_message)}</div>`
                      : "";
                  return `
                    <div class="ds-infer-job-hist-row" data-infer-job-id="${escapeHtml(j.job_id)}">
                      <div class="ds-infer-job-hist-main">
                        <div class="ds-infer-job-hist-head">
                          <span class="ds-infer-job-hist-name" title="${escapeHtml(j.model_name || "AI 解译任务")}">${escapeHtml(j.model_name || "AI 解译任务")}</span>
                          <span class="ds-infer-job-badge ${sm.cls}">${sm.label}</span>
                        </div>
                        <div class="ds-infer-job-hist-sub">${escapeHtml(subParts.join(" · "))}</div>
                        ${errLine}
                      </div>
                      <button type="button" class="btn btn-xs danger-outline" data-del-infer-job="${escapeHtml(j.job_id)}" title="删除此解译任务记录">删除</button>
                    </div>
                  `;
                })
                .join("")}
            </div>
          </details>
        `
        : "";

    box.innerHTML = runningHtml + historyHtml;

    const detailsEl = box.querySelector(".ds-infer-jobs-history");
    detailsEl?.addEventListener("toggle", () => {
      trState.inferJobsHistoryOpen = detailsEl.open;
    });

    box.querySelectorAll("[data-stop-infer-job]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const jid = btn.dataset.stopInferJob;
        btn.disabled = true;
        try {
          await apiJson(`/api/v1/ai-inference/jobs/${encodeURIComponent(jid)}/stop`, {
            method: "POST",
          });
          showToast("已发送停止解译指令");
        } catch (err) {
          showToast(err.message);
          btn.disabled = false;
        }
      });
    });
    box.querySelectorAll("[data-del-infer-job]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const jid = btn.dataset.delInferJob;
        btn.disabled = true;
        try {
          await apiJson(`/api/v1/ai-inference/jobs/${encodeURIComponent(jid)}`, {
            method: "DELETE",
          });
          const cur = (trState.inferJobsByDs.get(dsCode) || []).filter((x) => x.job_id !== jid);
          trState.inferJobsByDs.set(dsCode, cur);
          renderDatasetAiInferJobsBox(dsCode);
          showToast("已删除解译任务记录");
        } catch (err) {
          showToast(err.message || "删除解译任务失败");
          btn.disabled = false;
        }
      });
    });
  }

  async function openDatasetAiInferModal(preferModelId = null, opts = {}) {
    if (!requireLogin()) return;
    const isFromProject = Boolean(opts?.projectId);
    let allDs = Array.isArray(state.modelDatasets) && state.modelDatasets.length > 0
      ? state.modelDatasets
      : Array.isArray(state.datasetsAll) && state.datasetsAll.length > 0
        ? state.datasetsAll
        : [];
    if (allDs.length === 0) {
      try {
        const raw = await apiJson("/api/v1/model/datasets?limit=200");
        allDs = Array.isArray(raw) ? raw : Array.isArray(raw?.datasets) ? raw.datasets : [];
        state.datasetsAll = allDs;
      } catch {}
    }

    let dsCode = opts?.datasetCode || state.activeMosaicDatasetCode || (isFromProject ? allDs[0]?.code || "" : "");
    if (!dsCode) {
      showToast("请先打开或创建一个数据集");
      return;
    }
    trState.inferTargetProjectId = opts?.projectId || null;
    trState.inferSelectedDatasetCode = dsCode;
    $("ds-ai-infer-err")?.classList.add("hidden");

    const t1Wrap = $("wrap-ds-ai-infer-t1");
    const t1Sel = $("sel-ds-ai-infer-t1");
    if (t1Wrap && t1Sel) {
      t1Wrap.classList.toggle("hidden", !isFromProject);
      if (isFromProject) {
        t1Sel.innerHTML = allDs
          .map((d) => {
            const cnt = d.item_count != null ? ` · ${d.item_count}景` : "";
            return `<option value="${escapeHtml(d.code)}">${escapeHtml(d.name)}${cnt} (${escapeHtml(
              d.code
            )})</option>`;
          })
          .join("");
        if (dsCode && Array.from(t1Sel.options).some((o) => o.value === dsCode)) {
          t1Sel.value = dsCode;
        }
        t1Sel.onchange = async () => {
          trState.inferSelectedDatasetCode = t1Sel.value;
          if (typeof window.__activateDatasetMosaicForInfer === "function") {
            await window.__activateDatasetMosaicForInfer(t1Sel.value);
          }
          populateT2Select(t1Sel.value, "");
          updateDatasetAiInferEstimate();
        };
      }
    }

    const populateT2Select = (baseCode, preferT2 = "") => {
      const t2Sel = $("sel-ds-ai-infer-t2");
      if (!t2Sel) return;
      const baseDs = allDs.find((d) => d && d.code === baseCode) || null;
      const curBbox =
        (Array.isArray(baseDs?.bbox) && baseDs.bbox.length === 4 ? baseDs.bbox : null) ||
        (Array.isArray(state.activeMosaicDatasetBbox) && state.activeMosaicDatasetBbox.length === 4
          ? state.activeMosaicDatasetBbox
          : null);
      const others = allDs.filter((d) => d && d.code !== baseCode);
      const overlapping = [];
      const nonOverlapping = [];
      for (const d of others) {
        const b = Array.isArray(d.bbox) && d.bbox.length === 4 ? d.bbox : null;
        if (curBbox && b && intersectBbox(curBbox, b)) {
          overlapping.push(d);
        } else {
          nonOverlapping.push(d);
        }
      }
      const renderOpt = (d) => {
        const cnt = d.item_count != null ? ` · ${d.item_count}景` : "";
        return `<option value="${escapeHtml(d.code)}">${escapeHtml(d.name)}${cnt} (${escapeHtml(
          d.code
        )})</option>`;
      };
      let html = `<option value="">（不选，仅使用当前单时相）</option>`;
      if (overlapping.length > 0) {
        html += `<optgroup label="同区域空间重叠数据集（推荐配对）">${overlapping
          .map(renderOpt)
          .join("")}</optgroup>`;
      }
      if (nonOverlapping.length > 0) {
        html += `<optgroup label="其他区域数据集">${nonOverlapping
          .map(renderOpt)
          .join("")}</optgroup>`;
      }
      t2Sel.innerHTML = html;
      if (preferT2 && Array.from(t2Sel.options).some((o) => o.value === preferT2)) {
        t2Sel.value = preferT2;
      }
    };

    if ($("ds-ai-infer-summary")) {
      if (isFromProject) {
        $("ds-ai-infer-summary").innerHTML = `<div>所属解译项目：<strong>${escapeHtml(
          opts.projectName || "AI 解译项目"
        )}</strong></div>`;
      } else {
        $("ds-ai-infer-summary").innerHTML = `<div>目标数据集：<strong>${escapeHtml(
          opts?.datasetName || state.activeMosaicDatasetName || dsCode
        )}</strong> <code translate="no">${escapeHtml(dsCode)}</code></div>`;
      }
    }

    if (isFromProject && dsCode && state.activeMosaicDatasetCode !== dsCode) {
      if (typeof window.__activateDatasetMosaicForInfer === "function") {
        await window.__activateDatasetMosaicForInfer(dsCode);
      }
    }

    try {
      const data = await apiJson("/api/v1/ai-models");
      const activeModels = (Array.isArray(data.models) ? data.models : []).filter(
        (m) => m.status === "ACTIVE"
      );
      activeModels.sort(
        (a, b) => (a.source_kind === "TRAINED" ? -1 : 1) - (b.source_kind === "TRAINED" ? -1 : 1)
      );
      trState.inferModels = activeModels;
      const sel = $("sel-ds-ai-infer-model");
      if (sel) {
        sel.innerHTML = activeModels
          .map((m) => {
            const tag = m.source_kind === "TRAINED" ? "训练发布" : "预置基座";
            return `<option value="${escapeHtml(m.model_id)}" data-task="${escapeHtml(
              m.task_type
            )}">[${tag} · ${escapeHtml(TASK_LABELS[m.task_type] || m.task_type)}] ${escapeHtml(
              m.name
            )} (${escapeHtml(m.version)})</option>`;
          })
          .join("");
        if (preferModelId && Array.from(sel.options).some((o) => o.value === preferModelId)) {
          sel.value = preferModelId;
        }
      }

      populateT2Select(dsCode, opts?.compareDatasetCode || "");
      const threshEl = $("inp-ds-ai-infer-thresh");
      const threshValEl = $("ds-ai-infer-thresh-val");
      if (threshEl && threshValEl) {
        threshValEl.textContent = Number(threshEl.value || 0.45).toFixed(2);
      }
      syncDatasetInferT2Visibility();
      setDatasetAiInferAoiMode(trState.inferCustomBbox ? "custom_bbox" : "viewport");
      openModal("modal-ds-ai-infer");
    } catch (err) {
      showToast(`加载可用 AI 模型列表失败: ${err.message}`);
    }
  }

  function isBitemporalCapableModel(model) {
    if (!model) return false;
    if (model.task_type === "change_detection") return true;
    if (model.input_spec?.supports_bitemporal) return true;
    const wp = String(model.weights_path || "").toLowerCase();
    const code = String(model.code || "").toLowerCase();
    return wp.includes("ftw") || wp.includes("efnet") || wp.includes("prue") || code.includes("ftw");
  }

  function syncDatasetInferT2Visibility() {
    const sel = $("sel-ds-ai-infer-model");
    const model = trState.inferModels.find((m) => m.model_id === sel?.value) || null;
    const isCd = model?.task_type === "change_detection";
    const supportsT2 = isBitemporalCapableModel(model);
    const wrap = $("wrap-ds-ai-infer-t2");
    if (wrap) {
      wrap.classList.toggle("hidden", !supportsT2);
      const lbl = wrap.querySelector("span");
      if (lbl) {
        lbl.textContent = isCd
          ? "对比后时相 (T2) 数据集（双时相变化检测必填）"
          : "对比第二时相 (T2) 数据集（FTW 推荐选跨季哨兵/多光谱数据集，双时相切块精度提升 6×）";
      }
    }
    const patchSel = $("sel-ds-ai-infer-patch-size");
    const modelPatch = Number(model?.input_spec?.patch_size);
    if (patchSel && Number.isFinite(modelPatch) && modelPatch > 0) {
      const nearest = [256, 512, 1024, 2048].reduce((best, v) =>
        Math.abs(v - modelPatch) < Math.abs(best - modelPatch) ? v : best
      );
      patchSel.value = String(nearest);
    }
    const defThresh = Number(model?.input_spec?.default_threshold);
    const threshEl = $("inp-ds-ai-infer-thresh");
    const threshValEl = $("ds-ai-infer-thresh-val");
    if (threshEl && Number.isFinite(defThresh) && defThresh >= 0.1 && defThresh <= 0.9) {
      threshEl.value = defThresh.toFixed(2);
      if (threshValEl) threshValEl.textContent = defThresh.toFixed(2);
    }
    updateDatasetAiInferEstimate();
  }

  // ---------------------------------------------------------------------------
  // 8. 事件绑定
  // ---------------------------------------------------------------------------

  function bindPreviewModalZoomEvents() {
    const stage = $("tr-preview-zoom-stage");
    if (!stage) return;

    stage.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        e.stopPropagation();
        const rect = stage.getBoundingClientRect();
        const rawDelta = e.deltaMode === 1 ? e.deltaY * 24 : e.deltaY;
        const factor = Math.exp(-Math.max(-180, Math.min(180, rawDelta)) * 0.0022);
        zoomPreviewModalAt(
          (Number(trState.pvZoom) || 1) * factor,
          e.clientX - rect.left,
          e.clientY - rect.top
        );
      },
      { passive: false }
    );

    stage.addEventListener("dblclick", (e) => {
      if (e.target.closest(".ssb-zoom-hud")) return;
      e.preventDefault();
      if ((Number(trState.pvZoom) || 1) > 1.02) {
        trState.pvZoom = 1;
        trState.pvPanX = 0;
        trState.pvPanY = 0;
        applyPreviewZoomTransform();
      } else {
        const rect = stage.getBoundingClientRect();
        zoomPreviewModalAt(2.5, e.clientX - rect.left, e.clientY - rect.top);
      }
    });

    let drag = null;
    stage.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || e.target.closest(".ssb-zoom-hud")) return;
      if ((Number(trState.pvZoom) || 1) <= 1.01) return;
      e.preventDefault();
      drag = {
        id: e.pointerId,
        sx: e.clientX,
        sy: e.clientY,
        ox: Number(trState.pvPanX) || 0,
        oy: Number(trState.pvPanY) || 0,
      };
      stage.classList.add("is-panning");
      try {
        stage.setPointerCapture(e.pointerId);
      } catch {
        // ignore
      }
    });
    stage.addEventListener("pointermove", (e) => {
      if (!drag || e.pointerId !== drag.id) return;
      e.preventDefault();
      trState.pvPanX = drag.ox + (e.clientX - drag.sx);
      trState.pvPanY = drag.oy + (e.clientY - drag.sy);
      applyPreviewZoomTransform();
    });
    const endDrag = (e) => {
      if (!drag || (e && e.pointerId != null && e.pointerId !== drag.id)) return;
      const pid = drag.id;
      drag = null;
      stage.classList.remove("is-panning");
      try {
        if (stage.hasPointerCapture(pid)) stage.releasePointerCapture(pid);
      } catch {
        // ignore
      }
    };
    stage.addEventListener("pointerup", endDrag);
    stage.addEventListener("pointercancel", endDrag);

    $("btn-tr-pv-zoom-in")?.addEventListener("click", (e) => {
      e.stopPropagation();
      zoomPreviewModalAt((Number(trState.pvZoom) || 1) * 1.35);
    });
    $("btn-tr-pv-zoom-out")?.addEventListener("click", (e) => {
      e.stopPropagation();
      zoomPreviewModalAt((Number(trState.pvZoom) || 1) / 1.35);
    });
    $("btn-tr-pv-zoom-reset")?.addEventListener("click", (e) => {
      e.stopPropagation();
      trState.pvZoom = 1;
      trState.pvPanX = 0;
      trState.pvPanY = 0;
      applyPreviewZoomTransform();
    });
  }

  // ---------------------------------------------------------------------------
  // 8. 交互式神经网络结构拓扑图检视器 (SVG 无级缩放 + 样本集实时张量维度推导)
  // ---------------------------------------------------------------------------

  function openArchitectureTopologyForActiveProject(archId, callerMode = "project", overrideImgSize = null) {
    const proj = trState.activeProjectDetail?.project;
    const ss = trState.activeProjectDetail?.sample_set;
    const fgClasses = Array.isArray(ss?.label_classes)
      ? ss.label_classes.filter((c) => Number(c.id) > 0).length
      : 0;
    const inCh = Number(ss?.band_count) || 3;
    const imgSz =
      Number(overrideImgSize) ||
      Number(ss?.patch_size) ||
      Number(
        trState.architectures.find((a) => a.arch_id === archId)?.recommended_patch_size
      ) ||
      512;
    const bitDepthLabel = ss
      ? `${inCh}B ${ss.channel_mode === "multiband_16bit" ? "16-bit GeoTIFF" : "8-bit RGB"}`
      : "";
    openArchitectureTopologyModal(archId || proj?.default_arch_id || "segformer_b2", {
      callerMode,
      taskFilter: proj?.task_type || null,
      sourceTaskType: ss ? ss.task_type || proj?.task_type || null : null,
      inChannels: inCh,
      imgSize: imgSz,
      numFgClasses: fgClasses > 0 ? fgClasses : 4,
      bitDepthLabel,
      sourceLabel: ss ? `已代入样本集: ${ss.name}` : "架构推荐规格",
    });
  }

  async function openArchitectureTopologyModal(archId, opts = {}) {
    if (trState.architectures.length === 0 && state.authenticated) {
      await loadArchitectures();
    }
    const spec =
      trState.architectures.find((a) => a.arch_id === archId) ||
      opts.fallbackSpec ||
      trState.architectures[0];
    if (!spec) return;

    trState.topoArchSpec = spec;
    trState.topoCallerMode = opts.callerMode || null;

    const defCh = spec.supports_multiband_16bit ? Math.max(1, Number(opts.inChannels) || 3) : 3;
    const defSz = Math.max(128, Number(opts.imgSize) || Number(spec.recommended_patch_size) || 512);
    const defK = Math.max(1, Number(opts.numFgClasses) || 4);
    trState.topoDefaultSpec = {
      inChannels: defCh,
      imgSize: defSz,
      numFgClasses: defK,
      bitDepthLabel: opts.bitDepthLabel || "",
      sourceLabel: opts.sourceLabel || "架构推荐规格",
      sourceTaskType: opts.sourceTaskType || spec.task_type || null,
    };
    trState.topoLiveSpec = { ...trState.topoDefaultSpec, customized: false };

    // 构建顶部架构对比下拉框（按四大任务分组，方便一键横向对比不同网络）
    const archSel = $("sel-tr-topo-arch");
    if (archSel) {
      const pool = [...trState.architectures];
      if (!pool.some((a) => a.arch_id === spec.arch_id)) {
        pool.unshift(spec);
      }
      const groups = new Map();
      for (const item of pool) {
        const gKey = item.task_type || "segmentation";
        if (!groups.has(gKey)) groups.set(gKey, []);
        groups.get(gKey).push(item);
      }
      const orderedKeys = opts.taskFilter
        ? [opts.taskFilter, ...Array.from(groups.keys()).filter((k) => k !== opts.taskFilter)]
        : Array.from(groups.keys());
      archSel.innerHTML = orderedKeys
        .filter((k) => groups.has(k))
        .map(
          (k) =>
            `<optgroup label="${escapeHtml(TASK_LABELS[k] || k)}">` +
            groups
              .get(k)
              .map(
                (a) =>
                  `<option value="${escapeHtml(a.arch_id)}">${escapeHtml(a.name)} (${escapeHtml(
                    a.arch_id
                  )})</option>`
              )
              .join("") +
            `</optgroup>`
        )
        .join("");
      archSel.value = spec.arch_id;
    }

    syncTopologyToolbarControls();
    openModal("modal-tr-arch-topology");
    requestAnimationFrame(() => {
      rebuildAndRenderTopologyGraph({ fitToStage: true });
    });
  }

  function syncTopologyToolbarControls() {
    const spec = trState.topoArchSpec;
    if (!spec) return;
    const badge = $("tr-topo-task-badge");
    if (badge) {
      badge.className = `ds-proj-task-badge is-${spec.task_type || "segmentation"}`;
      badge.textContent = TASK_LABELS[spec.task_type] || spec.task_type;
    }
    if ($("modal-tr-topo-title")) {
      $("modal-tr-topo-title").textContent = spec.name || spec.arch_id;
    }
    if ($("tr-topo-arch-code")) {
      $("tr-topo-arch-code").textContent = spec.arch_id;
    }
    const ctxEl = $("tr-topo-ctx-source");
    if (ctxEl) {
      const def = trState.topoDefaultSpec;
      const taskMatched = !def.sourceTaskType || def.sourceTaskType === spec.task_type;
      let txt = "架构推荐规格";
      if (trState.topoLiveSpec.customized) {
        txt = "手动试算规格";
      } else if (taskMatched && def.sourceLabel) {
        txt = def.sourceLabel;
      }
      ctxEl.textContent = txt;
      ctxEl.title = txt;
    }

    const applyBtn = $("btn-tr-topo-apply-arch");
    if (applyBtn) {
      const proj = trState.activeProjectDetail?.project;
      const sameTask = proj && proj.task_type === spec.task_type;
      const canApply =
        Boolean(sameTask) &&
        (trState.topoCallerMode === "arch-picker" ||
          trState.topoCallerMode === "launch-run" ||
          (trState.topoCallerMode === "project" && proj.default_arch_id !== spec.arch_id));
      applyBtn.classList.toggle("hidden", !canApply);
    }

    const bandSel = $("sel-tr-topo-bands");
    if (bandSel) {
      const targetCh = spec.supports_multiband_16bit ? trState.topoLiveSpec.inChannels : 3;
      if (!Array.from(bandSel.options).some((o) => Number(o.value) === targetCh)) {
        const opt = document.createElement("option");
        opt.value = String(targetCh);
        opt.textContent = `${targetCh} 波段 (样本集)`;
        bandSel.appendChild(opt);
      }
      bandSel.value = String(targetCh);
      bandSel.disabled = !spec.supports_multiband_16bit;
      bandSel.title = spec.supports_multiband_16bit
        ? "支持任意 1~12 波段多光谱/SAR 输入，切换可实时观察首层卷积张量变化"
        : "该检测架构固定采用 3 通道标准拉伸 RGB 输入";
    }

    const szSel = $("sel-tr-topo-imgsize");
    if (szSel) {
      const targetSz = trState.topoLiveSpec.imgSize;
      if (!Array.from(szSel.options).some((o) => Number(o.value) === targetSz)) {
        const opt = document.createElement("option");
        opt.value = String(targetSz);
        opt.textContent = `${targetSz} × ${targetSz}`;
        szSel.appendChild(opt);
      }
      szSel.value = String(targetSz);
    }

    const clsInp = $("inp-tr-topo-classes");
    if (clsInp) {
      clsInp.value = String(trState.topoLiveSpec.numFgClasses || 4);
    }
  }

  function applyTopologyZoomTransform() {
    const content = $("tr-topo-svg-content");
    if (!content) return;
    const z = Math.max(0.45, Math.min(3.0, Number(trState.topoZoom) || 1));
    const tx = Number(trState.topoPanX) || 0;
    const ty = Number(trState.topoPanY) || 0;
    trState.topoZoom = z;
    content.style.transform = `translate3d(${tx.toFixed(1)}px, ${ty.toFixed(1)}px, 0) scale(${z.toFixed(
      4
    )})`;
    if ($("btn-tr-topo-zoom-reset")) {
      $("btn-tr-topo-zoom-reset").textContent = `${Math.round(z * 100)}%`;
    }
  }

  function fitTopologyToStage() {
    const stage = $("tr-topo-svg-stage");
    const svg = stage?.querySelector("svg.tr-topo-svg");
    if (!stage || !svg) return;
    const rect = stage.getBoundingClientRect();
    const availW = Math.max(320, rect.width - 28);
    const availH = Math.max(240, rect.height - 52); // 留出底部 28px 图例栏与顶部间距
    const svgW = Number(svg.getAttribute("width")) || 1282;
    const svgH = Number(svg.getAttribute("height")) || 520;
    const scale = Math.min(1.06, availW / svgW, availH / svgH);
    trState.topoZoom = Math.max(0.45, scale);
    trState.topoPanX = (rect.width - svgW * trState.topoZoom) * 0.5;
    trState.topoPanY = Math.max(10, (rect.height - 28 - svgH * trState.topoZoom) * 0.5);
    applyTopologyZoomTransform();
  }

  function zoomTopologyAt(nextZoomRaw, anchorX = null, anchorY = null) {
    const stage = $("tr-topo-svg-stage");
    if (!stage) return;
    const rect = stage.getBoundingClientRect();
    const prevZ = Math.max(0.45, Number(trState.topoZoom) || 1);
    const nextZ = Math.max(0.45, Math.min(3.0, nextZoomRaw));
    const mx = anchorX == null ? rect.width * 0.5 : anchorX;
    const my = anchorY == null ? (rect.height - 28) * 0.5 : anchorY;
    const ix = (mx - (Number(trState.topoPanX) || 0)) / prevZ;
    const iy = (my - (Number(trState.topoPanY) || 0)) / prevZ;
    trState.topoZoom = nextZ;
    trState.topoPanX = mx - ix * nextZ;
    trState.topoPanY = my - iy * nextZ;
    applyTopologyZoomTransform();
  }

  function rebuildAndRenderTopologyGraph({ fitToStage = false } = {}) {
    const spec = trState.topoArchSpec;
    if (!spec) return;
    const bp = buildArchitectureTopologyBlueprint(spec, trState.topoLiveSpec);
    trState.topoBlueprint = bp;

    const nodes = bp.nodes || [];
    if (!trState.topoSelectedNodeId || !nodes.some((n) => n.id === trState.topoSelectedNodeId)) {
      const preferred =
        nodes.find((n) => n.kind === "head") ||
        nodes.find((n) => n.kind === "neck") ||
        nodes[0] ||
        null;
      trState.topoSelectedNodeId = preferred ? preferred.id : null;
    }

    if ($("tr-topo-summary-metrics")) {
      const vram = spec.min_vram_gb ? ` · 显存 ≥ ${spec.min_vram_gb} GB` : "";
      const mTxt = `参数量 ~${bp.paramsEst} · 计算量 ~${bp.flopsEst}${vram}`;
      $("tr-topo-summary-metrics").textContent = mTxt;
      $("tr-topo-summary-metrics").title = `${mTxt} · 骨干: ${bp.backboneName}`;
    }

    const wrap = $("tr-topo-svg-content");
    if (wrap) {
      wrap.innerHTML = renderTopologySvgMarkup(bp, trState.topoSelectedNodeId);
      wrap.querySelectorAll(".topo-node").forEach((g) => {
        g.addEventListener("click", (e) => {
          e.stopPropagation();
          selectTopologyNode(g.dataset.nodeId);
        });
      });
    }

    renderTopologyNodeInspector();
    if (fitToStage) {
      fitTopologyToStage();
    } else {
      applyTopologyZoomTransform();
    }
  }

  function selectTopologyNode(nodeId) {
    if (!nodeId || !trState.topoBlueprint) return;
    trState.topoSelectedNodeId = nodeId;
    const wrap = $("tr-topo-svg-content");
    if (wrap) {
      wrap.querySelectorAll(".topo-node").forEach((g) => {
        g.classList.toggle("is-selected", g.dataset.nodeId === nodeId);
      });
      wrap.querySelectorAll(".topo-edge-g").forEach((eg) => {
        const isHi = eg.dataset.from === nodeId || eg.dataset.to === nodeId;
        const p = eg.querySelector(".topo-edge");
        const lbl = eg.querySelector(".topo-edge-label");
        if (p) {
          p.classList.toggle("is-hi", isHi);
          p.setAttribute("marker-end", isHi ? "url(#topo-arrow-hi)" : "url(#topo-arrow)");
        }
        if (lbl) lbl.classList.toggle("is-hi", isHi);
      });
    }
    renderTopologyNodeInspector();
  }

  function renderTopologyNodeInspector() {
    const pane = $("tr-topo-inspector");
    const bp = trState.topoBlueprint;
    const spec = trState.topoArchSpec;
    if (!pane || !bp || !spec) return;

    const kindLabels = {
      input: "输入层 (Input)",
      backbone: "骨干特征层 (Backbone)",
      neck: "融合与交互层 (Neck / Fusion)",
      head: "任务解码头 (Prediction Head)",
      output: "损失与输出 (Loss & GeoJSON)",
    };
    const node =
      (bp.nodes || []).find((n) => n.id === trState.topoSelectedNodeId) || bp.nodes?.[0] || null;

    const nodeCardHtml = node
      ? `
        <div class="tr-topo-insp-sec">
          <div class="tr-topo-insp-title">
            <span>${escapeHtml(node.title)}</span>
            <span class="tr-badge">${escapeHtml(kindLabels[node.kind] || node.kind)}</span>
          </div>
          <div class="tr-topo-kv">
            <span class="tr-topo-k">输出张量</span>
            <span class="tr-topo-v mono-text"><strong>${escapeHtml(node.shape)}</strong></span>
            <span class="tr-topo-k">空间尺度</span>
            <span class="tr-topo-v mono-text">${escapeHtml(node.stride || "--")}</span>
            <span class="tr-topo-k">核心算子</span>
            <span class="tr-topo-v mono-text">${escapeHtml(node.ops || node.sub || "--")}</span>
          </div>
          <div class="tr-topo-role-note">${escapeHtml(node.role || "")}</div>
        </div>
      `
      : "";

    const highlightsHtml = (bp.highlights || [])
      .map((h) => `<li>${escapeHtml(h)}</li>`)
      .join("");

    pane.innerHTML = `
      ${nodeCardHtml}
      <div class="tr-topo-insp-sec">
        <div class="tr-topo-insp-title">
          <span>网络整体规格摘要</span>
          <code class="mono-text" style="font-size:11px;color:var(--muted)" translate="no">${escapeHtml(
            spec.primary_metric || "mIoU"
          )}</code>
        </div>
        <div class="tr-topo-kv">
          <span class="tr-topo-k">骨干结构</span>
          <span class="tr-topo-v">${escapeHtml(bp.backboneName)}</span>
          <span class="tr-topo-k">解码预测头</span>
          <span class="tr-topo-v">${escapeHtml(bp.headName)}</span>
          <span class="tr-topo-k">监督损失</span>
          <span class="tr-topo-v mono-text">${escapeHtml(bp.lossSummary)}</span>
          <span class="tr-topo-k">执行引擎</span>
          <span class="tr-topo-v mono-text">${escapeHtml(spec.engine_kind || "pytorch")}</span>
        </div>
      </div>
      <div class="tr-topo-insp-sec">
        <div class="tr-topo-insp-title"><span>遥感场景架构设计亮点</span></div>
        <ul class="tr-topo-highlights">${highlightsHtml}</ul>
      </div>
    `;
  }

  function bindTopologyModalEvents() {
    $("btn-tr-view-bound-arch")?.addEventListener("click", () => {
      const proj = trState.activeProjectDetail?.project;
      if (proj) {
        openArchitectureTopologyForActiveProject(proj.default_arch_id, "project");
      }
    });

    $("tr-run-arch-badge")?.addEventListener("click", () => {
      const run = getSelectedRun();
      if (run) {
        openArchitectureTopologyForActiveProject(
          run.arch_id,
          "project",
          run.hyperparams?.img_size || null
        );
      }
    });

    $("sel-tr-topo-arch")?.addEventListener("change", (e) => {
      const nextSpec = trState.architectures.find((a) => a.arch_id === e.target.value);
      if (!nextSpec) return;
      trState.topoArchSpec = nextSpec;
      trState.topoSelectedNodeId = null;
      const def = trState.topoDefaultSpec;
      const sameTask = def.sourceTaskType && def.sourceTaskType === nextSpec.task_type;
      trState.topoLiveSpec.inChannels = nextSpec.supports_multiband_16bit
        ? sameTask
          ? def.inChannels || 3
          : 3
        : 3;
      trState.topoLiveSpec.imgSize = sameTask
        ? def.imgSize || nextSpec.recommended_patch_size || 512
        : nextSpec.recommended_patch_size || 512;
      trState.topoLiveSpec.bitDepthLabel = sameTask ? def.bitDepthLabel || "" : "";
      trState.topoLiveSpec.customized = false;
      syncTopologyToolbarControls();
      rebuildAndRenderTopologyGraph({ fitToStage: true });
    });

    $("sel-tr-topo-bands")?.addEventListener("change", (e) => {
      trState.topoLiveSpec.inChannels = Math.max(1, Number(e.target.value) || 3);
      trState.topoLiveSpec.bitDepthLabel = "";
      trState.topoLiveSpec.customized = true;
      syncTopologyToolbarControls();
      rebuildAndRenderTopologyGraph({ fitToStage: false });
    });

    $("sel-tr-topo-imgsize")?.addEventListener("change", (e) => {
      trState.topoLiveSpec.imgSize = Math.max(128, Number(e.target.value) || 512);
      trState.topoLiveSpec.customized = true;
      syncTopologyToolbarControls();
      rebuildAndRenderTopologyGraph({ fitToStage: false });
    });

    $("inp-tr-topo-classes")?.addEventListener("input", (e) => {
      trState.topoLiveSpec.numFgClasses = Math.max(1, Math.min(128, Number(e.target.value) || 1));
      trState.topoLiveSpec.customized = true;
      syncTopologyToolbarControls();
      rebuildAndRenderTopologyGraph({ fitToStage: false });
    });

    $("btn-tr-topo-reset-spec")?.addEventListener("click", () => {
      const spec = trState.topoArchSpec;
      const def = trState.topoDefaultSpec;
      const sameTask = !def.sourceTaskType || def.sourceTaskType === spec?.task_type;
      trState.topoLiveSpec = {
        ...def,
        inChannels: spec?.supports_multiband_16bit ? (sameTask ? def.inChannels : 3) : 3,
        imgSize: sameTask ? def.imgSize : spec?.recommended_patch_size || 512,
        bitDepthLabel: sameTask ? def.bitDepthLabel || "" : "",
        customized: false,
      };
      syncTopologyToolbarControls();
      rebuildAndRenderTopologyGraph({ fitToStage: true });
    });

    $("btn-tr-topo-apply-arch")?.addEventListener("click", async () => {
      const spec = trState.topoArchSpec;
      if (!spec) return;
      if (trState.topoCallerMode === "arch-picker") {
        trState.archPickerSelectedId = spec.arch_id;
        renderProjectArchPickerCards();
        closeModal("modal-tr-arch-topology");
        showToast(`已在模型选择器中选中：${spec.name}`);
        return;
      }
      if (trState.topoCallerMode === "launch-run") {
        trState.selectedArchId = spec.arch_id;
        applyArchRecommendedHyperparams(spec);
        renderLaunchArchCards();
        closeModal("modal-tr-arch-topology");
        showToast(`已切换本次训练网络结构为：${spec.name}`);
        return;
      }
      if (trState.topoCallerMode === "project") {
        trState.archPickerSelectedId = spec.arch_id;
        closeModal("modal-tr-arch-topology");
        await saveProjectDefaultArch();
      }
    });

    const stage = $("tr-topo-svg-stage");
    if (!stage) return;

    $("btn-tr-topo-zoom-in")?.addEventListener("click", () =>
      zoomTopologyAt((Number(trState.topoZoom) || 1) * 1.2)
    );
    $("btn-tr-topo-zoom-out")?.addEventListener("click", () =>
      zoomTopologyAt((Number(trState.topoZoom) || 1) / 1.2)
    );
    $("btn-tr-topo-zoom-reset")?.addEventListener("click", () => fitTopologyToStage());

    stage.addEventListener(
      "wheel",
      (ev) => {
        ev.preventDefault();
        const rect = stage.getBoundingClientRect();
        const factor = ev.deltaY < 0 ? 1.12 : 1 / 1.12;
        zoomTopologyAt(
          (Number(trState.topoZoom) || 1) * factor,
          ev.clientX - rect.left,
          ev.clientY - rect.top
        );
      },
      { passive: false }
    );

    let dragging = false;
    let startX = 0;
    let startY = 0;
    let originPanX = 0;
    let originPanY = 0;

    stage.addEventListener("pointerdown", (ev) => {
      if (
        ev.button !== 0 ||
        ev.target.closest(".ssb-zoom-hud") ||
        ev.target.closest(".tr-topo-legend-bar") ||
        ev.target.closest(".topo-node")
      ) {
        return;
      }
      dragging = true;
      startX = ev.clientX;
      startY = ev.clientY;
      originPanX = Number(trState.topoPanX) || 0;
      originPanY = Number(trState.topoPanY) || 0;
      stage.classList.add("is-panning");
      try {
        stage.setPointerCapture(ev.pointerId);
      } catch {}
    });

    stage.addEventListener("pointermove", (ev) => {
      if (!dragging) return;
      trState.topoPanX = originPanX + (ev.clientX - startX);
      trState.topoPanY = originPanY + (ev.clientY - startY);
      applyTopologyZoomTransform();
    });

    const endDrag = (ev) => {
      if (!dragging) return;
      dragging = false;
      stage.classList.remove("is-panning");
      try {
        stage.releasePointerCapture(ev.pointerId);
      } catch {}
    };
    stage.addEventListener("pointerup", endDrag);
    stage.addEventListener("pointercancel", endDrag);
    stage.addEventListener("dblclick", (ev) => {
      if (ev.target.closest(".ssb-zoom-hud") || ev.target.closest(".topo-node")) return;
      fitTopologyToStage();
    });
  }

  function bindTrainingEvents() {
    if (trState.initialized) return;
    trState.initialized = true;

    document.querySelectorAll("[data-tr-subtab]").forEach((btn) => {
      btn.addEventListener("click", () => switchSideSubtab(btn.dataset.trSubtab));
    });

    $("btn-tr-toggle-projects-sidebar")?.addEventListener("click", () => {
      if (trState.sideSubtab !== "projects") {
        trState.projectsSidebarCollapsed = false;
        switchSideSubtab("projects");
        return;
      }
      trState.projectsSidebarCollapsed = !trState.projectsSidebarCollapsed;
      syncTrainingSidebarCollapseState();
      requestAnimationFrame(() => redrawActiveProjectCharts());
    });

    window.addEventListener("resize", () => {
      if (
        $("app-shell")?.classList.contains("mode-training") &&
        trState.sideSubtab === "projects"
      ) {
        redrawActiveProjectCharts();
      }
    });

    document.querySelectorAll("[data-run-view]").forEach((btn) => {
      btn.addEventListener("click", () => switchRunSubView(btn.dataset.runView));
    });

    $("btn-tr-copy-log")?.addEventListener("click", async () => {
      const run = getSelectedRun();
      const raw = run?.log_tail || "";
      if (!raw) {
        showToast("当前暂无可复制的训练日志");
        return;
      }
      await navigator.clipboard?.writeText(raw);
      showToast("已复制本次训练实时日志");
    });

    $("inp-tr-proj-search")?.addEventListener("input", renderProjectsList);
    $("sel-tr-proj-task")?.addEventListener("change", renderProjectsList);
    document.querySelectorAll(".tr-scope-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const nextScope = btn.dataset.trScope === "all" ? "all" : "mine";
        if (trState.projectScope === nextScope) return;
        trState.projectScope = nextScope;
        document.querySelectorAll(".tr-scope-btn").forEach((b) => {
          b.classList.toggle("active", b.dataset.trScope === nextScope);
        });
        trState.activeProjectId = null;
        trState.activeProjectDetail = null;
        trState.selectedRunId = null;
        refreshTrainingWorkspace({ silent: false });
      });
    });
    $("inp-tr-model-search")?.addEventListener("input", renderAiModelsList);
    $("sel-tr-model-task")?.addEventListener("change", renderAiModelsList);
    $("inp-tr-worker-search")?.addEventListener("input", renderWorkersList);
    $("sel-tr-worker-status")?.addEventListener("change", renderWorkersList);
    $("btn-tr-refresh-workers")?.addEventListener("click", () =>
      refreshTrainingWorkspace({ silent: false })
    );

    $("btn-tr-welcome-ss")?.addEventListener("click", () => {
      window.openSampleSetBrowserModal?.();
    });
    $("btn-tr-preview-bound-ss")?.addEventListener("click", () => {
      const ss = trState.activeProjectDetail?.sample_set;
      if (ss) window.openSampleSetBrowserModal?.(ss.sample_set_id);
    });
    $("btn-tr-change-arch")?.addEventListener("click", openProjectArchPickerModal);
    $("btn-tr-arch-picker-save")?.addEventListener("click", saveProjectDefaultArch);

    $("btn-tr-proj-pub-pill")?.addEventListener("click", () => {
      const pubModels = trState.activeProjectDetail?.published_models || [];
      if (pubModels.length > 0) {
        trState.selectedModelId = pubModels[0].model_id;
      }
      switchSideSubtab("models");
      renderAiModelsList();
      renderAiModelInspectorStage();
    });

    $("btn-tr-new-project")?.addEventListener("click", () => openTrainingProjectModal("create"));
    $("btn-tr-welcome-create")?.addEventListener("click", () => openTrainingProjectModal("create"));
    $("btn-tr-edit-project")?.addEventListener("click", () => {
      const p = trState.activeProjectDetail?.project;
      if (p) openTrainingProjectModal("edit", p);
    });

    trTaskParadigmDropdown = createTaskParadigmDropdown($("tr-task-paradigm-dropdown"), {
      value: "segmentation",
      ariaLabel: "选择遥感模型任务大类",
      onChange: (nextTask) => {
        if ($("sel-tr-proj-form-task")) $("sel-tr-proj-form-task").value = nextTask;
        populateFormArchOptions(nextTask, null);
        $("inp-tr-proj-ss-id").value = "";
        $("inp-tr-proj-ss-display").value = "";
      },
    });

    $("btn-tr-proj-pick-ss")?.addEventListener("click", () => {
      const t = $("sel-tr-proj-form-task")?.value || "segmentation";
      openAuthorizedSampleSetPicker("project-form", t);
    });
    $("btn-tr-bind-sample-set")?.addEventListener("click", () => {
      const p = trState.activeProjectDetail?.project;
      if (p) openAuthorizedSampleSetPicker("active-project", p.task_type);
    });
    $("btn-tr-empty-pick-ss")?.addEventListener("click", () => {
      const p = trState.activeProjectDetail?.project;
      if (p) openAuthorizedSampleSetPicker("active-project", p.task_type);
    });
    $("inp-tr-ss-picker-query")?.addEventListener("input", renderAuthorizedSampleSetPickerList);

    $("btn-tr-open-launch-modal")?.addEventListener("click", () =>
      openLaunchRunModal({ cloneFromRun: null })
    );
    $("btn-tr-empty-launch")?.addEventListener("click", () =>
      openLaunchRunModal({ cloneFromRun: null })
    );
    $("btn-tr-clone-run")?.addEventListener("click", () => {
      const cur = getSelectedRun();
      openLaunchRunModal({ cloneFromRun: cur });
    });

    $("btn-tr-clear-compare")?.addEventListener("click", () => {
      trState.compareRunIds = [];
      renderProjectMainStage();
    });

    bindChartHoverInteraction("tr-canvas-loss", "loss");
    bindChartHoverInteraction("tr-canvas-metric", "metric");
    bindPreviewModalZoomEvents();
    bindTopologyModalEvents();

    $("form-tr-project")?.addEventListener("submit", async (e) => {
      e.preventDefault();
      if (!requireLogin()) return;
      const errEl = $("tr-proj-modal-err");
      errEl?.classList.add("hidden");
      try {
        const name = $("inp-tr-proj-name").value.trim();
        const code = $("inp-tr-proj-code").value.trim();
        const taskType = $("sel-tr-proj-form-task").value;
        const archId = $("sel-tr-proj-form-arch").value;
        const ssId = $("inp-tr-proj-ss-id").value.trim() || null;
        const desc = $("inp-tr-proj-desc").value.trim() || null;

        if (trState.editingProject) {
          await apiJson(
            `/api/v1/training/projects/${encodeURIComponent(
              trState.editingProject.training_project_id
            )}`,
            {
              method: "PATCH",
              body: {
                name,
                default_arch_id: archId,
                sample_set_id: ssId,
                description: desc,
                is_public: false,
              },
            }
          );
          showToast("已更新模型训练项目");
        } else {
          const res = await apiJson("/api/v1/training/projects", {
            method: "POST",
            body: {
              name,
              code: code || undefined,
              task_type: taskType,
              default_arch_id: archId,
              sample_set_id: ssId,
              description: desc,
              is_public: false,
            },
          });
          trState.activeProjectId = res.project?.training_project_id || null;
          showToast(`已创建训练项目「${name}」`);
        }
        closeModal("modal-tr-project");
        await refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        if (errEl) {
          errEl.textContent = err.message;
          errEl.classList.remove("hidden");
        }
      }
    });

    $("btn-tr-proj-delete")?.addEventListener("click", async () => {
      const p = trState.editingProject;
      if (!p || !requireLogin()) return;
      const ok = await showConfirmDialog({
        title: "删除模型训练项目",
        targetHtml: `<strong>${escapeHtml(p.name)}</strong> <code translate="no">${escapeHtml(
          p.code
        )}</code>`,
        message: "将删除该项目及其历史训练实验记录（已固化发布的 AI 模型与底层样本集不受影响）。",
        confirmLabel: "确认删除",
        danger: true,
      });
      if (!ok) return;
      try {
        await apiJson(`/api/v1/training/projects/${encodeURIComponent(p.training_project_id)}`, {
          method: "DELETE",
        });
        closeModal("modal-tr-project");
        if (trState.activeProjectId === p.training_project_id) {
          trState.activeProjectId = null;
          trState.activeProjectDetail = null;
        }
        showToast("已删除模型训练项目");
        await refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        showToast(err.message);
      }
    });

    $("btn-tr-launch-next")?.addEventListener("click", () => {
      setLaunchRunStep(2);
    });

    $("btn-tr-launch-prev")?.addEventListener("click", () => {
      setLaunchRunStep(1);
    });

    $("btn-tr-launch-change-arch")?.addEventListener("click", () => {
      setLaunchRunStep(1);
    });

    $("btn-tr-launch-step2-topo")?.addEventListener("click", () => {
      if (trState.selectedArchId) {
        openArchitectureTopologyForActiveProject(trState.selectedArchId, "launch-run");
      }
    });

    document.querySelectorAll("#modal-tr-launch-run [data-tr-launch-step]").forEach((btn) => {
      btn.addEventListener("click", () => {
        setLaunchRunStep(Number(btn.dataset.trLaunchStep));
      });
    });

    $("btn-tr-submit-run")?.addEventListener("click", async () => {
      if (!requireLogin()) return;
      const proj = trState.activeProjectDetail?.project;
      if (!proj || !proj.sample_set_id) {
        showToast("请先为当前训练项目绑定一个已授权的样本集");
        return;
      }
      const archId = trState.selectedArchId || proj.default_arch_id;
      const runName = ($("inp-tr-run-note")?.value || "").trim() || undefined;
      const hyperparams = {
        epochs: Math.max(1, Number($("inp-tr-hp-epochs")?.value) || 30),
        batch_size: Math.max(1, Number($("inp-tr-hp-batch")?.value) || 8),
        lr: Number($("inp-tr-hp-lr")?.value) || 0.0005,
        img_size: Number($("sel-tr-hp-imgsize")?.value) || 512,
        optimizer: $("sel-tr-hp-opt")?.value || "adamw",
        early_stop_patience: Math.max(3, Number($("inp-tr-hp-patience")?.value) || 10),
        augment_preset: $("sel-tr-hp-aug")?.value || "rs_standard",
        amp: $("sel-tr-hp-amp")?.value !== "false",
      };
      try {
        const res = await apiJson(
          `/api/v1/training/projects/${encodeURIComponent(proj.training_project_id)}/runs`,
          {
            method: "POST",
            body: {
              run_name: runName,
              arch_id: archId,
              sample_set_id: proj.sample_set_id,
              hyperparams,
            },
          }
        );
        closeModal("modal-tr-launch-run");
        trState.selectedRunId = res.run?.run_id || null;
        showToast(`第 ${res.run?.run_number || ""} 次训练已入队，等待 ib-modules 算力节点执行`);
        await refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        showToast(`启动训练失败: ${err.message}`);
      }
    });

    $("btn-tr-stop-run")?.addEventListener("click", async () => {
      if (!requireLogin()) return;
      const run = getSelectedRun();
      if (!run) return;
      try {
        await apiJson(`/api/v1/training/runs/${encodeURIComponent(run.run_id)}/stop`, {
          method: "POST",
        });
        showToast("已下发平滑停止指令，容器保存最新权重后退出");
        await refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        showToast(err.message);
      }
    });

    $("btn-tr-delete-run")?.addEventListener("click", async () => {
      if (!requireLogin()) return;
      const run = getSelectedRun();
      if (!run) return;
      const ok = await showConfirmDialog({
        title: "删除本次训练记录",
        targetHtml: `<strong>Run #${run.run_number}</strong> <code translate="no">${escapeHtml(
          run.arch_id
        )}</code>`,
        message: "将删除本次训练的工作目录、中间权重与验证预览图。",
        confirmLabel: "确认删除",
        danger: true,
      });
      if (!ok) return;
      try {
        await apiJson(`/api/v1/training/runs/${encodeURIComponent(run.run_id)}`, {
          method: "DELETE",
        });
        trState.selectedRunId = null;
        showToast("已删除该次训练记录");
        await refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        showToast(err.message);
      }
    });

    $("btn-tr-open-publish")?.addEventListener("click", openPublishRunModal);

    $("form-tr-publish-model")?.addEventListener("submit", async (e) => {
      e.preventDefault();
      if (!requireLogin()) return;
      const run = getSelectedRun();
      if (!run) return;
      const errEl = $("tr-pub-modal-err");
      errEl?.classList.add("hidden");
      try {
        const res = await apiJson(
          `/api/v1/training/runs/${encodeURIComponent(run.run_id)}/publish`,
          {
            method: "POST",
            body: {
              name: $("inp-tr-pub-name").value.trim(),
              code: $("inp-tr-pub-code").value.trim(),
              version: $("inp-tr-pub-version").value.trim(),
              default_threshold: Number($("inp-tr-pub-thresh").value) || 0.5,
              description: $("inp-tr-pub-desc").value.trim() || null,
              is_public: $("chk-tr-pub-public").checked,
            },
          }
        );
        closeModal("modal-tr-publish-model");
        showToast(`已将 Run #${run.run_number} 固化发布为 AI 模型「${res.model?.name} (${res.model?.version})」！`);
        if (res.model?.model_id) {
          trState.selectedModelId = res.model.model_id;
        }
        await refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        if (errEl) {
          errEl.textContent = err.message;
          errEl.classList.remove("hidden");
        }
      }
    });

    // 样本集授权管理对话框事件（含用户名实时联想搜索下拉框）
    $("sel-ss-grant-type")?.addEventListener("change", (e) => {
      const isUser = e.target.value === "USER";
      $("sel-ss-grant-project")?.classList.toggle("hidden", isUser);
      $("ss-grant-user-wrap")?.classList.toggle("hidden", !isUser);
      if (isUser) {
        $("inp-ss-grant-user")?.focus();
        fetchAndRenderGrantUserSuggestions($("inp-ss-grant-user")?.value || "");
      } else {
        hideGrantUserSuggestions();
      }
    });

    $("inp-ss-grant-user")?.addEventListener("focus", (e) => {
      fetchAndRenderGrantUserSuggestions(e.target.value);
    });

    $("inp-ss-grant-user")?.addEventListener("input", (e) => {
      if (trState.userSuggestTimer) clearTimeout(trState.userSuggestTimer);
      const val = e.target.value;
      trState.userSuggestTimer = setTimeout(() => {
        fetchAndRenderGrantUserSuggestions(val);
      }, 130);
    });

    $("inp-ss-grant-user")?.addEventListener("keydown", (e) => {
      const pop = $("ss-grant-user-suggest");
      const open = pop && !pop.classList.contains("hidden");
      const len = trState.userSuggestItems.length;
      if (open && len > 0) {
        if (e.key === "ArrowDown") {
          e.preventDefault();
          trState.userSuggestIndex = (trState.userSuggestIndex + 1) % len;
          highlightGrantUserSuggestion();
          return;
        }
        if (e.key === "ArrowUp") {
          e.preventDefault();
          trState.userSuggestIndex = (trState.userSuggestIndex - 1 + len) % len;
          highlightGrantUserSuggestion();
          return;
        }
        if (e.key === "Enter" && trState.userSuggestIndex >= 0) {
          e.preventDefault();
          selectGrantUserSuggestion(trState.userSuggestItems[trState.userSuggestIndex]);
          return;
        }
      }
      if (e.key === "Enter") {
        e.preventDefault();
        $("btn-ss-grant-add")?.click();
      }
    });

    document.addEventListener("mousedown", (ev) => {
      const wrap = $("ss-grant-user-wrap");
      if (wrap && !wrap.contains(ev.target)) {
        hideGrantUserSuggestions();
      }
    });

    $("chk-ss-grant-public")?.addEventListener("change", async (e) => {
      const ss = trState.activeGrantSampleSet;
      if (!ss) return;
      try {
        const res = await apiJson(
          `/api/v1/model/sample-sets/${encodeURIComponent(ss.sample_set_id)}`,
          {
            method: "PATCH",
            body: { is_public: e.target.checked },
          }
        );
        trState.activeGrantSampleSet = res.sample_set;
        showToast(e.target.checked ? "已设为公开共享样本集" : "已设为私有需授权样本集");
        refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        e.target.checked = !e.target.checked;
        showToast(err.message);
      }
    });

    $("btn-ss-grant-add")?.addEventListener("click", async () => {
      const ss = trState.activeGrantSampleSet;
      if (!ss) return;
      const gType = $("sel-ss-grant-type").value;
      const gRef =
        gType === "USER"
          ? $("inp-ss-grant-user").value.trim()
          : $("sel-ss-grant-project").value.trim();
      if (!gRef) {
        showToast(gType === "USER" ? "请输入要授权的用户名" : "请先创建一个同任务类型的训练项目");
        return;
      }
      try {
        await apiJson(`/api/v1/model/sample-sets/${encodeURIComponent(ss.sample_set_id)}/grants`, {
          method: "POST",
          body: {
            grant_type: gType,
            grantee_username: gType === "USER" ? gRef : undefined,
            grantee_project_id: gType === "TRAINING_PROJECT" ? gRef : undefined,
            can_download: Boolean($("chk-ss-grant-download")?.checked),
          },
        });
        if ($("inp-ss-grant-user")) $("inp-ss-grant-user").value = "";
        hideGrantUserSuggestions();
        showToast("已添加样本集引用授权");
        await reloadSampleSetGrantsList(ss.sample_set_id);
        refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        showToast(err.message);
      }
    });

    $("btn-ss-generate-confirm")?.addEventListener("click", generateSampleSetFromActiveSampleProject);
    $("btn-ds-ai-infer-open")?.addEventListener("click", () => openDatasetAiInferModal(null));
    $("sel-ds-ai-infer-model")?.addEventListener("change", syncDatasetInferT2Visibility);
    $("inp-ds-ai-infer-thresh")?.addEventListener("input", (e) => {
      const valEl = $("ds-ai-infer-thresh-val");
      if (valEl) valEl.textContent = Number(e.target.value || 0.45).toFixed(2);
    });
    $("sel-ds-ai-infer-gsd-mode")?.addEventListener("change", updateDatasetAiInferEstimate);
    $("sel-ds-ai-infer-patch-size")?.addEventListener("change", updateDatasetAiInferEstimate);
    $("sel-ds-ai-infer-overlap")?.addEventListener("change", updateDatasetAiInferEstimate);
    document.querySelectorAll("#ds-ai-infer-aoi-seg [data-infer-aoi]").forEach((btn) => {
      btn.addEventListener("click", () => setDatasetAiInferAoiMode(btn.dataset.inferAoi));
    });
    $("btn-ds-ai-infer-draw-aoi")?.addEventListener("click", () => {
      if (typeof startDatasetAiInferDrawAoi === "function") {
        startDatasetAiInferDrawAoi();
      }
    });

    $("form-ds-ai-infer")?.addEventListener("submit", async (e) => {
      e.preventDefault();
      if (!requireLogin()) return;
      const dsCode =
        (trState.inferTargetProjectId && $("sel-ds-ai-infer-t1")?.value) ||
        trState.inferSelectedDatasetCode ||
        state.activeMosaicDatasetCode;
      if (!dsCode) return;
      const errEl = $("ds-ai-infer-err");
      errEl?.classList.add("hidden");
      const effBbox = resolveInferEffectiveBbox();
      if (!effBbox) {
        if (errEl) {
          errEl.textContent = "当前解译范围无效或与数据集无交集，请重新调整视野或框选 AOI";
          errEl.classList.remove("hidden");
        }
        return;
      }
      const btn = $("btn-ds-ai-infer-submit");
      const origTxt = btn?.textContent || "提交原生分辨率解译";
      if (btn) {
        btn.disabled = true;
        btn.textContent = "正在提交异步解译任务…";
      }
      try {
        const sel = $("sel-ds-ai-infer-model");
        const model = trState.inferModels.find((m) => m.model_id === sel?.value) || null;
        const supportsT2 = isBitemporalCapableModel(model);
        const t2Code = supportsT2 ? String($("sel-ds-ai-infer-t2")?.value || "").trim() : "";
        const res = await apiJson(
          `/api/v1/model/datasets/${encodeURIComponent(dsCode)}/ai-infer`,
          {
            method: "POST",
            body: {
              model_id: sel.value,
              project_id: trState.inferTargetProjectId || undefined,
              compare_dataset_code: t2Code || undefined,
              aoi_mode: trState.inferAoiMode,
              aoi_bbox: effBbox,
              gsd_mode: $("sel-ds-ai-infer-gsd-mode")?.value || "model_gsd",
              patch_size: Number($("sel-ds-ai-infer-patch-size")?.value) || undefined,
              overlap_px: Number($("sel-ds-ai-infer-overlap")?.value ?? 64),
              threshold: Number($("inp-ds-ai-infer-thresh").value) || 0.45,
              merge_seam_polygons: true,
              title: $("inp-ds-ai-infer-title").value.trim() || undefined,
            },
          }
        );
        closeModal("modal-ds-ai-infer");
        if (trState.inferTargetProjectId && typeof window.__onInferenceProjectJobSubmitted === "function") {
          window.__onInferenceProjectJobSubmitted(trState.inferTargetProjectId, res.job || null, dsCode);
        } else if (typeof switchDatasetInspectorTab === "function") {
          switchDatasetInspectorTab("inferences");
        }
        if (res.job) {
          handleDatasetInferRealtimeEvent({
            job_id: res.job.job_id,
            dataset_code: dsCode,
            model_name: res.job.model_name,
            status: res.job.status,
            progress_pct: res.job.progress_pct || 0,
            processed_tiles: res.job.processed_tiles || 0,
            total_tiles: res.job.params?.estimated_tiles || res.job.total_tiles || 0,
            detected_count: 0,
          });
        }
        showToast("已提交原生分辨率 AI 解译任务，算力节点正在后台执行并实时回传进度");
      } catch (err) {
        if (errEl) {
          errEl.textContent = err.message;
          errEl.classList.remove("hidden");
        }
      } finally {
        if (btn) {
          btn.disabled = false;
          btn.textContent = origTxt;
        }
      }
    });
  }

  bindTrainingEvents();

  return {
    onAuthChanged(isAuthenticated, username, isAdmin) {
      $("tr-admin-scope-bar")?.classList.toggle("hidden", !(isAuthenticated && isAdmin));
      if (!isAuthenticated) {
        $("tr-top-subtabs")?.classList.add("hidden");
        resetTrainingWorkspaceState();
        return;
      }
      if (trState.loadedForUser !== username) {
        resetTrainingWorkspaceState();
        trState.loadedForUser = username;
        $("tr-admin-scope-bar")?.classList.toggle("hidden", !isAdmin);
        refreshTrainingWorkspace({ silent: true });
      }
    },
    onTabSwitched(tabName) {
      const isTraining = tabName === "training" && state.authenticated;
      $("app-shell")?.classList.toggle("mode-training", isTraining);
      $("tr-top-subtabs")?.classList.toggle("hidden", !isTraining);
      $("training-main-stage")?.classList.toggle("hidden", !isTraining);
      syncTrainingSidebarCollapseState();
      if (isTraining && trState.sideSubtab === "projects") {
        requestAnimationFrame(() => redrawActiveProjectCharts());
      }
      syncTrainingPolling(isTraining);
    },
    onOpenSampleSetExportModal(proj, fallbackCode) {
      const baseName = proj ? proj.name || proj.code : fallbackCode || "dataset";
      const baseCode = proj ? proj.code : fallbackCode || "sample";
      if ($("inp-ss-create-name")) $("inp-ss-create-name").value = `${baseName} 样本集`;
      if ($("inp-ss-create-code")) $("inp-ss-create-code").value = `${baseCode}-ss`;
      if ($("chk-ss-is-public")) $("chk-ss-is-public").checked = Boolean(proj?.is_public);
      const task = proj?.task_type || "segmentation";
      $("wrap-ss-channel-mode")?.classList.toggle("hidden", task === "detection");
      if (task === "detection" && $("sel-ss-channel-mode")) {
        $("sel-ss-channel-mode").value = "rgb_8bit";
      }
      if ($("btn-ss-generate-confirm")) {
        $("btn-ss-generate-confirm").disabled = !proj;
        $("btn-ss-generate-confirm").title = proj
          ? "将样本工程切分落盘至服务器 AI 共享目录，生成可授权引用的标准化样本集"
          : "仅多任务样本工程支持生成持久化样本集（当前单数据集可点击左侧下载临时 ZIP）";
      }
    },
    refreshPublishedModelsInSampleExtractSelect,
    refreshTrainingWorkspace,
    refreshDatasetAiInferJobs,
    openDatasetAiInferModal,
    onDatasetAiInferAoiDrawn(bbox) {
      trState.inferCustomBbox = bbox;
      setDatasetAiInferAoiMode("custom_bbox");
      openModal("modal-ds-ai-infer");
    },
    onRealtimeEvent: handleRealtimeEvent,
    onRealtimeWsStateChanged(isConnected, isReconnect) {
      trState.wsConnected = Boolean(isConnected);
      if (isConnected && isReconnect && state.authenticated) {
        scheduleCoalescedRefresh(100);
      }
    },
  };
}
