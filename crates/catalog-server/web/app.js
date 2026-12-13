/* global ol */

const BASEMAP_STORAGE_KEY = "cangling_catalog_xyz_basemap";

const state = {
  authenticated: false,
  adminConfigured: true,
  username: null,
  searchHits: [],
  selectedIds: new Set(),
  activeItemId: null,
  drawAoiActive: false,
  map: null,
  layers: {
    basemap: null,
    graticule: null,
    mvtFootprints: null,
    quicklook: null,
    cogTiles: null,
    highlightVector: null,
    aoiVector: null,
  },
};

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

// ---------------- OpenLayers 离线地图初始化 ----------------

function initMap() {
  const savedBasemap = localStorage.getItem(BASEMAP_STORAGE_KEY) || "";
  $("inp-basemap-url").value = savedBasemap;

  const basemapLayer = new ol.layer.Tile({
    visible: Boolean(savedBasemap),
    source: savedBasemap ? new ol.source.XYZ({ url: savedBasemap, crossOrigin: "anonymous" }) : null,
  });

  const graticuleLayer = new ol.layer.Graticule({
    strokeStyle: new ol.style.Stroke({
      color: "rgba(56, 189, 248, 0.16)",
      width: 1,
      lineDash: [3, 5],
    }),
    showLabels: true,
    wrapX: true,
    lonLabelStyle: new ol.style.Text({
      font: "10px ui-monospace, monospace",
      fill: new ol.style.Fill({ color: "rgba(142, 162, 192, 0.78)" }),
      stroke: new ol.style.Stroke({ color: "#060d18", width: 2 }),
    }),
    latLabelStyle: new ol.style.Text({
      font: "10px ui-monospace, monospace",
      fill: new ol.style.Fill({ color: "rgba(142, 162, 192, 0.78)" }),
      stroke: new ol.style.Stroke({ color: "#060d18", width: 2 }),
    }),
  });

  const mvtFootprintsLayer = new ol.layer.VectorTile({
    declutter: false,
    source: new ol.source.VectorTile({
      format: new ol.format.MVT(),
      url: "/tiles/footprints/{z}/{x}/{y}.pbf",
      maxZoom: 14,
    }),
    style: (feature) => {
      const status = feature.get("availability_status");
      const isLocal = status === "LOCAL_ARCHIVE";
      const isSelected = feature.get("id") === state.activeItemId;
      return new ol.style.Style({
        stroke: new ol.style.Stroke({
          color: isSelected
            ? "#f59e0b"
            : isLocal
              ? "rgba(16, 185, 129, 0.88)"
              : "rgba(56, 189, 248, 0.75)",
          width: isSelected ? 2.6 : 1.4,
        }),
        fill: new ol.style.Fill({
          color: isLocal ? "rgba(16, 185, 129, 0.13)" : "rgba(56, 189, 248, 0.09)",
        }),
      });
    },
  });

  const quicklookLayer = new ol.layer.Image({
    visible: true,
    opacity: 0.92,
  });

  const cogTilesLayer = new ol.layer.Tile({
    visible: true,
    opacity: 0.92,
  });

  const highlightSource = new ol.source.Vector({ wrapX: true });
  const highlightVector = new ol.layer.Vector({
    source: highlightSource,
    style: new ol.style.Style({
      stroke: new ol.style.Stroke({ color: "#fbbf24", width: 2.5 }),
      fill: new ol.style.Fill({ color: "rgba(251, 191, 36, 0.08)" }),
    }),
  });

  const aoiSource = new ol.source.Vector({ wrapX: true });
  const aoiVector = new ol.layer.Vector({
    source: aoiSource,
    style: new ol.style.Style({
      stroke: new ol.style.Stroke({
        color: "#f59e0b",
        width: 2,
        lineDash: [6, 4],
      }),
      fill: new ol.style.Fill({ color: "rgba(245, 158, 11, 0.08)" }),
    }),
  });

  const map = new ol.Map({
    target: "map",
    layers: [
      basemapLayer,
      graticuleLayer,
      quicklookLayer,
      cogTilesLayer,
      mvtFootprintsLayer,
      aoiVector,
      highlightVector,
    ],
    view: new ol.View({
      center: ol.proj.fromLonLat([112.5, 34.5]),
      zoom: 4.2,
      minZoom: 1.5,
      maxZoom: 20,
    }),
  });

  state.map = map;
  state.layers = {
    basemap: basemapLayer,
    graticule: graticuleLayer,
    mvtFootprints: mvtFootprintsLayer,
    quicklook: quicklookLayer,
    cogTiles: cogTilesLayer,
    highlightVector,
    aoiVector,
  };

  // 光标实时 WGS84 经纬度与缩放级别
  map.on("pointermove", (evt) => {
    if (evt.dragging) return;
    const [lon, lat] = ol.proj.toLonLat(evt.coordinate);
    const normLon = ((((lon + 180) % 360) + 360) % 360) - 180;
    $("cursor-coords").textContent = `WGS84: ${normLon.toFixed(5)}°, ${lat.toFixed(5)}°`;
  });

  map.getView().on("change:resolution", () => {
    const z = map.getView().getZoom();
    if (z != null) {
      $("map-zoom-label").textContent = `Zoom: ${z.toFixed(1)}`;
    }
  });

  // 点击地图上的 MVT 景框要素直接打开影像详情
  map.on("singleclick", (evt) => {
    if (state.drawAoiActive) return;
    map.forEachFeatureAtPixel(evt.pixel, (feat) => {
      const itemId = feat.get("id") || feat.get("itemId");
      if (itemId) {
        selectAndInspectScene(itemId, { flyTo: false });
        return true;
      }
      return false;
    });
  });

  // 地图矩形框选 AOI（点击“地图框选 AOI”激活，或按住 Shift 键随时框选）
  const dragBox = new ol.interaction.DragBox({
    condition: (evt) => state.drawAoiActive || ol.events.condition.shiftKeyOnly(evt),
  });

  dragBox.on("boxend", () => {
    const extent3857 = dragBox.getGeometry().getExtent();
    const [minLon, minLat, maxLon, maxLat] = ol.proj.transformExtent(
      extent3857,
      "EPSG:3857",
      "EPSG:4326"
    );
    const w = Math.max(-180, Math.min(180, minLon));
    const s = Math.max(-90, Math.min(90, minLat));
    const e = Math.max(-180, Math.min(180, maxLon));
    const n = Math.max(-90, Math.min(90, maxLat));
    const bboxStr = `${w.toFixed(4)},${s.toFixed(4)},${e.toFixed(4)},${n.toFixed(4)}`;
    $("f-bbox").value = bboxStr;
    renderAoiBoxOnMap([w, s, e, n]);
    setDrawAoiMode(false);
    runSearch();
  });

  map.addInteraction(dragBox);
}

function setDrawAoiMode(active) {
  state.drawAoiActive = active;
  const btn = $("btn-draw-aoi");
  btn.classList.toggle("active", active);
  btn.textContent = active ? "请在地图拖拽矩形..." : "地图框选 AOI";
  $("map").style.cursor = active ? "crosshair" : "";
}

function renderAoiBoxOnMap(bbox) {
  const src = state.layers.aoiVector.getSource();
  src.clear();
  if (!bbox || bbox.length !== 4) return;
  const [w, s, e, n] = bbox;
  const extent3857 = ol.proj.transformExtent(
    [w, clampLatForMercator(s), e, clampLatForMercator(n)],
    "EPSG:4326",
    "EPSG:3857"
  );
  const poly = ol.geom.Polygon.fromExtent(extent3857);
  src.addFeature(new ol.Feature({ geometry: poly }));
}

function refreshMvtTiles() {
  const src = state.layers.mvtFootprints?.getSource();
  if (src) {
    src.clear();
    src.refresh();
  }
}

// ---------------- 健康检查与管理员会话鉴权 ----------------

async function refreshHealthAndAuth() {
  const origin = window.location.origin;
  $("mcp-snippet").textContent = JSON.stringify({
    mcpServers: { "cangling-catalog": { type: "http", url: `${origin}/mcp` } },
  });
  $("daemon-snippet").textContent = `${origin}/api/v1/model/items/{item_id}/raster-source`;
  $("patch-snippet").textContent = `${origin}/api/v1/model/items/{item_id}/patch?bbox=W,S,E,N&width=512&height=512&format=png`;

  try {
    const [hResp, aResp] = await Promise.all([
      fetch("/health"),
      fetch("/api/v1/auth/status"),
    ]);
    const h = await hResp.json();
    const pill = $("status-pill");
    pill.textContent = h.database_connected
      ? `PostGIS 在线 · v${h.version}`
      : `无库降级 · v${h.version}`;
    pill.className = `pill ${h.database_connected ? "ok" : "warn"}`;

    const tilePill = $("tile-pill");
    tilePill.textContent = h.remote_tile_cache
      ? "瓦片直出 + Cangling Tile 缓存"
      : "自有 GDAL WebP/MVT 直出";
    tilePill.className = "pill ok";

    if (aResp.ok) {
      const auth = await aResp.json();
      applyAuthState(auth);
    }
  } catch {
    const pill = $("status-pill");
    pill.textContent = "服务离线";
    pill.className = "pill warn";
  }
}

function applyAuthState(auth) {
  state.authenticated = Boolean(auth.authenticated);
  state.adminConfigured = Boolean(auth.configured);
  state.username = auth.username || null;

  const badge = $("auth-badge");
  const btn = $("btn-auth-action");
  const notice = $("ingest-auth-notice");

  if (state.authenticated) {
    badge.textContent = `管理员: ${state.username}`;
    badge.className = "pill ok";
    btn.textContent = "退出登录";
    notice.classList.add("hidden");
  } else {
    badge.textContent = state.adminConfigured ? "访客只读" : "未设管理员密码";
    badge.className = "pill";
    btn.textContent = "管理员登录";
    notice.classList.remove("hidden");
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
    await refreshHealthAndAuth();
    loadIngestJobs();
    showToast("管理员登录成功，已启用写操作与目录扫描权限");
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  }
}

async function handleLogout() {
  await fetch("/api/v1/auth/logout", { method: "POST" });
  await refreshHealthAndAuth();
  showToast("已安全退出管理员会话");
}

// ---------------- 时空检索与地图联动 ----------------

function parseBboxInput() {
  const raw = $("f-bbox").value.trim();
  if (!raw) return null;
  const parts = raw.split(",").map((s) => Number(s.trim()));
  if (parts.length !== 4 || parts.some((n) => Number.isNaN(n))) {
    throw new Error("Bounds 格式须为 4 个英文逗号分隔数字: west,south,east,north");
  }
  return parts;
}

async function runSearch() {
  const summary = $("search-summary");
  summary.textContent = "检索中...";

  let bbox = null;
  try {
    bbox = parseBboxInput();
  } catch (e) {
    showToast(e.message);
    summary.textContent = e.message;
    return;
  }
  renderAoiBoxOnMap(bbox);

  const payload = { limit: Number($("f-limit").value) || 50 };
  if (bbox) payload.bbox = bbox;

  const startVal = $("f-start").value;
  if (startVal) payload.start_datetime = new Date(startVal + "Z").toISOString();
  const endVal = $("f-end").value;
  if (endVal) payload.end_datetime = new Date(endVal + "Z").toISOString();

  const constellation = $("f-constellation").value;
  if (constellation) payload.constellations = [constellation];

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
    const data = await resp.json();
    if (!resp.ok) {
      summary.textContent = data.error || "检索失败";
      return;
    }
    state.searchHits = Array.isArray(data) ? data : [];
    summary.textContent = `命中 ${state.searchHits.length} 景影像`;
    renderSearchResults();
  } catch (err) {
    summary.textContent = `检索异常: ${err}`;
  }
}

function renderSearchResults() {
  const wrap = $("results-list");
  if (!state.searchHits.length) {
    wrap.innerHTML = `<div class="empty-hint">当前时空与质量过滤条件下未命中影像。</div>`;
    updateSelectionToolbar();
    return;
  }

  wrap.innerHTML = state.searchHits
    .map((hit) => {
      const it = hit.item;
      const isLocal = it.availability_status === "LOCAL_ARCHIVE";
      const isActive = it.id === state.activeItemId;
      const isChecked = state.selectedIds.has(it.id);
      const acq = (it.acquisition_time || "").replace("T", " ").slice(0, 19);
      const gsdText = it.gsd != null ? `${Number(it.gsd).toFixed(2)}m` : "-";
      const cloudText = it.cloud_cover != null ? `云 ${Number(it.cloud_cover).toFixed(1)}%` : "SAR/无云量";
      const areaText = it.area_km2 != null ? `${Number(it.area_km2).toFixed(1)} km²` : "";
      const covBadge =
        hit.aoi_coverage_pct != null
          ? `<span class="tag tag-cov">AOI 覆盖 ${Number(hit.aoi_coverage_pct).toFixed(1)}%</span>`
          : "";
      const thumbHtml = it.has_quicklook
        ? `<img src="/api/v1/items/${encodeURIComponent(it.id)}/quicklook.webp" alt="quicklook" loading="lazy" />`
        : `<span>${escapeHtml(it.sensor_type)}<br/>仅矢量框</span>`;

      return `
        <article class="scene-card ${isActive ? "selected" : ""}" data-item-id="${escapeHtml(it.id)}">
          <div class="scene-thumb">${thumbHtml}</div>
          <div class="scene-body">
            <div class="scene-top">
              <span class="scene-title" title="${escapeHtml(it.stac_id)}">${escapeHtml(it.stac_id)}</span>
              <span class="tag ${isLocal ? "tag-archive" : "tag-remote"}">${isLocal ? "归档 COG" : "远端编目"}</span>
            </div>
            <div class="scene-metrics">
              <span>${escapeHtml(it.satellite_id)}</span>
              <span>· GSD ${gsdText}</span>
              <span>· ${cloudText}</span>
              ${areaText ? `<span>· ${areaText}</span>` : ""}
            </div>
            <div class="scene-actions">
              <span class="muted-text" style="font-size:11px">${escapeHtml(acq)} UTC ${covBadge}</span>
              <div class="btn-row" onclick="event.stopPropagation()">
                <label class="checkbox-inline" title="勾选加入 AI 数据集">
                  <input type="checkbox" class="chk-select-scene" data-id="${escapeHtml(it.id)}" ${isChecked ? "checked" : ""} />
                </label>
                <button type="button" class="btn btn-xs btn-ghost btn-view-stac" data-id="${escapeHtml(it.id)}">STAC</button>
              </div>
            </div>
          </div>
        </article>
      `;
    })
    .join("");

  wrap.querySelectorAll(".scene-card").forEach((card) => {
    card.addEventListener("click", () => {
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

  wrap.querySelectorAll(".btn-view-stac").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const id = btn.dataset.id;
      const resp = await fetch(`/stac/v1/items/${encodeURIComponent(id)}`);
      const stac = await resp.json();
      openJsonModal(`STAC 1.0.0 Item — ${stac.id || id}`, stac);
    });
  });

  updateSelectionToolbar();
}

function updateSelectionToolbar() {
  const count = state.selectedIds.size;
  $("selected-count").textContent = String(count);
  $("btn-open-create-ds").disabled = count === 0;
}

async function selectAndInspectScene(itemId, { flyTo = true } = {}) {
  state.activeItemId = itemId;
  document.querySelectorAll(".scene-card").forEach((el) => {
    el.classList.toggle("selected", el.dataset.itemId === itemId);
  });
  state.layers.mvtFootprints?.changed();

  try {
    const [detailResp, fpResp] = await Promise.all([
      fetch(`/api/v1/items/${encodeURIComponent(itemId)}`),
      fetch(`/api/v1/items/${encodeURIComponent(itemId)}/footprint.geojson`),
    ]);
    if (!detailResp.ok) return;
    const { item, assets, offerings } = await detailResp.json();

    // 1. 高亮精确 MultiPolygon 边界（含跨 ±180° 反子午线双多边形）
    const hlSrc = state.layers.highlightVector.getSource();
    hlSrc.clear();
    if (fpResp.ok) {
      const fc = await fpResp.json();
      const feats = new ol.format.GeoJSON().readFeatures(fc, {
        dataProjection: "EPSG:4326",
        featureProjection: "EPSG:3857",
      });
      hlSrc.addFeatures(feats);
    }

    // 2. 叠加透明 WebP 快视图与动态 COG XYZ 瓦片层
    const bbox = item.bbox;
    const crossesAntimeridian = bbox && bbox[2] - bbox[0] > 180;
    if (item.has_quicklook && bbox && !crossesAntimeridian) {
      const ext3857 = ol.proj.transformExtent(
        [
          bbox[0],
          clampLatForMercator(bbox[1]),
          bbox[2],
          clampLatForMercator(bbox[3]),
        ],
        "EPSG:4326",
        "EPSG:3857"
      );
      state.layers.quicklook.setSource(
        new ol.source.ImageStatic({
          url: `/api/v1/items/${encodeURIComponent(item.id)}/quicklook.webp`,
          imageExtent: ext3857,
          projection: "EPSG:3857",
        })
      );
    } else {
      state.layers.quicklook.setSource(null);
    }

    const hasLocalCog = assets.some(
      (a) =>
        a.storage_backend === "POSIX_SHARED" &&
        ["visual_cog", "analytic_cog", "raw_archive"].includes(a.asset_key)
    );
    if (hasLocalCog) {
      state.layers.cogTiles.setSource(
        new ol.source.XYZ({
          url: `/tiles/raster/${encodeURIComponent(item.id)}/{z}/{x}/{y}.webp`,
          maxZoom: 20,
        })
      );
    } else {
      state.layers.cogTiles.setSource(null);
    }

    // 3. 镜头飞行定位
    if (flyTo && bbox) {
      if (crossesAntimeridian) {
        state.map.getView().animate({
          center: ol.proj.fromLonLat([180, 0.5 * (bbox[1] + bbox[3])]),
          zoom: 7,
          duration: 450,
        });
      } else {
        const ext3857 = ol.proj.transformExtent(
          [
            bbox[0],
            clampLatForMercator(bbox[1]),
            bbox[2],
            clampLatForMercator(bbox[3]),
          ],
          "EPSG:4326",
          "EPSG:3857"
        );
        state.map.getView().fit(ext3857, {
          padding: [70, 400, 60, 70],
          maxZoom: 14,
          duration: 450,
        });
      }
    }

    // 4. 渲染右下角影像详情抽屉
    renderInspectorDrawer(item, assets, offerings || [], hasLocalCog);
  } catch (err) {
    showToast(`加载影像详情失败: ${err}`);
  }
}

function renderInspectorDrawer(item, assets, offerings, hasLocalCog) {
  const card = $("inspector-card");
  card.classList.remove("hidden");

  const isLocal = item.availability_status === "LOCAL_ARCHIVE";
  const badge = $("insp-status-badge");
  badge.textContent = item.availability_status;
  badge.className = `tag ${isLocal ? "tag-archive" : "tag-remote"}`;

  $("insp-title").textContent = item.stac_id;
  $("insp-meta-grid").innerHTML = `
    <div class="insp-kv"><span>星座 / 卫星</span><strong>${escapeHtml(item.constellation || "-")} / ${escapeHtml(item.satellite_id)}</strong></div>
    <div class="insp-kv"><span>采集时间 (UTC)</span><strong>${escapeHtml((item.acquisition_time || "").slice(0, 19).replace("T", " "))}</strong></div>
    <div class="insp-kv"><span>地面分辨率 (GSD)</span><strong>${item.gsd != null ? Number(item.gsd).toFixed(2) + " m" : "-"}</strong></div>
    <div class="insp-kv"><span>椭球景面积</span><strong>${item.area_km2 != null ? Number(item.area_km2).toFixed(2) + " km²" : "-"}</strong></div>
    <div class="insp-kv"><span>模态 / 产品级别</span><strong>${escapeHtml(item.sensor_type)} · ${escapeHtml(item.product_level)}</strong></div>
    <div class="insp-kv"><span>云量 / 侧摆角</span><strong>${item.cloud_cover != null ? item.cloud_cover + "%" : "-"} / ${item.off_nadir != null ? item.off_nadir + "°" : "-"}</strong></div>
  `;

  const origin = window.location.origin;
  const linksWrap = $("insp-links");
  const tileTemplate = `${origin}/tiles/raster/${item.id}/{z}/{x}/{y}.webp`;
  const rsUrl = `${origin}/api/v1/model/items/${item.id}/raster-source`;

  linksWrap.innerHTML = `
    <button type="button" class="btn btn-xs btn-outline" id="btn-insp-stac">STAC JSON</button>
    ${hasLocalCog ? `<button type="button" class="btn btn-xs btn-outline" id="btn-copy-xyz">复制 XYZ 瓦片模板</button>` : ""}
    ${hasLocalCog ? `<button type="button" class="btn btn-xs btn-outline" id="btn-view-rs">RasterSource</button>` : ""}
  `;

  $("btn-insp-stac").onclick = async () => {
    const r = await fetch(`/stac/v1/items/${encodeURIComponent(item.id)}`);
    openJsonModal(`STAC Item — ${item.stac_id}`, await r.json());
  };
  if (hasLocalCog) {
    $("btn-copy-xyz").onclick = async () => {
      await navigator.clipboard.writeText(tileTemplate);
      showToast("已复制动态 WebP 瓦片 URL 模板");
    };
    $("btn-view-rs").onclick = async () => {
      const r = await fetch(rsUrl);
      openJsonModal(`Daemon RasterSource — ${item.stac_id}`, await r.json());
    };
  }

  const assetsList = $("insp-assets-list");
  if (!assets.length) {
    assetsList.innerHTML = `<div class="muted-text">暂无挂载物理资产文件（纯远端编目条目）</div>`;
  } else {
    assetsList.innerHTML = assets
      .map((a) => {
        const dlHref =
          a.storage_backend === "POSIX_SHARED"
            ? `/api/v1/items/${encodeURIComponent(item.id)}/assets/${encodeURIComponent(a.asset_key)}`
            : a.href;
        return `
          <div class="asset-item">
            <div>
              <strong>${escapeHtml(a.asset_key)}</strong>
              <span class="tag">${escapeHtml(a.asset_role)}</span>
              <div class="muted-text" style="font-size:10.5px">${escapeHtml(a.mime_type)} · ${formatBytes(a.file_size_bytes)}</div>
            </div>
            <a class="btn btn-xs btn-ghost" href="${escapeHtml(dlHref)}" target="_blank" rel="noopener">下载</a>
          </div>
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
      .map(
        (o) => `
          <div class="asset-item">
            <div>
              <strong>${escapeHtml(o.vendor_code)}</strong>
              <span class="tag">${o.unit_price_per_km2 === 0 ? "开源免费" : o.unit_price_per_km2 != null ? o.unit_price_per_km2 + " " + escapeHtml(o.currency) + "/km²" : "商业询价"}</span>
              <div class="muted-text" style="font-size:10.5px">${escapeHtml(o.vendor_scene_id)}</div>
            </div>
          </div>
        `
      )
      .join("");
  }
}

// ---------------- 入库与目录扫描 ----------------

async function triggerDirectoryScan() {
  if (!state.authenticated) {
    openModal("modal-login");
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
      showToast(
        `扫描完成：新增入库 ${data.ingested_count} 景，幂等跳过 ${data.deduplicated_count} 景`
      );
      refreshMvtTiles();
      loadIngestJobs();
      runSearch();
    }
  } catch (err) {
    box.textContent = `扫描请求异常: ${err}`;
  }
}

async function triggerStacSync() {
  if (!state.authenticated) {
    openModal("modal-login");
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

async function loadIngestJobs() {
  const wrap = $("jobs-list");
  try {
    const resp = await fetch("/api/v1/ingest/jobs?limit=30");
    if (resp.status === 401) {
      wrap.innerHTML = `<div class="empty-hint">请先点击右上角“管理员登录”查看入库任务队列。</div>`;
      return;
    }
    const jobs = await resp.json();
    if (!Array.isArray(jobs) || !jobs.length) {
      wrap.innerHTML = `<div class="empty-hint">暂无入库任务记录。</div>`;
      return;
    }
    wrap.innerHTML = jobs
      .map((j) => {
        const ok = j.status === "COMPLETED";
        return `
          <div class="job-row">
            <div class="scene-top">
              <strong>${escapeHtml(j.file_name)}</strong>
              <span class="tag ${ok ? "tag-archive" : ""}">${escapeHtml(j.status)}</span>
            </div>
            <div class="scene-metrics">
              <span>${escapeHtml(j.source_kind)}</span>
              <span>· ${formatBytes(j.received_bytes)}</span>
              <span>· ${escapeHtml((j.updated_at || "").slice(0, 19).replace("T", " "))}</span>
            </div>
            ${
              j.target_item_id
                ? `<div><button type="button" class="btn btn-xs btn-ghost btn-jump-item" data-id="${escapeHtml(j.target_item_id)}">地图定位该影像</button></div>`
                : ""
            }
          </div>
        `;
      })
      .join("");

    wrap.querySelectorAll(".btn-jump-item").forEach((b) => {
      b.addEventListener("click", () => selectAndInspectScene(b.dataset.id, { flyTo: true }));
    });
  } catch (err) {
    wrap.innerHTML = `<div class="empty-hint">读取队列失败: ${escapeHtml(err)}</div>`;
  }
}

// ---------------- 版本化模型数据集 ----------------

async function loadModelDatasets() {
  const wrap = $("datasets-list");
  try {
    const resp = await fetch("/api/v1/model/datasets");
    const list = await resp.json();
    if (!resp.ok) {
      wrap.innerHTML = `<div class="empty-hint">${escapeHtml(list.error || "加载失败")}</div>`;
      return;
    }
    if (!list.length) {
      wrap.innerHTML = `<div class="empty-hint">暂无模型数据集。可在“时空检索”中勾选影像后点击“组建数据集”，或由 Agent 通过 MCP 创建。</div>`;
      return;
    }
    wrap.innerHTML = list
      .map((ds) => {
        const shaShort = ds.manifest_sha256 ? ds.manifest_sha256.slice(0, 16) + "…" : "未锁定";
        return `
          <div class="ds-card">
            <div class="scene-top">
              <strong>${escapeHtml(ds.name)} (${escapeHtml(ds.code)})</strong>
              <span class="tag ${ds.is_frozen ? "tag-archive" : "tag-cov"}">${ds.is_frozen ? "FROZEN 已固化" : "DRAFT 草稿"}</span>
            </div>
            <div class="scene-metrics">
              <span>任务: ${escapeHtml(ds.task_type)}</span>
              <span>· 样本景数: ${ds.item_count}</span>
              <span>· SHA256: <code>${escapeHtml(shaShort)}</code></span>
            </div>
            <div class="btn-row">
              <button type="button" class="btn btn-xs btn-outline btn-ds-manifest" data-code="${escapeHtml(ds.code)}">查看 Manifest</button>
              ${
                !ds.is_frozen
                  ? `<button type="button" class="btn btn-xs btn-accent btn-ds-freeze" data-code="${escapeHtml(ds.code)}">固化冻结</button>`
                  : ""
              }
            </div>
          </div>
        `;
      })
      .join("");

    wrap.querySelectorAll(".btn-ds-manifest").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const code = btn.dataset.code;
        const r = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}/manifest`);
        openJsonModal(`Model Dataset Manifest — ${code}`, await r.json());
      });
    });

    wrap.querySelectorAll(".btn-ds-freeze").forEach((btn) => {
      btn.addEventListener("click", async () => {
        if (!state.authenticated) {
          openModal("modal-login");
          return;
        }
        const code = btn.dataset.code;
        const r = await fetch(`/api/v1/model/datasets/${encodeURIComponent(code)}/freeze`, {
          method: "POST",
        });
        if (r.ok) {
          showToast(`数据集 ${code} 已固化冻结并锁定 SHA-256 指纹`);
          loadModelDatasets();
        } else {
          const e = await r.json();
          showToast(e.error || "冻结失败");
        }
      });
    });
  } catch (err) {
    wrap.innerHTML = `<div class="empty-hint">加载数据集异常: ${escapeHtml(err)}</div>`;
  }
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

  const item_ids = Array.from(state.selectedIds);
  const payload = {
    code: $("ds-code").value.trim(),
    name: $("ds-name").value.trim(),
    task_type: $("ds-task").value.trim() || "segmentation",
    item_ids,
    patch_spec: {
      tile_size: Number($("ds-tile-size").value) || 512,
      overlap: Number($("ds-overlap").value) || 64,
      format: "png",
    },
    freeze: $("ds-freeze").checked,
  };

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
    closeModal("modal-dataset");
    showToast(`数据集 ${data.code} 创建成功（共 ${data.item_count} 景）`);
    switchTab("datasets");
    loadModelDatasets();
  } catch (err) {
    errEl.textContent = String(err);
    errEl.classList.remove("hidden");
  }
}

// ---------------- 星座与卫星载荷字典 ----------------

async function loadDictionary() {
  const wrap = $("dict-table-wrap");
  try {
    const [cResp, sResp] = await Promise.all([
      fetch("/api/v1/constellations"),
      fetch("/api/v1/satellites"),
    ]);
    if (!cResp.ok || !sResp.ok) {
      wrap.innerHTML = `<div class="empty-hint">未连接 PostGIS 数据库</div>`;
      return;
    }
    const constellations = await cResp.json();
    const satellites = await sResp.json();

    // 同步填充检索面板的星座下拉框
    const sel = $("f-constellation");
    const current = sel.value;
    sel.innerHTML =
      `<option value="">全部星座 (${constellations.length})</option>` +
      constellations
        .map(
          (c) =>
            `<option value="${escapeHtml(c.code)}">${escapeHtml(c.code)} — ${escapeHtml(c.name)}</option>`
        )
        .join("");
    sel.value = current;

    const rows = satellites
      .map(
        (s) => `
        <tr>
          <td><strong>${escapeHtml(s.satellite_id)}</strong><br/><span class="muted-text">${escapeHtml(s.name)}</span></td>
          <td>${escapeHtml(s.constellation)}</td>
          <td><span class="tag">${escapeHtml(s.primary_sensor)}</span></td>
          <td>${s.design_gsd_m ?? "-"} m</td>
        </tr>`
      )
      .join("");

    wrap.innerHTML = `
      <table>
        <thead>
          <tr><th>卫星</th><th>星座</th><th>模态</th><th>GSD</th></tr>
        </thead>
        <tbody>${rows}</tbody>
      </table>`;
  } catch (err) {
    wrap.innerHTML = `<div class="empty-hint">读取字典异常: ${escapeHtml(err)}</div>`;
  }
}

// ---------------- UI 事件绑定 ----------------

function openJsonModal(title, obj) {
  $("json-modal-title").textContent = title;
  $("json-modal-content").textContent = JSON.stringify(obj, null, 2);
  openModal("modal-json");
}

function switchTab(tabName) {
  document.querySelectorAll(".tab").forEach((b) => {
    b.classList.toggle("active", b.dataset.tab === tabName);
  });
  document.querySelectorAll(".tab-pane").forEach((p) => {
    p.classList.toggle("active", p.id === `tab-${tabName}`);
  });
  if (tabName === "ingest") loadIngestJobs();
  if (tabName === "datasets") loadModelDatasets();
}

function bindEvents() {
  document.querySelectorAll(".tab").forEach((btn) => {
    btn.addEventListener("click", () => switchTab(btn.dataset.tab));
  });

  document.querySelectorAll("[data-close-modal]").forEach((btn) => {
    btn.addEventListener("click", () => closeModal(btn.dataset.closeModal));
  });

  $("btn-auth-action").addEventListener("click", () => {
    if (state.authenticated) handleLogout();
    else openModal("modal-login");
  });
  $("btn-ingest-login").addEventListener("click", () => openModal("modal-login"));
  $("form-login").addEventListener("submit", handleLoginSubmit);

  $("btn-search").addEventListener("click", runSearch);
  $("btn-draw-aoi").addEventListener("click", () => setDrawAoiMode(!state.drawAoiActive));
  $("btn-clear-aoi").addEventListener("click", () => {
    $("f-bbox").value = "";
    renderAoiBoxOnMap(null);
    runSearch();
  });
  $("btn-fit-world").addEventListener("click", () => {
    state.map.getView().animate({
      center: ol.proj.fromLonLat([105, 28]),
      zoom: 2.6,
      duration: 400,
    });
  });

  $("btn-select-all").addEventListener("click", () => {
    const allSelected =
      state.searchHits.length > 0 &&
      state.searchHits.every((h) => state.selectedIds.has(h.item.id));
    state.searchHits.forEach((h) => {
      if (allSelected) state.selectedIds.delete(h.item.id);
      else state.selectedIds.add(h.item.id);
    });
    renderSearchResults();
  });

  $("btn-open-create-ds").addEventListener("click", () => {
    if (!state.authenticated) {
      openModal("modal-login");
      return;
    }
    $("ds-selected-preview").textContent = `已勾选 ${state.selectedIds.size} 景空间影像加入该样本集`;
    if (!$("ds-code").value) {
      $("ds-code").value = `dataset-${new Date().toISOString().slice(0, 10)}`;
    }
    openModal("modal-dataset");
  });
  $("form-create-dataset").addEventListener("submit", handleCreateDatasetSubmit);

  $("btn-trigger-scan").addEventListener("click", triggerDirectoryScan);
  $("btn-trigger-stac-sync").addEventListener("click", triggerStacSync);
  $("btn-refresh-jobs").addEventListener("click", loadIngestJobs);
  $("btn-refresh-datasets").addEventListener("click", loadModelDatasets);
  $("btn-refresh-dict").addEventListener("click", loadDictionary);

  // 地图顶部 HUD 图层开关
  $("chk-layer-mvt").addEventListener("change", (e) =>
    state.layers.mvtFootprints.setVisible(e.target.checked)
  );
  $("chk-layer-quicklook").addEventListener("change", (e) =>
    state.layers.quicklook.setVisible(e.target.checked)
  );
  $("chk-layer-cog").addEventListener("change", (e) =>
    state.layers.cogTiles.setVisible(e.target.checked)
  );
  $("chk-layer-graticule").addEventListener("change", (e) =>
    state.layers.graticule.setVisible(e.target.checked)
  );
  $("rng-raster-opacity").addEventListener("input", (e) => {
    const op = Number(e.target.value) / 100;
    state.layers.quicklook.setOpacity(op);
    state.layers.cogTiles.setOpacity(op);
  });

  $("btn-basemap-cfg").addEventListener("click", () => {
    $("basemap-popover").classList.toggle("hidden");
  });
  $("btn-apply-basemap").addEventListener("click", () => {
    const url = $("inp-basemap-url").value.trim();
    if (!url) {
      localStorage.removeItem(BASEMAP_STORAGE_KEY);
      state.layers.basemap.setSource(null);
      state.layers.basemap.setVisible(false);
    } else {
      localStorage.setItem(BASEMAP_STORAGE_KEY, url);
      state.layers.basemap.setSource(new ol.source.XYZ({ url, crossOrigin: "anonymous" }));
      state.layers.basemap.setVisible(true);
    }
    $("basemap-popover").classList.add("hidden");
    showToast(url ? "已切换自定义 XYZ 底图" : "已切回离线经纬网模式");
  });
  $("btn-clear-basemap").addEventListener("click", () => {
    $("inp-basemap-url").value = "";
    localStorage.removeItem(BASEMAP_STORAGE_KEY);
    state.layers.basemap.setSource(null);
    state.layers.basemap.setVisible(false);
    $("basemap-popover").classList.add("hidden");
    showToast("已停用外部底图，当前为 100% 离线经纬网模式");
  });

  $("btn-close-inspector").addEventListener("click", () => {
    $("inspector-card").classList.add("hidden");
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
}

// ---------------- 启动入口 ----------------

initMap();
bindEvents();
refreshHealthAndAuth();
loadDictionary();
runSearch();
