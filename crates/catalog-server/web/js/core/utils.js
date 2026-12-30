// =============================================================================
// ImageBot 核心通用工具函数 (js/core/utils.js)
// =============================================================================

export function $(id) {
  return document.getElementById(id);
}

export function escapeHtml(str) {
  return String(str ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

export function clampLatForMercator(lat) {
  return Math.max(-85.0511, Math.min(85.0511, lat));
}

export function formatBytes(bytes) {
  if (bytes == null) return "-";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function formatCompactBytes(bytes) {
  const n = Number(bytes) || 0;
  if (n <= 0) return "0 B";
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function pad2(n) {
  return String(n).padStart(2, "0");
}

export function formatZhPickerValue(y, m0, d, hh, mm) {
  return `${y}-${pad2(m0 + 1)}-${pad2(d)} ${pad2(hh)}:${pad2(mm)}`;
}

export function dayKey(part) {
  if (!part) return 0;
  return part.y * 10000 + (part.m0 + 1) * 100 + part.d;
}

export function shiftYearMonth(y, m0, deltaMonths) {
  const total = y * 12 + m0 + deltaMonths;
  const ny = Math.floor(total / 12);
  const nm0 = ((total % 12) + 12) % 12;
  return { y: ny, m0: nm0 };
}

export function parseFlexibleDateTimeParts(raw, isEnd = false) {
  const s = String(raw || "").trim();
  if (!s) return null;
  const m = s.match(
    /^(\d{4})[-/年](\d{1,2})[-/月](\d{1,2})日?(?:[T\s]+(\d{1,2}):(\d{1,2})(?::(\d{1,2}))?)?Z?$/
  );
  if (!m) {
    throw new Error("日期时间格式应为 YYYY-MM-DD HH:mm（例如 2026-11-29 03:18）");
  }
  const year = Number(m[1]);
  const month = Number(m[2]);
  const day = Number(m[3]);
  const hasTime = m[4] != null;
  const hour = hasTime ? Number(m[4]) : isEnd ? 23 : 0;
  const minute = hasTime ? Number(m[5]) : isEnd ? 59 : 0;
  const second =
    m[6] != null ? Number(m[6]) : isEnd && (!hasTime || (hour === 23 && minute === 59)) ? 59 : 0;

  if (
    month < 1 ||
    month > 12 ||
    day < 1 ||
    day > 31 ||
    hour < 0 ||
    hour > 23 ||
    minute < 0 ||
    minute > 59 ||
    second < 0 ||
    second > 59
  ) {
    throw new Error("日期或时间数值超出合法范围");
  }
  const ts = Date.UTC(year, month - 1, day, hour, minute, second);
  const check = new Date(ts);
  if (
    check.getUTCFullYear() !== year ||
    check.getUTCMonth() !== month - 1 ||
    check.getUTCDate() !== day
  ) {
    throw new Error(`无效的公历日期: ${year}-${pad2(month)}-${pad2(day)}`);
  }
  return { year, month0: month - 1, day, hour, minute, second, isoUtc: check.toISOString() };
}
