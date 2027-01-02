// =============================================================================
// ImageBot 独立一级模块：「算力资源」任务队列、GPU 算力资源中心与节点拓扑流
// (js/modules/compute.js)
// =============================================================================

import { $, escapeHtml } from "../core/utils.js";

function formatRelativeAge(isoStr) {
  if (!isoStr) return "--";
  const ts = Date.parse(isoStr);
  if (!Number.isFinite(ts)) return "--";
  const diffSec = Math.max(0, Math.round((Date.now() - ts) / 1000));
  if (diffSec < 60) return `${diffSec} 秒前`;
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)} 分钟前`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)} 小时前`;
  return `${Math.floor(diffSec / 86400)} 天前`;
}

function formatShortDateTime(isoStr) {
  if (!isoStr) return "--";
  const d = new Date(isoStr);
  if (!Number.isFinite(d.getTime())) return "--";
  const pad = (n) => String(n).padStart(2, "0");
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function formatDurationEstimate(sec) {
  const s = Math.max(15, Math.round(Number(sec) || 0));
  if (s < 90) return `约 ${s} 秒`;
  const mins = Math.round(s / 60);
  if (mins < 60) return `约 ${mins} 分钟`;
  const hrs = s / 3600;
  if (hrs < 10) return `约 ${hrs.toFixed(1)} 小时`;
  return `约 ${Math.round(hrs)} 小时`;
}

function estimateTrainingRunSeconds(r) {
  if (Number.isFinite(Number(r?.eta_seconds)) && Number(r.eta_seconds) > 0) {
    return Number(r.eta_seconds);
  }
  const hp = r?.hyperparams && typeof r.hyperparams === "object" ? r.hyperparams : {};
  const epochs = Math.max(1, Number(r?.total_epochs || hp.epochs || 40));
  const patch = Number(hp.patch_size || hp.imgsz || 512);
  const arch = String(r?.arch_id || "").toLowerCase();
  // 按常见单卡 GPU（8~24GB）经验速度估算每 Epoch 耗时
  let secPerEpoch = 18;
  if (arch.includes("swin") || arch.includes("convnext") || arch.includes("dual")) {
    secPerEpoch = 28;
  } else if (arch.includes("yolo")) {
    secPerEpoch = 14;
  }
  if (patch >= 1024) secPerEpoch *= 1.8;
  else if (patch >= 768) secPerEpoch *= 1.35;
  return epochs * secPerEpoch + 25;
}

function estimateInferenceJobSeconds(j) {
  const tiles = Number(j?.total_tiles || 0);
  if (tiles > 0) {
    return tiles * 0.55 + 20;
  }
  const params = j?.params && typeof j.params === "object" ? j.params : {};
  const areaKm2 = Number(params.aoi_area_km2 || params.area_km2 || 0);
  if (areaKm2 > 0) {
    // 粗估约 35 km²/分钟（含切图、推理与矢量入库）
    return Math.max(30, (areaKm2 / 35) * 60 + 20);
  }
  return 120;
}

function vramLevelClass(pct) {
  if (pct >= 90) return "is-crit";
  if (pct >= 75) return "is-warn";
  return "";
}

const GPU_CARD_SVG = `<svg viewBox="0 0 28 28" width="26" height="26" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <rect x="2.5" y="6" width="23" height="14" rx="1.2" />
  <circle cx="9.5" cy="13" r="3.4" />
  <path d="M9.5 9.6v6.8M6.1 13h6.8" stroke-width="1.15" />
  <circle cx="19" cy="13" r="3.4" />
  <path d="M19 9.6v6.8M15.6 13h6.8" stroke-width="1.15" />
  <path d="M6.5 20v3M10.5 20v3M14.5 20v3M18.5 20v3" />
  <path d="M2.5 9.5H1M2.5 16.5H1" />
</svg>`;

const CPU_CHIP_SVG = `<svg viewBox="0 0 28 28" width="26" height="26" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <rect x="6" y="6" width="16" height="16" rx="1.2" />
  <rect x="10.5" y="10.5" width="7" height="7" />
  <path d="M10 2.5V6M14 2.5V6M18 2.5V6M10 22v3.5M14 22v3.5M18 22v3.5M2.5 10H6M2.5 14H6M2.5 18H6M22 10h3.5M22 14h3.5M22 18h3.5" />
</svg>`;

export function initComputeModule(ctx) {
  const { state, showToast, switchTab } = ctx;

  const cmState = {
    initialized: false,
    active: false,
    workers: [],
    architectures: [],
    activeJobs: [],
    activeTrainingRuns: [],
    canManagePriority: false,
    sharedAiDir: "",
    pluginDir: "",
    guideTab: "cli", // "cli" | "docker" | "plugin"
    pollTimer: null,
  };

  async function apiJson(url, opts = {}) {
    const resp = await fetch(url, { credentials: "same-origin", ...opts });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      throw new Error(data.error || data.message || `HTTP ${resp.status}`);
    }
    return data;
  }

  async function toggleWorkerPaused(workerId, nextPaused) {
    try {
      await apiJson(
        `/api/v1/training/workers/${encodeURIComponent(workerId)}/paused`,
        {
          method: "PATCH",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ paused: Boolean(nextPaused) }),
        }
      );
      showToast(
        nextPaused
          ? `已暂停节点 ${workerId} 接受新任务（当前运行中任务不受影响）`
          : `已恢复节点 ${workerId} 接受新任务`
      );
      await refreshComputeWorkspace({ silent: true });
    } catch (err) {
      showToast(`切换节点调度状态失败: ${err.message}`);
    }
  }

  async function adjustTaskPriority(kind, id, action) {
    try {
      const res = await apiJson(
        `/api/v1/compute/queue/${encodeURIComponent(kind)}/${encodeURIComponent(id)}/priority`,
        {
          method: "PATCH",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ action }),
        }
      );
      const p = Number(res.priority || 0);
      const label = action === "top" ? "已置顶" : action === "up" ? "已提高优先级" : "已降低优先级";
      showToast(`${label}（当前优先级 ${p >= 0 ? `+${p}` : p}）`);
      await refreshComputeWorkspace({ silent: true });
    } catch (err) {
      showToast(`调整任务优先级失败: ${err.message}`);
    }
  }

  function updateNavBadge() {
    const badge = $("nav-online-workers-badge");
    if (!badge) return;
    const onlineCnt = cmState.workers.filter((w) => w.is_online).length;
    if (onlineCnt > 0) {
      badge.textContent = String(onlineCnt);
      badge.classList.remove("hidden");
    } else {
      badge.classList.add("hidden");
    }
  }

  function buildUnifiedQueueItems() {
    const items = [];
    const seenRunIds = new Set();
    for (const j of cmState.activeJobs) {
      const estSec = estimateInferenceJobSeconds(j);
      items.push({
        id: j.job_id,
        kind: "inference",
        kindLabel: "AI 解译",
        status: j.status,
        priority: Number(j.priority || 0),
        title: j.model_name || "AI 解译任务",
        sub: j.dataset_code || "",
        workerId: j.worker_id || "",
        createdBy: j.created_by || "",
        estimatedDuration: formatDurationEstimate(estSec),
        progressPct: Math.max(0, Math.min(100, Math.round(Number(j.progress_pct || 0)))),
        detail:
          j.status === "RUNNING"
            ? `${j.processed_tiles || 0}/${j.total_tiles || "?"} 切片`
            : "排队等待算力认领",
        createdAt: j.created_at || "",
      });
    }
    for (const r of cmState.activeTrainingRuns) {
      seenRunIds.add(String(r.run_id));
      const estSec = estimateTrainingRunSeconds(r);
      items.push({
        id: r.run_id,
        kind: "training",
        kindLabel: "模型训练",
        status: r.status,
        priority: Number(r.priority || 0),
        title: r.run_name || r.training_project_name || `训练 #${r.run_number || ""}`,
        sub: r.arch_id || r.training_project_code || "",
        workerId: r.worker_id || "",
        createdBy: r.created_by || "",
        estimatedDuration: formatDurationEstimate(estSec),
        progressPct:
          r.status === "RUNNING"
            ? Math.max(0, Math.min(100, Math.round(Number(r.progress_pct || 0))))
            : null,
        detail: r.status === "RUNNING" ? `Epoch ${r.current_epoch || 0}/${r.total_epochs || "?"}` : "排队等待算力认领",
        createdAt: r.created_at || "",
      });
    }
    for (const w of cmState.workers) {
      if (w.is_online && w.active_run_id && !seenRunIds.has(String(w.active_run_id))) {
        items.push({
          id: w.active_run_id,
          kind: "training",
          kindLabel: "模型训练",
          status: "RUNNING",
          priority: 0,
          title: `训练运行 ${w.active_run_id}`,
          sub: w.gpu_name || w.device_kind || "GPU",
          workerId: w.worker_id,
          createdBy: "",
          estimatedDuration: "",
          progressPct: null,
          detail: "GPU 训练执行中",
          createdAt: w.last_heartbeat_at || "",
        });
      }
    }
    // 运行中优先，其次按排队调度优先级（priority DESC, createdAt ASC）
    const rank = { RUNNING: 0, STOPPING: 1, QUEUED: 2 };
    items.sort((a, b) => {
      const dr = (rank[a.status] ?? 9) - (rank[b.status] ?? 9);
      if (dr !== 0) return dr;
      if (a.status === "QUEUED" && b.status === "QUEUED") {
        const dp = (b.priority || 0) - (a.priority || 0);
        if (dp !== 0) return dp;
        return String(a.createdAt || "").localeCompare(String(b.createdAt || ""));
      }
      return String(b.createdAt || "").localeCompare(String(a.createdAt || ""));
    });
    return items;
  }

  async function refreshComputeWorkspace({ silent = true } = {}) {
    try {
      const [workersRes, archRes, queueRes] = await Promise.all([
        apiJson("/api/v1/training/workers").catch(() => ({ workers: [] })),
        apiJson("/api/v1/training/architectures").catch(() => ({ architectures: [] })),
        state.authenticated
          ? apiJson("/api/v1/compute/queue").catch(() => ({
              can_manage_priority: false,
              inference_jobs: [],
              training_runs: [],
            }))
          : Promise.resolve({
              can_manage_priority: false,
              inference_jobs: [],
              training_runs: [],
            }),
      ]);
      cmState.workers = Array.isArray(workersRes.workers) ? workersRes.workers : [];
      cmState.architectures = Array.isArray(archRes.architectures) ? archRes.architectures : [];
      cmState.sharedAiDir = archRes.shared_ai_dir || cmState.sharedAiDir || "";
      cmState.pluginDir = archRes.plugin_dir || cmState.pluginDir || "";
      cmState.canManagePriority = Boolean(
        queueRes.can_manage_priority || (state.authenticated && state.role === "admin")
      );
      const infJobs = Array.isArray(queueRes.inference_jobs) ? queueRes.inference_jobs : [];
      cmState.activeJobs = infJobs.filter(
        (j) => j.status === "RUNNING" || j.status === "QUEUED" || j.status === "STOPPING"
      );
      const trRuns = Array.isArray(queueRes.training_runs) ? queueRes.training_runs : [];
      cmState.activeTrainingRuns = trRuns.filter(
        (r) => r.status === "RUNNING" || r.status === "QUEUED" || r.status === "STOPPING"
      );

      updateNavBadge();
      if (cmState.active) {
        renderTaskQueueSidebar();
        renderComputeStage();
      }
      if (!silent) {
        const onCnt = cmState.workers.filter((w) => w.is_online).length;
        showToast(`算力节点探测完成：${onCnt} 在线 / ${cmState.workers.length} 已注册`);
      }
    } catch (err) {
      if (!silent) showToast(`探测算力节点失败: ${err.message}`);
    }
  }

  function renderTaskQueueSidebar() {
    const listEl = $("compute-queue-list");
    if (!listEl) return;

    const q = ($("inp-compute-queue-search")?.value || "").trim().toLowerCase();
    const sf = $("sel-compute-queue-status")?.value || "";
    const allItems = buildUnifiedQueueItems();
    const runCnt = allItems.filter((it) => it.status === "RUNNING" || it.status === "STOPPING").length;
    const queuedCnt = allItems.filter((it) => it.status === "QUEUED").length;
    const filtered = allItems.filter((it) => {
      if (sf && it.status !== sf) return false;
      if (
        q &&
        !`${it.title} ${it.sub} ${it.workerId} ${it.kindLabel}`.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
    const sumEl = $("compute-queue-summary");
    if (sumEl) {
      const filterSuffix =
        filtered.length !== allItems.length ? ` · 当前显示 ${filtered.length}` : "";
      sumEl.textContent = `队列长度 ${allItems.length} · 运行 ${runCnt} · 等待 ${queuedCnt}${filterSuffix}`;
    }

    if (allItems.length === 0) {
      listEl.innerHTML = `
        <div class="cm-queue-empty">
          <div class="cm-queue-empty-title">当前无等待或运行中的任务</div>
          <div class="cm-queue-empty-desc">所有 GPU 算力节点均处于空闲待命状态，提交模型训练或 AI 解译任务后将实时进入此队列。</div>
          <div class="cm-queue-empty-actions">
            <button type="button" class="btn btn-xs" data-cm-jump="inference">前往 AI 解译</button>
            <button type="button" class="btn btn-xs" data-cm-jump="training">前往模型训练</button>
          </div>
        </div>
      `;
      listEl.querySelectorAll("[data-cm-jump]").forEach((btn) => {
        btn.addEventListener("click", () => switchTab(btn.dataset.cmJump));
      });
      return;
    }

    if (filtered.length === 0) {
      listEl.innerHTML = `<div class="empty-hint" style="padding:18px 14px">没有符合筛选条件的排队或运行任务。</div>`;
      return;
    }

    listEl.innerHTML = filtered
      .map((it) => {
        const isRun = it.status === "RUNNING";
        const isQueued = it.status === "QUEUED";
        const prio = Number(it.priority || 0);
        const stBadge = isRun
          ? `<span class="tr-badge is-running">${
              it.progressPct != null ? `运行中 ${it.progressPct}%` : "运行中"
            }</span>`
          : `<span class="tr-badge is-warn">等待中</span>`;
        const prioBadge =
          isQueued && prio !== 0
            ? `<span class="cm-prio-badge ${prio > 0 ? "is-high" : "is-low"}" title="调度优先级（数值越大越优先认领）">P${
                prio > 0 ? `+${prio}` : prio
              }</span>`
            : "";
        const progHtml =
          isRun && it.progressPct != null
            ? `<div class="compute-mini-vram">
                 <div class="tr-vram-bar"><div class="tr-vram-fill" style="width:${it.progressPct}%"></div></div>
                 <span class="mono-text" style="font-size:10.5px;color:var(--text-2)">${it.progressPct}%</span>
               </div>`
            : "";
        const prioCtrlHtml =
          isQueued && cmState.canManagePriority
            ? `<div class="cm-prio-ctrl" data-cm-prio-wrap="1">
                 <span class="cm-prio-label mono-text">优先级 ${prio > 0 ? `+${prio}` : prio}</span>
                 <div class="cm-prio-btns">
                   <button type="button" class="cm-prio-btn" data-cm-prio-kind="${escapeHtml(
                     it.kind
                   )}" data-cm-prio-id="${escapeHtml(it.id)}" data-cm-prio-act="top" title="置顶最优先调度">置顶</button>
                   <button type="button" class="cm-prio-btn" data-cm-prio-kind="${escapeHtml(
                     it.kind
                   )}" data-cm-prio-id="${escapeHtml(it.id)}" data-cm-prio-act="up" title="提高优先级 (+10)">↑</button>
                   <button type="button" class="cm-prio-btn" data-cm-prio-kind="${escapeHtml(
                     it.kind
                   )}" data-cm-prio-id="${escapeHtml(it.id)}" data-cm-prio-act="down" title="降低优先级 (-10)">↓</button>
                 </div>
               </div>`
            : "";
        const ownerMetaParts = [];
        if (it.createdBy) ownerMetaParts.push(`<span>${escapeHtml(it.createdBy)}</span>`);
        if (it.createdAt) {
          ownerMetaParts.push(
            `<span class="mono-text" title="创建于 ${escapeHtml(it.createdAt)}">${escapeHtml(
              formatShortDateTime(it.createdAt)
            )}</span>`
          );
        }
        if (it.estimatedDuration) {
          ownerMetaParts.push(
            `<span title="按任务规模与单卡 GPU 经验速度粗略估算">预计 ${escapeHtml(
              it.estimatedDuration
            )}</span>`
          );
        }
        const ownerMetaHtml =
          ownerMetaParts.length > 0
            ? `<div class="cm-queue-owner-meta">${ownerMetaParts.join("<span>·</span>")}</div>`
            : "";
        return `
          <div class="tr-side-item cm-queue-item">
            <div class="tr-side-item-head">
              ${stBadge}
              ${prioBadge}
              <span class="tr-side-item-title" title="${escapeHtml(it.title)}">${escapeHtml(
                it.title
              )}</span>
            </div>
            <div class="tr-side-item-meta">
              <span>${escapeHtml(it.kindLabel)}</span>
              ${it.sub ? `<span>·</span><span class="mono-text">${escapeHtml(it.sub)}</span>` : ""}
              <span>·</span>
              <span class="mono-text">${escapeHtml(it.workerId || "等待认领")}</span>
            </div>
            ${ownerMetaHtml}
            ${progHtml}
            ${prioCtrlHtml}
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll("[data-cm-prio-act]").forEach((btn) => {
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        adjustTaskPriority(btn.dataset.cmPrioKind, btn.dataset.cmPrioId, btn.dataset.cmPrioAct);
      });
    });
  }

  function renderWorkerTopologyRow(w) {
    const runningInf = cmState.activeJobs.find(
      (j) => j.worker_id === w.worker_id && (j.status === "RUNNING" || j.status === "STOPPING")
    );
    const hasTrain = Boolean(w.is_online && w.active_run_id);
    const isBusy = Boolean(w.is_online && (runningInf || hasTrain));
    const isCpu = String(w.device_kind || "").toLowerCase() === "cpu";
    const totalMb = Number(w.vram_total_mb) || 0;
    const freeMb = w.vram_free_mb != null ? Number(w.vram_free_mb) : totalMb;
    const usedMb = Math.max(0, totalMb - freeMb);
    const usedPct = totalMb > 0 ? Math.min(100, (usedMb / totalMb) * 100) : 0;

    const caps =
      Array.isArray(w.capabilities) && w.capabilities.length > 0
        ? w.capabilities
        : ["train", "infer"];
    const archs = Array.isArray(w.supported_archs) ? w.supported_archs : [];
    const shownArchs = archs.slice(0, 6);
    const extraArchCnt = Math.max(0, archs.length - shownArchs.length);

    const isPaused = Boolean(w.paused);
    const statusCls = !w.is_online
      ? "is-offline"
      : isBusy
      ? "is-busy"
      : isPaused
      ? "is-paused"
      : "is-idle";
    const statusLabel = !w.is_online
      ? "已离线"
      : isBusy
      ? isPaused
        ? "执行中 · 暂停接新单"
        : "执行任务中"
      : isPaused
      ? "已暂停接单"
      : "在线空闲";

    // 右侧任务区块
    let taskBlockHtml = "";
    if (!w.is_online) {
      taskBlockHtml = `
        <div class="cm-task-card is-offline">
          <div class="cm-task-head">
            <span class="tr-badge">节点离线</span>
            <span class="muted-text mono-text" style="font-size:11px">${escapeHtml(
              formatRelativeAge(w.last_heartbeat_at)
            )}</span>
          </div>
          <div class="cm-task-idle-text">暂不可调度任务，请检查算力容器心跳</div>
        </div>
      `;
    } else if (runningInf) {
      const pct = Math.max(0, Math.min(100, Math.round(Number(runningInf.progress_pct || 0))));
      taskBlockHtml = `
        <div class="cm-task-card is-busy" data-cm-jump="inference" title="点击前往 AI 解译查看实时进度">
          <div class="cm-task-head">
            <span class="tr-badge is-running">AI 解译 · ${pct}%</span>
            <span class="muted-text mono-text" style="font-size:11px">${runningInf.processed_tiles || 0}/${
              runningInf.total_tiles || "?"
            } 切片</span>
          </div>
          <div class="cm-task-title" title="${escapeHtml(runningInf.model_name || "")}">${escapeHtml(
            runningInf.model_name || "AI 解译任务"
          )}</div>
          <div class="cm-task-sub mono-text">${escapeHtml(runningInf.dataset_code || "")}</div>
          <div class="tr-vram-bar" style="margin-top:4px"><div class="tr-vram-fill" style="width:${pct}%"></div></div>
        </div>
      `;
    } else if (hasTrain) {
      taskBlockHtml = `
        <div class="cm-task-card is-busy" data-cm-jump="training" title="点击前往模型训练查看详情">
          <div class="cm-task-head">
            <span class="tr-badge is-running">模型训练中</span>
            <span class="muted-text mono-text" style="font-size:11px">GPU 占用</span>
          </div>
          <div class="cm-task-title mono-text" title="${escapeHtml(w.active_run_id)}">${escapeHtml(
            w.active_run_id
          )}</div>
          <div class="cm-task-sub">正在执行深度学习训练迭代</div>
        </div>
      `;
    } else if (isPaused) {
      taskBlockHtml = `
        <div class="cm-task-card is-paused">
          <div class="cm-task-head">
            <span class="tr-badge is-warn">已暂停接受任务</span>
          </div>
          <div class="cm-task-idle-text">管理员已暂停该节点认领新任务，点击左侧「恢复接单」即可重新参与调度</div>
        </div>
      `;
    } else {
      taskBlockHtml = `
        <div class="cm-task-card is-idle">
          <div class="cm-task-head">
            <span class="tr-badge is-ok">等待接受任务</span>
          </div>
          <div class="cm-task-idle-text">算力就绪，可即时认领队列中的模型训练或 AI 解译任务</div>
        </div>
      `;
    }

    const pauseBtnHtml =
      w.is_online && cmState.canManagePriority
        ? `<div class="cm-node-actions">
             <button type="button" class="cm-node-toggle-btn${
               isPaused ? " is-resume" : ""
             }" data-cm-worker-pause="${escapeHtml(w.worker_id)}" data-cm-next-paused="${
               isPaused ? "0" : "1"
             }">${isPaused ? "恢复接单" : "暂停接单"}</button>
           </div>`
        : "";

    return `
      <div class="cm-topo-row ${statusCls}">
        <!-- 01 · GPU 节点图标与身份 -->
        <div class="cm-node-card">
          <div class="cm-node-icon ${statusCls}">${isCpu ? CPU_CHIP_SVG : GPU_CARD_SVG}</div>
          <div class="cm-node-meta">
            <div class="cm-node-id-line">
              <span class="cm-status-dot ${statusCls}"></span>
              <strong class="mono-text" title="${escapeHtml(w.worker_id)}">${escapeHtml(
                w.worker_id
              )}</strong>
            </div>
            <div class="cm-node-sub mono-text">${escapeHtml(w.hostname || "--")} · v${escapeHtml(
              w.version || "0.2"
            )}</div>
            <div class="cm-node-sub">${escapeHtml(statusLabel)} · ${escapeHtml(
              formatRelativeAge(w.last_heartbeat_at)
            )}</div>
            ${pauseBtnHtml}
          </div>
        </div>

        <div class="cm-flow-wire ${w.is_online && !isPaused ? "is-ready" : ""}${isBusy ? " is-active" : ""}" aria-hidden="true">
          <i class="cm-wire-pin"></i><span class="cm-wire-line"></span><i class="cm-wire-pin"></i>
        </div>

        <!-- 02 · GPU 性能与能力 -->
        <div class="cm-perf-card">
          <div class="cm-perf-head">
            <strong class="cm-perf-gpu" title="${escapeHtml(w.gpu_name || "")}">${escapeHtml(
              w.gpu_name || w.device_kind || "CUDA / CPU Worker"
            )}</strong>
            <div class="cm-cap-chips">
              ${caps
                .map((c) => `<span class="ds-badge-mini">${escapeHtml(String(c))}</span>`)
                .join("")}
            </div>
          </div>
          ${
            totalMb > 0
              ? `<div class="cm-perf-vram">
                   <div class="cm-perf-vram-row mono-text">
                     <span>显存 ${(usedMb / 1024).toFixed(1)} / ${(totalMb / 1024).toFixed(1)} GB</span>
                     <span>${usedPct.toFixed(0)}% · 空闲 ${(freeMb / 1024).toFixed(1)} GB</span>
                   </div>
                   <div class="tr-vram-bar"><div class="tr-vram-fill ${vramLevelClass(
                     usedPct
                   )}" style="width:${usedPct.toFixed(1)}%"></div></div>
                 </div>`
              : `<div class="muted-text" style="font-size:11.5px">未上报独立显存容量</div>`
          }
          <div class="cm-perf-archs">
            ${
              shownArchs.length > 0
                ? `${shownArchs
                    .map((a) => `<code class="tr-hp-chip" translate="no">${escapeHtml(a)}</code>`)
                    .join("")}${
                    extraArchCnt > 0
                      ? `<span class="muted-text mono-text" style="font-size:10.5px">+${extraArchCnt}</span>`
                      : ""
                  }`
                : `<span class="muted-text" style="font-size:11px">支持平台全部内置遥感训练与推理架构</span>`
            }
          </div>
        </div>

        <div class="cm-flow-wire ${w.is_online && !isPaused ? "is-ready" : ""}${isBusy ? " is-active" : ""}" aria-hidden="true">
          <i class="cm-wire-pin"></i><span class="cm-wire-line"></span><i class="cm-wire-pin"></i>
        </div>

        <!-- 03 · 正在执行的任务 / 等待接受任务 -->
        ${taskBlockHtml}
      </div>
    `;
  }

  function renderComputeStage() {
    const ws = $("compute-workspace");
    if (!ws || !cmState.active) return;

    const online = cmState.workers.filter((w) => w.is_online);
    const pausedOnline = online.filter((w) => w.paused);
    const busyTrain = online.filter((w) => w.active_run_id);
    const runningInf = cmState.activeJobs.filter((j) => j.status === "RUNNING");
    const queuedInf = cmState.activeJobs.filter((j) => j.status === "QUEUED");

    const totalVramMb = online.reduce((acc, w) => acc + (Number(w.vram_total_mb) || 0), 0);
    const freeVramMb = online.reduce(
      (acc, w) => acc + (w.vram_free_mb != null ? Number(w.vram_free_mb) : Number(w.vram_total_mb) || 0),
      0
    );
    const usedVramMb = Math.max(0, totalVramMb - freeVramMb);
    const clusterVramPct = totalVramMb > 0 ? Math.min(100, (usedVramMb / totalVramMb) * 100) : 0;

    const sharedDir = cmState.sharedAiDir || "<CATALOG_SHARED_AI_DIR>";
    const pluginDir = cmState.pluginDir || `${sharedDir}/model-plugins`;
    const pluginArchCnt = cmState.architectures.filter(
      (a) => a.source_kind === "PLUGIN" || a.source_kind === "WORKER"
    ).length;
    const builtinArchCnt = Math.max(0, cmState.architectures.length - pluginArchCnt);

    // 在线节点排前，离线节点排后
    const sortedWorkers = [...cmState.workers].sort((a, b) => Number(Boolean(b.is_online)) - Number(Boolean(a.is_online)));

    ws.innerHTML = `
      <div class="tr-model-body cm-stage-body">
        <!-- 1. GPU 算力资源中心制图板卡片（参考解译流水线，含 4 个 KPI Blocks） -->
        <div class="anatomy-plate-panel cm-center-plate">
          <div class="anat-plate-bar anat-plate-top">
            <div class="anat-corner anat-corner-fig">
              <h3 class="anat-fig-name">GPU 算力资源中心</h3>
              <span class="tr-badge ${online.length > 0 ? "is-ok" : "is-warn"}">${
                online.length > 0 ? `集群在线 (${online.length})` : "等待节点接入"
              }</span>
            </div>
            <div class="anat-corner anat-corner-ctrl">
              <code class="anat-watch-code">ib-modules · 训练 / 解译统一调度</code>
              <div class="anat-btn-group">
                <button type="button" id="btn-compute-stage-refresh" class="anat-btn">刷新状态</button>
              </div>
            </div>
          </div>

          <div class="cm-anat-ruler is-4col" aria-hidden="true">
            <div class="cm-anat-station"><span>01 · 在线节点 / 已注册</span><i></i></div>
            <div class="cm-anat-station"><span>02 · 集群显存占用</span><i></i></div>
            <div class="cm-anat-station"><span>03 · 实时任务负载</span><i></i></div>
            <div class="cm-anat-station"><span>04 · 模型架构生态</span><i></i></div>
          </div>

          <div class="cm-kpi-grid">
            <div class="cm-kpi-block">
              <strong class="cm-kpi-val is-ok">${online.length} / ${cmState.workers.length}</strong>
              <small>${online.length > 0 ? "心跳正常 (≤ 45s)" : "等待算力容器接入"}</small>
            </div>
            <div class="cm-kpi-block">
              <strong class="cm-kpi-val mono-text">${
                totalVramMb > 0
                  ? `${(usedVramMb / 1024).toFixed(1)} / ${(totalVramMb / 1024).toFixed(1)} GB`
                  : "--"
              }</strong>
              <small>${
                totalVramMb > 0
                  ? `利用率 ${clusterVramPct.toFixed(1)}% · 可用 ${(freeVramMb / 1024).toFixed(1)} GB`
                  : "暂无在线 GPU 节点"
              }</small>
            </div>
            <div class="cm-kpi-block">
              <strong class="cm-kpi-val mono-text">训练 ${busyTrain.length} · 解译 ${runningInf.length}</strong>
              <small>${
                queuedInf.length > 0
                  ? `${queuedInf.length} 个任务排队等待中`
                  : `${Math.max(
                      0,
                      online.length - busyTrain.length - runningInf.length - pausedOnline.length
                    )} 个节点空闲可用${pausedOnline.length > 0 ? ` · ${pausedOnline.length} 个已暂停` : ""}`
              }</small>
            </div>
            <div class="cm-kpi-block">
              <strong class="cm-kpi-val mono-text">${cmState.architectures.length} 款架构</strong>
              <small>内置 ${builtinArchCnt} 款 · 插件热扩展 ${pluginArchCnt} 款</small>
            </div>
          </div>
        </div>

        <!-- 2. 参与的 GPU 计算节点拓扑流水线（节点图标 -> 性能与能力 -> 当前执行任务 / 等待接受任务） -->
        <div class="anatomy-plate-panel cm-nodes-plate">
          <div class="anat-plate-bar anat-plate-top">
            <div class="anat-corner anat-corner-fig">
              <h3 class="anat-fig-name">参与的 GPU 计算节点</h3>
              <span class="muted-text mono-text" style="font-size:11.5px">${sortedWorkers.length} 个已注册节点</span>
            </div>
            <div class="anat-corner anat-corner-ctrl">
              <div class="anat-btn-group">
                <button type="button" id="btn-compute-open-onboard" class="anat-btn">节点接入方法</button>
              </div>
            </div>
          </div>

          <div class="cm-anat-ruler is-topo" aria-hidden="true">
            <div class="cm-anat-station"><span>01 · 计算节点</span><i></i></div>
            <div></div>
            <div class="cm-anat-station"><span>02 · GPU 性能与能力</span><i></i></div>
            <div></div>
            <div class="cm-anat-station"><span>03 · 当前执行任务</span><i></i></div>
          </div>

          <div class="cm-topo-list">
            ${
              sortedWorkers.length > 0
                ? sortedWorkers.map(renderWorkerTopologyRow).join("")
                : `<div class="empty-hint" style="padding:28px 14px">尚无注册的 GPU 计算节点，请点击右上角「节点接入方法」启动 ib-modules Worker。</div>`
            }
          </div>
        </div>
      </div>
    `;

    $("btn-compute-stage-refresh")?.addEventListener("click", () =>
      refreshComputeWorkspace({ silent: false })
    );
    $("btn-compute-open-onboard")?.addEventListener("click", () => {
      openComputeOnboardModal();
    });
    ws.querySelectorAll("[data-cm-worker-pause]").forEach((btn) => {
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        toggleWorkerPaused(btn.dataset.cmWorkerPause, btn.dataset.cmNextPaused === "1");
      });
    });
    ws.querySelectorAll("[data-cm-jump]").forEach((el) => {
      el.addEventListener("click", () => switchTab(el.dataset.cmJump));
    });
    if ($("modal-compute-onboard") && !$("modal-compute-onboard").classList.contains("hidden")) {
      renderComputeOnboardModalBody();
    }
  }

  function ensureComputeOnboardModal() {
    let modal = $("modal-compute-onboard");
    if (modal) return modal;
    modal = document.createElement("div");
    modal.id = "modal-compute-onboard";
    modal.className = "modal-backdrop hidden";
    modal.setAttribute("role", "dialog");
    modal.setAttribute("aria-modal", "true");
    modal.setAttribute("aria-label", "新的计算节点接入方法");
    modal.innerHTML = `
      <div class="modal-card" style="width:min(760px, 92vw);max-width:760px;height:min(360px, 80vh)">
        <div class="modal-head">
          <h3>新的计算节点接入方法</h3>
          <button type="button" id="btn-compute-onboard-close" class="close-btn" aria-label="关闭">✕</button>
        </div>
        <div id="compute-onboard-modal-body" class="modal-body" style="flex:1 1 auto;min-height:0;overflow-y:auto;padding:14px 16px"></div>
        <div class="modal-foot" style="justify-content:space-between">
          <span class="muted-text mono-text" style="font-size:11.5px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">Catalog: ${escapeHtml(
            window.location.origin
          )}</span>
          <button type="button" id="btn-compute-onboard-foot-close" class="btn btn-sm">关闭</button>
        </div>
      </div>
    `;
    document.body.appendChild(modal);
    modal.addEventListener("click", (e) => {
      if (e.target === modal) closeComputeOnboardModal();
    });
    $("btn-compute-onboard-close")?.addEventListener("click", closeComputeOnboardModal);
    $("btn-compute-onboard-foot-close")?.addEventListener("click", closeComputeOnboardModal);
    window.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && !modal.classList.contains("hidden")) {
        e.stopPropagation();
        closeComputeOnboardModal();
      }
    });
    return modal;
  }

  function closeComputeOnboardModal() {
    $("modal-compute-onboard")?.classList.add("hidden");
  }

  function openComputeOnboardModal() {
    const modal = ensureComputeOnboardModal();
    renderComputeOnboardModalBody();
    modal.classList.remove("hidden");
  }

  function renderComputeOnboardModalBody() {
    const body = $("compute-onboard-modal-body");
    if (!body) return;
    const sharedDir = cmState.sharedAiDir || "<CATALOG_SHARED_AI_DIR>";
    const pluginDir = cmState.pluginDir || `${sharedDir}/model-plugins`;
    const pluginArchCnt = cmState.architectures.filter(
      (a) => a.source_kind === "PLUGIN" || a.source_kind === "WORKER"
    ).length;
    const cliCmd = `ib-modules all --catalog-url ${window.location.origin} --shared-dir "${sharedDir}"`;
    const dockerCmd = `docker run -d --name ib-modules-worker --gpus all --network host \\\n  -v "${sharedDir}:${sharedDir}" \\\n  -e CATALOG_AUTH_TOKEN="<CATALOG_AUTH_TOKEN>" \\\n  imagebot/ib-modules:latest all --catalog-url ${window.location.origin} --shared-dir "${sharedDir}"`;

    let guideBodyHtml = "";
    if (cmState.guideTab === "docker") {
      guideBodyHtml = `
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px">
          <span class="muted-text" style="font-size:12px">Docker GPU 容器化守护启动（挂载共享目录零拷贝读写样本与权重）</span>
          <button type="button" id="btn-compute-copy-docker" class="btn btn-xs">复制 Docker 命令</button>
        </div>
        <pre class="tr-worker-cmd-pre" translate="no">${escapeHtml(dockerCmd)}</pre>
      `;
    } else if (cmState.guideTab === "plugin") {
      guideBodyHtml = `
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px">
          <span style="font-size:12.5px">插件挂载路径：<code class="mono-text" translate="no">${escapeHtml(
            pluginDir
          )}</code></span>
          <button type="button" id="btn-compute-copy-plugin" class="btn btn-xs">复制插件目录</button>
        </div>
        <div class="muted-text" style="font-size:12.5px;line-height:1.65">
          1. <strong>零代码声明扩展</strong>：在目录中新建 <code translate="no">models.yaml</code> 或 <code translate="no">*.arch.json</code>，即可直接扩展任意 Ultralytics（如 YOLO26-OBB）、SMP 分割或 timm 分类骨干。<br/>
          2. <strong>自定义 PyTorch 网络</strong>：放入带 <code translate="no">@register_model(...)</code> 装饰器的 <code translate="no">*.py</code> 模块，算力节点心跳时自动上报注册并按 <code translate="no">supported_archs</code> 精准认领任务。
        </div>
      `;
    } else {
      guideBodyHtml = `
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px">
          <span class="muted-text" style="font-size:12px">本地 Python / Conda GPU 环境直接启动 Worker（同时承载模型训练与 AI 解译）</span>
          <button type="button" id="btn-compute-copy-cli" class="btn btn-xs">复制启动命令</button>
        </div>
        <pre class="tr-worker-cmd-pre" translate="no">${escapeHtml(cliCmd)}</pre>
      `;
    }

    body.innerHTML = `
      <div class="compute-guide-tabs" role="tablist" style="margin-bottom:12px">
        <button type="button" class="compute-guide-tab${
          cmState.guideTab === "cli" ? " active" : ""
        }" data-compute-guide="cli">本地 Python 启动</button>
        <button type="button" class="compute-guide-tab${
          cmState.guideTab === "docker" ? " active" : ""
        }" data-compute-guide="docker">Docker GPU 容器</button>
        <button type="button" class="compute-guide-tab${
          cmState.guideTab === "plugin" ? " active" : ""
        }" data-compute-guide="plugin">动态模型插件 (${pluginArchCnt})</button>
      </div>
      <div>${guideBodyHtml}</div>
    `;

    body.querySelectorAll("[data-compute-guide]").forEach((btn) => {
      btn.addEventListener("click", () => {
        cmState.guideTab = btn.dataset.computeGuide || "cli";
        renderComputeOnboardModalBody();
      });
    });
    const copyText = async (txt, msg) => {
      try {
        await navigator.clipboard.writeText(txt);
        showToast(msg);
      } catch {
        showToast("复制失败，请手动选中复制");
      }
    };
    $("btn-compute-copy-cli")?.addEventListener("click", () =>
      copyText(cliCmd, "已复制本地算力启动命令")
    );
    $("btn-compute-copy-docker")?.addEventListener("click", () =>
      copyText(dockerCmd, "已复制 Docker GPU 启动命令")
    );
    $("btn-compute-copy-plugin")?.addEventListener("click", () =>
      copyText(pluginDir, "已复制动态模型插件目录路径")
    );
  }

  function bindEventsOnce() {
    if (cmState.initialized) return;
    cmState.initialized = true;
    $("inp-compute-queue-search")?.addEventListener("input", renderTaskQueueSidebar);
    $("sel-compute-queue-status")?.addEventListener("change", renderTaskQueueSidebar);
    $("btn-compute-refresh")?.addEventListener("click", () =>
      refreshComputeWorkspace({ silent: false })
    );
  }

  function syncPolling() {
    if (cmState.pollTimer) {
      clearInterval(cmState.pollTimer);
      cmState.pollTimer = null;
    }
    if (cmState.active) {
      cmState.pollTimer = setInterval(() => {
        if (!document.hidden && cmState.active) {
          refreshComputeWorkspace({ silent: true });
        }
      }, 15000);
    }
  }

  function onTabSwitched(tabName) {
    bindEventsOnce();
    const isCompute = tabName === "compute";
    cmState.active = isCompute;
    $("app-shell")?.classList.toggle("mode-compute", isCompute);
    $("compute-main-stage")?.classList.toggle("hidden", !isCompute);
    syncPolling();
    if (isCompute) {
      refreshComputeWorkspace({ silent: true });
    }
  }

  function handleRealtimeEvent(evt) {
    const topic = String(evt?.topic || evt?.kind || evt?.event || "");
    if (
      topic.includes("worker") ||
      topic.includes("training") ||
      topic.includes("inference") ||
      topic.includes("architecture")
    ) {
      refreshComputeWorkspace({ silent: true });
    }
  }

  setTimeout(() => {
    refreshComputeWorkspace({ silent: true });
  }, 900);

  return {
    onTabSwitched,
    refreshComputeWorkspace,
    handleRealtimeEvent,
  };
}
