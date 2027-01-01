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
    sharedAiDir: "",
    pluginDir: "",
    guideTab: "cli", // "cli" | "docker" | "plugin"
    pollTimer: null,
  };

  async function apiJson(url) {
    const resp = await fetch(url, { credentials: "same-origin" });
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      throw new Error(data.error || data.message || `HTTP ${resp.status}`);
    }
    return data;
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
    for (const j of cmState.activeJobs) {
      items.push({
        id: j.job_id,
        kind: "inference",
        kindLabel: "AI 解译",
        status: j.status,
        title: j.model_name || "AI 解译任务",
        sub: j.dataset_code || "",
        workerId: j.worker_id || "",
        progressPct: Math.max(0, Math.min(100, Math.round(Number(j.progress_pct || 0)))),
        detail:
          j.status === "RUNNING"
            ? `${j.processed_tiles || 0}/${j.total_tiles || "?"} 切片`
            : "排队等待算力认领",
        createdAt: j.created_at || "",
      });
    }
    for (const w of cmState.workers) {
      if (w.is_online && w.active_run_id) {
        items.push({
          id: w.active_run_id,
          kind: "training",
          kindLabel: "模型训练",
          status: "RUNNING",
          title: `训练运行 ${w.active_run_id}`,
          sub: w.gpu_name || w.device_kind || "GPU",
          workerId: w.worker_id,
          progressPct: null,
          detail: "GPU 训练执行中",
          createdAt: w.last_heartbeat_at || "",
        });
      }
    }
    // 运行中优先，其次排队等待
    const rank = { RUNNING: 0, STOPPING: 1, QUEUED: 2 };
    items.sort((a, b) => (rank[a.status] ?? 9) - (rank[b.status] ?? 9));
    return items;
  }

  async function refreshComputeWorkspace({ silent = true } = {}) {
    try {
      const [workersRes, archRes, jobsRes] = await Promise.all([
        apiJson("/api/v1/training/workers").catch(() => ({ workers: [] })),
        apiJson("/api/v1/training/architectures").catch(() => ({ architectures: [] })),
        state.authenticated
          ? apiJson("/api/v1/ai-inference/jobs").catch(() => ({ jobs: [] }))
          : Promise.resolve({ jobs: [] }),
      ]);
      cmState.workers = Array.isArray(workersRes.workers) ? workersRes.workers : [];
      cmState.architectures = Array.isArray(archRes.architectures) ? archRes.architectures : [];
      cmState.sharedAiDir = archRes.shared_ai_dir || cmState.sharedAiDir || "";
      cmState.pluginDir = archRes.plugin_dir || cmState.pluginDir || "";
      const allJobs = Array.isArray(jobsRes.jobs) ? jobsRes.jobs : [];
      cmState.activeJobs = allJobs.filter(
        (j) => j.status === "RUNNING" || j.status === "QUEUED" || j.status === "STOPPING"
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
        const stBadge = isRun
          ? `<span class="tr-badge is-running">${
              it.progressPct != null ? `运行中 ${it.progressPct}%` : "运行中"
            }</span>`
          : `<span class="tr-badge is-warn">等待中</span>`;
        const progHtml =
          isRun && it.progressPct != null
            ? `<div class="compute-mini-vram">
                 <div class="tr-vram-bar"><div class="tr-vram-fill" style="width:${it.progressPct}%"></div></div>
                 <span class="mono-text" style="font-size:10.5px;color:var(--text-2)">${it.progressPct}%</span>
               </div>`
            : "";
        return `
          <div class="tr-side-item cm-queue-item" data-cm-jump="${escapeHtml(it.kind)}">
            <div class="tr-side-item-head">
              ${stBadge}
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
            ${progHtml}
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll("[data-cm-jump]").forEach((row) => {
      row.addEventListener("click", () => switchTab(row.dataset.cmJump));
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

    const statusCls = !w.is_online ? "is-offline" : isBusy ? "is-busy" : "is-idle";
    const statusLabel = !w.is_online ? "已离线" : isBusy ? "执行任务中" : "在线空闲";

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
          </div>
        </div>

        <div class="cm-flow-wire ${w.is_online ? "is-ready" : ""}${isBusy ? " is-active" : ""}" aria-hidden="true">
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

        <div class="cm-flow-wire ${w.is_online ? "is-ready" : ""}${isBusy ? " is-active" : ""}" aria-hidden="true">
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

    const cliCmd = `ib-modules all --catalog-url ${window.location.origin} --shared-dir "${sharedDir}"`;
    const dockerCmd = `docker run -d --name ib-modules-worker --gpus all --network host \\\n  -v "${sharedDir}:${sharedDir}" \\\n  -e CATALOG_AUTH_TOKEN="<CATALOG_AUTH_TOKEN>" \\\n  imagebot/ib-modules:latest all --catalog-url ${window.location.origin} --shared-dir "${sharedDir}"`;

    // 在线节点排前，离线节点排后
    const sortedWorkers = [...cmState.workers].sort((a, b) => Number(Boolean(b.is_online)) - Number(Boolean(a.is_online)));

    let guideBodyHtml = "";
    if (cmState.guideTab === "docker") {
      guideBodyHtml = `
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px">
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
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px">
          <span class="muted-text" style="font-size:12px">本地 Python / Conda GPU 环境直接启动 Worker（同时承载模型训练与 AI 解译）</span>
          <button type="button" id="btn-compute-copy-cli" class="btn btn-xs">复制启动命令</button>
        </div>
        <pre class="tr-worker-cmd-pre" translate="no">${escapeHtml(cliCmd)}</pre>
      `;
    }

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
                  : `${Math.max(0, online.length - busyTrain.length - runningInf.length)} 个节点空闲可用`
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
                : `<div class="empty-hint" style="padding:28px 14px">尚无注册的 GPU 计算节点，请参考下方接入方法启动 ib-modules Worker。</div>`
            }
          </div>
        </div>

        <!-- 3. 新的计算节点接入方法 -->
        <div class="tr-card cm-onboard-card">
          <div class="tr-card-head">
            <strong>新的计算节点接入方法</strong>
            <div class="compute-guide-tabs" role="tablist">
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
          </div>
          <div style="padding:12px 14px">${guideBodyHtml}</div>
        </div>
      </div>
    `;

    $("btn-compute-stage-refresh")?.addEventListener("click", () =>
      refreshComputeWorkspace({ silent: false })
    );
    ws.querySelectorAll("[data-cm-jump]").forEach((el) => {
      el.addEventListener("click", () => switchTab(el.dataset.cmJump));
    });
    ws.querySelectorAll("[data-compute-guide]").forEach((btn) => {
      btn.addEventListener("click", () => {
        cmState.guideTab = btn.dataset.computeGuide || "cli";
        renderComputeStage();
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
