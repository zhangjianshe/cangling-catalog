const statusPill = document.getElementById("status-pill");
const dbState = document.getElementById("db-state");
const tileState = document.getElementById("tile-state");
const mcpSnippet = document.getElementById("mcp-snippet");
const dictWrap = document.getElementById("dict-table-wrap");
const searchOutput = document.getElementById("search-output");

mcpSnippet.textContent = JSON.stringify({
  type: "http",
  url: `${window.location.origin}/mcp`,
});

async function loadHealth() {
  try {
    const resp = await fetch("/health");
    const data = await resp.json();
    statusPill.textContent = `${data.status.toUpperCase()} · v${data.version}`;
    if (data.status === "ok") statusPill.classList.add("ok");
    dbState.textContent = data.database_connected
      ? "PostGIS 已连接 · 时空分区就绪"
      : "未连接数据库（仅协议与静态端点可用）";
    tileState.textContent = data.remote_tile_cache
      ? "自有 GDAL /vsimem 引擎 + cangling-tile 缓存已启用"
      : "自有 GDAL /vsimem 实时渲染模式（未配置远程缓存）";
  } catch (err) {
    statusPill.textContent = "服务离线";
    dbState.textContent = String(err);
  }
}

async function loadDictionary() {
  try {
    const resp = await fetch("/api/v1/satellites");
    if (!resp.ok) {
      dictWrap.textContent = `暂无法读取字典 (HTTP ${resp.status})`;
      return;
    }
    const list = await resp.json();
    if (!Array.isArray(list) || list.length === 0) {
      dictWrap.textContent = "字典为空";
      return;
    }
    const rows = list
      .map(
        (s) =>
          `<tr><td><code>${s.satellite_id}</code></td><td>${s.constellation}</td><td>${s.sensor_type}</td><td>${s.native_gsd_m ?? "-"} m</td><td>${s.swath_width_km ?? "-"} km</td><td>${s.status}</td></tr>`
      )
      .join("");
    dictWrap.innerHTML = `<table><thead><tr><th>卫星代码</th><th>所属星座</th><th>传感器模态</th><th>原生 GSD</th><th>幅宽</th><th>状态</th></tr></thead><tbody>${rows}</tbody></table>`;
  } catch (err) {
    dictWrap.textContent = `加载字典失败: ${err}`;
  }
}

async function runSearch() {
  const payload = { limit: 20 };
  const rawBbox = document.getElementById("f-bbox").value.trim();
  if (rawBbox) {
    const nums = rawBbox.split(",").map((v) => Number(v.trim()));
    if (nums.length === 4 && nums.every(Number.isFinite)) {
      payload.bbox = nums;
    }
  }
  const sensor = document.getElementById("f-sensor").value;
  if (sensor) payload.sensor_type = sensor;
  const gsd = document.getElementById("f-gsd").value;
  if (gsd) payload.max_gsd = Number(gsd);
  const cloud = document.getElementById("f-cloud").value;
  if (cloud) payload.max_cloud_cover = Number(cloud);

  searchOutput.textContent = "正在检索...";
  try {
    const resp = await fetch("/api/v1/items/search", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const data = await resp.json();
    searchOutput.textContent = JSON.stringify(data, null, 2);
  } catch (err) {
    searchOutput.textContent = `检索失败: ${err}`;
  }
}

document.getElementById("btn-search").addEventListener("click", runSearch);
document.getElementById("btn-refresh-dict").addEventListener("click", loadDictionary);

loadHealth();
loadDictionary();
