const DATA = __DATA__;
const P = DATA.P;
const STATIONS = DATA.stations;
const RAIL_RANGE = DATA.railRange;

const stage = document.querySelector(".cp-stage");
const svg = stage.querySelector("svg");
const readout = document.querySelector("[data-readout]");
const statusEl = stage.querySelector("[data-status]");

const carriageEl = svg.querySelector('[data-part="carriage"]');
const plungerEl = svg.querySelector('[data-part="rmse-plunger"]');
const needleEl = svg.querySelector('[data-part="rmse-needle"]');
const knobPtrEl = svg.querySelector('[data-part="knob-ptr"]');
const gpuRamEl = svg.querySelector('[data-part="gpu-ram"]');
const tagStampEl = svg.querySelector('[data-part="tag-stamper"]');
const bridgeLiftEl = svg.querySelector('[data-part="gantry-upper"]');
const springBackEl = svg.querySelector('[data-part="coil-back"]');
const springFrontEl = svg.querySelector('[data-part="coil-front"]');

const scrTitle = svg.querySelector("[data-scr-title]");
const scrPct = svg.querySelector("[data-scr-pct]");
const scrSub = svg.querySelector("[data-scr-sub]");
const scrRmse = svg.querySelector("[data-scr-rmse]");
const scrBar = svg.querySelector("[data-scr-bar]");
const stageViews = [...svg.querySelectorAll("[data-stage-view]")];
const stationLeds = [...svg.querySelectorAll("[data-station-led]")];

const still = matchMedia("(prefers-reduced-motion: reduce)");
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

let cx = STATIONS[0].x;
let targetX = STATIONS[0].x;
let lifted = false;
let liftSpring = { x: 0, v: 0 };
let needleSpring = { x: 4.6, v: 0 };
let gpuSpring = { x: 0, v: 0 };
let stampSpring = { x: 0, v: 0 };

let frame = 0;
let last = 0;
let visible = false;
let touring = !still.matches;
let tourClock = 0;
let idleTimer = 0;
let dragging = false;
let lastAnnouncedIdx = -1;

function stepSpring(s, want, dt, stiff, drag, calm) {
  if (calm) {
    s.x = want;
    s.v = 0;
    return true;
  }
  const steps = 4;
  const h = dt / steps;
  for (let i = 0; i < steps; i++) {
    s.v += ((want - s.x) * stiff - s.v * drag) * h;
    s.x += s.v * h;
  }
  if (Math.abs(want - s.x) < 5e-4 && Math.abs(s.v) < 5e-4) {
    s.x = want;
    s.v = 0;
    return true;
  }
  return false;
}

function needlePathAt(rmseM) {
  // Map RMSE [1.5m .. 5.2m] onto 260 degrees of sweep on the Station 3 dial face
  const norm = clamp((rmseM - 1.5) / 3.7, 0, 1);
  const angle = (-0.72 + norm * 1.44) * Math.PI;
  const [dx, dy, dz] = DATA.dial;
  const r = DATA.dialR;
  const tail = [dx - Math.sin(angle) * 2.8, dy + Math.cos(angle) * 2.8];
  const tip = [dx + Math.sin(angle) * (r - 3.6), dy - Math.cos(angle) * (r - 3.6)];
  return lineOnTop(tail, tip, dz + 0.18, P);
}

function knobPtrPathAt(share) {
  const angle = (-0.75 + share * 1.5) * Math.PI;
  const [kx, ky, kz] = DATA.knob;
  const r = DATA.knobR;
  return lineOnTop(
    [kx, ky],
    [kx + Math.sin(angle) * (r - 0.7), ky - Math.cos(angle) * (r - 0.7)],
    kz + 0.12,
    P,
  );
}

function pipelineAt(posX) {
  const x = clamp(posX, RAIL_RANGE[0], RAIL_RANGE[1]);
  const rawIdx = (x - DATA.stationStartX) / DATA.stationStepX;
  const cIdx = clamp(rawIdx, 0, STATIONS.length - 1);
  const i0 = Math.min(STATIONS.length - 2, Math.max(0, Math.floor(cIdx)));
  const frac = clamp(cIdx - i0, 0, 1);
  const ease = frac * frac * (3 - 2 * frac);
  const s0 = STATIONS[i0];
  const s1 = STATIONS[i0 + 1];
  const nearestIdx = Math.round(cIdx);
  const nearest = STATIONS[nearestIdx];
  const pct = Math.round(s0.pct + (s1.pct - s0.pct) * ease);
  const rmseM = s0.rmseM + (s1.rmseM - s0.rmseM) * ease;
  const gpu = Math.max(0, 1 - Math.abs(rawIdx - 4) / 0.55);
  const stamp = Math.max(0, 1 - Math.abs(rawIdx - 5) / 0.48);
  return {
    x,
    share: (x - RAIL_RANGE[0]) / (RAIL_RANGE[1] - RAIL_RANGE[0]),
    nearestIdx,
    nearest,
    pct,
    rmseM,
    gpuEngage: lifted ? 0 : gpu * gpu * (3 - 2 * gpu),
    stampEngage: lifted ? 0 : stamp * stamp * (3 - 2 * stamp),
  };
}

function announceChoice(st) {
  const desc = `工位 ${st.nearest.num} ${st.nearest.cnName}，总进度 ${st.pct}%，几何精度 RMSE ${st.rmseM.toFixed(2)} 米${lifted ? "，龙门检修抬升已开启" : ""}`;
  stage.setAttribute("aria-valuenow", String(st.nearestIdx + 1));
  stage.setAttribute("aria-valuetext", desc);
  if (statusEl && lastAnnouncedIdx !== st.nearestIdx) {
    lastAnnouncedIdx = st.nearestIdx;
    statusEl.textContent = desc;
  }
}

function draw() {
  const st = pipelineAt(cx);
  if (carriageEl) {
    carriageEl.setAttribute("transform", translateAlong(P, [cx, 0, 0]));
  }

  // Return coil spring on the right side of the lead screw compresses smoothly as carriage advances
  if (springBackEl && springFrontEl) {
    const c = coil(cx + 13.5, DATA.leadEnd, [0, DATA.leadZ], 2.5, 9, "x", P);
    springBackEl.setAttribute("d", c.back);
    springFrontEl.setAttribute("d", c.front);
  }

  // Plunger height rides the RMSE drop (higher at 4.60m raw RPC, settles lower at 2.25m calibrated lock)
  const plungerDz = ((needleSpring.x - 2.25) / (4.6 - 2.25)) * 2.6;
  if (plungerEl) {
    plungerEl.setAttribute("transform", translateAlong(P, [0, 0, plungerDz]));
  }
  if (needleEl) {
    needleEl.setAttribute("d", needlePathAt(needleSpring.x));
  }
  if (knobPtrEl) {
    knobPtrEl.setAttribute("d", knobPtrPathAt(st.share));
  }
  if (gpuRamEl) {
    const dz = -gpuSpring.x * 4.2;
    if (Math.abs(dz) < 0.01) gpuRamEl.removeAttribute("transform");
    else gpuRamEl.setAttribute("transform", translateAlong(P, [0, 0, dz]));
  }
  if (tagStampEl) {
    const dz = -stampSpring.x * 4.6;
    if (Math.abs(dz) < 0.01) tagStampEl.removeAttribute("transform");
    else tagStampEl.setAttribute("transform", translateAlong(P, [0, 0, dz]));
  }
  if (bridgeLiftEl) {
    const dz = liftSpring.x * 13;
    if (Math.abs(dz) < 0.01) {
      bridgeLiftEl.removeAttribute("transform");
      holdStill(bridgeLiftEl, [0, 0]);
    } else {
      const tr = translateAlong(P, [0, 0, dz]);
      bridgeLiftEl.setAttribute("transform", tr);
      const m = /translate\(([-\d.]+)\s+([-\d.]+)\)/.exec(tr);
      if (m) holdStill(bridgeLiftEl, [Number(m[1]), Number(m[2])]);
    }
  }

  // Update station LEDs & tilted CRT inspection monitor
  stationLeds.forEach((el, idx) => {
    el.setAttribute("data-on", idx <= st.nearestIdx ? "1" : "0");
  });
  stageViews.forEach((el, idx) => {
    el.setAttribute("data-active", idx === st.nearestIdx ? "1" : "0");
  });
  if (scrTitle) scrTitle.textContent = `${st.nearest.num} ${st.nearest.shortCn}`;
  if (scrPct) scrPct.textContent = `${st.pct}%`;
  if (scrSub) scrSub.textContent = st.nearest.screenSub;
  if (scrRmse) scrRmse.textContent = `RMSE ${needleSpring.x.toFixed(2)}m`;
  if (scrBar) {
    const maxW = 156;
    scrBar.setAttribute("width", Math.max(4, (maxW * st.pct) / 100).toFixed(1));
  }

  const text = `${st.nearest.num} ${st.nearest.shortCn} · ${st.pct}% · RMSE ${needleSpring.x.toFixed(2)} m${liftSpring.x > 0.15 ? " · 检修抬升" : ""}`;
  if (readout && readout.textContent !== text) {
    readout.textContent = text;
  }
}

function tourTargetAt(clock) {
  // Dwell ~2.1s at each of the 8 real pipeline stations so every stage can be read calmly
  const idx = Math.floor(clock / 2.1) % STATIONS.length;
  return STATIONS[idx].x;
}

function tick(now) {
  const dt = last ? Math.min((now - last) / 1000, 1 / 30) : 1 / 60;
  last = now;
  const calm = still.matches;

  if (touring && !calm) {
    tourClock += dt;
    targetX = tourTargetAt(tourClock);
  }

  if (calm) {
    cx = targetX;
  } else {
    cx += (targetX - cx) * (1 - Math.exp(-dt / 0.22));
    if (Math.abs(targetX - cx) < 0.015) cx = targetX;
  }

  const st = pipelineAt(cx);
  const s1 = stepSpring(needleSpring, st.rmseM, dt, 320, 28, calm);
  const s2 = stepSpring(gpuSpring, st.gpuEngage, dt, 260, 26, calm);
  const s3 = stepSpring(stampSpring, st.stampEngage, dt, 300, 28, calm);
  const s4 = stepSpring(liftSpring, lifted ? 1 : 0, dt, 140, 20, calm);

  draw();

  const settled = !touring && cx === targetX && s1 && s2 && s3 && s4;
  frame = visible && !settled ? requestAnimationFrame(tick) : 0;
}

function run() {
  if (!frame && visible) {
    last = 0;
    frame = requestAnimationFrame(tick);
  }
}

function holdTour() {
  touring = false;
  clearTimeout(idleTimer);
  idleTimer = setTimeout(() => {
    if (!dragging && !lifted && !still.matches) {
      const curIdx = pipelineAt(cx).nearestIdx;
      tourClock = curIdx * 2.1;
      touring = true;
      run();
    }
  }, 3600);
}

function steerTo(nextX, announce = false) {
  holdTour();
  targetX = clamp(nextX, RAIL_RANGE[0], RAIL_RANGE[1]);
  if (announce) announceChoice(pipelineAt(targetX));
  run();
}

function pointerToRailX(clientX, clientY) {
  const rect = svg.getBoundingClientRect();
  const vbX = ((clientX - rect.left) / Math.max(1, rect.width)) * DATA.width;
  const vbY = ((clientY - rect.top) / Math.max(1, rect.height)) * DATA.height;
  const [o0, o1] = DATA.railScreen0;
  const [e0, e1] = DATA.railScreen1;
  const dx = e0 - o0;
  const dy = e1 - o1;
  const len2 = Math.max(1, dx * dx + dy * dy);
  const t = clamp(((vbX - o0) * dx + (vbY - o1) * dy) / len2, 0, 1);
  return RAIL_RANGE[0] + t * (RAIL_RANGE[1] - RAIL_RANGE[0]);
}

stage.addEventListener("pointerdown", (e) => {
  dragging = true;
  try {
    stage.setPointerCapture(e.pointerId);
  } catch (_) {}
  steerTo(pointerToRailX(e.clientX, e.clientY), true);
});

stage.addEventListener("pointermove", (e) => {
  if (!dragging && e.pointerType === "touch") return;
  steerTo(pointerToRailX(e.clientX, e.clientY), dragging);
});

const endDrag = (e) => {
  if (!dragging) return;
  dragging = false;
  try {
    stage.releasePointerCapture(e.pointerId);
  } catch (_) {}
  // Gently snap to nearest station detent when released within 8 units
  const st = pipelineAt(targetX);
  if (Math.abs(targetX - st.nearest.x) < 10) {
    targetX = st.nearest.x;
  }
  announceChoice(pipelineAt(targetX));
  holdTour();
  run();
};
stage.addEventListener("pointerup", endDrag);
stage.addEventListener("pointercancel", endDrag);

stage.addEventListener("keydown", (e) => {
  const curBase = touring ? cx : targetX;
  const curIdx = pipelineAt(curBase).nearestIdx;
  if (e.key === "ArrowRight" || e.key === "ArrowUp") {
    e.preventDefault();
    const next = Math.min(STATIONS.length - 1, curIdx + (e.shiftKey ? 2 : 1));
    steerTo(STATIONS[next].x, true);
  } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
    e.preventDefault();
    const next = Math.max(0, curIdx - (e.shiftKey ? 2 : 1));
    steerTo(STATIONS[next].x, true);
  } else if (e.key === "Home") {
    e.preventDefault();
    steerTo(STATIONS[0].x, true);
  } else if (e.key === "End") {
    e.preventDefault();
    steerTo(STATIONS[STATIONS.length - 1].x, true);
  } else if (e.key >= "1" && e.key <= "8") {
    e.preventDefault();
    steerTo(STATIONS[Number(e.key) - 1].x, true);
  } else if (e.key === " " || e.key === "Enter") {
    e.preventDefault();
    lifted = !lifted;
    holdTour();
    announceChoice(pipelineAt(targetX));
    run();
  } else if (e.key === "Escape") {
    e.preventDefault();
    lifted = false;
    holdTour();
    announceChoice(pipelineAt(targetX));
    run();
  }
});

stage.addEventListener("focus", () => {
  announceChoice(pipelineAt(cx));
});

new IntersectionObserver(
  (entries) => {
    visible = entries[entries.length - 1].isIntersecting;
    if (visible) run();
  },
  { rootMargin: "120px 0px" },
).observe(stage);

draw();
