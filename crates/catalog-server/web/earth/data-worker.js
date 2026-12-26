// Multi-tier persistent Earth tile & DEM cache worker:
// - L1a: Browser CacheStorage (localhost / 127.0.0.1 / HTTPS) — now caches ALL layers
//        including `cangling-imagery-agri-*` satellite tiles (with 24h background Stale-While-Revalidate).
// - L1b: Browser IndexedDB fallback (works on non-HTTPS LAN IPs where `self.caches` is disabled).
// - L2:  `cangling-catalog` server local disk Read-Through cache (`/api/v1/earth-cache?u=...`)
//        so even first-time browsers / hard refreshes hit local SSD instead of external WAN round-trips.

const AGRI_REVALIDATE_MS = 24 * 60 * 60 * 1000;
const IDB_NAME = "cangling_earth_tiles_v1";
const IDB_STORE = "tiles";
const IDB_MAX_ENTRIES = 3500;
const OVERLAY_MEM_MAX_ENTRIES = 768;
const overlayMemCache = new Map();

function overlayMemGet(key) {
  const existing = overlayMemCache.get(key);
  if (!existing) return null;
  // Refresh LRU order
  overlayMemCache.delete(key);
  overlayMemCache.set(key, existing);
  return existing.slice(0);
}

function overlayMemPut(key, arrayBuffer) {
  if (!(arrayBuffer instanceof ArrayBuffer)) return;
  if (overlayMemCache.has(key)) {
    overlayMemCache.delete(key);
  }
  overlayMemCache.set(key, arrayBuffer.slice(0));
  while (overlayMemCache.size > OVERLAY_MEM_MAX_ENTRIES) {
    const oldestKey = overlayMemCache.keys().next().value;
    if (oldestKey === undefined) break;
    overlayMemCache.delete(oldestKey);
  }
}

let idbPromise = null;
let idbWritesSincePrune = 0;

function openTileIdb() {
  if (idbPromise) return idbPromise;
  if (typeof indexedDB === "undefined") return Promise.resolve(null);
  idbPromise = new Promise((resolve) => {
    try {
      const req = indexedDB.open(IDB_NAME, 1);
      req.onupgradeneeded = () => {
        const db = req.result;
        if (!db.objectStoreNames.contains(IDB_STORE)) {
          const store = db.createObjectStore(IDB_STORE, { keyPath: "url" });
          store.createIndex("ts", "ts", { unique: false });
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
  return idbPromise;
}

async function idbGet(url) {
  const db = await openTileIdb();
  if (!db) return null;
  return new Promise((resolve) => {
    try {
      const tx = db.transaction(IDB_STORE, "readonly");
      const req = tx.objectStore(IDB_STORE).get(url);
      req.onsuccess = () => resolve(req.result || null);
      req.onerror = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

async function idbPut(url, arrayBuffer) {
  const db = await openTileIdb();
  if (!db) return;
  try {
    const copy = arrayBuffer.slice(0);
    await new Promise((resolve) => {
      const tx = db.transaction(IDB_STORE, "readwrite");
      tx.objectStore(IDB_STORE).put({ url, bytes: copy, ts: Date.now() });
      tx.oncomplete = () => resolve();
      tx.onerror = () => resolve();
    });
    idbWritesSincePrune += 1;
    if (idbWritesSincePrune >= 200) {
      idbWritesSincePrune = 0;
      pruneIdbIfNeeded(db);
    }
  } catch {
    // Quota or private-mode restriction must never block rendering.
  }
}

function pruneIdbIfNeeded(db) {
  try {
    const tx = db.transaction(IDB_STORE, "readwrite");
    const store = tx.objectStore(IDB_STORE);
    const countReq = store.count();
    countReq.onsuccess = () => {
      const excess = countReq.result - IDB_MAX_ENTRIES;
      if (excess <= 0) return;
      let removed = 0;
      const idx = store.index("ts");
      idx.openCursor().onsuccess = (evt) => {
        const cursor = evt.target.result;
        if (cursor && removed < excess + 250) {
          cursor.delete();
          removed += 1;
          cursor.continue();
        }
      };
    };
  } catch {
    // ignore
  }
}

function xyzToBingQuadKey(x, y, z) {
  let qk = "";
  for (let i = z; i > 0; i--) {
    let digit = 0;
    const mask = 1 << (i - 1);
    if ((x & mask) !== 0) digit += 1;
    if ((y & mask) !== 0) digit += 2;
    qk += String(digit);
  }
  return qk;
}

function normalizeUpstreamTileUrl(rawUrl) {
  let url = rawUrl;
  // Support Microsoft Bing VirtualEarth `{q}` / `{quadkey}` URLs bridged via `_qz={z}&_qx={x}&_qy={y}`
  if (/(\{q\}|%7Bq%7D|\{quadkey\}|%7Bquadkey%7D)/i.test(url)) {
    try {
      const parsed = new URL(url, self.location?.origin || "https://localhost");
      const qz = Number(parsed.searchParams.get("_qz"));
      const qx = Number(parsed.searchParams.get("_qx"));
      const qy = Number(parsed.searchParams.get("_qy"));
      if (Number.isInteger(qz) && qz >= 0 && Number.isInteger(qx) && Number.isInteger(qy)) {
        const qk = xyzToBingQuadKey(qx, qy, Math.min(23, qz));
        parsed.searchParams.delete("_qz");
        parsed.searchParams.delete("_qx");
        parsed.searchParams.delete("_qy");
        url = parsed
          .toString()
          .replace(/(\{q\}|%7Bq%7D|\{quadkey\}|%7Bquadkey%7D)/gi, qk);
        if (url.includes("ecn.t0.tiles.virtualearth.net")) {
          const sub = Math.abs(qx + qy) & 3;
          url = url.replace("ecn.t0.tiles.virtualearth.net", `ecn.t${sub}.tiles.virtualearth.net`);
        }
      }
    } catch {
      // keep raw url on parse failure
    }
  } else if (url.startsWith("https://mt1.google.com/vt/")) {
    const m = /[?&]x=(\d+)&y=(\d+)/.exec(url);
    if (m) {
      const sub = (Number(m[1]) + Number(m[2])) & 3;
      url = url.replace("https://mt1.google.com/", `https://mt${sub}.google.com/`);
    }
  } else if (url.startsWith("https://t0.tianditu.gov.cn/")) {
    const m = /TILECOL=(\d+)/i.exec(url) || /[?&]x=(\d+)/i.exec(url);
    if (m) {
      const sub = Number(m[1]) & 7;
      url = url.replace("https://t0.tianditu.gov.cn/", `https://t${sub}.tianditu.gov.cn/`);
    }
  }
  return url;
}

function canProxyViaCatalogServer(url) {
  return (
    url.startsWith("https://agri.cangling.cn:22002/") ||
    url.startsWith("https://tile.openstreetmap.org/")
  );
}

async function fetchFromNetworkOrServerCache(url) {
  if (canProxyViaCatalogServer(url)) {
    const proxyUrl = `/api/v1/earth-cache?u=${encodeURIComponent(url)}`;
    try {
      const proxyResp = await fetch(proxyUrl, { credentials: "same-origin" });
      if (proxyResp.ok) {
        return await proxyResp.arrayBuffer();
      }
      if (proxyResp.status === 404) {
        throw new Error(`tile HTTP status 404 for ${url}`);
      }
    } catch (err) {
      if (String(err).includes("status 404")) throw err;
      // Fall back to direct upstream fetch if local proxy endpoint is unreachable.
    }
  }
  const isSameOrigin =
    url.startsWith("/") || (self.location?.origin && url.startsWith(self.location.origin));
  const directResp = await fetch(url, isSameOrigin ? { credentials: "same-origin" } : undefined);
  if (!directResp.ok) {
    throw new Error(`tile HTTP status ${directResp.status} for ${url}`);
  }
  return await directResp.arrayBuffer();
}

async function putInCacheStorage(cache, request, arrayBuffer) {
  try {
    const resp = new Response(arrayBuffer.slice(0), {
      status: 200,
      headers: {
        "Content-Type": "application/octet-stream",
        "X-Cached-At": String(Date.now()),
      },
    });
    await cache.put(request, resp);
  } catch {
    // Quota errors must not block rendering.
  }
}

async function fetchBytes(rawUrl, cacheName) {
  const url = normalizeUpstreamTileUrl(rawUrl);
  // Dynamic COG / dataset mosaic XYZ overlay tiles use server-side `cangling-tile` as persistent L2 cache
  // and keep a session-scoped L1 RAM LRU here so re-imports / dataset edits never hit stale IndexedDB data.
  if (cacheName?.startsWith("cangling-overlay-")) {
    const memKey = `${cacheName}|${url}`;
    const hitBytes = overlayMemGet(memKey);
    if (hitBytes) {
      return { bytes: hitBytes, hit: true };
    }
    const freshBytes = await fetchFromNetworkOrServerCache(url);
    overlayMemPut(memKey, freshBytes);
    return { bytes: freshBytes, hit: false };
  }

  const isAgriImagery = Boolean(cacheName?.startsWith("cangling-imagery-agri-"));
  const effectiveCacheName = cacheName || "cangling-earth-default-v1";

  // 1. L1a: Browser CacheStorage (secure contexts: localhost / 127.0.0.1 / HTTPS)
  if (self.caches) {
    let cache = null;
    const request = new Request(url);
    try {
      cache = await caches.open(effectiveCacheName);
      const cached = await cache.match(request);
      if (cached) {
        const cachedAt = Number(cached.headers.get("x-cached-at") || "0");
        const bytes = await cached.arrayBuffer();
        if (isAgriImagery && (!cachedAt || Date.now() - cachedAt > AGRI_REVALIDATE_MS)) {
          // Non-blocking background Stale-While-Revalidate refresh
          fetchFromNetworkOrServerCache(url)
            .then((fresh) => putInCacheStorage(cache, request, fresh))
            .catch(() => {});
        }
        return { bytes, hit: true };
      }
    } catch {
      // Fall through to network/L2 fetch
    }

    const freshBytes = await fetchFromNetworkOrServerCache(url);
    if (cache) {
      await putInCacheStorage(cache, request, freshBytes);
    }
    return { bytes: freshBytes, hit: false };
  }

  // 2. L1b: IndexedDB persistent cache fallback (HTTP LAN IPs where `self.caches` is undefined)
  const hitRow = await idbGet(url);
  if (hitRow && hitRow.bytes instanceof ArrayBuffer) {
    if (isAgriImagery && Date.now() - (hitRow.ts || 0) > AGRI_REVALIDATE_MS) {
      fetchFromNetworkOrServerCache(url)
        .then((fresh) => idbPut(url, fresh))
        .catch(() => {});
    }
    return { bytes: hitRow.bytes.slice(0), hit: true };
  }

  const freshBytes = await fetchFromNetworkOrServerCache(url);
  idbPut(url, freshBytes);
  return { bytes: freshBytes, hit: false };
}

self.onmessage = async ({ data }) => {
  const { id, url, cacheName } = data;
  try {
    const { bytes, hit } = await fetchBytes(url, cacheName);
    self.postMessage({ id, bytes, hit }, [bytes]);
  } catch (error) {
    self.postMessage({ id, error: String(error) });
  }
};
