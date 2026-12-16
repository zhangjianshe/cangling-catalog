import { keeper_command, keeper_image } from "./pkg/cangling_desktop.js";

let ready = false;
let activeBackend = "webgl2";
let gpuRendererName = "WebGL2";
let lastViewJson = "";
let lastCameraSampleTs = 0;
let lastPointerPickTs = 0;
let lastCameraMoveTs = 0;
let pointerDownPos = null;
let fpsFrameCount = 0;
let fpsWindowStart = performance.now();
let measuredFps = 0;

// Image layer upload cache: id -> polygonJson
const uploadedImages = new Map();
const activeFetchControllers = new Set();
let imageGeneration = 0;
let pendingVectorScene = null;
let pendingLayersConfig = { boundaries: false, graticule: false, source: 0 };
let pendingBackground = "#090e14";
let pendingInitialCamera = {
  longitude: 105.0,
  latitude: 33.5,
  height: 8_800_000,
  tilt: 0,
  heading: 0,
};

const listeners = {
  ready: new Set(),
  camera: new Set(),
  pointer: new Set(),
  vectorPick: new Set(),
  groundClick: new Set(),
  dblclickLocation: new Set(),
};

function callNative(method, args = {}) {
  return JSON.parse(keeper_command(method, JSON.stringify(args)));
}

function emit(kind, payload) {
  for (const fn of listeners[kind] || []) {
    try {
      fn(payload);
    } catch (err) {
      console.error(`[catalogEarth:${kind}]`, err);
    }
  }
}

function cancelImageFetches() {
  imageGeneration += 1;
  for (const ctrl of activeFetchControllers) {
    ctrl.abort();
  }
  activeFetchControllers.clear();
}

async function applyImageOverlays(descriptors = []) {
  cancelImageFetches();
  const turn = imageGeneration;
  const capped = descriptors.filter((d) => d && d.id && Array.isArray(d.polygon)).slice(0, 8);
  if (!ready) {
    return;
  }

  const wantedIds = new Set(capped.map((d) => d.id));
  for (const cachedId of Array.from(uploadedImages.keys())) {
    if (!wantedIds.has(cachedId)) {
      uploadedImages.delete(cachedId);
    }
  }

  // First prune any removed IDs so Rust's 8-layer GPU slot budget is freed before new uploads.
  const alreadyUploadedScene = capped
    .filter((d) => uploadedImages.get(d.id) === JSON.stringify(d.polygon))
    .map((d) => ({
      id: d.id,
      visible: d.visible !== false,
      polygon: d.polygon,
    }));
  try {
    callNative("image_scene", alreadyUploadedScene);
  } catch (err) {
    console.warn("[catalogEarth:image_scene prune]", err);
  }

  await Promise.all(
    capped
      .filter((d) => d.visible !== false && d.url)
      .map(async (layer) => {
        const polyJson = JSON.stringify(layer.polygon);
        if (uploadedImages.get(layer.id) === polyJson) {
          return;
        }
        const controller = new AbortController();
        const timer = setTimeout(() => controller.abort(), 15000);
        activeFetchControllers.add(controller);
        try {
          const resp = await fetch(layer.url, {
            signal: controller.signal,
            credentials: "same-origin",
          });
          if (!resp.ok) {
            return;
          }
          const bytes = new Uint8Array(await resp.arrayBuffer());
          if (turn !== imageGeneration || !ready) {
            return;
          }
          keeper_image(layer.id, bytes, polyJson);
          uploadedImages.set(layer.id, polyJson);
        } catch (err) {
          if (err?.name !== "AbortError") {
            console.warn(`[catalogEarth:keeper_image ${layer.id}]`, err);
          }
        } finally {
          clearTimeout(timer);
          activeFetchControllers.delete(controller);
        }
      })
  );

  if (turn !== imageGeneration || !ready) {
    return;
  }

  const finalScene = capped
    .filter((d) => uploadedImages.has(d.id))
    .map((d) => ({
      id: d.id,
      visible: d.visible !== false,
      polygon: d.polygon,
    }));
  try {
    callNative("image_scene", finalScene);
  } catch (err) {
    console.warn("[catalogEarth:image_scene apply]", err);
  }
}

const catalogEarth = {
  isReady() {
    return ready;
  },
  setBackendName(name, rendererDesc = "") {
    activeBackend = name || "webgl2";
    if (rendererDesc) gpuRendererName = rendererDesc;
  },
  getBackendName() {
    return activeBackend;
  },
  getGpuRendererName() {
    return gpuRendererName;
  },
  getFps() {
    return measuredFps;
  },
  on(kind, fn) {
    if (!listeners[kind] || typeof fn !== "function") return () => {};
    listeners[kind].add(fn);
    if (kind === "ready" && ready) {
      setTimeout(() => fn(catalogEarth.getView()), 0);
    }
    return () => listeners[kind].delete(fn);
  },
  getView() {
    if (!ready) return { ...pendingInitialCamera };
    try {
      return callNative("get_view");
    } catch {
      return { ...pendingInitialCamera };
    }
  },
  setView(partial = {}) {
    const base = ready ? catalogEarth.getView() : pendingInitialCamera;
    const next = {
      longitude: Number.isFinite(partial.longitude) ? partial.longitude : base.longitude,
      latitude: Number.isFinite(partial.latitude) ? partial.latitude : base.latitude,
      height: Math.min(
        40_000_000,
        Math.max(30, Number.isFinite(partial.height) ? partial.height : base.height)
      ),
      tilt: Math.min(75, Math.max(0, Number.isFinite(partial.tilt) ? partial.tilt : base.tilt)),
      heading: Number.isFinite(partial.heading) ? partial.heading : base.heading,
    };
    pendingInitialCamera = next;
    if (!ready) return next;
    const applied = callNative("set_view", next);
    lastViewJson = JSON.stringify(applied);
    emit("camera", applied);
    return applied;
  },
  zoomByFactor(factor = 0.62) {
    const cur = catalogEarth.getView();
    return catalogEarth.setView({
      ...cur,
      height: Math.min(30_000_000, Math.max(40, cur.height * factor)),
    });
  },
  toggleTilt() {
    const cur = catalogEarth.getView();
    const nextTilt = cur.tilt > 8 ? 0 : 42;
    return catalogEarth.setView({
      ...cur,
      tilt: nextTilt,
    });
  },
  resetNorth() {
    const cur = catalogEarth.getView();
    return catalogEarth.setView({
      ...cur,
      heading: 0,
      tilt: 0,
    });
  },
  /** 与键盘 H 键相同：平滑飞回启动时的正北朝上全局视角 */
  flyHome() {
    if (!ready) return null;
    try {
      return callNative("fly_home");
    } catch (err) {
      console.warn("[catalogEarth:fly_home]", err);
      return null;
    }
  },
  pickNormalized(nx, ny) {
    if (!ready) return null;
    if (!Number.isFinite(nx) || !Number.isFinite(ny)) return null;
    const clampedX = Math.min(1, Math.max(0, nx));
    const clampedY = Math.min(1, Math.max(0, ny));
    try {
      return callNative("pick", { x: clampedX, y: clampedY });
    } catch {
      return null;
    }
  },
  pickClientPoint(clientX, clientY) {
    if (!ready || !window.innerWidth || !window.innerHeight) return null;
    return catalogEarth.pickNormalized(clientX / window.innerWidth, clientY / window.innerHeight);
  },
  setLayers(patch = {}) {
    pendingLayersConfig = { ...pendingLayersConfig, ...patch };
    if (!ready) return pendingLayersConfig;
    return callNative("layers", pendingLayersConfig);
  },
  getLayers() {
    return { ...pendingLayersConfig };
  },
  setBackground(color = "#090e14") {
    pendingBackground = color;
    document.documentElement.style.backgroundColor = color;
    document.body.style.backgroundColor = color;
    if (!ready) return { color };
    return callNative("set_background", { color });
  },
  setVectorScene(layers = []) {
    pendingVectorScene = Array.isArray(layers) ? layers.slice(0, 32) : [];
    if (!ready) return null;
    return callNative("vector_scene", pendingVectorScene);
  },
  setImageOverlays(descriptors = []) {
    return applyImageOverlays(descriptors);
  },
};

window.catalogEarth = catalogEarth;

// IMPORTANT: cangling-earth-ready and cangling-earth-frame fire while Rust holds a RefCell borrow.
// Always defer keeper_command calls via setTimeout(..., 0) to prevent re-entrant RefCell panics.
window.addEventListener("cangling-earth-ready", () => {
  const statusEl = document.getElementById("status");
  if (statusEl) {
    statusEl.remove();
  }
  setTimeout(() => {
    try {
      callNative("set_background", { color: pendingBackground });
      callNative("layers", pendingLayersConfig);
      const view = callNative("set_view", pendingInitialCamera);
      if (pendingVectorScene) {
        callNative("vector_scene", pendingVectorScene);
      }
      ready = true;
      lastViewJson = JSON.stringify(view);
      emit("ready", view);
      emit("camera", view);
    } catch (err) {
      console.error("[catalogEarth:init]", err);
    }
  }, 0);
});

window.addEventListener("cangling-earth-frame", () => {
  if (!ready) return;
  const now = performance.now();
  fpsFrameCount += 1;
  const fpsElapsed = now - fpsWindowStart;
  if (fpsElapsed >= 500) {
    measuredFps = Math.round((fpsFrameCount * 1000) / fpsElapsed);
    fpsFrameCount = 0;
    fpsWindowStart = now;
  }
  if (now - lastCameraSampleTs < 350) return;
  lastCameraSampleTs = now;
  setTimeout(() => {
    if (!ready) return;
    try {
      const view = callNative("get_view");
      const encoded = JSON.stringify(view);
      if (encoded !== lastViewJson) {
        lastViewJson = encoded;
        lastCameraMoveTs = performance.now();
        emit("camera", view);
      }
    } catch {
      // ignore transient frame query error
    }
  }, 0);
});

document.addEventListener("visibilitychange", () => {
  if (!ready) return;
  try {
    callNative("pause", document.hidden);
  } catch {
    // ignore
  }
});

window.addEventListener("pointerdown", (e) => {
  if (e.target?.tagName !== "CANVAS") return;
  pointerDownPos = { x: e.clientX, y: e.clientY, button: e.button };
});

window.addEventListener("pointermove", (e) => {
  if (!ready || e.buttons !== 0 || e.target?.tagName !== "CANVAS") return;
  const now = performance.now();
  if (now - lastPointerPickTs < 150 || now - lastCameraMoveTs < 220) return;
  lastPointerPickTs = now;
  const hit = catalogEarth.pickClientPoint(e.clientX, e.clientY);
  emit("pointer", hit);
});

window.addEventListener("click", (e) => {
  if (!ready || e.target?.tagName !== "CANVAS") return;
  if (pointerDownPos) {
    const dx = e.clientX - pointerDownPos.x;
    const dy = e.clientY - pointerDownPos.y;
    if (Math.hypot(dx, dy) > 5) {
      return;
    }
  }
  try {
    const nx = e.clientX / window.innerWidth;
    const ny = e.clientY / window.innerHeight;
    const picked = callNative("vector_pick", { x: nx, y: ny });
    if (picked) {
      emit("vectorPick", picked);
      return;
    }
    const ground = catalogEarth.pickNormalized(nx, ny);
    if (ground) {
      emit("groundClick", ground);
    }
  } catch {
    // ignore
  }
});

window.addEventListener("dblclick", (e) => {
  if (!ready || e.target?.tagName !== "CANVAS") return;
  const pt = catalogEarth.pickClientPoint(e.clientX, e.clientY);
  if (pt) {
    emit("dblclickLocation", pt);
  }
});
