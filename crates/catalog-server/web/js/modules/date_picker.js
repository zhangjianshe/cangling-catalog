// =============================================================================
// ImageBot 全中文双月联动 + 月旬时间轴 + 农情物候日期选择器 (js/modules/date_picker.js)
// =============================================================================

import {
  $,
  pad2,
  formatZhPickerValue,
  dayKey,
  shiftYearMonth,
  parseFlexibleDateTimeParts,
} from "../core/utils.js";

// ---------------- 全中文日期时间选择器 (UTC) ----------------

const DT_TARGETS = {
  search: {
    barId: "dt-range-bar",
    startId: "f-start",
    endId: "f-end",
    clearId: "dt-range-inline-clear",
  },
  stacSync: {
    barId: "stac-sync-dt-range-bar",
    startId: "stac-sync-start",
    endId: "stac-sync-end",
    clearId: "stac-sync-dt-inline-clear",
  },
  infDsp: {
    barId: "inf-dsp-dt-bar",
    startId: "inp-inf-dsp-start",
    endId: "inp-inf-dsp-end",
    clearId: "inf-dsp-dt-clear",
  },
};

const dtPicker = {
  targetKey: "search",
  viewYear: 2026,
  viewMonth: 10, // 左侧面板月份 (0-based, 右侧自动为下一月)
  startDate: null, // { y, m0, d } | null
  endDate: null, // { y, m0, d } | null
  hoverDate: null, // { y, m0, d } | null
  picking: "start", // "start" | "end"
  startHour: 0,
  startMinute: 0,
  endHour: 23,
  endMinute: 59,
  backupStart: "",
  backupEnd: "",
};

function activeDtTarget(targetKey = dtPicker.targetKey) {
  return DT_TARGETS[targetKey] || DT_TARGETS.search;
}

function initZhDateTimePicker() {
  const sHour = $("dt-start-hour");
  const sMin = $("dt-start-minute");
  const eHour = $("dt-end-hour");
  const eMin = $("dt-end-minute");
  if (!sHour || !sMin || !eHour || !eMin) return;

  const hourOpts = Array.from(
    { length: 24 },
    (_, h) => `<option value="${h}">${pad2(h)}时</option>`
  ).join("");
  const minOpts = Array.from(
    { length: 60 },
    (_, m) => `<option value="${m}">${pad2(m)}分</option>`
  ).join("");

  sHour.innerHTML = hourOpts;
  eHour.innerHTML = hourOpts;
  sMin.innerHTML = minOpts;
  eMin.innerHTML = minOpts;

  const shiftView = (deltaMonths) => {
    const next = shiftYearMonth(dtPicker.viewYear, dtPicker.viewMonth, deltaMonths);
    dtPicker.viewYear = next.y;
    dtPicker.viewMonth = next.m0;
    renderZhDateTimeRangeCalendars();
  };

  $("dt-prev-year").addEventListener("click", (e) => {
    e.stopPropagation();
    shiftView(-12);
  });
  $("dt-next-year").addEventListener("click", (e) => {
    e.stopPropagation();
    shiftView(12);
  });
  $("dt-prev-month").addEventListener("click", (e) => {
    e.stopPropagation();
    shiftView(-1);
  });
  $("dt-next-month").addEventListener("click", (e) => {
    e.stopPropagation();
    shiftView(1);
  });

  const onTimeSelectChange = () => {
    dtPicker.startHour = Number(sHour.value) || 0;
    dtPicker.startMinute = Number(sMin.value) || 0;
    dtPicker.endHour = Number(eHour.value) || 0;
    dtPicker.endMinute = Number(eMin.value) || 0;
    syncRangePickerToInputs();
    updateRangeStatusLabel();
  };
  [sHour, sMin, eHour, eMin].forEach((sel) => sel.addEventListener("change", onTimeSelectChange));

  document.querySelectorAll(".dt-preset-btn").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      applyDateRangePreset(btn.dataset.preset);
      closeZhDateTimePicker();
    });
  });

  $("dt-btn-clear").addEventListener("click", (e) => {
    e.stopPropagation();
    clearDateRangeInputs();
    closeZhDateTimePicker();
  });

  $("dt-btn-cancel").addEventListener("click", (e) => {
    e.stopPropagation();
    const t = activeDtTarget();
    if ($(t.startId)) $(t.startId).value = dtPicker.backupStart;
    if ($(t.endId)) $(t.endId).value = dtPicker.backupEnd;
    updateInlineClearVisibility(dtPicker.targetKey);
    closeZhDateTimePicker();
  });

  $("dt-btn-ok").addEventListener("click", (e) => {
    e.stopPropagation();
    syncRangePickerToInputs();
    closeZhDateTimePicker();
  });

  const bindDtRangeTarget = (targetKey, triggerBtnId) => {
    const t = activeDtTarget(targetKey);
    const inlineClear = $(t.clearId);
    if (inlineClear) {
      inlineClear.addEventListener("click", (e) => {
        e.stopPropagation();
        clearDateRangeInputs(targetKey);
        if (dtPicker.targetKey === targetKey) {
          closeZhDateTimePicker();
        }
      });
    }

    [t.startId, t.endId].forEach((id) => {
      const inp = $(id);
      if (!inp) return;
      const role = inp.dataset.dtRole || "start";
      inp.addEventListener("focus", () => openZhDateTimePicker(role, targetKey));
      inp.addEventListener("click", (e) => {
        e.stopPropagation();
        openZhDateTimePicker(role, targetKey);
      });
      inp.addEventListener("input", () => {
        updateInlineClearVisibility(targetKey);
        if (dtPicker.targetKey === targetKey) {
          syncInputsIntoOpenRangePicker();
        }
      });
    });

    const triggerBtn = $(triggerBtnId);
    if (triggerBtn) {
      triggerBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        const pop = $("zh-dt-popover");
        if (pop && !pop.hidden && dtPicker.targetKey === targetKey) {
          closeZhDateTimePicker();
        } else {
          openZhDateTimePicker("start", targetKey);
        }
      });
    }
  };

  bindDtRangeTarget("search", "dt-range-trigger");
  bindDtRangeTarget("stacSync", "stac-sync-dt-trigger");
  bindDtRangeTarget("infDsp", "inf-dsp-dt-trigger");
  initDtDekadTimeline();

  const calWrap = document.querySelector(".dt-calendars");
  if (calWrap) {
    calWrap.addEventListener("mouseleave", () => {
      if (dtPicker.picking === "end" && dtPicker.hoverDate) {
        dtPicker.hoverDate = null;
        updateRangeHighlightClasses();
      }
    });
  }

  dtPicker.targetKey = "search";
  if (!$("f-start")?.value.trim() && !$("f-end")?.value.trim()) {
    applyDateRangePreset("7d");
  } else {
    updateInlineClearVisibility("search");
  }
  updateInlineClearVisibility("stacSync");
}

function updateInlineClearVisibility(targetKey = dtPicker.targetKey) {
  const t = activeDtTarget(targetKey);
  const clearBtn = $(t.clearId);
  if (!clearBtn) return;
  const hasVal = Boolean($(t.startId)?.value.trim() || $(t.endId)?.value.trim());
  clearBtn.classList.toggle("hidden", !hasVal);
}

function clearDateRangeInputs(targetKey = dtPicker.targetKey) {
  const t = activeDtTarget(targetKey);
  if ($(t.startId)) $(t.startId).value = "";
  if ($(t.endId)) $(t.endId).value = "";
  if (dtPicker.targetKey === targetKey) {
    dtPicker.startDate = null;
    dtPicker.endDate = null;
    dtPicker.hoverDate = null;
    dtPicker.picking = "start";
  }
  updateInlineClearVisibility(targetKey);
}

function applyDateRangePreset(presetKey) {
  const now = new Date();
  const endUtc = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate()));
  let startUtc = new Date(endUtc.getTime());

  switch (presetKey) {
    case "today":
      break;
    case "7d":
      startUtc.setUTCDate(startUtc.getUTCDate() - 6);
      break;
    case "30d":
      startUtc.setUTCDate(startUtc.getUTCDate() - 29);
      break;
    case "90d":
      startUtc.setUTCDate(startUtc.getUTCDate() - 89);
      break;
    case "180d":
      startUtc.setUTCDate(startUtc.getUTCDate() - 182);
      break;
    case "1y":
      startUtc.setUTCDate(startUtc.getUTCDate() - 364);
      break;
    case "ytd":
      startUtc = new Date(Date.UTC(now.getUTCFullYear(), 0, 1));
      break;
    default:
      break;
  }

  dtPicker.startDate = {
    y: startUtc.getUTCFullYear(),
    m0: startUtc.getUTCMonth(),
    d: startUtc.getUTCDate(),
  };
  dtPicker.endDate = {
    y: endUtc.getUTCFullYear(),
    m0: endUtc.getUTCMonth(),
    d: endUtc.getUTCDate(),
  };
  dtPicker.hoverDate = null;
  dtPicker.picking = "start";
  dtPicker.startHour = 0;
  dtPicker.startMinute = 0;
  dtPicker.endHour = 23;
  dtPicker.endMinute = 59;

  $("dt-start-hour").value = "0";
  $("dt-start-minute").value = "0";
  $("dt-end-hour").value = "23";
  $("dt-end-minute").value = "59";

  const leftMonth = shiftYearMonth(dtPicker.endDate.y, dtPicker.endDate.m0, -1);
  dtPicker.viewYear = leftMonth.y;
  dtPicker.viewMonth = leftMonth.m0;

  syncRangePickerToInputs();
  renderZhDateTimeRangeCalendars();
}

function syncInputsIntoOpenRangePicker() {
  const pop = $("zh-dt-popover");
  if (!pop || pop.hidden) return;
  const t = activeDtTarget();
  const sVal = $(t.startId)?.value || "";
  const eVal = $(t.endId)?.value || "";
  let sParsed = null;
  let eParsed = null;
  try {
    sParsed = parseFlexibleDateTimeParts(sVal, false);
  } catch {
    sParsed = null;
  }
  try {
    eParsed = parseFlexibleDateTimeParts(eVal, true);
  } catch {
    eParsed = null;
  }
  if (sParsed) {
    dtPicker.startDate = { y: sParsed.year, m0: sParsed.month0, d: sParsed.day };
    dtPicker.startHour = sParsed.hour;
    dtPicker.startMinute = sParsed.minute;
    $("dt-start-hour").value = String(dtPicker.startHour);
    $("dt-start-minute").value = String(dtPicker.startMinute);
  } else if (!sVal.trim()) {
    dtPicker.startDate = null;
  }
  if (eParsed) {
    dtPicker.endDate = { y: eParsed.year, m0: eParsed.month0, d: eParsed.day };
    dtPicker.endHour = eParsed.hour;
    dtPicker.endMinute = eParsed.minute;
    $("dt-end-hour").value = String(dtPicker.endHour);
    $("dt-end-minute").value = String(dtPicker.endMinute);
  } else if (!eVal.trim()) {
    dtPicker.endDate = null;
  }
  updateRangeHighlightClasses();
  updateRangeStatusLabel();
  syncDtDekadTimelineHighlight();
}

const dtDekadState = {
  year: new Date().getUTCFullYear(),
  dragging: false,
  anchorIdx: null,
  hoverIdx: null,
};

function dekadIdxToDates(year, idx) {
  const m0 = Math.floor(idx / 3);
  const sub = idx % 3;
  const lastDay = new Date(Date.UTC(year, m0 + 1, 0)).getUTCDate();
  if (sub === 0) return { start: { y: year, m0, d: 1 }, end: { y: year, m0, d: 10 }, label: `${m0 + 1}月上旬` };
  if (sub === 1) return { start: { y: year, m0, d: 11 }, end: { y: year, m0, d: 20 }, label: `${m0 + 1}月中旬` };
  return { start: { y: year, m0, d: 21 }, end: { y: year, m0, d: lastDay }, label: `${m0 + 1}月下旬` };
}

function applyDtDekadRange(year, idxA, idxB) {
  const lo = Math.max(0, Math.min(35, Math.min(idxA, idxB)));
  const hi = Math.max(0, Math.min(35, Math.max(idxA, idxB)));
  const dLo = dekadIdxToDates(year, lo);
  const dHi = dekadIdxToDates(year, hi);
  dtPicker.startDate = dLo.start;
  dtPicker.endDate = dHi.end;
  dtPicker.startHour = 0;
  dtPicker.startMinute = 0;
  dtPicker.endHour = 23;
  dtPicker.endMinute = 59;
  dtPicker.picking = "start";
  dtPicker.hoverDate = null;
  dtPicker.viewYear = dLo.start.y;
  dtPicker.viewMonth = dLo.start.m0;
  if ($("dt-start-hour")) $("dt-start-hour").value = "0";
  if ($("dt-start-minute")) $("dt-start-minute").value = "0";
  if ($("dt-end-hour")) $("dt-end-hour").value = "23";
  if ($("dt-end-minute")) $("dt-end-minute").value = "59";
  syncRangePickerToInputs();
  renderZhDateTimeRangeCalendars();
  updateRangeStatusLabel();
  syncDtDekadTimelineHighlight();
}

function renderDtDekadTrack() {
  const track = $("dt-dekad-track");
  if (!track) return;
  if ($("dt-dekad-year-label")) $("dt-dekad-year-label").textContent = `${dtDekadState.year}年`;
  const subLabels = ["上", "中", "下"];
  const subTitles = ["上旬 (1–10日)", "中旬 (11–20日)", "月下旬 (21–月末)"];
  let html = "";
  for (let m0 = 0; m0 < 12; m0++) {
    html += `<div class="dt-dekad-month">
      <button type="button" class="dt-dekad-month-hd" data-dekad-month="${m0}" title="点击整月选择 ${dtDekadState.year}年${m0 + 1}月">${m0 + 1}月</button>
      <div class="dt-dekad-cells">`;
    for (let s = 0; s < 3; s++) {
      const idx = m0 * 3 + s;
      html += `<div class="dt-dekad-cell" data-dekad-idx="${idx}" title="${dtDekadState.year}年${m0 + 1}月${subTitles[s]}（点击或拖动框选）">${subLabels[s]}</div>`;
    }
    html += `</div></div>`;
  }
  track.innerHTML = html;

  track.querySelectorAll("[data-dekad-month]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const m0 = Number(btn.dataset.dekadMonth);
      applyDtDekadRange(dtDekadState.year, m0 * 3, m0 * 3 + 2);
    });
  });

  syncDtDekadTimelineHighlight();
}

function syncDtDekadTimelineHighlight() {
  const track = $("dt-dekad-track");
  const readout = $("dt-dekad-readout");
  if (!track) return;
  const y = dtDekadState.year;
  let loIdx = -1;
  let hiIdx = -1;

  if (dtDekadState.dragging && dtDekadState.anchorIdx != null && dtDekadState.hoverIdx != null) {
    loIdx = Math.min(dtDekadState.anchorIdx, dtDekadState.hoverIdx);
    hiIdx = Math.max(dtDekadState.anchorIdx, dtDekadState.hoverIdx);
  } else if (dtPicker.startDate && dtPicker.endDate) {
    const sKey = dayKey(dtPicker.startDate);
    const eKey = dayKey(dtPicker.endDate);
    for (let idx = 0; idx < 36; idx++) {
      const d = dekadIdxToDates(y, idx);
      const dS = dayKey(d.start);
      const dE = dayKey(d.end);
      if (dE >= sKey && dS <= eKey) {
        if (loIdx === -1) loIdx = idx;
        hiIdx = idx;
      }
    }
  }

  track.querySelectorAll("[data-dekad-idx]").forEach((cell) => {
    const idx = Number(cell.dataset.dekadIdx);
    const inR = loIdx !== -1 && idx >= loIdx && idx <= hiIdx;
    const isEdge = loIdx !== -1 && (idx === loIdx || idx === hiIdx);
    cell.classList.toggle("is-in-range", inR && !isEdge);
    cell.classList.toggle("is-edge", isEdge);
  });

  if (readout) {
    if (loIdx !== -1 && hiIdx !== -1) {
      const a = dekadIdxToDates(y, loIdx).label;
      const b = dekadIdxToDates(y, hiIdx).label;
      readout.textContent = loIdx === hiIdx ? `${y}年 ${a}` : `${y}年 ${a} → ${b}`;
    } else {
      readout.textContent = "点击或按住拖动选择上/中/下旬";
    }
  }
}

function initDtDekadTimeline() {
  const track = $("dt-dekad-track");
  if (!track || track.dataset.dekadBound) return;
  track.dataset.dekadBound = "1";
  renderDtDekadTrack();

  $("dt-dekad-prev-year")?.addEventListener("click", (e) => {
    e.stopPropagation();
    dtDekadState.year -= 1;
    renderDtDekadTrack();
  });
  $("dt-dekad-next-year")?.addEventListener("click", (e) => {
    e.stopPropagation();
    dtDekadState.year += 1;
    renderDtDekadTrack();
  });

  const cellIdxFromPoint = (clientX, clientY) => {
    const el = document.elementFromPoint(clientX, clientY)?.closest?.("[data-dekad-idx]");
    if (el) return Number(el.dataset.dekadIdx);
    const rect = track.getBoundingClientRect();
    if (rect.width <= 0) return null;
    const ratio = Math.max(0, Math.min(0.9999, (clientX - rect.left) / rect.width));
    return Math.floor(ratio * 36);
  };

  track.addEventListener("pointerdown", (e) => {
    const cell = e.target.closest("[data-dekad-idx]");
    if (!cell || e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    const idx = Number(cell.dataset.dekadIdx);
    dtDekadState.dragging = true;
    dtDekadState.anchorIdx = idx;
    dtDekadState.hoverIdx = idx;
    track.setPointerCapture?.(e.pointerId);
    syncDtDekadTimelineHighlight();
  });

  track.addEventListener("pointermove", (e) => {
    if (!dtDekadState.dragging) return;
    const idx = cellIdxFromPoint(e.clientX, e.clientY);
    if (idx != null && idx !== dtDekadState.hoverIdx) {
      dtDekadState.hoverIdx = idx;
      syncDtDekadTimelineHighlight();
    }
  });

  const finishDrag = (e) => {
    if (!dtDekadState.dragging) return;
    e?.stopPropagation?.();
    const a = dtDekadState.anchorIdx;
    const b = dtDekadState.hoverIdx ?? a;
    dtDekadState.dragging = false;
    dtDekadState.anchorIdx = null;
    dtDekadState.hoverIdx = null;
    if (a != null && b != null) {
      applyDtDekadRange(dtDekadState.year, a, b);
    }
  };
  track.addEventListener("pointerup", finishDrag);
  track.addEventListener("pointercancel", finishDrag);

  const CROP_STAGE_DEKADS = {
    winter_wheat: { planting: [28, 29], growing: [9, 13], harvest: [15, 16] },
    summer_corn: { planting: [16, 17], growing: [20, 23], harvest: [26, 27] },
    spring_corn: { planting: [11, 13], growing: [19, 23], harvest: [26, 28] },
    soybean: { planting: [12, 13], growing: [19, 22], harvest: [26, 27] },
    single_rice: { planting: [13, 14], growing: [20, 23], harvest: [26, 28] },
    early_rice: { planting: [9, 11], growing: [14, 17], harvest: [19, 20] },
    late_rice: { planting: [20, 21], growing: [24, 27], harvest: [29, 31] },
  };

  const syncCropStageTooltips = () => {
    const cropKey = $("sel-dt-crop-preset")?.value || "winter_wheat";
    const spec = CROP_STAGE_DEKADS[cropKey] || CROP_STAGE_DEKADS.winter_wheat;
    document.querySelectorAll(".dt-crop-stage-btn").forEach((btn) => {
      const stage = btn.dataset.cropStage;
      const pair = spec[stage];
      if (!pair) return;
      const a = dekadIdxToDates(dtDekadState.year, pair[0]).label;
      const b = dekadIdxToDates(dtDekadState.year, pair[1]).label;
      btn.title = `${dtDekadState.year}年 ${a} ～ ${b}`;
    });
  };

  $("sel-dt-crop-preset")?.addEventListener("click", (e) => e.stopPropagation());
  $("sel-dt-crop-preset")?.addEventListener("change", (e) => {
    e.stopPropagation();
    syncCropStageTooltips();
  });
  document.querySelectorAll(".dt-crop-stage-btn").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const cropKey = $("sel-dt-crop-preset")?.value || "winter_wheat";
      const spec = CROP_STAGE_DEKADS[cropKey] || CROP_STAGE_DEKADS.winter_wheat;
      const pair = spec[btn.dataset.cropStage];
      if (!pair) return;
      applyDtDekadRange(dtDekadState.year, pair[0], pair[1]);
    });
  });
  syncCropStageTooltips();
}

function openZhDateTimePicker(focusRole = "start", targetKey = "search") {
  const prevTargetKey = dtPicker.targetKey;
  dtPicker.targetKey = DT_TARGETS[targetKey] ? targetKey : "search";
  const t = activeDtTarget();
  const bar = $(t.barId);
  const pop = $("zh-dt-popover");
  if (!bar || !pop) return;

  if (prevTargetKey !== dtPicker.targetKey) {
    $(activeDtTarget(prevTargetKey).barId)?.classList.remove("active");
  }

  const wasHidden = pop.hidden || prevTargetKey !== dtPicker.targetKey;
  if (wasHidden) {
    const startRaw = $(t.startId)?.value || "";
    const endRaw = $(t.endId)?.value || "";
    dtPicker.backupStart = startRaw;
    dtPicker.backupEnd = endRaw;

    let sParsed = null;
    let eParsed = null;
    try {
      sParsed = parseFlexibleDateTimeParts(startRaw, false);
    } catch {
      sParsed = null;
    }
    try {
      eParsed = parseFlexibleDateTimeParts(endRaw, true);
    } catch {
      eParsed = null;
    }

    if (sParsed) {
      dtPicker.startDate = { y: sParsed.year, m0: sParsed.month0, d: sParsed.day };
      dtPicker.startHour = sParsed.hour;
      dtPicker.startMinute = sParsed.minute;
    } else {
      dtPicker.startDate = null;
      dtPicker.startHour = 0;
      dtPicker.startMinute = 0;
    }

    if (eParsed) {
      dtPicker.endDate = { y: eParsed.year, m0: eParsed.month0, d: eParsed.day };
      dtPicker.endHour = eParsed.hour;
      dtPicker.endMinute = eParsed.minute;
    } else {
      dtPicker.endDate = null;
      dtPicker.endHour = 23;
      dtPicker.endMinute = 59;
    }

    const now = new Date();
    const curY = now.getUTCFullYear();
    const curM0 = now.getUTCMonth();

    if (dtPicker.startDate) {
      dtDekadState.year = dtPicker.startDate.y;
      renderDtDekadTrack();
      const sameAsCur = dtPicker.startDate.y === curY && dtPicker.startDate.m0 === curM0;
      const singleMonth =
        !dtPicker.endDate ||
        (dtPicker.endDate.y === dtPicker.startDate.y &&
          dtPicker.endDate.m0 === dtPicker.startDate.m0);
      if (sameAsCur && singleMonth) {
        const prev = shiftYearMonth(curY, curM0, -1);
        dtPicker.viewYear = prev.y;
        dtPicker.viewMonth = prev.m0;
      } else {
        dtPicker.viewYear = dtPicker.startDate.y;
        dtPicker.viewMonth = dtPicker.startDate.m0;
      }
    } else {
      const prev = shiftYearMonth(curY, curM0, -1);
      dtPicker.viewYear = prev.y;
      dtPicker.viewMonth = prev.m0;
    }
  }

  dtPicker.hoverDate = null;
  dtPicker.picking =
    focusRole === "end" && dtPicker.startDate && !dtPicker.endDate ? "end" : "start";

  $("dt-start-hour").value = String(dtPicker.startHour);
  $("dt-start-minute").value = String(dtPicker.startMinute);
  $("dt-end-hour").value = String(dtPicker.endHour);
  $("dt-end-minute").value = String(dtPicker.endMinute);

  renderZhDateTimeRangeCalendars();

  bar.classList.add("active");
  pop.hidden = false;

  const rect = bar.getBoundingClientRect();
  const popW = pop.offsetWidth || 588;
  const popH = pop.offsetHeight || 342;
  let left = rect.left;
  if (left + popW > window.innerWidth - 8) {
    left = Math.max(8, window.innerWidth - popW - 8);
  }
  let top = rect.bottom + 4;
  if (top + popH > window.innerHeight - 8) {
    top = Math.max(8, rect.top - popH - 4);
  }
  pop.style.left = `${left}px`;
  pop.style.top = `${top}px`;
}

function closeZhDateTimePicker() {
  const pop = $("zh-dt-popover");
  if (pop) pop.hidden = true;
  Object.values(DT_TARGETS).forEach((spec) => {
    $(spec.barId)?.classList.remove("active");
  });
  dtPicker.hoverDate = null;
  dtPicker.picking = "start";
}

function syncRangePickerToInputs() {
  const t = activeDtTarget();
  if (dtPicker.startDate && $(t.startId)) {
    $(t.startId).value = formatZhPickerValue(
      dtPicker.startDate.y,
      dtPicker.startDate.m0,
      dtPicker.startDate.d,
      dtPicker.startHour,
      dtPicker.startMinute
    );
  }
  if (dtPicker.endDate && $(t.endId)) {
    $(t.endId).value = formatZhPickerValue(
      dtPicker.endDate.y,
      dtPicker.endDate.m0,
      dtPicker.endDate.d,
      dtPicker.endHour,
      dtPicker.endMinute
    );
  }
  updateInlineClearVisibility(dtPicker.targetKey);
}

function updateRangeStatusLabel() {
  const el = $("dt-range-status");
  if (!el) return;
  if (dtPicker.startDate && dtPicker.endDate) {
    const s = formatZhPickerValue(
      dtPicker.startDate.y,
      dtPicker.startDate.m0,
      dtPicker.startDate.d,
      dtPicker.startHour,
      dtPicker.startMinute
    );
    const e = formatZhPickerValue(
      dtPicker.endDate.y,
      dtPicker.endDate.m0,
      dtPicker.endDate.d,
      dtPicker.endHour,
      dtPicker.endMinute
    );
    el.textContent = `${s} 至 ${e}`;
  } else if (dtPicker.startDate && dtPicker.picking === "end") {
    const s = `${dtPicker.startDate.y}-${pad2(dtPicker.startDate.m0 + 1)}-${pad2(dtPicker.startDate.d)}`;
    el.textContent = `已选起点 ${s}，请点击结束日期`;
  } else {
    el.textContent = "请依次点击开始日期与结束日期";
  }
}

function renderSingleMonthGrid(gridEl, titleEl, year, month0) {
  titleEl.textContent = `${year}年 ${month0 + 1}月`;
  const firstDow = new Date(Date.UTC(year, month0, 1)).getUTCDay();
  const daysInMonth = new Date(Date.UTC(year, month0 + 1, 0)).getUTCDate();
  const prevMonthDays = new Date(Date.UTC(year, month0, 0)).getUTCDate();

  const now = new Date();
  const todayKey = dayKey({
    y: now.getUTCFullYear(),
    m0: now.getUTCMonth(),
    d: now.getUTCDate(),
  });

  const cells = [];
  for (let i = 0; i < 42; i += 1) {
    let y = year;
    let m0 = month0;
    let d = 0;
    let outside = false;

    if (i < firstDow) {
      outside = true;
      d = prevMonthDays - firstDow + 1 + i;
      const prev = shiftYearMonth(year, month0, -1);
      y = prev.y;
      m0 = prev.m0;
    } else if (i >= firstDow + daysInMonth) {
      outside = true;
      d = i - firstDow - daysInMonth + 1;
      const next = shiftYearMonth(year, month0, 1);
      y = next.y;
      m0 = next.m0;
    } else {
      d = i - firstDow + 1;
    }

    const k = dayKey({ y, m0, d });
    const isToday = !outside && k === todayKey;
    const cls = ["dt-day", outside ? "outside" : "", isToday ? "today" : ""]
      .filter(Boolean)
      .join(" ");

    cells.push(
      `<button type="button" class="${cls}" data-y="${y}" data-m="${m0}" data-d="${d}" data-key="${k}" data-outside="${outside ? "1" : "0"}">${d}</button>`
    );
  }

  gridEl.innerHTML = cells.join("");

  gridEl.querySelectorAll(".dt-day").forEach((btn) => {
    btn.addEventListener("mouseenter", () => {
      if (dtPicker.picking !== "end" || !dtPicker.startDate) return;
      dtPicker.hoverDate = {
        y: Number(btn.dataset.y),
        m0: Number(btn.dataset.m),
        d: Number(btn.dataset.d),
      };
      updateRangeHighlightClasses();
    });

    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const clicked = {
        y: Number(btn.dataset.y),
        m0: Number(btn.dataset.m),
        d: Number(btn.dataset.d),
      };
      handleRangeDayClick(clicked);
    });
  });
}

function handleRangeDayClick(clicked) {
  const t = activeDtTarget();
  if (dtPicker.picking === "start" || !dtPicker.startDate) {
    dtPicker.startDate = clicked;
    dtPicker.endDate = null;
    dtPicker.hoverDate = null;
    dtPicker.picking = "end";
    if ($(t.startId)) {
      $(t.startId).value = formatZhPickerValue(
        clicked.y,
        clicked.m0,
        clicked.d,
        dtPicker.startHour,
        dtPicker.startMinute
      );
    }
    if ($(t.endId)) $(t.endId).value = "";
    updateInlineClearVisibility(dtPicker.targetKey);
  } else {
    const aKey = dayKey(dtPicker.startDate);
    const bKey = dayKey(clicked);
    if (bKey < aKey) {
      dtPicker.endDate = dtPicker.startDate;
      dtPicker.startDate = clicked;
    } else {
      dtPicker.endDate = clicked;
    }
    if (
      dayKey(dtPicker.startDate) === dayKey(dtPicker.endDate) &&
      dtPicker.startHour * 60 + dtPicker.startMinute >
        dtPicker.endHour * 60 + dtPicker.endMinute
    ) {
      dtPicker.endHour = 23;
      dtPicker.endMinute = 59;
      $("dt-end-hour").value = "23";
      $("dt-end-minute").value = "59";
    }
    dtPicker.hoverDate = null;
    dtPicker.picking = "start";
    syncRangePickerToInputs();
  }
  updateRangeHighlightClasses();
  updateRangeStatusLabel();
  syncDtDekadTimelineHighlight();
}

function updateRangeHighlightClasses() {
  const sPart = dtPicker.startDate;
  const rawEnd =
    dtPicker.picking === "end" && dtPicker.hoverDate ? dtPicker.hoverDate : dtPicker.endDate;

  let loKey = sPart ? dayKey(sPart) : 0;
  let hiKey = rawEnd ? dayKey(rawEnd) : loKey;
  if (loKey && hiKey && hiKey < loKey) {
    const tmp = loKey;
    loKey = hiKey;
    hiKey = tmp;
  }

  ["dt-days-left", "dt-days-right"].forEach((gridId) => {
    const grid = $(gridId);
    if (!grid) return;
    grid.querySelectorAll(".dt-day").forEach((btn) => {
      const outside = btn.dataset.outside === "1";
      const k = Number(btn.dataset.key);
      const isStart = !outside && loKey > 0 && k === loKey;
      const isEnd = !outside && hiKey > 0 && rawEnd != null && k === hiKey;
      const inRange = !outside && loKey > 0 && hiKey > loKey && k > loKey && k < hiKey;

      btn.classList.toggle("is-start", isStart);
      btn.classList.toggle("is-end", isEnd);
      btn.classList.toggle("in-range", inRange);
    });
  });
}

function renderZhDateTimeRangeCalendars() {
  const right = shiftYearMonth(dtPicker.viewYear, dtPicker.viewMonth, 1);
  renderSingleMonthGrid(
    $("dt-days-left"),
    $("dt-month-title-left"),
    dtPicker.viewYear,
    dtPicker.viewMonth
  );
  renderSingleMonthGrid(
    $("dt-days-right"),
    $("dt-month-title-right"),
    right.y,
    right.m0
  );
  updateRangeHighlightClasses();
  updateRangeStatusLabel();
  syncDtDekadTimelineHighlight();
}


export {
  initZhDateTimePicker,
  openZhDateTimePicker,
  closeZhDateTimePicker,
  updateInlineClearVisibility,
};
