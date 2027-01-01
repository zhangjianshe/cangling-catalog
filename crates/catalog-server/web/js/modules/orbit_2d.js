/**
 * ImageBot 2D 平面星下点轨道与实时日照区模块（Plate Carrée 等距圆柱投影）
 * - 使用 NASA Blue Marble（日照区）+ NASA Black Marble（黑夜区城市灯光）真实全球 2:1 底图
 * - 支持正弦波星下点轨迹（已过虚线 / 未来高亮实线，自动处理跨 ±180° 接缝）
 * - 实时天文计算太阳直射点、晨昏线（Solar Terminator）、日照/黑夜分区与卫星日照/地影状态
 * - 可拖动非模式浮窗，支持「中国居中 (105°E)」与「全球标准 (0°)」无缝平移切换，点击地图联动 3D 地球定位
 */

const DEG2RAD = Math.PI / 180;
const RAD2DEG = 180 / Math.PI;
const EARTH_RADIUS_KM = 6371.0;

/**
 * 根据 UTC 毫秒时间戳计算太阳直射点（Sub-Solar Point）经纬度
 */
function computeSubSolarPoint(nowMs) {
  const jd = nowMs / 86400000 + 2440587.5;
  const n = jd - 2451545.0;
  const L = (280.460 + 0.9856474 * n) % 360;
  const g = ((357.528 + 0.9856003 * n) % 360) * DEG2RAD;
  const lambda = (L + 1.915 * Math.sin(g) + 0.020 * Math.sin(2 * g)) * DEG2RAD;
  const epsilon = (23.439 - 0.0000004 * n) * DEG2RAD;
  const sinDec = Math.sin(epsilon) * Math.sin(lambda);
  const decRad = Math.asin(Math.max(-1, Math.min(1, sinDec)));
  const raRad = Math.atan2(Math.cos(epsilon) * Math.sin(lambda), Math.cos(lambda));
  const gmstDeg = (280.46061837 + 360.98564736629 * n) % 360;
  let subLon = (raRad * RAD2DEG - gmstDeg) % 360;
  if (subLon > 180) subLon -= 360;
  if (subLon < -180) subLon += 360;
  return {
    lon: subLon,
    lat: decRad * RAD2DEG,
    decRad,
    lonRad: subLon * DEG2RAD,
  };
}

/**
 * 判断卫星（高度 altKm）当前处于日照区还是地球本影（地影区）
 */
function isSatelliteInSunlight(satLon, satLat, altKm, sun) {
  const latR = satLat * DEG2RAD;
  const lonR = satLon * DEG2RAD;
  const sunLatR = sun.decRad;
  const sunLonR = sun.lonRad;
  const cosPsi =
    Math.sin(latR) * Math.sin(sunLatR) +
    Math.cos(latR) * Math.cos(sunLatR) * Math.cos(lonR - sunLonR);
  if (cosPsi >= 0) return true;
  const r = EARTH_RADIUS_KM + Math.max(0, Number(altKm) || 0);
  const sinPsi = Math.sqrt(Math.max(0, 1 - cosPsi * cosPsi));
  return r * sinPsi > EARTH_RADIUS_KM;
}

/**
 * 计算卫星地平可见圆（球面小圆）采样点 [[lon, lat], ...]
 */
function computeHorizonFootprint(satLon, satLat, altKm, steps = 72) {
  const h = Math.max(10, Number(altKm) || 500);
  const theta = Math.acos(Math.min(1, EARTH_RADIUS_KM / (EARTH_RADIUS_KM + h)));
  const lat1 = satLat * DEG2RAD;
  const lon1 = satLon * DEG2RAD;
  const sinLat1 = Math.sin(lat1);
  const cosLat1 = Math.cos(lat1);
  const sinT = Math.sin(theta);
  const cosT = Math.cos(theta);
  const pts = [];
  for (let i = 0; i <= steps; i++) {
    const brng = (i / steps) * 2 * Math.PI;
    const lat2 = Math.asin(
      Math.max(-1, Math.min(1, sinLat1 * cosT + cosLat1 * sinT * Math.cos(brng)))
    );
    const lon2 =
      lon1 +
      Math.atan2(
        Math.sin(brng) * sinT * cosLat1,
        cosT - sinLat1 * Math.sin(lat2)
      );
    let degLon = lon2 * RAD2DEG;
    while (degLon > 180) degLon -= 360;
    while (degLon < -180) degLon += 360;
    pts.push([degLon, lat2 * RAD2DEG]);
  }
  return pts;
}

export function initOrbit2dModule(ctx) {
  const { $, state, getEarth, formatLonLat, formatUtcClock } = ctx;

  let centerLon = 105; // 默认 105°E 中国居中；支持一键切换 0° 全球标准

  // 预加载 NASA Blue Marble（日照底图）与 Black Marble（夜间灯光底图）
  const dayImg = new Image();
  const nightImg = new Image();
  let dayLoaded = false;
  let nightLoaded = false;
  dayImg.decoding = "async";
  nightImg.decoding = "async";
  dayImg.onload = () => {
    dayLoaded = true;
    if (isOpen()) render();
  };
  nightImg.onload = () => {
    nightLoaded = true;
    if (isOpen()) render();
  };
  dayImg.src = "/ui/img/world_day.jpg";
  nightImg.src = "/ui/img/world_night.jpg";

  function isOpen() {
    const win = $("modal-orbit-2d");
    return Boolean(win && !win.classList.contains("hidden"));
  }

  function lonToX(lon, padL, mapW) {
    let d = ((lon - centerLon + 540) % 360) - 180;
    return padL + ((d + 180) / 360) * mapW;
  }

  function latToY(lat, padT, mapH) {
    return padT + ((90 - lat) / 180) * mapH;
  }

  function xToLon(x, padL, mapW) {
    let lon = centerLon - 180 + ((x - padL) / mapW) * 360;
    while (lon > 180) lon -= 360;
    while (lon < -180) lon += 360;
    return lon;
  }

  function yToLat(y, padT, mapH) {
    return Math.max(-90, Math.min(90, 90 - ((y - padT) / mapH) * 180));
  }

  /** 将 0° 居中的 2:1 等距底图按 centerLon 无缝平移铺满 [padL, padT, mapW, mapH] */
  function drawShiftedEquirectImage(c, img, padL, padT, mapW, mapH) {
    const shiftPx = ((centerLon / 360) * mapW) % mapW;
    const baseX = padL - shiftPx;
    c.drawImage(img, baseX - mapW, padT, mapW, mapH);
    c.drawImage(img, baseX, padT, mapW, mapH);
    c.drawImage(img, baseX + mapW, padT, mapW, mapH);
  }

  /** 绘制跨接缝自动断开的折线 */
  function strokeWrappedPolyline(c, pts, padL, padT, mapW, mapH) {
    if (!pts || pts.length < 2) return;
    c.beginPath();
    let prevX = null;
    for (let i = 0; i < pts.length; i++) {
      const x = lonToX(pts[i][0], padL, mapW);
      const y = latToY(pts[i][1], padT, mapH);
      if (prevX === null || Math.abs(x - prevX) > mapW * 0.45) {
        c.moveTo(x, y);
      } else {
        c.lineTo(x, y);
      }
      prevX = x;
    }
    c.stroke();
  }

  function render() {
    const win = $("modal-orbit-2d");
    const canvas = $("orbit-2d-canvas");
    if (!win || !canvas || win.classList.contains("hidden")) return;

    const orbit = state.orbit;
    const live = state.orbitLive;
    const nowMs = Date.now();
    const sun = computeSubSolarPoint(nowMs);
    const isDark = document.documentElement.dataset.theme === "dark";

    const titleEl = $("orbit-2d-title");
    if (titleEl) {
      titleEl.textContent = orbit
        ? `平面星下点轨道 · ${orbit.satellite_id}`
        : "平面星下点轨道与日照区";
    }
    const clockEl = $("orbit-2d-utc");
    if (clockEl) {
      clockEl.textContent = formatUtcClock(nowMs);
    }
    const centerBtn = $("btn-orbit-2d-center");
    if (centerBtn) {
      centerBtn.textContent = centerLon === 105 ? "中心: 105°E" : "中心: 0°";
      centerBtn.title =
        centerLon === 105
          ? "当前中国居中 (105°E)，点击切换为本初子午线居中 (0°)"
          : "当前全球标准 (0°)，点击切换为中国居中 (105°E)";
    }

    const rect = canvas.getBoundingClientRect();
    const cssW = Math.max(480, Math.round(rect.width || 720));
    const cssH = Math.round(cssW * 0.5) + 26;
    if (canvas.style.height !== `${cssH}px`) {
      canvas.style.height = `${cssH}px`;
    }
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const targetW = Math.round(cssW * dpr);
    const targetH = Math.round(cssH * dpr);
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }

    const c = canvas.getContext("2d");
    c.save();
    c.scale(dpr, dpr);

    const padL = 32;
    const padR = 10;
    const padT = 8;
    const padB = 20;
    const mapW = cssW - padL - padR;
    const mapH = cssH - padT - padB;

    // 1. 画布外围背景
    c.fillStyle = isDark ? "#0d1117" : "#f6f8fa";
    c.fillRect(0, 0, cssW, cssH);

    // 裁剪至主地图区域
    c.save();
    c.beginPath();
    c.rect(padL, padT, mapW, mapH);
    c.clip();

    // 2. 日照区底图（NASA Blue Marble）
    if (dayLoaded) {
      drawShiftedEquirectImage(c, dayImg, padL, padT, mapW, mapH);
    } else {
      c.fillStyle = "#16304c";
      c.fillRect(padL, padT, mapW, mapH);
    }

    // 3. 计算实时天文晨昏线（Solar Terminator）
    const termPts = [];
    const tanDec = Math.tan(sun.decRad);
    const safeTanDec = Math.abs(tanDec) < 1e-4 ? (tanDec >= 0 ? 1e-4 : -1e-4) : tanDec;
    const sampleN = 180;
    for (let i = 0; i <= sampleN; i++) {
      const frac = i / sampleN;
      const x = padL + frac * mapW;
      const lon = centerLon - 180 + frac * 360;
      const ha = (lon - sun.lon) * DEG2RAD;
      const lat = Math.atan(-Math.cos(ha) / safeTanDec) * RAD2DEG;
      termPts.push([x, latToY(lat, padT, mapH)]);
    }
    const nightPoleY = sun.decRad >= 0 ? padT + mapH : padT;

    // 黑夜区裁剪：叠加 NASA Black Marble 夜间城市灯光 + 深蓝夜影
    c.save();
    c.beginPath();
    c.moveTo(termPts[0][0], termPts[0][1]);
    for (let i = 1; i < termPts.length; i++) c.lineTo(termPts[i][0], termPts[i][1]);
    c.lineTo(padL + mapW, nightPoleY);
    c.lineTo(padL, nightPoleY);
    c.closePath();
    c.clip();

    if (nightLoaded) {
      drawShiftedEquirectImage(c, nightImg, padL, padT, mapW, mapH);
      c.fillStyle = "rgba(2, 8, 23, 0.24)";
      c.fillRect(padL, padT, mapW, mapH);
    } else {
      c.fillStyle = "rgba(2, 6, 23, 0.56)";
      c.fillRect(padL, padT, mapW, mapH);
    }
    c.restore();

    // 4. 经纬网格（30° 间隔 + 赤道实线）
    c.lineWidth = 0.65;
    c.strokeStyle = "rgba(226, 232, 240, 0.22)";
    c.setLineDash([3, 3]);
    for (let lat = -60; lat <= 60; lat += 30) {
      const y = latToY(lat, padT, mapH);
      c.beginPath();
      c.moveTo(padL, y);
      c.lineTo(padL + mapW, y);
      c.stroke();
    }
    for (let deg = -180; deg <= 180; deg += 30) {
      const x = padL + ((deg + 180) / 360) * mapW;
      c.beginPath();
      c.moveTo(x, padT);
      c.lineTo(x, padT + mapH);
      c.stroke();
    }
    c.setLineDash([]);
    const eqY = latToY(0, padT, mapH);
    c.strokeStyle = "rgba(226, 232, 240, 0.38)";
    c.lineWidth = 0.85;
    c.beginPath();
    c.moveTo(padL, eqY);
    c.lineTo(padL + mapW, eqY);
    c.stroke();

    // 晨昏线亮边（柔光金橙色）
    c.beginPath();
    c.moveTo(termPts[0][0], termPts[0][1]);
    for (let i = 1; i < termPts.length; i++) c.lineTo(termPts[i][0], termPts[i][1]);
    c.strokeStyle = "rgba(251, 191, 36, 0.78)";
    c.lineWidth = 1.4;
    c.stroke();

    // 太阳直射点图标（☀）
    const sunX = lonToX(sun.lon, padL, mapW);
    const sunY = latToY(sun.lat, padT, mapH);
    const sunGrad = c.createRadialGradient(sunX, sunY, 1, sunX, sunY, 16);
    sunGrad.addColorStop(0, "rgba(253, 224, 71, 0.96)");
    sunGrad.addColorStop(0.45, "rgba(250, 204, 21, 0.36)");
    sunGrad.addColorStop(1, "rgba(250, 204, 21, 0)");
    c.fillStyle = sunGrad;
    c.beginPath();
    c.arc(sunX, sunY, 16, 0, Math.PI * 2);
    c.fill();
    c.fillStyle = "#fde047";
    c.strokeStyle = "#b45309";
    c.lineWidth = 1;
    c.beginPath();
    c.arc(sunX, sunY, 4.2, 0, Math.PI * 2);
    c.fill();
    c.stroke();

    // 5. 正弦波星下点轨道轨迹（已过虚线 + 未来实线）
    let inSun = null;
    if (orbit && live) {
      const sm = orbit.samples || [];
      const pastPts = sm.slice(0, live.idx + 1).map((p) => [p[1], p[2]]);
      pastPts.push([live.lon, live.lat]);
      const futurePts = [[live.lon, live.lat], ...sm.slice(live.idx + 1).map((p) => [p[1], p[2]])];

      // 卫星地平覆盖足迹圆（球面小圆）
      const footprint = computeHorizonFootprint(live.lon, live.lat, live.alt, 72);
      c.strokeStyle = "rgba(56, 189, 248, 0.85)";
      c.lineWidth = 1.25;
      c.setLineDash([4, 3]);
      strokeWrappedPolyline(c, footprint, padL, padT, mapW, mapH);
      c.setLineDash([]);

      // 已过轨迹（浅银白虚线）
      c.strokeStyle = "rgba(226, 232, 240, 0.72)";
      c.lineWidth = 1.5;
      c.setLineDash([5, 4]);
      strokeWrappedPolyline(c, pastPts, padL, padT, mapW, mapH);
      c.setLineDash([]);

      // 未来轨迹（正弦波高亮金橙线）
      c.strokeStyle = "#fbbf24";
      c.lineWidth = 2.1;
      strokeWrappedPolyline(c, futurePts, padL, padT, mapW, mapH);

      // 卫星当前位置标点
      const satX = lonToX(live.lon, padL, mapW);
      const satY = latToY(live.lat, padT, mapH);
      inSun = isSatelliteInSunlight(live.lon, live.lat, live.alt, sun);

      c.fillStyle = inSun ? "rgba(16, 185, 129, 0.30)" : "rgba(129, 140, 248, 0.34)";
      c.beginPath();
      c.arc(satX, satY, 10.5, 0, Math.PI * 2);
      c.fill();

      c.fillStyle = inSun ? "#10b981" : "#818cf8";
      c.strokeStyle = "#ffffff";
      c.lineWidth = 1.6;
      c.beginPath();
      c.arc(satX, satY, 4.8, 0, Math.PI * 2);
      c.fill();
      c.stroke();

      // 卫星标签（防出界自动左右翻转）
      const label = `${orbit.satellite_id} · ${Math.round(live.alt)} km`;
      c.font = "600 11px ui-monospace, SFMono-Regular, Menlo, monospace";
      const tw = c.measureText(label).width;
      const flipLeft = satX + tw + 18 > padL + mapW;
      const lx = flipLeft ? satX - tw - 14 : satX + 10;
      const ly = Math.max(padT + 14, Math.min(padT + mapH - 6, satY - 8));
      c.fillStyle = "rgba(13, 17, 23, 0.84)";
      c.fillRect(lx - 4, ly - 11, tw + 8, 15);
      c.strokeStyle = inSun ? "#10b981" : "#818cf8";
      c.lineWidth = 0.95;
      c.strokeRect(lx - 4, ly - 11, tw + 8, 15);
      c.fillStyle = "#f8fafc";
      c.fillText(label, lx, ly);
    }

    c.restore(); // 结束地图裁剪

    // 6. 地图外框与经纬度刻度文字
    c.strokeStyle = isDark ? "#30363d" : "#d0d7de";
    c.lineWidth = 1;
    c.strokeRect(padL, padT, mapW, mapH);

    c.fillStyle = isDark ? "#8b949e" : "#57606a";
    c.font = "10px ui-monospace, SFMono-Regular, Menlo, monospace";
    c.textAlign = "right";
    c.textBaseline = "middle";
    for (let lat = -60; lat <= 60; lat += 30) {
      const y = latToY(lat, padT, mapH);
      const txt = lat === 0 ? "0°" : `${Math.abs(lat)}°${lat > 0 ? "N" : "S"}`;
      c.fillText(txt, padL - 4, y);
    }
    c.textAlign = "center";
    c.textBaseline = "top";
    for (let offset = -150; offset <= 150; offset += 30) {
      let deg = centerLon + offset;
      while (deg > 180) deg -= 360;
      while (deg < -180) deg += 360;
      const x = padL + ((offset + 180) / 360) * mapW;
      const txt =
        deg === 0 ? "0°" : Math.abs(deg) === 180 ? "180°" : `${Math.abs(deg)}°${deg > 0 ? "E" : "W"}`;
      c.fillText(txt, x, padT + mapH + 4);
    }

    c.restore();

    const metaEl = $("orbit-2d-meta");
    if (metaEl) {
      const sunStr = `太阳直射点 ${formatLonLat(sun.lon, sun.lat)}`;
      const satStr = live
        ? `星下点 ${formatLonLat(live.lon, live.lat)} · ${inSun ? "日照区" : "地影区"}`
        : "未选择卫星";
      metaEl.textContent = `${sunStr} · ${satStr}`;
    }
  }

  function open() {
    const win = $("modal-orbit-2d");
    if (!win) return;
    win.classList.remove("hidden");
    if (!win.dataset.dragged) {
      const card = $("orbit-card");
      const cardRect = card && !card.classList.contains("hidden") ? card.getBoundingClientRect() : null;
      const w = win.offsetWidth || 720;
      const left = cardRect
        ? Math.max(12, Math.min(window.innerWidth - w - 12, Math.round(cardRect.right + 12)))
        : Math.max(12, Math.round((window.innerWidth - w) / 2));
      const top = cardRect && cardRect.height > 0 ? Math.round(cardRect.top) : 98;
      win.style.left = `${left}px`;
      win.style.top = `${top}px`;
    }
    render();
  }

  function close() {
    const win = $("modal-orbit-2d");
    if (win) win.classList.add("hidden");
  }

  function toggle() {
    if (isOpen()) close();
    else open();
    return isOpen();
  }

  function initDrag() {
    const win = $("modal-orbit-2d");
    const handle = $("orbit-2d-drag-handle");
    if (!win || !handle) return;
    let dragging = false;
    let startX = 0;
    let startY = 0;
    let origLeft = 0;
    let origTop = 0;

    handle.addEventListener("mousedown", (e) => {
      if (e.button !== 0 || e.target.closest("button, a, input, select")) return;
      dragging = true;
      const rect = win.getBoundingClientRect();
      startX = e.clientX;
      startY = e.clientY;
      origLeft = rect.left;
      origTop = rect.top;
      win.dataset.dragged = "1";
      document.body.style.userSelect = "none";
      e.preventDefault();
    });

    window.addEventListener("mousemove", (e) => {
      if (!dragging) return;
      const dx = e.clientX - startX;
      const dy = e.clientY - startY;
      const maxL = Math.max(12, window.innerWidth - win.offsetWidth - 12);
      const maxT = Math.max(48, window.innerHeight - 64);
      const nextL = Math.max(12, Math.min(maxL, origLeft + dx));
      const nextT = Math.max(48, Math.min(maxT, origTop + dy));
      win.style.left = `${Math.round(nextL)}px`;
      win.style.top = `${Math.round(nextT)}px`;
    });

    window.addEventListener("mouseup", () => {
      if (!dragging) return;
      dragging = false;
      document.body.style.userSelect = "";
    });
  }

  function bindEvents() {
    initDrag();
    $("btn-orbit-2d-close")?.addEventListener("click", () => {
      close();
      ctx.onToggleChanged?.();
    });
    $("btn-orbit-2d-center")?.addEventListener("click", () => {
      centerLon = centerLon === 105 ? 0 : 105;
      render();
    });
    $("orbit-2d-canvas")?.addEventListener("click", (e) => {
      const canvas = $("orbit-2d-canvas");
      if (!canvas) return;
      const rect = canvas.getBoundingClientRect();
      const padL = 32;
      const padR = 10;
      const padT = 8;
      const padB = 20;
      const mapW = rect.width - padL - padR;
      const mapH = rect.height - padT - padB;
      const x = e.clientX - rect.left;
      const y = e.clientY - rect.top;
      if (x < padL || x > padL + mapW || y < padT || y > padT + mapH) return;
      const lon = xToLon(x, padL, mapW);
      const lat = yToLat(y, padT, mapH);
      getEarth()?.setView?.({ longitude: lon, latitude: lat, height: 11_000_000, tilt: 0 });
    });
    window.addEventListener("resize", () => {
      if (isOpen()) render();
    });
  }

  return {
    open,
    close,
    toggle,
    isOpen,
    render,
    bindEvents,
  };
}
