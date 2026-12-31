// =============================================================================
// ImageBot 外部样本集 (ZIP) 导入向导模块 (js/modules/sample_set_import.js)
// =============================================================================

import { $, formatBytes } from "../core/utils.js";

const TASK_LABELS = {
  segmentation: "地物分割",
  detection: "目标检测",
  change_detection: "变化检测",
  classification: "场景分类",
};

export function initSampleSetImportModule(ctx) {
  const { state, openModal, closeModal, showToast, onImported } = ctx;

  let selectedFile = null;
  let uploading = false;

  function resetForm() {
    selectedFile = null;
    uploading = false;
    if ($("inp-ss-import-file")) $("inp-ss-import-file").value = "";
    if ($("inp-ss-import-name")) $("inp-ss-import-name").value = "";
    if ($("inp-ss-import-code")) $("inp-ss-import-code").value = "";
    if ($("sel-ss-import-task")) $("sel-ss-import-task").value = "auto";
    if ($("inp-ss-import-gsd")) $("inp-ss-import-gsd").value = "";
    if ($("inp-ss-import-desc")) $("inp-ss-import-desc").value = "";
    if ($("chk-ss-import-public")) $("chk-ss-import-public").checked = false;
    if ($("ss-import-file-hint")) {
      $("ss-import-file-hint").textContent =
        "最大支持 2 GB · 自动兼容 ImageBot 标准包与常见开源遥感样本目录";
    }
    $("ss-import-progress-wrap")?.classList.add("hidden");
    $("ss-import-error")?.classList.add("hidden");
    if ($("btn-ss-import-submit")) {
      $("btn-ss-import-submit").disabled = false;
      $("btn-ss-import-submit").textContent = "开始导入";
    }
  }

  function applySelectedFile(file) {
    if (!file) return;
    if (!String(file.name || "").toLowerCase().endsWith(".zip")) {
      showToast("请选择 .zip 格式的样本集压缩包");
      return;
    }
    selectedFile = file;
    if ($("ss-import-file-hint")) {
      $("ss-import-file-hint").textContent = `已选择：${file.name}（${formatBytes(file.size)}）`;
    }
    const nameInp = $("inp-ss-import-name");
    if (nameInp && !nameInp.value.trim()) {
      nameInp.value = file.name.replace(/\.zip$/i, "");
    }
    $("ss-import-error")?.classList.add("hidden");
  }

  function openImportModal() {
    if (!state.authenticated) {
      showToast("请先登录账号后再导入外部样本集");
      openModal("modal-login");
      return;
    }
    resetForm();
    openModal("modal-sample-set-import");
  }

  function bindEvents() {
    $("btn-hud-import-sample-set")?.addEventListener("click", openImportModal);
    $("btn-ssb-import-external")?.addEventListener("click", openImportModal);
    $("btn-tr-ss-import-external")?.addEventListener("click", openImportModal);

    const dropzone = $("ss-import-dropzone");
    const fileInput = $("inp-ss-import-file");
    dropzone?.addEventListener("click", () => {
      if (!uploading) fileInput?.click();
    });
    fileInput?.addEventListener("change", () => {
      const f = fileInput.files && fileInput.files[0];
      if (f) applySelectedFile(f);
    });
    dropzone?.addEventListener("dragover", (e) => {
      e.preventDefault();
      dropzone.style.borderColor = "var(--accent)";
    });
    dropzone?.addEventListener("dragleave", () => {
      dropzone.style.borderColor = "";
    });
    dropzone?.addEventListener("drop", (e) => {
      e.preventDefault();
      dropzone.style.borderColor = "";
      if (uploading) return;
      const f = e.dataTransfer?.files?.[0];
      if (f) applySelectedFile(f);
    });

    $("form-ss-import")?.addEventListener("submit", (e) => {
      e.preventDefault();
      if (uploading) return;
      const errEl = $("ss-import-error");
      if (!selectedFile) {
        if (errEl) {
          errEl.textContent = "请先选择要导入的 .zip 样本集压缩包";
          errEl.classList.remove("hidden");
        }
        return;
      }

      uploading = true;
      errEl?.classList.add("hidden");
      const progWrap = $("ss-import-progress-wrap");
      const progLabel = $("ss-import-progress-label");
      const progPct = $("ss-import-progress-pct");
      const progFill = $("ss-import-progress-fill");
      const submitBtn = $("btn-ss-import-submit");

      progWrap?.classList.remove("hidden");
      if (progLabel) progLabel.textContent = "正在上传样本集压缩包…";
      if (progPct) progPct.textContent = "0%";
      if (progFill) progFill.style.width = "0%";
      if (submitBtn) {
        submitBtn.disabled = true;
        submitBtn.textContent = "导入中…";
      }

      const fd = new FormData();
      fd.append("file", selectedFile);
      const name = ($("inp-ss-import-name")?.value || "").trim();
      const code = ($("inp-ss-import-code")?.value || "").trim();
      const task = ($("sel-ss-import-task")?.value || "auto").trim();
      const gsd = ($("inp-ss-import-gsd")?.value || "").trim();
      const desc = ($("inp-ss-import-desc")?.value || "").trim();
      const isPub = Boolean($("chk-ss-import-public")?.checked);
      if (name) fd.append("name", name);
      if (code) fd.append("code", code);
      fd.append("task_type", task);
      if (gsd) fd.append("target_gsd_m", gsd);
      if (desc) fd.append("description", desc);
      fd.append("is_public", isPub ? "true" : "false");

      const xhr = new XMLHttpRequest();
      xhr.open("POST", "/api/v1/model/sample-sets/import", true);
      xhr.withCredentials = true;

      xhr.upload.onprogress = (ev) => {
        if (!ev.lengthComputable) return;
        const pct = Math.min(99, Math.round((ev.loaded / ev.total) * 100));
        if (progPct) progPct.textContent = `${pct}%`;
        if (progFill) progFill.style.width = `${pct}%`;
        if (pct >= 99 && progLabel) {
          progLabel.textContent = "上传完成，正在服务端解压校验并生成标准清单…";
        }
      };

      xhr.onload = async () => {
        uploading = false;
        let data = {};
        try {
          data = JSON.parse(xhr.responseText || "{}");
        } catch {}
        if (xhr.status >= 200 && xhr.status < 300) {
          if (progPct) progPct.textContent = "100%";
          if (progFill) progFill.style.width = "100%";
          const ss = data.sample_set;
          const sum = data.import_summary || {};
          const taskLabel = TASK_LABELS[sum.detected_task_type || ss?.task_type] || ss?.task_type || "";
          showToast(
            `已导入样本集「${ss?.name || name || selectedFile.name}」（${taskLabel} · ${
              sum.patch_count ?? ss?.patch_count ?? 0
            } 切片）`
          );
          closeModal("modal-sample-set-import");
          if (typeof onImported === "function") {
            await onImported(ss);
          }
        } else {
          const msg = data.error || data.message || `导入失败 (HTTP ${xhr.status})`;
          if (errEl) {
            errEl.textContent = msg;
            errEl.classList.remove("hidden");
          }
          progWrap?.classList.add("hidden");
          if (submitBtn) {
            submitBtn.disabled = false;
            submitBtn.textContent = "重新导入";
          }
        }
      };

      xhr.onerror = () => {
        uploading = false;
        if (errEl) {
          errEl.textContent = "网络中断，上传失败，请检查网络连接后重试";
          errEl.classList.remove("hidden");
        }
        progWrap?.classList.add("hidden");
        if (submitBtn) {
          submitBtn.disabled = false;
          submitBtn.textContent = "重新导入";
        }
      };

      xhr.send(fd);
    });
  }

  bindEvents();

  return { openImportModal };
}
