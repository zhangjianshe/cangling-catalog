// =============================================================================
// ImageBot 内置纯 Rust 机器学习辅助样本标注模块 (ml_assist.js)
// - K-Means++ 无监督光谱聚类冷启动选区
// - 32-bin 直方图 CART 随机森林少样本快标 + 置信度实时过滤 + 跨责任格预标/熵排序
// =============================================================================

export function initMlAssistModule(ctx) {
  const {
    state,
    $,
    escapeHtml,
    showToast,
    withSampleProjectQuery,
    activeSampleProjectBodyFields,
    getFocusedGridCellEditStatus,
    fetchSamplesForFocusedGridCell,
    syncEarthVectorScene,
    renderDatasetInspectorSamplesPane,
    updateDatasetSampleAndInferenceTabCounts,
  } = ctx;

  const mlState = {
    open: false,
    tab: "kmeans", // "kmeans" | "rf"
    busy: false,
    imagerySource: "dataset", // "dataset" | "basemap"
    // K-Means
    kmResult: null,
    kmSelectedClusters: new Set(),
    // Random Forest
    rfResult: null,
    rfModelToken: null,
    rfMinConf: 0.55,
    rfSelectedClasses: new Set(),
    rfBatchResults: [],
  };

  function resolveActiveBasemapUrl() {
    if (state.earthBasemapSource === 2 && state.earthCustomBasemap?.url) {
      let u = String(state.earthCustomBasemap.url).trim();
      if (u.includes("{tk}")) {
        u = u.replace(/\{tk\}/g, encodeURIComponent(state.tiandituTk || ""));
      }
      if (/^https?:\/\//i.test(u)) return u;
    }
    if (state.earthBasemapSource === 1) {
      return "https://tile.openstreetmap.org/{z}/{x}/{y}.png";
    }
    return "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}";
  }

  function bingQuadkey(x, y, z) {
    let out = "";
    for (let i = z; i > 0; i--) {
      let digit = 0;
      const mask = 1 << (i - 1);
      if ((x & mask) !== 0) digit += 1;
      if ((y & mask) !== 0) digit += 2;
      out += String(digit);
    }
    return out;
  }

  function lonLatToMercatorTileF64(lon, lat, z) {
    const n = Math.pow(2, z);
    const x = ((lon + 180) / 360) * n;
    const clampedLat = Math.max(-85.05112878, Math.min(85.05112878, lat));
    const latRad = (clampedLat * Math.PI) / 180;
    const y = ((1 - Math.log(Math.tan(latRad) + 1 / Math.cos(latRad)) / Math.PI) * 0.5) * n;
    return [x, y];
  }

  function loadCorsImage(url, timeoutMs = 9000) {
    return new Promise((resolve) => {
      const img = new Image();
      img.crossOrigin = "anonymous";
      let done = false;
      const finish = (val) => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        resolve(val);
      };
      const timer = setTimeout(() => finish(null), timeoutMs);
      img.onload = () => finish(img);
      img.onerror = () => finish(null);
      img.src = url;
    });
  }

  // 方案 A：前端优先通过离屏 Canvas 拼接当前高清底图瓦片并导出 PNG Base64；
  // 若遇跨域 CORS 限制（Tainted Canvas）或拉取失败，返回 null 由服务端自动兜底拉取。
  async function captureBasemapCellPngBase64(bbox4326, maxDim = 512, basemapUrl = null) {
    if (!Array.isArray(bbox4326) || bbox4326.length !== 4) return null;
    const [wLon, sLat, eLon, nLat] = bbox4326.map(Number);
    if (
      !Number.isFinite(wLon) ||
      !Number.isFinite(sLat) ||
      !Number.isFinite(eLon) ||
      !Number.isFinite(nLat) ||
      wLon >= eLon ||
      sLat >= nLat
    ) {
      return null;
    }

    const tpl =
      basemapUrl &&
      /^https?:\/\//i.test(basemapUrl) &&
      ((basemapUrl.includes("{z}") && basemapUrl.includes("{x}") && (basemapUrl.includes("{y}") || basemapUrl.includes("{-y}"))) ||
        basemapUrl.includes("{q}"))
        ? basemapUrl
        : "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}";

    const spanLon = Math.max(1e-7, Math.abs(eLon - wLon));
    const spanLat = Math.max(1e-7, Math.abs(nLat - sLat));
    const midLatCos = Math.max(0.15, Math.abs(Math.cos(((0.5 * (sLat + nLat)) * Math.PI) / 180)));
    const aspect = (spanLon * midLatCos) / spanLat;
    const clampedMax = Math.max(64, Math.min(1024, Math.round(maxDim || 512)));
    const outW = aspect >= 1 ? clampedMax : Math.max(32, Math.min(clampedMax, Math.round(clampedMax * aspect)));
    const outH = aspect >= 1 ? Math.max(32, Math.min(clampedMax, Math.round(clampedMax / aspect))) : clampedMax;

    let bestZ = 12;
    for (let z = 18; z >= 12; z--) {
      const [fx0, fy0] = lonLatToMercatorTileF64(wLon, nLat, z);
      const [fx1, fy1] = lonLatToMercatorTileF64(eLon, sLat, z);
      const nx = Math.floor(Math.max(0, fx1)) - Math.floor(Math.max(0, fx0)) + 1;
      const ny = Math.floor(Math.max(0, fy1)) - Math.floor(Math.max(0, fy0)) + 1;
      if (nx <= 6 && ny <= 6) {
        bestZ = z;
        break;
      }
    }

    const [fx0, fy0] = lonLatToMercatorTileF64(wLon, nLat, bestZ);
    const [fx1, fy1] = lonLatToMercatorTileF64(eLon, sLat, bestZ);
    const maxTile = Math.pow(2, bestZ) - 1;
    const tx0 = Math.min(maxTile, Math.max(0, Math.floor(fx0)));
    const ty0 = Math.min(maxTile, Math.max(0, Math.floor(fy0)));
    const tx1 = Math.min(maxTile, Math.max(0, Math.floor(fx1)));
    const ty1 = Math.min(maxTile, Math.max(0, Math.floor(fy1)));
    const nx = tx1 - tx0 + 1;
    const ny = ty1 - ty0 + 1;

    const mosaicCanvas = document.createElement("canvas");
    mosaicCanvas.width = nx * 256;
    mosaicCanvas.height = ny * 256;
    const mCtx = mosaicCanvas.getContext("2d");
    if (!mCtx) return null;

    const subs = ["a", "b", "c", "d"];
    const jobs = [];
    for (let ty = ty0; ty <= ty1; ty++) {
      for (let tx = tx0; tx <= tx1; tx++) {
        const sub = subs[(tx + ty) % subs.length];
        const tmsY = maxTile - ty;
        const url = tpl
          .replace(/\{s\}/g, sub)
          .replace(/\{z\}/g, String(bestZ))
          .replace(/\{x\}/g, String(tx))
          .replace(/\{-y\}/g, String(tmsY))
          .replace(/\{y\}/g, String(ty))
          .replace(/\{q\}/g, bingQuadkey(tx, ty, bestZ));
        const dx = (tx - tx0) * 256;
        const dy = (ty - ty0) * 256;
        jobs.push(
          loadCorsImage(url).then((img) => {
            if (!img) return false;
            mCtx.drawImage(img, dx, dy, 256, 256);
            return true;
          })
        );
      }
    }

    const loadedFlags = await Promise.all(jobs);
    const loadedCount = loadedFlags.filter(Boolean).length;
    if (loadedCount === 0) return null;

    const cropX0 = Math.min(mosaicCanvas.width - 1, Math.max(0, Math.floor((fx0 - tx0) * 256)));
    const cropY0 = Math.min(mosaicCanvas.height - 1, Math.max(0, Math.floor((fy0 - ty0) * 256)));
    const cropX1 = Math.min(mosaicCanvas.width, Math.max(cropX0 + 1, Math.ceil((fx1 - tx0) * 256)));
    const cropY1 = Math.min(mosaicCanvas.height, Math.max(cropY0 + 1, Math.ceil((fy1 - ty0) * 256)));

    const outCanvas = document.createElement("canvas");
    outCanvas.width = outW;
    outCanvas.height = outH;
    const oCtx = outCanvas.getContext("2d");
    if (!oCtx) return null;
    oCtx.drawImage(
      mosaicCanvas,
      cropX0,
      cropY0,
      cropX1 - cropX0,
      cropY1 - cropY0,
      0,
      0,
      outW,
      outH
    );

    try {
      return outCanvas.toDataURL("image/png");
    } catch (_corsErr) {
      // 底图未开启 CORS 导致 Canvas 被污染，自动回退至后端拉取
      return null;
    }
  }

  function resolveSensorHint() {
    const scenes = Array.isArray(state.activeMosaicScenes) ? state.activeMosaicScenes : [];
    const tokens = new Set();
    for (const sc of scenes) {
      if (sc?.sensor_type) tokens.add(String(sc.sensor_type));
      if (sc?.satellite_id) tokens.add(String(sc.satellite_id));
    }
    return Array.from(tokens).join(" ");
  }

  function getActiveClassMeta() {
    const cid = Number(state.dsActiveClassId) || 1;
    const hit = (state.dsLabelClasses || []).find((c) => Number(c.id) === cid);
    return (
      hit || {
        id: cid,
        name: `类别 #${cid}`,
        color: "#2da44e",
      }
    );
  }

  function getClassMetaById(cid) {
    const hit = (state.dsLabelClasses || []).find((c) => Number(c.id) === Number(cid));
    return (
      hit || {
        id: Number(cid),
        name: `类别 #${cid}`,
        color: "#0969da",
      }
    );
  }

  function clearPreviewLayers() {
    state.mlAssistPreviewLayers = [];
    syncEarthVectorScene();
  }

  function rebuildPreviewLayers() {
    const layers = [];
    if (mlState.tab === "kmeans" && mlState.kmResult?.featureCollection?.features) {
      const byCluster = new Map();
      for (const f of mlState.kmResult.featureCollection.features) {
        const cid = Number(f?.properties?.cluster_id ?? -1);
        if (cid < 0) continue;
        if (!byCluster.has(cid)) byCluster.set(cid, []);
        byCluster.get(cid).push(f);
      }
      const anySelected = mlState.kmSelectedClusters.size > 0;
      for (const cl of mlState.kmResult.clusters || []) {
        const feats = byCluster.get(cl.cluster_id) || [];
        if (feats.length === 0) continue;
        const selected = mlState.kmSelectedClusters.has(cl.cluster_id);
        layers.push({
          path: `ml-km-c${cl.cluster_id}`,
          color: cl.color_hex || "#2da44e",
          width: selected ? 2.4 : 1.1,
          fillOpacity: selected ? 0.36 : anySelected ? 0.05 : 0.18,
          geojson: { type: "FeatureCollection", features: feats },
        });
      }
    } else if (mlState.tab === "rf" && mlState.rfResult?.featureCollection?.features) {
      const byClass = new Map();
      for (const f of mlState.rfResult.featureCollection.features) {
        const cid = Number(f?.properties?.class_id ?? 0);
        const conf = Number(f?.properties?.confidence ?? 1.0);
        if (!mlState.rfSelectedClasses.has(cid)) continue;
        if (conf < mlState.rfMinConf) continue;
        if (!byClass.has(cid)) byClass.set(cid, []);
        byClass.get(cid).push(f);
      }
      for (const [cid, feats] of byClass.entries()) {
        const meta = getClassMetaById(cid);
        layers.push({
          path: `ml-rf-cls-${cid}`,
          color: meta.color || "#0969da",
          width: 2.1,
          fillOpacity: 0.30,
          geojson: { type: "FeatureCollection", features: feats },
        });
      }
    }
    state.mlAssistPreviewLayers = layers;
    syncEarthVectorScene();
  }

  function renderPanel() {
    const card = $("map-ml-assist-card");
    if (!card) return;
    card.classList.toggle("hidden", !mlState.open);
    if (!mlState.open) return;

    card.querySelectorAll("[data-ml-tab]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.mlTab === mlState.tab);
    });
    $("ml-pane-kmeans")?.classList.toggle("hidden", mlState.tab !== "kmeans");
    $("ml-pane-rf")?.classList.toggle("hidden", mlState.tab !== "rf");

    const editSt = getFocusedGridCellEditStatus();
    const cellTag = $("ml-assist-cell-badge");
    if (cellTag) {
      cellTag.textContent = editSt.cell ? editSt.cell.cell_code : "未选责任格";
    }

    const srcSel = $("sel-ml-imagery-source");
    if (srcSel && srcSel.value !== mlState.imagerySource) {
      srcSel.value = mlState.imagerySource;
    }
    const activeRes = mlState.tab === "kmeans" ? mlState.kmResult : mlState.rfResult;
    const modEl = $("ml-assist-modality");
    if (modEl) {
      if (activeRes) {
        const srcTag =
          mlState.imagerySource === "basemap"
            ? activeRes.basemapCaptureMode === "client_canvas"
              ? "高清底图(前端画布) · "
              : "高清底图(服务端兜底) · "
            : "";
        const bt = activeRes.bitemporal ? " · 双时相差分" : "";
        modEl.textContent = `${srcTag}${activeRes.modalityLabel || activeRes.modality} · ${activeRes.bandCount} 波段${bt} · ${Math.round(activeRes.elapsedMs || 0)}ms`;
        modEl.classList.remove("hidden");
      } else if (mlState.imagerySource === "basemap") {
        modEl.textContent = "优先前端画布拼接高清底图上传，跨域受限时自动回退服务端拉取";
        modEl.classList.remove("hidden");
      } else {
        modEl.textContent = "自动适配多光谱 / RGB / 全色 / SAR 雷达与双时相特征";
        modEl.classList.remove("hidden");
      }
    }

    // ---- K-Means Pane ----
    const kmBtn = $("btn-ml-run-kmeans");
    if (kmBtn) {
      kmBtn.disabled = mlState.busy || !editSt.editable;
      kmBtn.textContent = mlState.busy && mlState.tab === "kmeans" ? "聚类中…" : "运行聚类";
    }
    const kmList = $("ml-kmeans-clusters");
    const activeCls = getActiveClassMeta();
    if ($("ml-km-target-cls")) {
      $("ml-km-target-cls").innerHTML = `<span class="ml-cls-dot" style="background:${escapeHtml(activeCls.color)}"></span>归入：${escapeHtml(activeCls.name)} (#${activeCls.id})`;
    }
    if (kmList) {
      const clusters = mlState.kmResult?.clusters || [];
      if (clusters.length === 0) {
        kmList.innerHTML = `<div class="ml-empty-hint">点击「运行聚类」对当前责任格自动按光谱与纹理分簇，再勾选目标簇一键入格。</div>`;
      } else {
        kmList.innerHTML = clusters
          .map((cl) => {
            const checked = mlState.kmSelectedClusters.has(cl.cluster_id);
            const pct = (Number(cl.area_ratio || 0) * 100).toFixed(1);
            const rgbCss = Array.isArray(cl.mean_rgb)
              ? `rgb(${cl.mean_rgb[0]},${cl.mean_rgb[1]},${cl.mean_rgb[2]})`
              : cl.color_hex;
            return `<label class="ml-cluster-row${checked ? " is-selected" : ""}">
              <input type="checkbox" data-ml-km-cid="${cl.cluster_id}" ${checked ? "checked" : ""} />
              <span class="ml-swatch" style="background:${escapeHtml(cl.color_hex)}" title="预览色"></span>
              <span class="ml-swatch is-rgb" style="background:${escapeHtml(rgbCss)}" title="影像均色"></span>
              <span class="ml-cluster-name">簇 #${cl.cluster_id + 1}</span>
              <span class="ml-cluster-meta">${pct}% · ${cl.feature_count} 图斑</span>
            </label>`;
          })
          .join("");
        kmList.querySelectorAll("[data-ml-km-cid]").forEach((cb) => {
          cb.addEventListener("change", () => {
            const id = Number(cb.dataset.mlKmCid);
            if (cb.checked) mlState.kmSelectedClusters.add(id);
            else mlState.kmSelectedClusters.delete(id);
            rebuildPreviewLayers();
            renderPanel();
          });
        });
      }
    }
    const kmSelectedFeatCount = getSelectedKMeansFeatures().length;
    if ($("btn-ml-commit-kmeans")) {
      $("btn-ml-commit-kmeans").disabled = mlState.busy || !editSt.editable || kmSelectedFeatCount === 0;
      $("btn-ml-commit-kmeans").textContent =
        kmSelectedFeatCount > 0 ? `采纳所选簇 (${kmSelectedFeatCount})` : "采纳所选簇";
    }

    // ---- Random Forest Pane ----
    const rfBtn = $("btn-ml-run-rf");
    if (rfBtn) {
      rfBtn.disabled = mlState.busy || !editSt.editable;
      rfBtn.textContent = mlState.busy && mlState.tab === "rf" ? "训练推理中…" : "训练并预测当前格";
    }
    const rfStatsEl = $("ml-rf-stats");
    const rfListEl = $("ml-rf-classes");
    const rfConfValEl = $("ml-rf-conf-val");
    if (rfConfValEl) rfConfValEl.textContent = `${Math.round(mlState.rfMinConf * 100)}%`;

    if (rfStatsEl) {
      if (mlState.rfResult) {
        const oob = (Number(mlState.rfResult.oobAccuracy || 0) * 100).toFixed(1);
        const mc = (Number(mlState.rfResult.meanConfidence || 0) * 100).toFixed(1);
        const ent = Number(mlState.rfResult.meanEntropy || 0).toFixed(2);
        rfStatsEl.textContent = `OOB 精度 ${oob}% · 平均置信度 ${mc}% · 不确定性熵 ${ent} (${mlState.rfResult.trainSampleCount} 采样点)`;
        rfStatsEl.classList.remove("hidden");
      } else {
        rfStatsEl.classList.add("hidden");
      }
    }

    if (rfListEl) {
      const summaries = mlState.rfResult?.classSummaries || [];
      if (summaries.length === 0) {
        rfListEl.innerHTML = `<div class="ml-empty-hint">请先在当前责任格内标注至少 2 类少量样本多边形，再点击「训练并预测当前格」。</div>`;
      } else {
        const allFeats = mlState.rfResult?.featureCollection?.features || [];
        rfListEl.innerHTML = summaries
          .map((cs) => {
            const meta = getClassMetaById(cs.class_id);
            const checked = mlState.rfSelectedClasses.has(cs.class_id);
            const filteredCnt = allFeats.filter(
              (f) =>
                Number(f?.properties?.class_id) === cs.class_id &&
                Number(f?.properties?.confidence ?? 1) >= mlState.rfMinConf
            ).length;
            const mc = (Number(cs.mean_confidence || 0) * 100).toFixed(0);
            return `<label class="ml-cluster-row${checked ? " is-selected" : ""}">
              <input type="checkbox" data-ml-rf-cid="${cs.class_id}" ${checked ? "checked" : ""} />
              <span class="ml-swatch" style="background:${escapeHtml(meta.color)}"></span>
              <span class="ml-cluster-name">${escapeHtml(meta.name)}</span>
              <span class="ml-cluster-meta">${filteredCnt} 图斑 · 置信 ${mc}%</span>
            </label>`;
          })
          .join("");
        rfListEl.querySelectorAll("[data-ml-rf-cid]").forEach((cb) => {
          cb.addEventListener("change", () => {
            const cid = Number(cb.dataset.mlRfCid);
            if (cb.checked) mlState.rfSelectedClasses.add(cid);
            else mlState.rfSelectedClasses.delete(cid);
            rebuildPreviewLayers();
            renderPanel();
          });
        });
      }
    }

    const rfFilteredFeatCount = getSelectedRfFeatures().length;
    if ($("btn-ml-commit-rf")) {
      $("btn-ml-commit-rf").disabled = mlState.busy || !editSt.editable || rfFilteredFeatCount === 0;
      $("btn-ml-commit-rf").textContent =
        rfFilteredFeatCount > 0 ? `采纳预测图斑 (${rfFilteredFeatCount})` : "采纳预测图斑";
    }
    const batchBtn = $("btn-ml-rf-uncertainty");
    if (batchBtn) {
      batchBtn.disabled = mlState.busy || !mlState.rfModelToken;
    }
    const batchList = $("ml-rf-batch-list");
    if (batchList) {
      if (mlState.rfBatchResults.length === 0) {
        batchList.classList.add("hidden");
      } else {
        batchList.classList.remove("hidden");
        batchList.innerHTML =
          `<div class="ml-sub-title">待标责任格不确定性排行（高熵优先标注）</div>` +
          mlState.rfBatchResults
            .map(
              (r) => `<div class="ml-batch-row">
                <span class="mono-text">${escapeHtml(r.cellCode)}</span>
                <span class="ml-cluster-meta">熵 ${Number(r.meanEntropy || 0).toFixed(2)} · 置信 ${(Number(r.meanConfidence || 0) * 100).toFixed(0)}%</span>
              </div>`
            )
            .join("");
      }
    }
  }

  function getSelectedKMeansFeatures() {
    if (!mlState.kmResult?.featureCollection?.features) return [];
    return mlState.kmResult.featureCollection.features.filter((f) =>
      mlState.kmSelectedClusters.has(Number(f?.properties?.cluster_id ?? -1))
    );
  }

  function getSelectedRfFeatures() {
    if (!mlState.rfResult?.featureCollection?.features) return [];
    return mlState.rfResult.featureCollection.features.filter(
      (f) =>
        mlState.rfSelectedClasses.has(Number(f?.properties?.class_id ?? 0)) &&
        Number(f?.properties?.confidence ?? 1) >= mlState.rfMinConf
    );
  }

  async function runKMeans() {
    const code = state.activeMosaicDatasetCode;
    const editSt = getFocusedGridCellEditStatus();
    if (!code || !editSt.editable || !editSt.cell) {
      showToast("请先点选一个可编辑的责任格");
      return;
    }
    mlState.busy = true;
    renderPanel();
    try {
      const k = Number($("sel-ml-kmeans-k")?.value || 6);
      const minArea = Number($("inp-ml-kmeans-min-area")?.value || 25);
      const includeTexture = Boolean($("chk-ml-kmeans-texture")?.checked ?? true);
      const basemapUrl = mlState.imagerySource === "basemap" ? resolveActiveBasemapUrl() : null;
      const basemapImageBase64 =
        mlState.imagerySource === "basemap"
          ? await captureBasemapCellPngBase64(editSt.cell.core_bbox, 512, basemapUrl)
          : null;
      const resp = await fetch(
        withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/ml-assist/kmeans`),
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            cell_id: editSt.cell.cell_id,
            k,
            min_area_m2: minArea,
            include_texture: includeTexture,
            sensor_hint: resolveSensorHint(),
            imagery_source: mlState.imagerySource,
            basemap_url: basemapUrl,
            basemap_image_base64: basemapImageBase64,
          }),
        }
      );
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        showToast(data.error || `K-Means 聚类失败 (${resp.status})`);
        return;
      }
      mlState.kmResult = data;
      mlState.kmSelectedClusters.clear();
      rebuildPreviewLayers();
      renderPanel();
      showToast(
        `聚类完成：${data.k} 簇 / ${data.featureCollection?.features?.length || 0} 图斑（${Math.round(data.elapsedMs || 0)}ms）`
      );
    } catch (err) {
      showToast(`K-Means 聚类异常: ${err}`);
    } finally {
      mlState.busy = false;
      renderPanel();
    }
  }

  async function runRfTrainPredict() {
    const code = state.activeMosaicDatasetCode;
    const editSt = getFocusedGridCellEditStatus();
    if (!code || !editSt.editable || !editSt.cell) {
      showToast("请先点选一个可编辑的责任格");
      return;
    }
    mlState.busy = true;
    renderPanel();
    try {
      const nTrees = Number($("sel-ml-rf-trees")?.value || 64);
      const minArea = Number($("inp-ml-rf-min-area")?.value || 25);
      const includeTexture = Boolean($("chk-ml-rf-texture")?.checked ?? true);
      const basemapUrl = mlState.imagerySource === "basemap" ? resolveActiveBasemapUrl() : null;
      const basemapImageBase64 =
        mlState.imagerySource === "basemap"
          ? await captureBasemapCellPngBase64(editSt.cell.core_bbox, 512, basemapUrl)
          : null;
      const resp = await fetch(
        withSampleProjectQuery(
          `/api/v1/model/datasets/${encodeURIComponent(code)}/ml-assist/rf/train-predict`
        ),
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            cell_id: editSt.cell.cell_id,
            n_trees: nTrees,
            min_confidence: 0.30,
            min_area_m2: minArea,
            include_texture: includeTexture,
            sensor_hint: resolveSensorHint(),
            imagery_source: mlState.imagerySource,
            basemap_url: basemapUrl,
            basemap_image_base64: basemapImageBase64,
          }),
        }
      );
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        showToast(data.error || `随机森林训练失败 (${resp.status})`);
        return;
      }
      mlState.rfResult = data;
      mlState.rfModelToken = data.modelToken || null;
      mlState.rfBatchResults = [];
      mlState.rfSelectedClasses = new Set((data.classSummaries || []).map((c) => c.class_id));
      rebuildPreviewLayers();
      renderPanel();
      showToast(
        `随机森林完成：OOB ${(Number(data.oobAccuracy || 0) * 100).toFixed(1)}% · ${data.featureCollection?.features?.length || 0} 候选图斑（${Math.round(data.elapsedMs || 0)}ms）`
      );
    } catch (err) {
      showToast(`随机森林推理异常: ${err}`);
    } finally {
      mlState.busy = false;
      renderPanel();
    }
  }

  async function runRfUncertaintyRank() {
    const code = state.activeMosaicDatasetCode;
    if (!code || !mlState.rfModelToken) return;
    const pendingCellObjs = (state.dsGridCells || [])
      .filter((c) => c.status !== "COMPLETED" && c.status !== "APPROVED")
      .slice(0, 12);
    const pendingCells = pendingCellObjs.map((c) => c.cell_id);
    if (pendingCells.length === 0) {
      showToast("当前工程暂无待完成责任格");
      return;
    }
    mlState.busy = true;
    renderPanel();
    try {
      const basemapUrl = mlState.imagerySource === "basemap" ? resolveActiveBasemapUrl() : null;
      let basemapImagesBase64 = null;
      if (mlState.imagerySource === "basemap") {
        const captured = {};
        for (const c of pendingCellObjs.slice(0, 8)) {
          const b64 = await captureBasemapCellPngBase64(c.core_bbox, 512, basemapUrl);
          if (!b64) {
            // 若首个责任格即触发 CORS 限制，直接停止前端拼图，交由服务端统一兜底
            if (Object.keys(captured).length === 0) break;
            continue;
          }
          captured[String(c.cell_id)] = b64;
        }
        if (Object.keys(captured).length > 0) {
          basemapImagesBase64 = captured;
        }
      }
      const resp = await fetch(
        withSampleProjectQuery(
          `/api/v1/model/datasets/${encodeURIComponent(code)}/ml-assist/rf/predict-cells`
        ),
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            model_token: mlState.rfModelToken,
            cell_ids: pendingCells,
            mode: "uncertainty_only",
            sensor_hint: resolveSensorHint(),
            imagery_source: mlState.imagerySource,
            basemap_url: basemapUrl,
            basemap_images_base64: basemapImagesBase64,
          }),
        }
      );
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        showToast(data.error || "评估待标责任格不确定性失败");
        return;
      }
      mlState.rfBatchResults = (data.results || []).sort(
        (a, b) => Number(b.meanEntropy || 0) - Number(a.meanEntropy || 0)
      );
      renderPanel();
    } catch (err) {
      showToast(`评估不确定性异常: ${err}`);
    } finally {
      mlState.busy = false;
      renderPanel();
    }
  }

  async function commitFeaturesToCell(features, overrideClassMeta = null) {
    const code = state.activeMosaicDatasetCode;
    const editSt = getFocusedGridCellEditStatus();
    if (!code || !editSt.editable || !editSt.cell || features.length === 0) return;

    mlState.busy = true;
    renderPanel();
    try {
      const payloadSamples = features.map((f) => {
        const cid = overrideClassMeta
          ? overrideClassMeta.id
          : Number(f?.properties?.class_id || state.dsActiveClassId || 1);
        const meta = overrideClassMeta || getClassMetaById(cid);
        return {
          geometry: f.geometry,
          feature_kind: "ANNOTATION",
          class_id: meta.id,
          class_name: meta.name,
          class_color: meta.color,
          properties: {
            ...(f.properties || {}),
            source: mlState.tab === "kmeans" ? "rust_kmeans" : "rust_random_forest",
          },
        };
      });

      const resp = await fetch(
        withSampleProjectQuery(`/api/v1/model/datasets/${encodeURIComponent(code)}/samples`),
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            ...activeSampleProjectBodyFields(),
            cell_id: editSt.cell.cell_id,
            samples: payloadSamples,
          }),
        }
      );
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        showToast(data.error || `写入样本失败 (${resp.status})`);
        return;
      }
      clearPreviewLayers();
      mlState.kmSelectedClusters.clear();
      await fetchSamplesForFocusedGridCell(code);
      updateDatasetSampleAndInferenceTabCounts();
      renderDatasetInspectorSamplesPane();
      showToast(`已采纳 ${payloadSamples.length} 个图斑写入责任格 ${editSt.cell.cell_code}`);
    } catch (err) {
      showToast(`写入样本异常: ${err}`);
    } finally {
      mlState.busy = false;
      renderPanel();
    }
  }

  function openPanel(tab = "kmeans") {
    mlState.open = true;
    mlState.tab = tab === "rf" ? "rf" : "kmeans";
    rebuildPreviewLayers();
    renderPanel();
  }

  function closePanel() {
    if (!mlState.open) return;
    mlState.open = false;
    clearPreviewLayers();
    renderPanel();
  }

  // 绑定面板交互
  const card = $("map-ml-assist-card");
  if (card) {
    card.querySelectorAll("[data-ml-tab]").forEach((btn) => {
      btn.addEventListener("click", () => {
        mlState.tab = btn.dataset.mlTab;
        rebuildPreviewLayers();
        renderPanel();
      });
    });
    $("btn-ml-assist-close")?.addEventListener("click", closePanel);
    $("btn-ml-run-kmeans")?.addEventListener("click", runKMeans);
    $("btn-ml-clear-kmeans")?.addEventListener("click", () => {
      mlState.kmResult = null;
      mlState.kmSelectedClusters.clear();
      clearPreviewLayers();
      renderPanel();
    });
    $("btn-ml-commit-kmeans")?.addEventListener("click", () => {
      commitFeaturesToCell(getSelectedKMeansFeatures(), getActiveClassMeta());
    });
    $("btn-ml-run-rf")?.addEventListener("click", runRfTrainPredict);
    $("sel-ml-imagery-source")?.addEventListener("change", (e) => {
      mlState.imagerySource = e.target.value === "basemap" ? "basemap" : "dataset";
      mlState.kmResult = null;
      mlState.kmSelectedClusters.clear();
      mlState.rfResult = null;
      mlState.rfModelToken = null;
      mlState.rfSelectedClasses.clear();
      clearPreviewLayers();
      renderPanel();
    });
    $("btn-ml-clear-rf")?.addEventListener("click", () => {
      mlState.rfResult = null;
      mlState.rfSelectedClasses.clear();
      clearPreviewLayers();
      renderPanel();
    });
    $("btn-ml-commit-rf")?.addEventListener("click", () => {
      commitFeaturesToCell(getSelectedRfFeatures(), null);
    });
    $("btn-ml-rf-uncertainty")?.addEventListener("click", runRfUncertaintyRank);
    $("rng-ml-rf-conf")?.addEventListener("input", (e) => {
      mlState.rfMinConf = Math.max(0.3, Math.min(0.95, Number(e.target.value) / 100));
      rebuildPreviewLayers();
      renderPanel();
    });

    // 标题栏自由拖拽
    const head = $("ml-assist-drag-head");
    if (head) {
      head.addEventListener("pointerdown", (e) => {
        if (e.target.closest("button")) return;
        const rect = card.getBoundingClientRect();
        const startX = e.clientX;
        const startY = e.clientY;
        const origLeft = rect.left;
        const origTop = rect.top;
        card.style.right = "auto";
        card.style.bottom = "auto";
        card.style.left = `${origLeft}px`;
        card.style.top = `${origTop}px`;
        const onMove = (ev) => {
          const nl = Math.max(8, Math.min(window.innerWidth - 160, origLeft + ev.clientX - startX));
          const nt = Math.max(48, Math.min(window.innerHeight - 80, origTop + ev.clientY - startY));
          card.style.left = `${nl}px`;
          card.style.top = `${nt}px`;
        };
        const onUp = () => {
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", onUp);
        };
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", onUp);
      });
    }
  }

  $("btn-ds-ml-assist")?.addEventListener("click", () => {
    if (mlState.open) closePanel();
    else openPanel(mlState.tab);
  });

  return {
    openPanel,
    closePanel,
    isOpen: () => mlState.open,
    onCellChanged: () => {
      mlState.kmResult = null;
      mlState.kmSelectedClusters.clear();
      mlState.rfResult = null;
      mlState.rfSelectedClasses.clear();
      clearPreviewLayers();
      if (mlState.open) renderPanel();
    },
    onClassChanged: () => {
      if (mlState.open) renderPanel();
    },
  };
}
