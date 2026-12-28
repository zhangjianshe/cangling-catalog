// =============================================================================
// ImageBot 遥感 AI 模型训练与样本集授权管理工作台 (training.js)
// =============================================================================

const TASK_LABELS = {
  segmentation: "地物分割",
  detection: "目标检测",
  change_detection: "变化检测",
  classification: "场景分类",
};

const RUN_STATUS_LABELS = {
  QUEUED: "排队等待容器",
  RUNNING: "容器训练中",
  STOPPING: "正在停止",
  STOPPED: "已手动停止",
  COMPLETED: "训练已完成",
  FAILED: "训练异常失败",
};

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
  } = ctx;

  const trState = {
    initialized: false,
    sideSubtab: "projects", // "projects" | "sample-sets" | "models"
    expTab: "monitor", // "monitor" | "eval" | "launch" | "published"
    architectures: [],
    workers: [],
    projects: [],
    sampleSets: [],
    aiModels: [],
    activeProjectId: null,
    activeProjectDetail: null, // { project, sample_set, runs, published_models }
    selectedRunId: null,
    selectedArchId: null,
    editingProject: null,
    ssPickerTarget: "active-project", // "active-project" | "project-form"
    ssPickerTaskFilter: "",
    activeGrantSampleSet: null,
    pollTimer: null,
  };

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

  // ---------------------------------------------------------------------------
  // 1. 数据加载与定时轮询
  // ---------------------------------------------------------------------------

  async function loadArchitectures() {
    try {
      const data = await apiJson("/api/v1/training/architectures");
      trState.architectures = Array.isArray(data.architectures) ? data.architectures : [];
    } catch {
      // ignore offline startup
    }
  }

  async function refreshTrainingWorkspace({ silent = false } = {}) {
    if (trState.architectures.length === 0) {
      await loadArchitectures();
    }
    try {
      const [projData, ssData, modelData, workerData] = await Promise.all([
        apiJson("/api/v1/training/projects").catch(() => ({ projects: [] })),
        apiJson("/api/v1/model/sample-sets").catch(() => ({ sample_sets: [] })),
        apiJson("/api/v1/ai-models?include_archived=true").catch(() => ({ models: [] })),
        apiJson("/api/v1/training/workers").catch(() => ({ workers: [] })),
      ]);

      trState.projects = Array.isArray(projData.projects) ? projData.projects : [];
      trState.sampleSets = Array.isArray(ssData.sample_sets) ? ssData.sample_sets : [];
      trState.aiModels = Array.isArray(modelData.models) ? modelData.models : [];
      trState.workers = Array.isArray(workerData.workers) ? workerData.workers : [];

      updateTopNavBadge();
      renderWorkerStatusBar();
      renderProjectsList();
      renderSampleSetsList();
      renderAiModelsList();

      if (!trState.activeProjectId && trState.projects.length > 0 && !silent) {
        await selectTrainingProject(trState.projects[0].training_project_id, { silent: true });
      } else if (trState.activeProjectId) {
        await selectTrainingProject(trState.activeProjectId, { silent: true });
      } else {
        renderProjectMainStage();
      }
    } catch (err) {
      if (!silent) showToast(`刷新模型训练工作台失败: ${err.message}`);
    }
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
      trState.pollTimer = setInterval(() => {
        const hasActiveRun =
          trState.projects.some((p) => {
            const st = p.active_run_status || p.latest_run_status;
            return st === "RUNNING" || st === "QUEUED" || st === "STOPPING";
          }) ||
          trState.sampleSets.some((s) => s.status === "GENERATING");
        if (hasActiveRun || document.querySelector(".tab.active")?.dataset.tab === "training") {
          refreshTrainingWorkspace({ silent: true });
        }
      }, 2500);
    }
  }

  // ---------------------------------------------------------------------------
  // 2. 左侧栏渲染：模型项目 | 样本集库 | 已发布模型 | 算力节点状态
  // ---------------------------------------------------------------------------

  function renderWorkerStatusBar() {
    const dot = $("tr-worker-dot");
    const sum = $("tr-worker-summary");
    const meta = $("tr-worker-gpu-meta");
    if (!sum || !meta) return;

    const online = trState.workers.filter((w) => w.is_online);
    if (online.length === 0) {
      dot?.classList.remove("is-local");
      sum.textContent = "暂无在线 ib-modules 训练容器";
      meta.textContent = "提交训练任务后将进入队列，容器上线自动认领";
      return;
    }
    dot?.classList.add("is-local");
    const w0 = online[0];
    const busyCnt = online.filter((w) => w.active_run_id).length;
    sum.textContent = `训练容器在线 ${online.length} 节点${
      busyCnt > 0 ? ` · ${busyCnt} 个执行中` : " · 空闲就绪"
    }`;
    const vramStr =
      w0.vram_total_mb && w0.vram_free_mb != null
        ? ` · 显存可用 ${(w0.vram_free_mb / 1024).toFixed(1)}/${(w0.vram_total_mb / 1024).toFixed(1)} GB`
        : "";
    meta.textContent = `${w0.gpu_name || w0.device_kind || "GPU"}${vramStr}`;
  }

  function switchSideSubtab(subtab) {
    trState.sideSubtab = subtab;
    document.querySelectorAll("[data-tr-subtab]").forEach((btn) => {
      const on = btn.dataset.trSubtab === subtab;
      btn.classList.toggle("active", on);
      btn.setAttribute("aria-selected", on ? "true" : "false");
    });
    $("tr-side-pane-projects") && ($("tr-side-pane-projects").hidden = subtab !== "projects");
    $("tr-side-pane-sample-sets") && ($("tr-side-pane-sample-sets").hidden = subtab !== "sample-sets");
    $("tr-side-pane-models") && ($("tr-side-pane-models").hidden = subtab !== "models");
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
      if (q && !`${p.name} ${p.code} ${p.description || ""}`.toLowerCase().includes(q)) return false;
      return true;
    });

    if (filtered.length === 0) {
      listEl.innerHTML = `<div class="empty-hint">${
        trState.projects.length === 0
          ? "暂无模型训练项目，点击右上角「+ 新建」创建项目。"
          : "没有符合筛选条件的模型训练项目。"
      }</div>`;
      return;
    }

    listEl.innerHTML = filtered
      .map((p) => {
        const isActive = p.training_project_id === trState.activeProjectId;
        const bestStr =
          p.best_metric_value != null
            ? `<span class="tr-badge is-ok">${escapeHtml(p.best_metric_name || "Metric")} ${Number(
                p.best_metric_value
              ).toFixed(1)}%</span>`
            : "";
        const runSt = p.active_run_status || p.latest_run_status;
        const stStr = runSt ? runStatusBadgeHtml(runSt) : "";
        const ssStr = p.sample_set_name
          ? `样本集: ${escapeHtml(p.sample_set_name)} (v${p.sample_set_version || 1})`
          : "未绑定样本集";
        return `
          <div class="tr-side-item ${isActive ? "active" : ""}" data-proj-id="${escapeHtml(
            p.training_project_id
          )}">
            <div class="tr-side-item-head">
              ${taskBadgeHtml(p.task_type)}
              <span class="tr-side-item-title">${escapeHtml(p.name)}</span>
              ${bestStr}
            </div>
            <div class="tr-side-item-meta">
              <code translate="no">${escapeHtml(p.code)}</code>
              <span>${ssStr}</span>
              <span>实验 ${p.run_count || 0} 次</span>
              ${stStr}
            </div>
          </div>
        `;
      })
      .join("");

    listEl.querySelectorAll("[data-proj-id]").forEach((row) => {
      row.addEventListener("click", () => {
        selectTrainingProject(row.dataset.projId, { silent: false });
      });
    });
  }

  function renderSampleSetsList() {
    const countEl = $("tr-count-sample-sets");
    if (countEl) countEl.textContent = String(trState.sampleSets.length);
    const listEl = $("tr-sample-sets-list");
    if (!listEl) return;

    const q = ($("inp-tr-ss-search")?.value || "").trim().toLowerCase();
    const tf = $("sel-tr-ss-task")?.value || "";
    const filtered = trState.sampleSets.filter((s) => {
      if (tf && s.task_type !== tf) return false;
      if (
        q &&
        !`${s.name} ${s.code} ${s.storage_path} ${s.source_project_code || ""}`
          .toLowerCase()
          .includes(q)
      ) {
        return false;
      }
      return true;
    });

    if (filtered.length === 0) {
      listEl.innerHTML = `<div class="empty-hint">暂无样本集，可在「样本工程 → 生成样本集」中落盘生成共享训练样本集。</div>`;
      return;
    }

    listEl.innerHTML = filtered
      .map((s) => {
        const chLabel =
          s.channel_mode === "multiband_16bit"
            ? `16-bit ${s.band_count}波段 TIF`
            : "8-bit RGB PNG";
        const authBadge = s.is_public
          ? `<span class="tr-badge is-ok">公开共享</span>`
          : s.can_reference
            ? `<span class="tr-badge is-running">私有 · 已授权(${s.grant_count || 0})</span>`
            : `<span class="tr-badge is-warn">私有 · 需申请授权</span>`;
        const stBadge =
          s.status === "GENERATING"
            ? `<span class="tr-badge is-running">生成中 ${Math.round(s.progress_pct || 0)}%</span>`
            : s.status === "FAILED"
              ? `<span class="tr-badge is-err">生成失败</span>`
              : "";
        const trCnt = s.split_counts?.train ?? 0;
        const valCnt = s.split_counts?.val ?? 0;

        return `
          <div class="tr-side-item" data-ss-row="${escapeHtml(s.sample_set_id)}">
            <div class="tr-side-item-head">
              ${taskBadgeHtml(s.task_type)}
              <span class="tr-side-item-title">${escapeHtml(s.name)}</span>
              <code translate="no">v${s.version}</code>
            </div>
            <div class="tr-side-item-meta">
              ${authBadge}
              ${stBadge}
              <span class="tr-badge">${escapeHtml(chLabel)}</span>
              <span>${s.patch_count} 切片 (Train ${trCnt} / Val ${valCnt})</span>
              <span>${escapeHtml(formatBytes(s.total_size_bytes ?? s.total_bytes))}</span>
            </div>
            <div class="tr-side-item-path" title="服务器 AI 共享目录存储地址">共享路径: ${escapeHtml(
              s.storage_path
            )}</div>
            <div class="tr-side-item-actions">
              ${
                s.can_manage
                  ? `<button type="button" class="btn btn-xs btn-ss-grants" data-ss-id="${escapeHtml(
                      s.sample_set_id
                    )}">授权管理</button>`
                  : ""
              }
              ${
                s.can_reference && s.status === "READY"
                  ? `<button type="button" class="btn btn-xs primary btn-ss-create-proj" data-ss-id="${escapeHtml(
                      s.sample_set_id
                    )}">以此新建训练项目</button>`
                  : ""
              }
              ${
                s.can_download && s.status === "READY"
                  ? `<button type="button" class="btn btn-xs btn-ss-dl" data-ss-id="${escapeHtml(
                      s.sample_set_id
                    )}">下载 ZIP</button>`
                  : ""
              }
              ${
                s.can_manage
                  ? `<button type="button" class="btn btn-xs danger-outline btn-ss-del" data-ss-id="${escapeHtml(
                      s.sample_set_id
                    )}">删除</button>`
                  : ""
              }
            </div>
          </div>
        `;
      })
      .join("");

    const byId = new Map(trState.sampleSets.map((s) => [s.sample_set_id, s]));
    listEl.querySelectorAll(".btn-ss-grants").forEach((b) => {
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        const ss = byId.get(b.dataset.ssId);
        if (ss) openSampleSetGrantsModal(ss);
      });
    });
    listEl.querySelectorAll(".btn-ss-create-proj").forEach((b) => {
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        const ss = byId.get(b.dataset.ssId);
        if (ss) openTrainingProjectModal("create", null, ss);
      });
    });
    listEl.querySelectorAll(".btn-ss-dl").forEach((b) => {
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        const ss = byId.get(b.dataset.ssId);
        if (!ss) return;
        const a = document.createElement("a");
        a.href = `/api/v1/model/sample-sets/${encodeURIComponent(ss.sample_set_id)}/download.zip`;
        a.download = `${ss.code}_v${ss.version}.zip`;
        a.click();
      });
    });
    listEl.querySelectorAll(".btn-ss-del").forEach((b) => {
      b.addEventListener("click", async (e) => {
        e.stopPropagation();
        const ss = byId.get(b.dataset.ssId);
        if (!ss || !requireLogin()) return;
        const ok = await showConfirmDialog({
          title: "删除样本集",
          targetHtml: `<strong>${escapeHtml(ss.name)}</strong> <code translate="no">${escapeHtml(
            ss.code
          )}_v${ss.version}</code>`,
          message: "将同时清理服务器共享目录下的样本切片文件与所有关联授权记录，不影响原样本工程图斑。",
          confirmLabel: "确认删除",
          danger: true,
        });
        if (!ok) return;
        try {
          await apiJson(`/api/v1/model/sample-sets/${encodeURIComponent(ss.sample_set_id)}`, {
            method: "DELETE",
          });
          showToast("已删除样本集");
          refreshTrainingWorkspace({ silent: true });
        } catch (err) {
          showToast(err.message);
        }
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
      listEl.innerHTML = `<div class="empty-hint">暂无匹配的已发布 AI 模型。</div>`;
      return;
    }

    listEl.innerHTML = filtered
      .map((m) => {
        const srcBadge =
          m.source_kind === "BUILTIN"
            ? `<span class="tr-badge">预置基座</span>`
            : `<span class="tr-badge is-running">训练发布</span>`;
        const stBadge =
          m.status === "ACTIVE"
            ? `<span class="tr-badge is-ok">启用中</span>`
            : `<span class="tr-badge is-warn">已归档</span>`;
        const bestVal = m.metrics_summary?.best_metric_value;
        const bestName = m.metrics_summary?.primary_metric_name || "";
        const metricHtml =
          bestVal != null
            ? `<span class="tr-badge is-ok">${escapeHtml(bestName)} ${Number(bestVal).toFixed(
                1
              )}%</span>`
            : "";
        const canManage =
          state.authenticated && (state.role === "admin" || m.published_by === state.username);

        return `
          <div class="tr-side-item">
            <div class="tr-side-item-head">
              ${taskBadgeHtml(m.task_type)}
              <span class="tr-side-item-title">${escapeHtml(m.name)}</span>
              <code translate="no">${escapeHtml(m.version)}</code>
            </div>
            <div class="tr-side-item-meta">
              ${srcBadge}
              ${stBadge}
              ${metricHtml}
              <code translate="no">${escapeHtml(m.arch_id)}</code>
            </div>
            <div class="tr-side-item-path">权重: ${escapeHtml(m.weights_path)}</div>
            ${
              canManage
                ? `<div class="tr-side-item-actions">
                    <button type="button" class="btn btn-xs btn-aim-toggle" data-mid="${escapeHtml(
                      m.model_id
                    )}">${m.status === "ACTIVE" ? "停用归档" : "重新启用"}</button>
                    ${
                      m.source_kind !== "BUILTIN"
                        ? `<button type="button" class="btn btn-xs danger-outline btn-aim-del" data-mid="${escapeHtml(
                            m.model_id
                          )}">删除</button>`
                        : ""
                    }
                  </div>`
                : ""
            }
          </div>
        `;
      })
      .join("");

    const byId = new Map(trState.aiModels.map((m) => [m.model_id, m]));
    listEl.querySelectorAll(".btn-aim-toggle").forEach((b) => {
      b.addEventListener("click", async () => {
        const m = byId.get(b.dataset.mid);
        if (!m || !requireLogin()) return;
        const nextStatus = m.status === "ACTIVE" ? "ARCHIVED" : "ACTIVE";
        try {
          await apiJson(`/api/v1/ai-models/${encodeURIComponent(m.model_id)}`, {
            method: "PATCH",
            body: { status: nextStatus },
          });
          showToast(nextStatus === "ACTIVE" ? "模型已启用" : "模型已归档停用");
          refreshTrainingWorkspace({ silent: true });
        } catch (err) {
          showToast(err.message);
        }
      });
    });
    listEl.querySelectorAll(".btn-aim-del").forEach((b) => {
      b.addEventListener("click", async () => {
        const m = byId.get(b.dataset.mid);
        if (!m || !requireLogin()) return;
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
          showToast("已删除 AI 模型");
          refreshTrainingWorkspace({ silent: true });
        } catch (err) {
          showToast(err.message);
        }
      });
    });
  }

  // ---------------------------------------------------------------------------
  // 3. 右侧主实验台：项目详情、Run 实时曲线与验证对比图、架构卡片矩阵
  // ---------------------------------------------------------------------------

  async function selectTrainingProject(projectId, { silent = false } = {}) {
    trState.activeProjectId = projectId;
    try {
      const detail = await apiJson(`/api/v1/training/projects/${encodeURIComponent(projectId)}`);
      trState.activeProjectDetail = detail;
      const runs = Array.isArray(detail.runs) ? detail.runs : [];
      if (!trState.selectedRunId || !runs.some((r) => r.run_id === trState.selectedRunId)) {
        trState.selectedRunId = runs.length > 0 ? runs[0].run_id : null;
      }
      renderProjectsList();
      renderProjectMainStage();
    } catch (err) {
      if (!silent) showToast(`加载训练项目详情失败: ${err.message}`);
    }
  }

  function switchExpTab(tab) {
    trState.expTab = tab;
    document.querySelectorAll("[data-tr-exp-tab]").forEach((btn) => {
      const on = btn.dataset.trExpTab === tab;
      btn.classList.toggle("active", on);
      btn.setAttribute("aria-selected", on ? "true" : "false");
    });
    ["monitor", "eval", "launch", "published"].forEach((k) => {
      const pane = $(`tr-exp-pane-${k}`);
      if (pane) pane.hidden = k !== tab;
    });
    if (tab === "launch") {
      renderLaunchArchCards();
    } else if (tab === "monitor") {
      renderSelectedRunMonitor();
    } else if (tab === "eval") {
      renderSelectedRunEvalTable();
    } else if (tab === "published") {
      renderProjectPublishedModels();
    }
  }

  function renderProjectMainStage() {
    const welcome = $("tr-empty-welcome");
    const ws = $("tr-project-workspace");
    const detail = trState.activeProjectDetail;
    if (!detail || !detail.project) {
      welcome?.classList.remove("hidden");
      ws?.classList.add("hidden");
      return;
    }
    welcome?.classList.add("hidden");
    ws?.classList.remove("hidden");

    const proj = detail.project;
    const ss = detail.sample_set;
    const runs = Array.isArray(detail.runs) ? detail.runs : [];
    const pubModels = Array.isArray(detail.published_models) ? detail.published_models : [];

    const badge = $("tr-proj-task-badge");
    if (badge) {
      badge.className = `ds-proj-task-badge is-${proj.task_type}`;
      badge.textContent = TASK_LABELS[proj.task_type] || proj.task_type;
    }
    if ($("tr-proj-title")) $("tr-proj-title").textContent = proj.name;
    if ($("tr-proj-code")) $("tr-proj-code").textContent = proj.code;
    if ($("tr-proj-desc")) $("tr-proj-desc").textContent = proj.description || "";

    const bestPill = $("tr-proj-best-pill");
    if (bestPill) {
      if (proj.best_metric_value != null) {
        bestPill.textContent = `最佳 ${proj.best_metric_name || "精度"}: ${Number(
          proj.best_metric_value
        ).toFixed(2)}%`;
        bestPill.classList.remove("hidden");
      } else {
        bestPill.classList.add("hidden");
      }
    }

    const ssInfo = $("tr-bound-ss-info");
    if (ssInfo) {
      if (ss) {
        const ch =
          ss.channel_mode === "multiband_16bit"
            ? `16-bit ${ss.band_count}波段`
            : "8-bit RGB";
        ssInfo.textContent = `${ss.name} (${ss.code} · v${ss.version} · ${ss.patch_count} 切片 · ${ch} · ${ss.storage_path})`;
      } else {
        ssInfo.textContent = "未绑定样本集（请点击右侧按钮绑定已授权样本集）";
      }
    }

    if ($("tr-exp-pub-count")) $("tr-exp-pub-count").textContent = String(pubModels.length);

    const curRun = runs.find((r) => r.run_id === trState.selectedRunId) || runs[0] || null;
    const isRunning =
      curRun && (curRun.status === "RUNNING" || curRun.status === "QUEUED" || curRun.status === "STOPPING");
    $("btn-tr-stop-run")?.classList.toggle("hidden", !isRunning);
    if ($("btn-tr-stop-run")) {
      $("btn-tr-stop-run").disabled = curRun?.status === "STOPPING";
    }
    if ($("btn-tr-open-publish")) {
      const canPub = Boolean(curRun && (curRun.best_checkpoint_path || curRun.last_checkpoint_path));
      $("btn-tr-open-publish").disabled = !canPub;
    }

    renderRunsStrip(runs);
    if (trState.expTab === "monitor") renderSelectedRunMonitor();
    else if (trState.expTab === "eval") renderSelectedRunEvalTable();
    else if (trState.expTab === "launch") renderLaunchArchCards();
    else if (trState.expTab === "published") renderProjectPublishedModels();
  }

  function renderRunsStrip(runs) {
    const strip = $("tr-runs-strip");
    if (!strip) return;
    if (runs.length === 0) {
      strip.innerHTML = "";
      return;
    }
    strip.innerHTML = runs
      .map((r) => {
        const on = r.run_id === trState.selectedRunId;
        const mStr =
          r.best_metric_value != null ? ` · ${r.primary_metric_name} ${r.best_metric_value.toFixed(1)}%` : "";
        return `
          <button type="button" class="tr-run-pill ${on ? "active" : ""}" data-run-id="${escapeHtml(
            r.run_id
          )}">
            <span>Run #${r.run_number}</span>
            <code translate="no">${escapeHtml(r.arch_id)}</code>
            ${runStatusBadgeHtml(r.status)}
            <span>${escapeHtml(mStr)}</span>
          </button>
        `;
      })
      .join("");

    strip.querySelectorAll("[data-run-id]").forEach((btn) => {
      btn.addEventListener("click", () => {
        trState.selectedRunId = btn.dataset.runId;
        renderProjectMainStage();
      });
    });
  }

  function getSelectedRun() {
    const runs = trState.activeProjectDetail?.runs || [];
    return runs.find((r) => r.run_id === trState.selectedRunId) || runs[0] || null;
  }

  function renderSelectedRunMonitor() {
    const run = getSelectedRun();
    const emptyEl = $("tr-monitor-empty");
    const contentEl = $("tr-monitor-content");
    if (!run) {
      emptyEl?.classList.remove("hidden");
      contentEl?.classList.add("hidden");
      return;
    }
    emptyEl?.classList.add("hidden");
    contentEl?.classList.remove("hidden");

    $("tr-kpi-status") && ($("tr-kpi-status").textContent = RUN_STATUS_LABELS[run.status] || run.status);
    $("tr-kpi-arch") &&
      ($("tr-kpi-arch").textContent = `${run.arch_id} · ${run.sample_set_code_ver || "样本集"}`);
    $("tr-kpi-epoch") && ($("tr-kpi-epoch").textContent = `${run.current_epoch} / ${run.total_epochs} Epochs`);

    let etaText = "--";
    if (run.status === "QUEUED") etaText = "排队等待 ib-modules 容器认领…";
    else if (run.status === "RUNNING" && run.eta_seconds != null) {
      const m = Math.floor(run.eta_seconds / 60);
      const s = run.eta_seconds % 60;
      etaText = `预计剩余 ${m > 0 ? `${m}分` : ""}${s}秒`;
    } else if (run.status === "COMPLETED") etaText = "训练已完成，权重已落盘";
    else if (run.status === "STOPPED") etaText = "已响应停止指令";
    else if (run.status === "FAILED") etaText = "运行失败";
    $("tr-kpi-eta") && ($("tr-kpi-eta").textContent = etaText);

    $("tr-kpi-metric-label") &&
      ($("tr-kpi-metric-label").textContent = `最佳验证精度 (${run.primary_metric_name})`);
    $("tr-kpi-metric") &&
      ($("tr-kpi-metric").textContent =
        run.best_metric_value != null ? `${Number(run.best_metric_value).toFixed(2)}%` : "--");
    $("tr-kpi-best-ep") &&
      ($("tr-kpi-best-ep").textContent = run.best_epoch ? `出现在第 ${run.best_epoch} 轮` : "--");

    const tl = run.latest_train_loss != null ? Number(run.latest_train_loss).toFixed(4) : "--";
    const vl = run.latest_val_loss != null ? Number(run.latest_val_loss).toFixed(4) : "--";
    $("tr-kpi-loss") && ($("tr-kpi-loss").textContent = `${tl} / ${vl}`);
    const hist = Array.isArray(run.metrics_history) ? run.metrics_history : [];
    const lastLr = hist.length > 0 ? hist[hist.length - 1].lr : run.hyperparams?.lr;
    $("tr-kpi-lr") && ($("tr-kpi-lr").textContent = `LR: ${lastLr != null ? lastLr : "--"}`);

    $("tr-kpi-worker") && ($("tr-kpi-worker").textContent = run.worker_id || "待分配容器");
    const vramTxt = run.vram_used_mb ? `峰值显存 ${run.vram_used_mb} MiB` : run.gpu_info || "--";
    $("tr-kpi-vram") && ($("tr-kpi-vram").textContent = vramTxt);

    const pct = Math.max(0, Math.min(100, Number(run.progress_pct) || 0));
    if ($("tr-progress-fill")) $("tr-progress-fill").style.width = `${pct}%`;
    if ($("tr-progress-text")) $("tr-progress-text").textContent = `${pct.toFixed(1)}%`;

    const errBanner = $("tr-run-error-banner");
    if (errBanner) {
      if (run.error_message) {
        errBanner.textContent = `训练异常: ${run.error_message}`;
        errBanner.classList.remove("hidden");
      } else {
        errBanner.classList.add("hidden");
      }
    }

    $("tr-chart-metric-title") &&
      ($("tr-chart-metric-title").textContent = `验证集 ${run.primary_metric_name} 收敛曲线`);
    $("tr-chart-metric-legend") &&
      ($("tr-chart-metric-legend").innerHTML = `<i class="lg-metric"></i>${escapeHtml(
        run.primary_metric_name
      )} (%)`);

    drawLossCanvas($("tr-canvas-loss"), hist, run.total_epochs);
    drawMetricCanvas($("tr-canvas-metric"), hist, run.total_epochs, run.primary_metric_name);

    // Previews Gallery
    const gal = $("tr-previews-gallery");
    if (gal) {
      const files = Array.isArray(run.preview_images) ? run.preview_images : [];
      if (files.length === 0) {
        gal.innerHTML = `<div class="muted-text" style="padding: 8px 0">等待首轮验证完成后生成对比预览图…</div>`;
      } else {
        const cacheKey = run.current_epoch || 0;
        gal.innerHTML = files
          .map((fn) => {
            const url = `/api/v1/training/runs/${encodeURIComponent(
              run.run_id
            )}/previews/${encodeURIComponent(fn)}?ep=${cacheKey}`;
            const tag = fn === "best.webp" ? "最佳权重预测对比 (best.webp)" : fn;
            return `
              <div class="tr-preview-item" data-zoom-url="${escapeHtml(url)}" data-zoom-title="${escapeHtml(
                tag
              )}">
                <img src="${escapeHtml(url)}" alt="${escapeHtml(tag)}" loading="lazy" />
                <div class="tr-preview-caption">
                  <span>${escapeHtml(tag)}</span>
                  <span>点击放大</span>
                </div>
              </div>
            `;
          })
          .join("");
        gal.querySelectorAll(".tr-preview-item").forEach((card) => {
          card.addEventListener("click", () => {
            if ($("img-tr-preview-zoom")) $("img-tr-preview-zoom").src = card.dataset.zoomUrl;
            if ($("modal-tr-preview-zoom-title")) {
              $("modal-tr-preview-zoom-title").textContent = `验证集对比预览 — ${card.dataset.zoomTitle}`;
            }
            openModal("modal-tr-preview-zoom");
          });
        });
      }
    }

    const logEl = $("tr-log-terminal");
    if (logEl) {
      logEl.textContent = run.log_tail || "等待训练容器输出日志…";
      logEl.scrollTop = logEl.scrollHeight;
    }
  }

  function drawLossCanvas(canvas, history, totalEpochs) {
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth || 520;
    const h = canvas.clientHeight || 200;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    const g = canvas.getContext("2d");
    g.scale(dpr, dpr);
    g.clearRect(0, 0, w, h);

    const isLight = document.documentElement.getAttribute("data-theme") === "light";
    const gridCol = isLight ? "rgba(31, 35, 40, 0.1)" : "rgba(240, 246, 252, 0.1)";
    const txtCol = isLight ? "#59636e" : "#8b949e";

    const padL = 44;
    const padR = 14;
    const padT = 14;
    const padB = 26;
    const pw = Math.max(20, w - padL - padR);
    const ph = Math.max(20, h - padT - padB);

    if (!history || history.length === 0) {
      g.fillStyle = txtCol;
      g.font = '12px "ImageBotIosevka", "Iosevka Term", "PingFang SC", "Noto Sans CJK SC", sans-serif';
      g.fillText("等待首个 Epoch 完成后绘制收敛曲线…", padL + 20, padT + ph / 2);
      return;
    }

    const vals = [];
    history.forEach((pt) => {
      if (Number.isFinite(pt.train_loss)) vals.push(pt.train_loss);
      if (Number.isFinite(pt.val_loss)) vals.push(pt.val_loss);
    });
    const maxV = Math.max(0.1, ...(vals.length ? vals : [1.0])) * 1.1;
    const maxEp = Math.max(totalEpochs || 1, history[history.length - 1].epoch || 1, 2);

    g.strokeStyle = gridCol;
    g.lineWidth = 1;
    g.font = '10.5px "ImageBotIosevka", "Iosevka Term", ui-monospace, monospace';
    g.fillStyle = txtCol;
    for (let i = 0; i <= 4; i++) {
      const y = padT + (ph * i) / 4;
      g.beginPath();
      g.moveTo(padL, y);
      g.lineTo(padL + pw, y);
      g.stroke();
      const v = maxV * (1 - i / 4);
      g.fillText(v.toFixed(2), 4, y + 3.5);
    }
    g.fillText("Ep 1", padL, h - 6);
    g.fillText(`Ep ${maxEp}`, padL + pw - 34, h - 6);

    const plotLine = (key, color) => {
      g.strokeStyle = color;
      g.lineWidth = 2;
      g.beginPath();
      let started = false;
      history.forEach((pt) => {
        const val = Number(pt[key]);
        if (!Number.isFinite(val)) return;
        const x = padL + ((pt.epoch - 1) / Math.max(1, maxEp - 1)) * pw;
        const y = padT + ph - (Math.min(maxV, Math.max(0, val)) / maxV) * ph;
        if (!started) {
          g.moveTo(x, y);
          started = true;
        } else {
          g.lineTo(x, y);
        }
      });
      g.stroke();
      g.fillStyle = color;
      history.forEach((pt) => {
        const val = Number(pt[key]);
        if (!Number.isFinite(val)) return;
        const x = padL + ((pt.epoch - 1) / Math.max(1, maxEp - 1)) * pw;
        const y = padT + ph - (Math.min(maxV, Math.max(0, val)) / maxV) * ph;
        g.fillRect(x - 2, y - 2, 4, 4);
      });
    };

    plotLine("train_loss", "#2f81f7");
    plotLine("val_loss", "#d29922");
  }

  function drawMetricCanvas(canvas, history, totalEpochs, metricName) {
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth || 520;
    const h = canvas.clientHeight || 200;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    const g = canvas.getContext("2d");
    g.scale(dpr, dpr);
    g.clearRect(0, 0, w, h);

    const isLight = document.documentElement.getAttribute("data-theme") === "light";
    const gridCol = isLight ? "rgba(31, 35, 40, 0.1)" : "rgba(240, 246, 252, 0.1)";
    const txtCol = isLight ? "#59636e" : "#8b949e";

    const padL = 44;
    const padR = 14;
    const padT = 14;
    const padB = 26;
    const pw = Math.max(20, w - padL - padR);
    const ph = Math.max(20, h - padT - padB);

    if (!history || history.length === 0) {
      g.fillStyle = txtCol;
      g.font = '12px "ImageBotIosevka", "Iosevka Term", "PingFang SC", "Noto Sans CJK SC", sans-serif';
      g.fillText(`等待首个 Epoch 评估 ${metricName || "精度"}…`, padL + 20, padT + ph / 2);
      return;
    }

    const maxEp = Math.max(totalEpochs || 1, history[history.length - 1].epoch || 1, 2);
    g.strokeStyle = gridCol;
    g.lineWidth = 1;
    g.font = '10.5px "ImageBotIosevka", "Iosevka Term", ui-monospace, monospace';
    g.fillStyle = txtCol;
    for (let i = 0; i <= 4; i++) {
      const y = padT + (ph * i) / 4;
      g.beginPath();
      g.moveTo(padL, y);
      g.lineTo(padL + pw, y);
      g.stroke();
      g.fillText(`${100 - i * 25}%`, 4, y + 3.5);
    }
    g.fillText("Ep 1", padL, h - 6);
    g.fillText(`Ep ${maxEp}`, padL + pw - 34, h - 6);

    g.strokeStyle = "#2da44e";
    g.lineWidth = 2.2;
    g.beginPath();
    let started = false;
    history.forEach((pt) => {
      const val = Number(pt.metric);
      if (!Number.isFinite(val)) return;
      const x = padL + ((pt.epoch - 1) / Math.max(1, maxEp - 1)) * pw;
      const y = padT + ph - (Math.min(100, Math.max(0, val)) / 100) * ph;
      if (!started) {
        g.moveTo(x, y);
        started = true;
      } else {
        g.lineTo(x, y);
      }
    });
    g.stroke();
    g.fillStyle = "#2da44e";
    history.forEach((pt) => {
      const val = Number(pt.metric);
      if (!Number.isFinite(val)) return;
      const x = padL + ((pt.epoch - 1) / Math.max(1, maxEp - 1)) * pw;
      const y = padT + ph - (Math.min(100, Math.max(0, val)) / 100) * ph;
      g.fillRect(x - 2.5, y - 2.5, 5, 5);
    });
  }

  function renderSelectedRunEvalTable() {
    const run = getSelectedRun();
    const wrap = $("tr-eval-table-wrap");
    const sum = $("tr-eval-summary");
    if (!wrap) return;
    const rep = run?.eval_report;
    const rows = Array.isArray(rep?.per_class) ? rep.per_class : [];
    if (!run || rows.length === 0) {
      if (sum) sum.textContent = "";
      wrap.innerHTML = `<div class="empty-hint">待训练实验产生验证评估报告后在此展示逐类 IoU / F1 / AP50 明细。</div>`;
      return;
    }
    if (sum) {
      sum.textContent = `Run #${run.run_number} (${run.arch_id}) · ${run.primary_metric_name}: ${
        rep.primary_value ?? run.best_metric_value ?? "--"
      }%${rep.oa != null ? ` · 总体精度 OA: ${rep.oa}%` : ""}`;
    }

    const isDet = run.task_type === "detection";
    const isCls = run.task_type === "classification";

    wrap.innerHTML = `
      <table class="tr-eval-table">
        <thead>
          <tr>
            <th>训练索引</th>
            <th>遥感类别名称</th>
            ${isDet ? "<th>AP@0.50 (%)</th>" : isCls ? "" : "<th>IoU (%)</th>"}
            <th>Precision (%)</th>
            <th>Recall (%)</th>
            ${isDet ? "<th>真值目标数</th>" : "<th>F1 (%)</th>"}
            ${!isDet ? `<th>${isCls ? "验证切片数" : "验证像素数"}</th>` : ""}
          </tr>
        </thead>
        <tbody>
          ${rows
            .map(
              (r) => `
            <tr>
              <td class="mono-text">#${r.train_index} (ID:${r.class_id ?? r.train_index})</td>
              <td><span class="tr-color-swatch" style="background:${escapeHtml(
                r.color || "#1f6feb"
              )}"></span><strong>${escapeHtml(r.name)}</strong></td>
              ${
                isDet
                  ? `<td class="mono-text">${r.ap50 ?? "--"}%</td>`
                  : isCls
                    ? ""
                    : `<td class="mono-text">${r.iou ?? "--"}%</td>`
              }
              <td class="mono-text">${r.precision ?? "--"}%</td>
              <td class="mono-text">${r.recall ?? "--"}%</td>
              ${
                isDet
                  ? `<td class="mono-text">${r.gt_instances ?? "--"}</td>`
                  : `<td class="mono-text">${r.f1 ?? "--"}%</td>`
              }
              ${
                !isDet
                  ? `<td class="mono-text">${r.support ?? r.support_pixels ?? "--"}</td>`
                  : ""
              }
            </tr>
          `
            )
            .join("")}
        </tbody>
      </table>
    `;
  }

  function renderLaunchArchCards() {
    const proj = trState.activeProjectDetail?.project;
    const ss = trState.activeProjectDetail?.sample_set;
    const grid = $("tr-arch-cards-grid");
    if (!proj || !grid) return;

    const matching = trState.architectures.filter((a) => a.task_type === proj.task_type);
    if (!trState.selectedArchId || !matching.some((a) => a.arch_id === trState.selectedArchId)) {
      const defArch =
        matching.find((a) => a.arch_id === proj.default_arch_id) || matching[0] || null;
      if (defArch) {
        trState.selectedArchId = defArch.arch_id;
        applyArchRecommendedHyperparams(defArch);
      }
    }

    if ($("tr-arch-match-hint")) {
      $("tr-arch-match-hint").textContent = `当前任务分类：${
        TASK_LABELS[proj.task_type] || proj.task_type
      }（共 ${matching.length} 款主流遥感模型架构）`;
    }

    if ($("tr-launch-ss-check")) {
      $("tr-launch-ss-check").textContent = ss
        ? `将使用已授权样本集：${ss.name} (v${ss.version} · ${ss.patch_count} 切片 · ${
            ss.channel_mode === "multiband_16bit" ? `16-bit ${ss.band_count}波段` : "8-bit RGB"
          })`
        : "⚠ 当前项目尚未绑定训练样本集，请先点击顶部「选择 / 更换样本集」";
    }

    grid.innerHTML = matching
      .map((a) => {
        const sel = a.arch_id === trState.selectedArchId;
        const tags = (a.tags || [])
          .map((t) => `<span class="tr-badge">${escapeHtml(t)}</span>`)
          .join("");
        return `
          <div class="tr-arch-card ${sel ? "selected" : ""}" data-arch-id="${escapeHtml(a.arch_id)}">
            <div class="tr-arch-card-head">
              <strong>${escapeHtml(a.name)}</strong>
              <code class="mono-text" translate="no">${escapeHtml(a.arch_id)}</code>
            </div>
            <div class="tr-arch-tags">
              ${tags}
              <span class="tr-badge">显存 ≥ ${a.min_vram_gb} GB</span>
              <span class="tr-badge">指标: ${escapeHtml(a.primary_metric)}</span>
            </div>
            <p class="tr-arch-desc">${escapeHtml(a.summary)}</p>
          </div>
        `;
      })
      .join("");

    const byId = new Map(matching.map((a) => [a.arch_id, a]));
    grid.querySelectorAll("[data-arch-id]").forEach((card) => {
      card.addEventListener("click", () => {
        const spec = byId.get(card.dataset.archId);
        if (!spec) return;
        trState.selectedArchId = spec.arch_id;
        applyArchRecommendedHyperparams(spec);
        renderLaunchArchCards();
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

  function renderProjectPublishedModels() {
    const wrap = $("tr-proj-published-list");
    if (!wrap) return;
    const models = trState.activeProjectDetail?.published_models || [];
    if (models.length === 0) {
      wrap.innerHTML = `<div class="empty-hint">本项目暂未发布 AI 模型版本。在实验完成后点击右上角「发布为 AI 模型」即可固化上线。</div>`;
      return;
    }
    wrap.innerHTML = models
      .map((m) => {
        const bestVal = m.metrics_summary?.best_metric_value;
        const bestName = m.metrics_summary?.primary_metric_name || "精度";
        return `
          <div class="tr-side-item" style="cursor: default">
            <div class="tr-side-item-head">
              ${taskBadgeHtml(m.task_type)}
              <span class="tr-side-item-title">${escapeHtml(m.name)}</span>
              <code translate="no">${escapeHtml(m.code)}:${escapeHtml(m.version)}</code>
              ${
                bestVal != null
                  ? `<span class="tr-badge is-ok">${escapeHtml(bestName)} ${Number(bestVal).toFixed(
                      2
                    )}%</span>`
                  : ""
              }
            </div>
            <div class="tr-side-item-meta">
              <span>架构: <code translate="no">${escapeHtml(m.arch_id)}</code></span>
              <span>来源实验: Run #${m.training_run_number || "-"}</span>
              <span>状态: ${m.status === "ACTIVE" ? "在线可用" : "已归档"}</span>
            </div>
            <div class="tr-side-item-path">共享模型包: ${escapeHtml(m.weights_path)}</div>
          </div>
        `;
      })
      .join("");
  }

  // ---------------------------------------------------------------------------
  // 4. 模态框交互：新建/编辑模型项目、带搜索的已授权样本集选择、样本集授权管理、发布模型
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
      taskSel.value = proj.task_type || "segmentation";
      taskSel.disabled = true;
      populateFormArchOptions(proj.task_type, proj.default_arch_id);
      $("inp-tr-proj-ss-id").value = proj.sample_set_id || "";
      $("inp-tr-proj-ss-display").value = proj.sample_set_name
        ? `${proj.sample_set_name} (v${proj.sample_set_version || 1})`
        : "";
      $("inp-tr-proj-desc").value = proj.description || "";
      $("chk-tr-proj-public").checked = Boolean(proj.is_public);
      $("btn-tr-proj-delete")?.classList.remove("hidden");
    } else {
      const initTask = prebindSampleSet?.task_type || "segmentation";
      $("inp-tr-proj-name").value = prebindSampleSet ? `${prebindSampleSet.name} 训练项目` : "";
      codeInp.value = prebindSampleSet ? `${prebindSampleSet.code}-model` : "";
      codeInp.disabled = false;
      taskSel.value = initTask;
      taskSel.disabled = false;
      populateFormArchOptions(initTask, null);
      $("inp-tr-proj-ss-id").value = prebindSampleSet ? prebindSampleSet.sample_set_id : "";
      $("inp-tr-proj-ss-display").value = prebindSampleSet
        ? `${prebindSampleSet.name} (${prebindSampleSet.code} · v${prebindSampleSet.version})`
        : "";
      $("inp-tr-proj-desc").value = "";
      $("chk-tr-proj-public").checked = true;
      $("btn-tr-proj-delete")?.classList.add("hidden");
    }

    openModal("modal-tr-project");
    if (document.querySelector(".tab.active")?.dataset.tab !== "training") {
      switchTab("training");
    }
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
              <span>${escapeHtml(formatBytes(s.total_size_bytes ?? s.total_bytes))}</span>
              <span>创建人: ${escapeHtml(s.created_by)}</span>
            </div>
            <div class="tr-side-item-path">共享目录: ${escapeHtml(s.storage_path)}</div>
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
          showToast(`样本集「${ss.name}」为私有，请联系创建人 (${ss.created_by}) 在样本集授权管理中授予引用权限`);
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
            showToast(`已绑定训练样本集：${ss.name} (v${ss.version})`);
            await refreshTrainingWorkspace({ silent: true });
          } catch (err) {
            showToast(err.message);
          }
        }
      });
    });
  }

  async function openSampleSetGrantsModal(ss) {
    if (!requireLogin()) return;
    trState.activeGrantSampleSet = ss;
    if ($("ss-grants-summary")) {
      $("ss-grants-summary").innerHTML =
        `<div>${taskBadgeHtml(ss.task_type)} <strong style="margin-left:6px">${escapeHtml(
          ss.name
        )}</strong> <code translate="no">${escapeHtml(ss.code)}_v${ss.version}</code></div>` +
        `<div class="mono-text muted-text" style="margin-top:4px;font-size:11.5px">服务器共享存储路径: ${escapeHtml(
          ss.storage_path
        )} (${ss.patch_count} 切片 · ${escapeHtml(formatBytes(ss.total_size_bytes ?? ss.total_bytes))})</div>`;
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
                  `<option value="${escapeHtml(p.training_project_id)}">${escapeHtml(p.name)} (${escapeHtml(
                    p.code
                  )})</option>`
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
      if (grants.length === 0) {
        wrap.innerHTML = `<div class="empty-hint" style="padding:14px">暂无单独授权记录（仅创建人与管理员可直接引用）。</div>`;
        return;
      }
      wrap.innerHTML = grants
        .map((g) => {
          const gType = g.grant_type || g.grantee_type;
          const who =
            gType === "TRAINING_PROJECT"
              ? `训练项目：${escapeHtml(g.grantee_project_name || g.grantee_project_code || g.grantee_project_id || "")}`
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

  // ---------------------------------------------------------------------------
  // 5. 样本工程 -> 生成样本集 (落盘共享目录) & 动态注入已发布 AI 模型列表
  // ---------------------------------------------------------------------------

  async function generateSampleSetFromActiveSampleProject() {
    if (!requireLogin()) return;
    const proj = state.activeSampleProject;
    if (!proj) {
      showToast("请先在「样本工程」视图中打开一个样本工程后再生成持久样本集（单数据集可直接点击左侧仅下载临时 ZIP）");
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
          ? `样本集「${ss.name} (v${ss.version})」已写入共享目录，共 ${ss.patch_count} 组切片！`
          : `样本集「${name}」已提交后台切分生成，请在「模型训练 → 样本集库」查看进度`
      );
      switchTab("training");
      switchSideSubtab("sample-sets");
      await refreshTrainingWorkspace({ silent: true });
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
        (m) => m.status === "ACTIVE" && m.source_kind === "TRAINED" && (!taskType || m.task_type === taskType)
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

  // ---------------------------------------------------------------------------
  // 6. 数据集「AI 全图解译」模态框
  // ---------------------------------------------------------------------------

  async function openDatasetAiInferModal() {
    if (!requireLogin()) return;
    const dsCode = state.activeMosaicDatasetCode;
    if (!dsCode) {
      showToast("请先打开一个数据集");
      return;
    }
    $("ds-ai-infer-err")?.classList.add("hidden");
    if ($("ds-ai-infer-summary")) {
      $("ds-ai-infer-summary").innerHTML = `<div>目标数据集：<strong>${escapeHtml(
        state.activeMosaicDatasetName || dsCode
      )}</strong> <code translate="no">${escapeHtml(dsCode)}</code></div>`;
    }

    try {
      const data = await apiJson("/api/v1/ai-models");
      const activeModels = (Array.isArray(data.models) ? data.models : []).filter(
        (m) => m.status === "ACTIVE"
      );
      // Put user-trained models first!
      activeModels.sort((a, b) => (a.source_kind === "TRAINED" ? -1 : 1) - (b.source_kind === "TRAINED" ? -1 : 1));
      trState.aiModels = activeModels;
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
      }

      const t2Sel = $("sel-ds-ai-infer-t2");
      if (t2Sel) {
        const allDs = Array.isArray(state.modelDatasets) ? state.modelDatasets : [];
        t2Sel.innerHTML = allDs
          .filter((d) => d.code !== dsCode)
          .map(
            (d) => `<option value="${escapeHtml(d.code)}">${escapeHtml(d.name)} (${escapeHtml(d.code)})</option>`
          )
          .join("");
      }
      syncDatasetInferT2Visibility();
      openModal("modal-ds-ai-infer");
    } catch (err) {
      showToast(`加载可用 AI 模型列表失败: ${err.message}`);
    }
  }

  function syncDatasetInferT2Visibility() {
    const sel = $("sel-ds-ai-infer-model");
    const opt = sel?.selectedOptions?.[0];
    const isCd = opt?.dataset?.task === "change_detection";
    $("wrap-ds-ai-infer-t2")?.classList.toggle("hidden", !isCd);
  }

  // ---------------------------------------------------------------------------
  // 7. 事件绑定
  // ---------------------------------------------------------------------------

  function bindTrainingEvents() {
    if (trState.initialized) return;
    trState.initialized = true;

    document.querySelectorAll("[data-tr-subtab]").forEach((btn) => {
      btn.addEventListener("click", () => switchSideSubtab(btn.dataset.trSubtab));
    });
    document.querySelectorAll("[data-tr-exp-tab]").forEach((btn) => {
      btn.addEventListener("click", () => switchExpTab(btn.dataset.trExpTab));
    });

    $("inp-tr-proj-search")?.addEventListener("input", renderProjectsList);
    $("sel-tr-proj-task")?.addEventListener("change", renderProjectsList);
    $("inp-tr-ss-search")?.addEventListener("input", renderSampleSetsList);
    $("sel-tr-ss-task")?.addEventListener("change", renderSampleSetsList);
    $("inp-tr-model-search")?.addEventListener("input", renderAiModelsList);
    $("sel-tr-model-task")?.addEventListener("change", renderAiModelsList);

    $("btn-tr-refresh-ss")?.addEventListener("click", () => refreshTrainingWorkspace({ silent: false }));
    $("btn-tr-refresh-models")?.addEventListener("click", () => refreshTrainingWorkspace({ silent: false }));

    $("btn-tr-new-project")?.addEventListener("click", () => openTrainingProjectModal("create"));
    $("btn-tr-welcome-create")?.addEventListener("click", () => openTrainingProjectModal("create"));
    $("btn-tr-edit-project")?.addEventListener("click", () => {
      const p = trState.activeProjectDetail?.project;
      if (p) openTrainingProjectModal("edit", p);
    });

    $("sel-tr-proj-form-task")?.addEventListener("change", (e) => {
      populateFormArchOptions(e.target.value, null);
      $("inp-tr-proj-ss-id").value = "";
      $("inp-tr-proj-ss-display").value = "";
    });

    $("btn-tr-proj-pick-ss")?.addEventListener("click", () => {
      const t = $("sel-tr-proj-form-task")?.value || "segmentation";
      openAuthorizedSampleSetPicker("project-form", t);
    });

    $("btn-tr-bind-sample-set")?.addEventListener("click", () => {
      const p = trState.activeProjectDetail?.project;
      if (p) openAuthorizedSampleSetPicker("active-project", p.task_type);
    });

    $("inp-tr-ss-picker-query")?.addEventListener("input", renderAuthorizedSampleSetPickerList);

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
        const isPublic = $("chk-tr-proj-public").checked;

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
                is_public: isPublic,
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
              is_public: isPublic,
            },
          });
          trState.activeProjectId = res.project?.training_project_id || null;
          showToast(`已创建模型训练项目「${name}」`);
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

    $("btn-tr-goto-launch")?.addEventListener("click", () => switchExpTab("launch"));

    $("btn-tr-submit-run")?.addEventListener("click", async () => {
      if (!requireLogin()) return;
      const proj = trState.activeProjectDetail?.project;
      if (!proj) return;
      if (!proj.sample_set_id) {
        showToast("请先为当前模型训练项目绑定一个已授权的样本集");
        openAuthorizedSampleSetPicker("active-project", proj.task_type);
        return;
      }
      const archId = trState.selectedArchId || proj.default_arch_id;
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
              arch_id: archId,
              sample_set_id: proj.sample_set_id,
              hyperparams,
            },
          }
        );
        trState.selectedRunId = res.run?.run_id || null;
        showToast(`训练任务 Run #${res.run?.run_number || ""} 已入队，等待 ib-modules 容器执行`);
        switchExpTab("monitor");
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
        showToast("已向训练容器下发平滑停止指令，将保存最新权重后退出");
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
        title: "删除训练实验记录",
        targetHtml: `<strong>Run #${run.run_number}</strong> <code translate="no">${escapeHtml(
          run.arch_id
        )}</code>`,
        message: "将删除该次训练实验的工作目录、中间权重与验证预览图。",
        confirmLabel: "确认删除",
        danger: true,
      });
      if (!ok) return;
      try {
        await apiJson(`/api/v1/training/runs/${encodeURIComponent(run.run_id)}`, {
          method: "DELETE",
        });
        trState.selectedRunId = null;
        showToast("已删除训练实验记录");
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
        showToast(`已成功发布 AI 模型「${res.model?.name} (${res.model?.version})」！`);
        switchExpTab("published");
        await refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        if (errEl) {
          errEl.textContent = err.message;
          errEl.classList.remove("hidden");
        }
      }
    });

    // Sample Set Grants Modal events
    $("sel-ss-grant-type")?.addEventListener("change", (e) => {
      const isUser = e.target.value === "USER";
      $("sel-ss-grant-project")?.classList.toggle("hidden", isUser);
      $("inp-ss-grant-user")?.classList.toggle("hidden", !isUser);
    });

    $("chk-ss-grant-public")?.addEventListener("change", async (e) => {
      const ss = trState.activeGrantSampleSet;
      if (!ss) return;
      try {
        const res = await apiJson(`/api/v1/model/sample-sets/${encodeURIComponent(ss.sample_set_id)}`, {
          method: "PATCH",
          body: { is_public: e.target.checked },
        });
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
        showToast("已添加样本集引用授权");
        await reloadSampleSetGrantsList(ss.sample_set_id);
        refreshTrainingWorkspace({ silent: true });
      } catch (err) {
        showToast(err.message);
      }
    });

    // Sample Project -> Generate Sample Set
    $("btn-ss-generate-confirm")?.addEventListener("click", generateSampleSetFromActiveSampleProject);

    // Dataset -> AI Whole Mosaic Inference
    $("btn-ds-ai-infer-open")?.addEventListener("click", openDatasetAiInferModal);
    $("sel-ds-ai-infer-model")?.addEventListener("change", syncDatasetInferT2Visibility);

    $("form-ds-ai-infer")?.addEventListener("submit", async (e) => {
      e.preventDefault();
      if (!requireLogin()) return;
      const dsCode = state.activeMosaicDatasetCode;
      if (!dsCode) return;
      const errEl = $("ds-ai-infer-err");
      errEl?.classList.add("hidden");
      const btn = $("btn-ds-ai-infer-submit");
      const origTxt = btn?.textContent || "开始全图解译";
      if (btn) {
        btn.disabled = true;
        btn.textContent = "ib-modules 正在滑窗推理解译…";
      }
      try {
        const sel = $("sel-ds-ai-infer-model");
        const isCd = sel?.selectedOptions?.[0]?.dataset?.task === "change_detection";
        const res = await apiJson(
          `/api/v1/model/datasets/${encodeURIComponent(dsCode)}/ai-infer`,
          {
            method: "POST",
            body: {
              model_id: sel.value,
              compare_dataset_code: isCd ? $("sel-ds-ai-infer-t2").value : undefined,
              threshold: Number($("inp-ds-ai-infer-thresh").value) || 0.45,
              max_tiles: Number($("sel-ds-ai-infer-tiles").value) || 16,
              title: $("inp-ds-ai-infer-title").value.trim() || undefined,
            },
          }
        );
        closeModal("modal-ds-ai-infer");
        showToast(`全图 AI 解译完成，提取 ${res.detected_count ?? 0} 个矢量图斑并已挂载至解译成果！`);
        if (typeof reloadActiveDatasetAssets === "function") {
          await reloadActiveDatasetAssets(dsCode, res.asset?.asset_id);
        }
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
    onTabSwitched(tabName) {
      const isTraining = tabName === "training";
      $("app-shell")?.classList.toggle("mode-training", isTraining);
      $("training-main-stage")?.classList.toggle("hidden", !isTraining);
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
  };
}
