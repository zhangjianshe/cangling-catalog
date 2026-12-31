// =============================================================================
// ImageBot 统一身份认证（OIDC）弹窗登录
// (js/core/oidc_popup.js)
//
// 交互方式与 Google 账号登录一致：在居中小窗口内完成认证中心登录与授权，
// 回调页通过 postMessage / BroadcastChannel / localStorage 三通道把结果回传给
// 发起页后自动关闭；发起页无需整页跳转即可进入工作台。
// 弹窗被拦截或在触屏小屏设备上时，调用方应回退为整页跳转。
// =============================================================================

export const OIDC_LOGIN_URL = "/api/v1/auth/oidc/login";
const CHANNEL = "imagebot-oidc";
const STORAGE_KEY = "imagebot-oidc-result";
const LISTEN_TTL_MS = 10 * 60 * 1000;

let current = null;

/** 触屏或窄屏设备上弹窗体验较差，直接使用整页跳转。 */
export function shouldUseOidcPopup() {
  try {
    if (window.matchMedia("(pointer: coarse)").matches) return false;
  } catch (_) {
    // ignore
  }
  return window.innerWidth >= 640;
}

/**
 * 打开统一身份认证弹窗。
 * @param {object} handlers
 * @param {() => void} [handlers.onSuccess]  登录成功（会话 Cookie 已写入）
 * @param {(msg: string) => void} [handlers.onError]  认证中心或回调返回错误
 * @param {() => void} [handlers.onClosed]  弹窗已关闭但尚未检测到登录完成（结果监听仍保持一段时间）
 * @param {() => void} [handlers.onBlocked]  弹窗被浏览器拦截
 */
export function openOidcPopup({ onSuccess, onError, onClosed, onBlocked } = {}) {
  if (current) current.dispose();

  const w = 480;
  const h = 640;
  const left = Math.round((window.screenX || 0) + Math.max(0, ((window.outerWidth || w) - w) / 2));
  const top = Math.round((window.screenY || 0) + Math.max(0, ((window.outerHeight || h) - h) / 2.6));
  const features = `popup=yes,width=${w},height=${h},left=${left},top=${top},resizable=yes,scrollbars=yes`;

  let popup = null;
  try {
    popup = window.open(`${OIDC_LOGIN_URL}?popup=1`, "imagebot-oidc-login", features);
  } catch (_) {
    popup = null;
  }
  if (!popup) {
    onBlocked && onBlocked();
    return null;
  }

  let finished = false;
  let closedNotified = false;
  let bc = null;

  const handle = {
    focus() {
      try {
        popup.focus();
      } catch (_) {
        // ignore
      }
    },
    dispose() {
      cleanup();
      try {
        if (!popup.closed) popup.close();
      } catch (_) {
        // ignore
      }
    },
  };
  current = handle;

  function cleanup() {
    clearInterval(pollTimer);
    clearTimeout(ttlTimer);
    window.removeEventListener("message", onMessage);
    window.removeEventListener("storage", onStorage);
    try {
      bc && bc.close();
    } catch (_) {
      // ignore
    }
    if (current === handle) current = null;
  }

  function finish(result) {
    if (finished) return;
    finished = true;
    cleanup();
    try {
      if (!popup.closed) popup.close();
    } catch (_) {
      // ignore
    }
    if (result && result.ok) {
      onSuccess && onSuccess();
    } else {
      onError && onError((result && result.error) || "统一身份认证失败，请重试");
    }
  }

  function accept(data) {
    if (data && typeof data === "object" && data.type === CHANNEL) finish(data);
  }

  function onMessage(ev) {
    if (ev.origin !== window.location.origin) return;
    accept(ev.data);
  }

  function onStorage(ev) {
    if (ev.key !== STORAGE_KEY || !ev.newValue) return;
    try {
      accept(JSON.parse(ev.newValue));
    } catch (_) {
      // ignore
    }
  }

  window.addEventListener("message", onMessage);
  window.addEventListener("storage", onStorage);
  if ("BroadcastChannel" in window) {
    try {
      bc = new BroadcastChannel(CHANNEL);
      bc.onmessage = (ev) => accept(ev.data);
    } catch (_) {
      bc = null;
    }
  }

  // 认证中心若设置了 COOP，发起页对弹窗的引用会被切断并提前报告 closed；
  // 因此检测到关闭后先核验会话，未登录时仅通知调用方，结果监听继续保留。
  let closedSince = 0;
  let checking = false;
  const pollTimer = setInterval(async () => {
    if (finished || closedNotified || checking) return;
    let closed = false;
    try {
      closed = popup.closed;
    } catch (_) {
      closed = false;
    }
    if (!closed) {
      closedSince = 0;
      return;
    }
    if (!closedSince) {
      closedSince = Date.now();
      return;
    }
    if (Date.now() - closedSince < 700) return;
    checking = true;
    try {
      const resp = await fetch("/api/v1/auth/status", { credentials: "same-origin", cache: "no-store" });
      const auth = await resp.json();
      if (auth && auth.authenticated) {
        finish({ type: CHANNEL, ok: true });
        return;
      }
    } catch (_) {
      // ignore
    } finally {
      checking = false;
    }
    if (!finished) {
      closedNotified = true;
      clearInterval(pollTimer);
      onClosed && onClosed();
    }
  }, 400);

  const ttlTimer = setTimeout(() => {
    if (!finished) cleanup();
  }, LISTEN_TTL_MS);

  return handle;
}
