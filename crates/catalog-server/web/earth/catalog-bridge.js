import {
  keeper_command,
  keeper_image,
  set_logo_visible,
  is_logo_visible,
  set_nav_visible,
  is_nav_visible,
  set_atmosphere_visible,
  is_atmosphere_visible,
} from "./pkg/cangling_desktop.js?v=19";

let ready = false;
let activeBackend = "webgl2";
let gpuRendererName = "WebGL2";
let lastViewJson = "";
let lastCameraSampleTs = 0;
let lastPointerPickTs = 0;
let lastPointerPickX = -1000;
let lastPointerPickY = -1000;
let lastCameraMoveTs = 0;
let pointerDownPos = null;
let fpsFrameCount = 0;
let fpsWindowStart = performance.now();
let measuredFps = 60;
let resizeCurtainEl = null;
let resizeCurtainFramesLeft = 0;
let resizeCurtainPreWidth = 0;
let resizeCurtainPreHeight = 0;
let resizeCurtainTimer = null;
let watchingFrames = false;
let cameraWatchStopTimer = null;
let fastPointerTracking = false;
let externalPaused = false;

function applyEffectivePauseState() {
  if (!ready) return;
  try {
    callNative("pause", Boolean(externalPaused || document.hidden));
  } catch {
    // ignore
  }
}

function syncNativeFrameWatch(wantWatch) {
  const next = Boolean(wantWatch);
  if (watchingFrames === next || !ready) return;
  watchingFrames = next;
  try {
    callNative("watch_frames", { active: next });
  } catch {
    // ignore
  }
}

function beginCameraWatch(durationMs = 2400) {
  if (!ready) return;
  syncNativeFrameWatch(true);
  if (cameraWatchStopTimer) {
    clearTimeout(cameraWatchStopTimer);
  }
  cameraWatchStopTimer = setTimeout(() => {
    cameraWatchStopTimer = null;
    try {
      const view = callNative("get_view");
      const encoded = JSON.stringify(view);
      if (encoded !== lastViewJson) {
        lastViewJson = encoded;
        schedulePersistCameraView(view);
        emit("camera", view);
      }
    } catch {
      // ignore
    }
    if (resizeCurtainFramesLeft <= 0) {
      syncNativeFrameWatch(false);
    }
  }, durationMs);
}

function hideResizeCurtain() {
  resizeCurtainFramesLeft = 0;
  if (!cameraWatchStopTimer) {
    syncNativeFrameWatch(false);
  }
  if (resizeCurtainTimer) {
    clearTimeout(resizeCurtainTimer);
    resizeCurtainTimer = null;
  }
  if (!resizeCurtainEl) return;
  resizeCurtainEl.style.transition = "opacity 70ms ease-out";
  resizeCurtainEl.style.opacity = "0";
  setTimeout(() => {
    if (resizeCurtainFramesLeft === 0 && resizeCurtainEl) {
      resizeCurtainEl.style.visibility = "hidden";
    }
  }, 80);
}

// Image layer upload cache: id -> { polyJson, polygon }
const uploadedImages = new Map();
const activeFetchControllers = new Set();
let imageGeneration = 0;
const EARTH_CAMERA_STORAGE_KEY = "cangling_catalog_earth_camera_v1";
const DEFAULT_INITIAL_CAMERA = {
  longitude: 105.0,
  latitude: 33.5,
  height: 8_800_000,
  tilt: 0,
  heading: 0,
};

function sanitizeCameraView(raw, fallback = DEFAULT_INITIAL_CAMERA) {
  if (!raw || typeof raw !== "object") {
    return { ...fallback };
  }
  const lonRaw = Number(raw.longitude);
  const latRaw = Number(raw.latitude);
  const heightRaw = Number(raw.height);
  const tiltRaw = Number(raw.tilt);
  const headingRaw = Number(raw.heading);

  const longitude = Number.isFinite(lonRaw)
    ? ((((lonRaw + 180) % 360) + 360) % 360) - 180
    : fallback.longitude;
  const latitude = Number.isFinite(latRaw)
    ? Math.min(89.999, Math.max(-89.999, latRaw))
    : fallback.latitude;
  const height = Number.isFinite(heightRaw)
    ? Math.min(40_000_000, Math.max(30, heightRaw))
    : fallback.height;
  const tilt = Number.isFinite(tiltRaw) ? Math.min(75, Math.max(0, tiltRaw)) : fallback.tilt;
  const heading = Number.isFinite(headingRaw)
    ? ((headingRaw % 360) + 360) % 360
    : fallback.heading;

  return { longitude, latitude, height, tilt, heading };
}

function loadSavedInitialCamera() {
  try {
    const raw = localStorage.getItem(EARTH_CAMERA_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_INITIAL_CAMERA };
    return sanitizeCameraView(JSON.parse(raw), DEFAULT_INITIAL_CAMERA);
  } catch {
    return { ...DEFAULT_INITIAL_CAMERA };
  }
}

let cameraPersistTimer = null;
let latestUnpersistedCamera = null;

function persistCameraViewNow(view) {
  if (cameraPersistTimer) {
    clearTimeout(cameraPersistTimer);
    cameraPersistTimer = null;
  }
  const target = view || latestUnpersistedCamera;
  if (!target) return;
  latestUnpersistedCamera = null;
  const clean = sanitizeCameraView(target, pendingInitialCamera);
  pendingInitialCamera = clean;
  try {
    localStorage.setItem(EARTH_CAMERA_STORAGE_KEY, JSON.stringify(clean));
  } catch {
    // ignore storage quota / privacy mode errors
  }
}

function schedulePersistCameraView(view) {
  if (!view) return;
  const clean = sanitizeCameraView(view, pendingInitialCamera);
  pendingInitialCamera = clean;
  latestUnpersistedCamera = clean;
  if (cameraPersistTimer) return;
  cameraPersistTimer = setTimeout(() => {
    cameraPersistTimer = null;
    persistCameraViewNow(latestUnpersistedCamera);
  }, 350);
}

let pendingVectorScene = null;
let pendingWorldLabels = [];
let pendingOverlayTileLayers = [];
let pendingOverlaySplit = { enabled: false, axis: "x", ratio: 0.5, flipped: false };
const DEFAULT_RASTER_DISPLAY_CHANNEL = {
  opacity: 1,
  hue: 0,
  saturation: 1,
  brightness: 1,
  contrast: 1,
  gamma: 1,
  invert: false,
};
let pendingRasterDisplayStyle = {
  overlay: { ...DEFAULT_RASTER_DISPLAY_CHANNEL },
  base: { ...DEFAULT_RASTER_DISPLAY_CHANNEL },
};
let pendingLogoVisible = true;
let pendingNavVisible = false;
let pendingAtmosphereVisible = true;
let pendingLayersConfig = {
  boundaries: false,
  graticule: false,
  logo: true,
  nav: false,
  atmosphere: true,
  source: 0,
};
let pendingBackground = "#090e14";
let pendingInitialCamera = loadSavedInitialCamera();

const listeners = {
  ready: new Set(),
  camera: new Set(),
  pointer: new Set(),
  vectorPick: new Set(),
  groundClick: new Set(),
  emptyClick: new Set(),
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

function isDetailOverlayId(id) {
  return typeof id === "string" && (id.startsWith("coghi-") || id.startsWith("dshi-"));
}

async function applyImageOverlays(descriptors = []) {
  cancelImageFetches();
  const turn = imageGeneration;
  // Base whole-scene layers first, dynamic high-res detail layers last so detail layers always draw on top
  const valid = descriptors.filter((d) => d && d.id && Array.isArray(d.polygon));
  const ordered = [
    ...valid.filter((d) => !isDetailOverlayId(d.id)),
    ...valid.filter((d) => isDetailOverlayId(d.id)),
  ].slice(0, 8);
  if (!ready) {
    return;
  }

  const wantedIds = new Set(ordered.map((d) => d.id));
  const wantsDetail = ordered.some((d) => isDetailOverlayId(d.id) && d.visible !== false);

  // Immediately prune removed base layers; keep the most recent high-res detail patch visible on GPU
  // while its replacement high-res patch is fetching over HTTP so panning never flashes blurry/blank.
  let keptPrevDetail = null;
  for (const [cachedId, entry] of Array.from(uploadedImages.entries())) {
    if (!wantedIds.has(cachedId)) {
      if (wantsDetail && isDetailOverlayId(cachedId) && !keptPrevDetail) {
        keptPrevDetail = { id: cachedId, polygon: entry.polygon };
      } else {
        uploadedImages.delete(cachedId);
      }
    }
  }

  const interimScene = ordered
    .filter((d) => uploadedImages.get(d.id)?.polyJson === JSON.stringify(d.polygon))
    .map((d) => ({
      id: d.id,
      visible: d.visible !== false,
      polygon: d.polygon,
    }));
  if (
    keptPrevDetail &&
    interimScene.length < 8 &&
    !interimScene.some((d) => isDetailOverlayId(d.id))
  ) {
    interimScene.push({
      id: keptPrevDetail.id,
      visible: true,
      polygon: keptPrevDetail.polygon,
    });
  } else if (keptPrevDetail) {
    uploadedImages.delete(keptPrevDetail.id);
    keptPrevDetail = null;
  }

  try {
    callNative("image_scene", interimScene);
  } catch (err) {
    console.warn("[catalogEarth:image_scene prune]", err);
  }

  // Upload base layers sequentially before detail layers so detail layers always append after base layers in GPU draw order
  for (const layer of ordered) {
    if (layer.visible === false || !layer.url) continue;
    const polyJson = JSON.stringify(layer.polygon);
    if (uploadedImages.get(layer.id)?.polyJson === polyJson) {
      continue;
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
        continue;
      }
      const bytes = new Uint8Array(await resp.arrayBuffer());
      if (turn !== imageGeneration || !ready) {
        return;
      }
      // If we held onto the previous detail slot during HTTP fetch, release it right before uploading the new texture
      if (keptPrevDetail && isDetailOverlayId(layer.id)) {
        uploadedImages.delete(keptPrevDetail.id);
        keptPrevDetail = null;
        const releaseScene = ordered
          .filter((d) => uploadedImages.has(d.id))
          .map((d) => ({
            id: d.id,
            visible: d.visible !== false,
            polygon: d.polygon,
          }));
        try {
          callNative("image_scene", releaseScene);
        } catch {
          // ignore interim slot release error
        }
      }
      keeper_image(layer.id, bytes, polyJson);
      uploadedImages.set(layer.id, { polyJson, polygon: layer.polygon });
    } catch (err) {
      if (err?.name !== "AbortError") {
        console.warn(`[catalogEarth:keeper_image ${layer.id}]`, err);
      }
    } finally {
      clearTimeout(timer);
      activeFetchControllers.delete(controller);
    }
  }

  if (turn !== imageGeneration || !ready) {
    return;
  }
  if (keptPrevDetail && !wantedIds.has(keptPrevDetail.id)) {
    uploadedImages.delete(keptPrevDetail.id);
  }

  const finalScene = ordered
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
    schedulePersistCameraView(next);
    if (!ready) return next;
    const applied = callNative("set_view", next);
    lastViewJson = JSON.stringify(applied);
    schedulePersistCameraView(applied);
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
      const res = callNative("fly_home");
      beginCameraWatch(3200);
      return res;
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
  setFastPointerTracking(active = false) {
    fastPointerTracking = Boolean(active);
    return fastPointerTracking;
  },
  projectCoordinates(coords = []) {
    if (!ready || !Array.isArray(coords) || coords.length === 0) return [];
    try {
      const res = callNative("project", coords);
      return Array.isArray(res) ? res : [];
    } catch {
      return [];
    }
  },
  setLayers(patch = {}) {
    if (typeof patch?.logo === "boolean") {
      pendingLogoVisible = patch.logo;
    } else if (typeof patch?.logoVisible === "boolean") {
      pendingLogoVisible = patch.logoVisible;
    }
    if (typeof patch?.nav === "boolean") {
      pendingNavVisible = patch.nav;
    } else if (typeof patch?.navVisible === "boolean") {
      pendingNavVisible = patch.navVisible;
    } else if (typeof patch?.navigation === "boolean") {
      pendingNavVisible = patch.navigation;
    }
    if (typeof patch?.atmosphere === "boolean") {
      pendingAtmosphereVisible = patch.atmosphere;
    } else if (typeof patch?.clouds === "boolean") {
      pendingAtmosphereVisible = patch.clouds;
    }
    pendingLayersConfig = {
      ...pendingLayersConfig,
      ...patch,
      logo: pendingLogoVisible,
      nav: pendingNavVisible,
      atmosphere: pendingAtmosphereVisible,
    };
    if (!ready) return pendingLayersConfig;
    return callNative("layers", pendingLayersConfig);
  },
  getLayers() {
    return {
      ...pendingLayersConfig,
      logo: pendingLogoVisible,
      nav: pendingNavVisible,
      atmosphere: pendingAtmosphereVisible,
    };
  },
  setAtmosphereVisible(visible = true) {
    const next = Boolean(visible);
    pendingAtmosphereVisible = next;
    pendingLayersConfig = { ...pendingLayersConfig, atmosphere: next };
    if (!ready) return next;
    try {
      return Boolean(set_atmosphere_visible(next));
    } catch {
      const res = callNative("set_atmosphere_visible", { visible: next });
      return Boolean(res?.visible ?? next);
    }
  },
  isAtmosphereVisible() {
    if (!ready) return pendingAtmosphereVisible;
    try {
      return Boolean(is_atmosphere_visible());
    } catch {
      try {
        const res = callNative("get_atmosphere_visible", {});
        return Boolean(res?.visible ?? pendingAtmosphereVisible);
      } catch {
        return pendingAtmosphereVisible;
      }
    }
  },
  setLogoVisible(visible = true) {
    const next = Boolean(visible);
    pendingLogoVisible = next;
    pendingLayersConfig = { ...pendingLayersConfig, logo: next };
    if (!ready) return next;
    try {
      return Boolean(set_logo_visible(next));
    } catch {
      const res = callNative("set_logo_visible", { visible: next });
      return Boolean(res?.visible ?? next);
    }
  },
  isLogoVisible() {
    if (!ready) return pendingLogoVisible;
    try {
      return Boolean(is_logo_visible());
    } catch {
      try {
        const res = callNative("get_logo_visible", {});
        return Boolean(res?.visible ?? pendingLogoVisible);
      } catch {
        return pendingLogoVisible;
      }
    }
  },
  setNavVisible(visible = false) {
    const next = Boolean(visible);
    pendingNavVisible = next;
    pendingLayersConfig = { ...pendingLayersConfig, nav: next };
    if (!ready) return next;
    try {
      return Boolean(set_nav_visible(next));
    } catch {
      const res = callNative("set_nav_visible", { visible: next });
      return Boolean(res?.visible ?? next);
    }
  },
  isNavVisible() {
    if (!ready) return pendingNavVisible;
    try {
      return Boolean(is_nav_visible());
    } catch {
      try {
        const res = callNative("get_nav_visible", {});
        return Boolean(res?.visible ?? pendingNavVisible);
      } catch {
        return pendingNavVisible;
      }
    }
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
  setWorldLabels(labels = []) {
    pendingWorldLabels = Array.isArray(labels) ? labels.slice(0, 512) : [];
    if (!ready) return null;
    return callNative("world_labels", pendingWorldLabels);
  },
  setOverlayTileLayers(layers = []) {
    pendingOverlayTileLayers = Array.isArray(layers) ? layers.slice(0, 4) : [];
    if (!ready) return null;
    return callNative("overlay_tiles", pendingOverlayTileLayers);
  },
  setOverlaySplit(config = {}) {
    const enabled = Boolean(config?.enabled);
    const axis = config?.axis === "y" ? "y" : config?.axis === "x" ? "x" : pendingOverlaySplit.axis || "x";
    const rawRatio = Number(config?.ratio);
    const ratio = Number.isFinite(rawRatio)
      ? Math.min(1, Math.max(0, rawRatio))
      : pendingOverlaySplit.ratio;
    const flipped =
      typeof config?.flipped === "boolean"
        ? config.flipped
        : config?.side === "right" || config?.side === "bottom"
          ? true
          : config?.side === "left" || config?.side === "top"
            ? false
            : Boolean(pendingOverlaySplit.flipped);
    pendingOverlaySplit = { enabled, axis, ratio, flipped };
    if (!ready) return { ...pendingOverlaySplit };
    try {
      return callNative("overlay_split", pendingOverlaySplit);
    } catch (err) {
      console.warn("[catalogEarth:overlay_split]", err);
      return { ...pendingOverlaySplit };
    }
  },
  getOverlaySplit() {
    return { ...pendingOverlaySplit };
  },
  setRasterDisplayStyle(patch = {}) {
    const sanitizeCh = (raw, prev) => {
      if (!raw || typeof raw !== "object") return { ...prev };
      const num = (v, fb, lo, hi) => {
        const n = Number(v);
        return Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : fb;
      };
      return {
        opacity: num(raw.opacity, prev.opacity, 0, 1),
        hue: num(raw.hue, prev.hue, -180, 180),
        saturation: num(raw.saturation, prev.saturation, 0, 3),
        brightness: num(raw.brightness, prev.brightness, 0.05, 3),
        contrast: num(raw.contrast, prev.contrast, 0.05, 3),
        gamma: num(raw.gamma, prev.gamma, 0.2, 4),
        invert: typeof raw.invert === "boolean" ? raw.invert : prev.invert,
      };
    };
    pendingRasterDisplayStyle = {
      overlay: sanitizeCh(patch.overlay, pendingRasterDisplayStyle.overlay),
      base: sanitizeCh(patch.base, pendingRasterDisplayStyle.base),
    };
    if (!ready) return pendingRasterDisplayStyle;
    try {
      callNative("raster_display_style", pendingRasterDisplayStyle);
    } catch (err) {
      console.warn("[catalogEarth:raster_display_style]", err);
    }
    return pendingRasterDisplayStyle;
  },
  getRasterDisplayStyle() {
    return {
      overlay: { ...pendingRasterDisplayStyle.overlay },
      base: { ...pendingRasterDisplayStyle.base },
    };
  },
  setImageOverlays(descriptors = []) {
    return applyImageOverlays(descriptors);
  },
  freezeFrameForResize() {
    if (!ready) return false;
    const glCanvas = document.querySelector("canvas:not(#resize-curtain)");
    if (!glCanvas || glCanvas.width <= 0 || glCanvas.height <= 0) return false;
    if (!resizeCurtainEl) {
      resizeCurtainEl = document.createElement("canvas");
      resizeCurtainEl.id = "resize-curtain";
      resizeCurtainEl.setAttribute("aria-hidden", "true");
      document.body.appendChild(resizeCurtainEl);
    }
    try {
      // With preserveDrawingBuffer=false (zero-copy swapchain), synchronously render one frame
      // in this JS turn so the drawing buffer is guaranteed populated right before drawImage.
      try {
        callNative("render_now");
      } catch {
        // ignore if renderer is mid-frame
      }
      resizeCurtainEl.width = glCanvas.width;
      resizeCurtainEl.height = glCanvas.height;
      const ctx = resizeCurtainEl.getContext("2d");
      if (!ctx) return false;
      ctx.drawImage(glCanvas, 0, 0);
      resizeCurtainEl.style.transition = "none";
      resizeCurtainEl.style.visibility = "visible";
      resizeCurtainEl.style.opacity = "1";
      resizeCurtainPreWidth = window.innerWidth;
      resizeCurtainPreHeight = window.innerHeight;
      resizeCurtainFramesLeft = 2;
      syncNativeFrameWatch(true);
      if (resizeCurtainTimer) clearTimeout(resizeCurtainTimer);
      resizeCurtainTimer = setTimeout(hideResizeCurtain, 220);
      return true;
    } catch {
      return false;
    }
  },
  setPaused(paused) {
    const next = Boolean(paused);
    if (externalPaused === next) return next;
    externalPaused = next;
    applyEffectivePauseState();
    return externalPaused;
  },
  isPaused() {
    return Boolean(externalPaused || document.hidden);
  },
};

window.catalogEarth = catalogEarth;
window.imageBotEarth = catalogEarth;

// IMPORTANT: cangling-earth-ready and cangling-earth-frame fire while Rust holds a RefCell borrow.
// Always defer keeper_command calls via setTimeout(..., 0) to prevent re-entrant RefCell panics.
  window.addEventListener("cangling-earth-ready", () => {
  const loaderEl = document.getElementById("earth-loader");
  if (loaderEl) {
    loaderEl.classList.add("is-done");
    setTimeout(() => loaderEl.remove(), 180);
  }
  const statusEl = document.getElementById("status");
  if (statusEl && (!loaderEl || !loaderEl.contains(statusEl))) {
    statusEl.remove();
  }
  setTimeout(() => {
    try {
      callNative("set_background", { color: pendingBackground });
      callNative("set_logo_visible", { visible: pendingLogoVisible });
      callNative("set_nav_visible", { visible: pendingNavVisible });
      callNative("set_atmosphere_visible", { visible: pendingAtmosphereVisible });
      callNative("layers", pendingLayersConfig);
      const view = callNative("set_view", pendingInitialCamera);
      if (pendingVectorScene) {
        callNative("vector_scene", pendingVectorScene);
      }
      if (pendingWorldLabels.length > 0) {
        callNative("world_labels", pendingWorldLabels);
      }
      if (pendingOverlayTileLayers.length > 0) {
        callNative("overlay_tiles", pendingOverlayTileLayers);
      }
      callNative("overlay_split", pendingOverlaySplit);
      callNative("raster_display_style", pendingRasterDisplayStyle);
      ready = true;
      lastViewJson = JSON.stringify(view);
      applyEffectivePauseState();
      emit("ready", view);
      emit("camera", view);
    } catch (err) {
      console.error("[catalogEarth:init]", err);
    }
  }, 0);
});

window.addEventListener("cangling-earth-frame", () => {
  if (!ready) return;
  if (resizeCurtainFramesLeft > 0) {
    const sizeChanged =
      window.innerWidth !== resizeCurtainPreWidth ||
      window.innerHeight !== resizeCurtainPreHeight;
    if (sizeChanged) {
      resizeCurtainFramesLeft -= 1;
      if (resizeCurtainFramesLeft <= 0) {
        hideResizeCurtain();
      }
    }
  }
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
        schedulePersistCameraView(view);
        emit("camera", view);
      }
    } catch {
      // ignore transient frame query error
    }
  }, 0);
});

document.addEventListener("visibilitychange", () => {
  if (!ready) return;
  if (document.hidden) {
    try {
      persistCameraViewNow(callNative("get_view"));
    } catch {
      persistCameraViewNow();
    }
  }
  applyEffectivePauseState();
});

window.addEventListener("pagehide", () => {
  if (!ready) {
    persistCameraViewNow();
    return;
  }
  try {
    persistCameraViewNow(callNative("get_view"));
  } catch {
    persistCameraViewNow();
  }
});

window.addEventListener("pointerdown", (e) => {
  if (e.target?.tagName !== "CANVAS") return;
  pointerDownPos = { x: e.clientX, y: e.clientY, button: e.button };
  beginCameraWatch(2600);
});

window.addEventListener(
  "wheel",
  (e) => {
    if (e.target?.tagName !== "CANVAS") return;
    if (fastPointerTracking) {
      emit("pointer", { draggingCamera: true });
    }
    beginCameraWatch(2600);
  },
  { passive: true }
);

window.addEventListener("keydown", () => {
  beginCameraWatch(2600);
});

window.addEventListener("pointermove", (e) => {
  if (!ready || e.target?.tagName !== "CANVAS") return;
  if (e.buttons !== 0) {
    if (fastPointerTracking) {
      emit("pointer", { draggingCamera: true });
    }
    beginCameraWatch(2600);
    return;
  }
  const minMovePx = fastPointerTracking ? 1 : 3;
  if (Math.hypot(e.clientX - lastPointerPickX, e.clientY - lastPointerPickY) < minMovePx) return;
  const now = performance.now();
  if (fastPointerTracking) {
    if (now - lastPointerPickTs < 14) return;
  } else if (now - lastPointerPickTs < 180 || now - lastCameraMoveTs < 220) {
    return;
  }
  lastPointerPickTs = now;
  lastPointerPickX = e.clientX;
  lastPointerPickY = e.clientY;
  const hit = catalogEarth.pickClientPoint(e.clientX, e.clientY);
  if (hit && typeof hit === "object") {
    hit.normX = window.innerWidth > 0 ? e.clientX / window.innerWidth : 0;
    hit.normY = window.innerHeight > 0 ? e.clientY / window.innerHeight : 0;
  }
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
    const mods = {
      shiftKey: Boolean(e.shiftKey),
      ctrlKey: Boolean(e.ctrlKey || e.metaKey),
      altKey: Boolean(e.altKey),
    };
    const picked = callNative("vector_pick", { x: nx, y: ny });
    if (picked && (picked.properties?.itemId || picked.properties?.id)) {
      const ground = catalogEarth.pickNormalized(nx, ny);
      emit("vectorPick", { ...picked, ...mods, ground });
      return;
    }
    const ground = catalogEarth.pickNormalized(nx, ny);
    if (ground) {
      emit("groundClick", { ...ground, ...mods });
    } else {
      emit("emptyClick", mods);
    }
  } catch {
    // ignore
  }
});

window.addEventListener("dblclick", (e) => {
  if (!ready || e.target?.tagName !== "CANVAS") return;
  beginCameraWatch(2800);
  const pt = catalogEarth.pickClientPoint(e.clientX, e.clientY);
  if (pt) {
    emit("dblclickLocation", pt);
  }
});
