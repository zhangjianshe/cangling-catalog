// =============================================================================
// ImageBot 独立一级模块：「算力资源」GPU 集群监控、显存负载与容器接入中心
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
    selectedWorkerId: null,
    guideTab: "cli", // "cli" | "docker" | "plugin"
    archFilter: "",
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

      if (
        !cmState.selectedWorkerId ||
        !cmState.workers.some((w) => w.worker_id === cmState.selectedWorkerId)
      ) {
        const firstOnline = cmState.workers.find((w) => w.is_online);
        cmState.selectedWorkerId = (firstOnline || cmState.workers[0])?.worker_id || null;
      }

      updateNavBadge();
      if (cmState.active) {
        renderWorkersSidebar();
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

  function renderWorkersSidebar() {
    const listEl = $("compute-workers-list");
    if (!listEl) return;

    const q = ($("inp-compute-worker-search")?.value || "").trim().toLowerCase();
    const sf = $("sel-compute-worker-status")?.value || "";

    const filtered = cmState.workers.filter((w) => {
      const isBusy = Boolean(w.is_online && w.active_run_id);
      if (sf === "idle" && !(w.is_online && !isBusy)) return false;
      if (sf === "busy" && !isBusy) return false;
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

    if (cmState.workers.length === 0) {
      listEl.innerHTML = `
        <div class="tr-side-item active">
          <div class="tr-side-item-head">
            <span class="tr-badge is-warn">待接入</span>
            <span class="tr-side-item-title">尚无注册的算力节点</span>
          </div>
          <div class="tr-side-item-meta">
            <span>在右侧查看 ib-modules GPU 容器启动命令即可一键接入集群</span>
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
        const isAct = w.worker_id === cmState.selectedWorkerId;
        const isBusy = Boolean(w.is_online && w.active_run_id);
        const stBadge = w.is_online
          ? isBusy
            ? `<span class="tr-badge is-running">繁忙</span>`
            : `<span class="tr-badge is-ok">在线空闲</span>`
          : `<span class="tr-badge">离线</span>`;
        const totalMb = Number(w.vram_total_mb) || 0;
        const freeMb = w.vram_free_mb != null ? Number(w.vram_free_mb) : totalMb;
        const usedMb = Math.max(0, totalMb - freeMb);
        const pct = totalMb > 0 ? Math.min(100, (usedMb / totalMb) * 100) : 0;
        const vramBarHtml =
          totalMb > 0
            ? `<div class="compute-mini-vram">
                <div class="tr-vram-bar"><div class="tr-vram-fill ${vramLevelClass(pct)}" style="width:${pct.toFixed(
                  1
                )}%"></div></div>
                <span class="mono-text" style="font-size:10.5px;color:var(--text-2)">${(
                  usedMb / 1024
                ).toFixed(1)}/${(totalMb / 1024).toFixed(1)}G</span>
              </div>`
            : "";
        return `
          <div class="tr-side-item ${isAct ? "active" : ""}" data-compute-worker="${escapeHtml(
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
              <span>${escapeHtml(formatRelativeAge(w.last_heartbeat_at))}</span>
            </div>
            ${vramBarHtml}
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll("[data-compute-worker]").forEach((row) => {
      row.addEventListener("click", () => {
        cmState.selectedWorkerId = row.dataset.computeWorker;
        renderWorkersSidebar();
        renderComputeStage();
      });
    });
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

    const sel =
      cmState.workers.find((w) => w.worker_id === cmState.selectedWorkerId) ||
      cmState.workers[0] ||
      null;

    let nodeDetailHtml = "";
    if (sel) {
      const totalMb = Number(sel.vram_total_mb) || 0;
      const freeMb = sel.vram_free_mb != null ? Number(sel.vram_free_mb) : totalMb;
      const usedMb = Math.max(0, totalMb - freeMb);
      const usedPct = totalMb > 0 ? Math.min(100, (usedMb / totalMb) * 100) : 0;
      const hbStr = sel.last_heartbeat_at
        ? `${new Date(sel.last_heartbeat_at).toLocaleString("zh-CN", { hour12: false })}（${formatRelativeAge(
            sel.last_heartbeat_at
          )}）`
        : "--";
      const caps =
        Array.isArray(sel.capabilities) && sel.capabilities.length > 0
          ? sel.capabilities.join(" / ")
          : "train / infer";
      const allArchs = Array.isArray(sel.supported_archs) ? sel.supported_archs : [];
      const archKw = cmState.archFilter.trim().toLowerCase();
      const filteredArchs = archKw
        ? allArchs.filter((a) => String(a).toLowerCase().includes(archKw))
        : allArchs;
      const archsHtml =
        allArchs.length > 0
          ? filteredArchs.length > 0
            ? filteredArchs
                .map((a) => `<code class="tr-hp-chip" translate="no">${escapeHtml(a)}</code>`)
                .join(" ")
            : `<span class="muted-text">未匹配到包含「${escapeHtml(cmState.archFilter)}」的架构</span>`
          : `<span class="muted-text">支持平台全部内置遥感训练与推理架构</span>`;

      nodeDetailHtml = `
        <div class="tr-card">
          <div class="tr-card-head">
            <strong>算力节点详情 · <code class="mono-text" translate="no">${escapeHtml(
              sel.worker_id
            )}</code></strong>
            <span class="tr-badge ${
              sel.is_online ? (sel.active_run_id ? "is-running" : "is-ok") : ""
            }">${sel.is_online ? (sel.active_run_id ? "任务执行中" : "在线空闲") : "已离线"}</span>
          </div>
          <div class="tr-spec-kv">
            <span class="tr-spec-k">计算设备 / GPU</span>
            <span class="tr-spec-v">${escapeHtml(
              sel.gpu_name || sel.device_kind || "CUDA / CPU Worker"
            )}</span>
            <span class="tr-spec-k">主机与版本</span>
            <span class="tr-spec-v">${escapeHtml(sel.hostname || "--")} · v${escapeHtml(
              sel.version || "0.2"
            )}</span>
            <span class="tr-spec-k">显存实时占用</span>
            <span class="tr-spec-v">
              ${
                totalMb > 0
                  ? `<div style="display:flex;flex-direction:column;gap:5px;max-width:420px">
                       <span>已用 ${(usedMb / 1024).toFixed(2)} GB / 总计 ${(
                         totalMb / 1024
                       ).toFixed(2)} GB（${usedPct.toFixed(1)}% · 空闲 ${(freeMb / 1024).toFixed(
                         2
                       )} GB）</span>
                       <div class="tr-vram-bar"><div class="tr-vram-fill ${vramLevelClass(
                         usedPct
                       )}" style="width:${usedPct.toFixed(1)}%"></div></div>
                     </div>`
                  : "未上报独立显存容量"
              }
            </span>
            <span class="tr-spec-k">服务职责</span>
            <span class="tr-spec-v">${escapeHtml(caps)}</span>
            <span class="tr-spec-k">当前训练任务</span>
            <span class="tr-spec-v">${
              sel.active_run_id
                ? `<code translate="no">${escapeHtml(sel.active_run_id)}</code>`
                : "空闲待命（可随时认领训练或 AI 解译任务）"
            }</span>
            <span class="tr-spec-k">最近心跳</span>
            <span class="tr-spec-v">${escapeHtml(hbStr)}</span>
            <span class="tr-spec-k">支持模型架构 (${allArchs.length})</span>
            <span class="tr-spec-v" style="display:flex;flex-direction:column;gap:7px">
              ${
                allArchs.length > 6
                  ? `<input id="inp-compute-arch-filter" type="search" class="compute-arch-filter" value="${escapeHtml(
                      cmState.archFilter
                    )}" placeholder="过滤架构名称…" autocomplete="off" spellcheck="false" />`
                  : ""
              }
              <div style="display:flex;flex-wrap:wrap;gap:5px">${archsHtml}</div>
            </span>
          </div>
        </div>
      `;
    }

    const activeJobsHtml =
      cmState.activeJobs.length > 0
        ? `<div class="tr-card">
            <div class="tr-card-head">
              <strong>当前运行 / 排队中的 AI 解译任务 (${cmState.activeJobs.length})</strong>
              <button type="button" id="btn-compute-goto-inf" class="btn btn-xs">前往 AI 解译</button>
            </div>
            <div>
              ${cmState.activeJobs
                .slice(0, 8)
                .map((j) => {
                  const pct = Math.max(0, Math.min(100, Math.round(Number(j.progress_pct || 0))));
                  return `<div class="compute-active-job-row">
                    <div style="display:flex;align-items:center;gap:8px;min-width:0">
                      <span class="tr-badge ${j.status === "RUNNING" ? "is-running" : "is-warn"}">${
                        j.status === "RUNNING" ? `解译中 ${pct}%` : "排队中"
                      }</span>
                      <strong style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${escapeHtml(
                        j.model_name || "AI 解译"
                      )}</strong>
                      <span class="muted-text mono-text">${escapeHtml(j.dataset_code || "")}</span>
                    </div>
                    <span class="muted-text mono-text">${escapeHtml(j.worker_id || "等待认领")}</span>
                  </div>`;
                })
                .join("")}
            </div>
          </div>`
        : "";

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
      <div class="tr-proj-header">
        <div class="tr-proj-header-main">
          <div class="tr-proj-title-line">
            <span class="tr-badge ${online.length > 0 ? "is-ok" : "is-warn"}">${
              online.length > 0 ? `算力集群在线 (${online.length})` : "暂无在线算力节点"
            }</span>
            <h2>GPU 算力资源中心 (ib-modules)</h2>
          </div>
          <div class="tr-proj-desc">统一管理训练与 AI 解译 GPU 算力节点，实时监测显存负载、任务认领状态，支持本地与远程 Docker 容器弹性扩容及动态模型插件热注册。</div>
        </div>
        <div class="tr-proj-header-actions">
          <button type="button" id="btn-compute-stage-refresh" class="btn">刷新节点状态</button>
        </div>
      </div>

      <div class="tr-model-body">
        <div class="tr-kpi-strip" style="grid-template-columns: repeat(4, minmax(0, 1fr))">
          <div class="tr-kpi-cell">
            <span class="tr-kpi-label">在线节点 / 已注册</span>
            <strong class="tr-kpi-highlight">${online.length} / ${cmState.workers.length}</strong>
            <small>${online.length > 0 ? "心跳正常 (≤ 45s)" : "等待算力容器接入"}</small>
          </div>
          <div class="tr-kpi-cell">
            <span class="tr-kpi-label">集群显存占用</span>
            <strong class="mono-text">${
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
          <div class="tr-kpi-cell">
            <span class="tr-kpi-label">实时任务负载</span>
            <strong class="mono-text">训练 ${busyTrain.length} · 解译 ${runningInf.length}</strong>
            <small>${
              queuedInf.length > 0
                ? `${queuedInf.length} 个解译任务排队中`
                : `${Math.max(0, online.length - busyTrain.length)} 个节点空闲可用`
            }</small>
          </div>
          <div class="tr-kpi-cell">
            <span class="tr-kpi-label">模型架构生态</span>
            <strong class="mono-text">${cmState.architectures.length} 款架构</strong>
            <small>内置 ${builtinArchCnt} 款 · 插件热扩展 ${pluginArchCnt} 款</small>
          </div>
        </div>

        ${nodeDetailHtml}
        ${activeJobsHtml}

        <div class="tr-card">
          <div class="tr-card-head">
            <strong>算力节点接入与热扩展指南</strong>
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
    $("btn-compute-goto-inf")?.addEventListener("click", () => switchTab("inference"));
    $("inp-compute-arch-filter")?.addEventListener("input", (e) => {
      cmState.archFilter = e.target.value || "";
      renderComputeStage();
      const inp = $("inp-compute-arch-filter");
      if (inp) {
        inp.focus();
        inp.setSelectionRange(inp.value.length, inp.value.length);
      }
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
    $("inp-compute-worker-search")?.addEventListener("input", renderWorkersSidebar);
    $("sel-compute-worker-status")?.addEventListener("change", renderWorkersSidebar);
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

  // 启动后轻量拉取一次在线算力数用于顶栏徽标展示
  setTimeout(() => {
    refreshComputeWorkspace({ silent: true });
  }, 900);

  return {
    onTabSwitched,
    refreshComputeWorkspace,
    handleRealtimeEvent,
  };
}
