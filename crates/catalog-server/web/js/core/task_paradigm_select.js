// =============================================================================
// 可复用「四大遥感任务范式」富卡片下拉选择器 (task_paradigm_select.js)
// - 统一用于「创建样本工程」「新建/编辑模型训练项目」等任务范式选择场景
// - 折叠态为标准单行 26px 下拉控件（与同排 input/select 严格等高）
// - 展开态以 document.body 悬浮层（z-index: 64）展示 4 个带矢量示意图的范式卡片块
// =============================================================================

export const TASK_PARADIGMS = [
  {
    value: "segmentation",
    title: "地物分割",
    subtitle: "多边形/斜框/路宽/一刀切 · 输出掩膜 + 防粘连边界",
    badgeClass: "is-segmentation",
    svg: `<svg class="sp-task-thumb" viewBox="0 0 76 56" width="76" height="56" aria-hidden="true">
      <rect width="76" height="56" class="sp-thumb-canvas" />
      <path d="M0 18h76M0 38h76M26 0v56M52 0v56" class="sp-thumb-grid" stroke-width="0.7" />
      <polygon points="6,8 35,6 32,29 8,32" fill="rgba(26,127,55,0.20)" stroke="#1a7f37" stroke-width="1.25" />
      <polygon points="38,7 69,10 66,31 35,28" fill="rgba(45,164,78,0.14)" stroke="#2da44e" stroke-width="1.2" />
      <path d="M4,44 Q24,35 44,43 T74,39 L74,51 Q48,54 28,48 T4,53 Z" fill="rgba(9,105,218,0.18)" stroke="#0969da" stroke-width="1.15" />
      <line x1="36.5" y1="5" x2="33.5" y2="31" class="sp-thumb-ink" stroke-width="1" stroke-dasharray="2 1.5" />
      <circle cx="6" cy="8" r="1.7" fill="var(--bg)" stroke="#1a7f37" stroke-width="1" />
      <circle cx="35" cy="6" r="1.7" fill="var(--bg)" stroke="#1a7f37" stroke-width="1" />
      <circle cx="32" cy="29" r="1.7" fill="var(--bg)" stroke="#1a7f37" stroke-width="1" />
      <circle cx="8" cy="32" r="1.7" fill="var(--bg)" stroke="#1a7f37" stroke-width="1" />
    </svg>`,
  },
  {
    value: "detection",
    title: "目标检测",
    subtitle: "有向旋转框 OBB / 正框 HBB · 输出 YOLO-OBB + DOTA",
    badgeClass: "is-detection",
    svg: `<svg class="sp-task-thumb" viewBox="0 0 76 56" width="76" height="56" aria-hidden="true">
      <rect width="76" height="56" class="sp-thumb-canvas" />
      <line x1="0" y1="44" x2="76" y2="12" class="sp-thumb-runway" stroke-width="5" />
      <line x1="0" y1="44" x2="76" y2="12" class="sp-thumb-grid" stroke-width="0.9" stroke-dasharray="4 3" />
      <g transform="translate(23 23) rotate(-26)">
        <rect x="-12" y="-8" width="24" height="16" fill="rgba(191,135,0,0.14)" stroke="#bf8700" stroke-width="1.25" />
        <path d="M-7,0 L7,0 M0,-5.5 L2,0 L0,5.5 M-5,-2.5 L-3.5,0 L-5,2.5" class="sp-thumb-ink" stroke-width="1.25" stroke-linecap="round" />
        <circle cx="12" cy="0" r="1.7" fill="#bf8700" />
      </g>
      <g transform="translate(54 36) rotate(22)">
        <rect x="-11" y="-5.5" width="22" height="11" fill="rgba(9,105,218,0.13)" stroke="#0969da" stroke-width="1.25" />
        <polygon points="-7,-2 4,-2 8,0 4,2 -7,2" class="sp-thumb-ink-fill" />
        <circle cx="11" cy="0" r="1.6" fill="#0969da" />
      </g>
      <rect x="49" y="6" width="20" height="14" fill="rgba(130,80,223,0.12)" stroke="#8250df" stroke-width="1.15" stroke-dasharray="2.5 1.5" />
      <rect x="53" y="10" width="12" height="6" fill="rgba(130,80,223,0.28)" />
    </svg>`,
  },
  {
    value: "change_detection",
    title: "变化检测",
    subtitle: "绑定 T1↔T2 双时相卷帘/闪现 · 输出 A/ + B/ + label/",
    badgeClass: "is-change_detection",
    svg: `<svg class="sp-task-thumb" viewBox="0 0 76 56" width="76" height="56" aria-hidden="true">
      <rect width="76" height="56" class="sp-thumb-canvas" />
      <rect x="0" y="0" width="38" height="56" fill="rgba(26,127,55,0.06)" />
      <path d="M5 17 L34 13 L34 44 L7 46 Z" fill="rgba(26,127,55,0.16)" stroke="#2da44e" stroke-width="1" />
      <rect x="38" y="0" width="38" height="56" fill="rgba(9,105,218,0.04)" />
      <polygon points="43,15 69,13 67,38 44,41" fill="rgba(207,34,46,0.18)" stroke="#cf222e" stroke-width="1.25" />
      <path d="M46 21 L65 19 M46 27 L64 25 M47 33 L63 31" stroke="rgba(207,34,46,0.45)" stroke-width="0.95" />
      <line x1="38" y1="0" x2="38" y2="56" class="sp-thumb-divider" stroke-width="1.3" />
      <circle cx="38" cy="28" r="5.5" fill="var(--bg)" class="sp-thumb-divider" stroke-width="1.15" />
      <path d="M35.5 28h5M36.8 26.5 35.2 28l1.6 1.5M39.2 26.5 40.8 28l-1.6 1.5" fill="none" class="sp-thumb-ink" stroke-width="1" stroke-linecap="round" stroke-linejoin="round" />
      <rect x="3" y="3" width="15" height="10" class="sp-thumb-pill" />
      <text x="10.5" y="10.2" text-anchor="middle" fill="#1a7f37" font-size="7" font-family="monospace" font-weight="700">T1</text>
      <rect x="58" y="3" width="15" height="10" class="sp-thumb-pill" />
      <text x="65.5" y="10.2" text-anchor="middle" fill="#cf222e" font-size="7" font-family="monospace" font-weight="700">T2</text>
    </svg>`,
  },
  {
    value: "classification",
    title: "场景分类",
    subtitle: "网格点选/框选刷类（支持多标签） · 输出 ImageFolder",
    badgeClass: "is-classification",
    svg: `<svg class="sp-task-thumb" viewBox="0 0 76 56" width="76" height="56" aria-hidden="true">
      <rect width="76" height="56" class="sp-thumb-canvas" />
      <rect x="5" y="5" width="20" height="14" fill="rgba(26,127,55,0.22)" stroke="#2da44e" stroke-width="1" />
      <rect x="28" y="5" width="20" height="14" fill="rgba(26,127,55,0.22)" stroke="#2da44e" stroke-width="1" />
      <rect x="51" y="5" width="20" height="14" fill="rgba(191,135,0,0.20)" stroke="#bf8700" stroke-width="1" />
      <rect x="5" y="21" width="20" height="14" fill="rgba(9,105,218,0.18)" stroke="#0969da" stroke-width="1" />
      <rect x="28" y="21" width="20" height="14" fill="rgba(26,127,55,0.22)" stroke="#2da44e" stroke-width="1" />
      <rect x="51" y="21" width="20" height="14" fill="rgba(191,135,0,0.20)" stroke="#bf8700" stroke-width="1" />
      <rect x="5" y="37" width="20" height="14" fill="rgba(9,105,218,0.18)" stroke="#0969da" stroke-width="1" />
      <rect x="28" y="37" width="20" height="14" fill="rgba(130,80,223,0.18)" stroke="#8250df" stroke-width="1" />
      <rect x="51" y="37" width="20" height="14" fill="rgba(130,80,223,0.18)" stroke="#8250df" stroke-width="1" />
      <rect x="3.5" y="3.5" width="46" height="33" fill="none" stroke="#0969da" stroke-width="1.2" stroke-dasharray="3 2" />
      <circle cx="44" cy="10" r="3.6" fill="#0969da" stroke="var(--bg)" stroke-width="0.9" />
      <path d="M42.3 10l1.2 1.2 2.3-2.4" fill="none" stroke="#ffffff" stroke-width="1.15" stroke-linecap="round" stroke-linejoin="round" />
    </svg>`,
  },
];

const PARADIGM_MAP = new Map(TASK_PARADIGMS.map((p) => [p.value, p]));
const OPEN_INSTANCES = new Set();

export function normalizeTaskParadigm(raw) {
  const s = String(raw || "").trim().toLowerCase();
  return PARADIGM_MAP.has(s) ? s : "segmentation";
}

export function closeAllTaskParadigmDropdowns() {
  for (const inst of Array.from(OPEN_INSTANCES)) {
    inst.close();
  }
}

export function createTaskParadigmDropdown(mountEl, options = {}) {
  if (!mountEl) return null;

  let currentValue = normalizeTaskParadigm(options.value);
  let isDisabled = Boolean(options.disabled);
  let openState = false;
  const onChange = typeof options.onChange === "function" ? options.onChange : null;
  const ariaLabel = options.ariaLabel || "选择遥感任务范式";

  // 触发器（折叠态）
  const root = document.createElement("div");
  root.className = "tpd-root";

  const trigger = document.createElement("button");
  trigger.type = "button";
  trigger.className = "tpd-trigger";
  if (options.triggerId) trigger.id = options.triggerId;
  trigger.setAttribute("aria-haspopup", "listbox");
  trigger.setAttribute("aria-expanded", "false");
  trigger.setAttribute("aria-label", ariaLabel);

  const badgeEl = document.createElement("span");
  badgeEl.className = "ds-proj-task-badge";

  const descEl = document.createElement("span");
  descEl.className = "tpd-trigger-desc";

  trigger.appendChild(badgeEl);
  trigger.appendChild(descEl);
  root.appendChild(trigger);
  mountEl.innerHTML = "";
  mountEl.appendChild(root);

  // 展开面板（挂载到 body，z-index: 64，避免被模态框 overflow 裁切）
  const popover = document.createElement("div");
  popover.className = "tpd-popover hidden";
  popover.setAttribute("role", "listbox");
  popover.setAttribute("aria-label", ariaLabel);

  const grid = document.createElement("div");
  grid.className = "tpd-grid sp-task-cards";

  const cardButtons = new Map();
  for (const item of TASK_PARADIGMS) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "sp-task-card";
    btn.dataset.taskParadigm = item.value;
    btn.setAttribute("role", "option");
    btn.setAttribute("aria-selected", "false");
    btn.innerHTML = `${item.svg}<div class="sp-task-card-body"><strong>${item.title}</strong><span>${item.subtitle}</span></div>`;
    btn.addEventListener("click", () => {
      if (isDisabled) return;
      const changed = currentValue !== item.value;
      setValue(item.value, { silent: !changed });
      close();
      trigger.focus();
    });
    grid.appendChild(btn);
    cardButtons.set(item.value, btn);
  }
  popover.appendChild(grid);
  document.body.appendChild(popover);

  function syncVisual() {
    const info = PARADIGM_MAP.get(currentValue) || TASK_PARADIGMS[0];
    badgeEl.className = `ds-proj-task-badge ${info.badgeClass}`;
    badgeEl.textContent = info.title;
    descEl.textContent = info.subtitle;
    trigger.title = `${info.title} — ${info.subtitle}`;
    trigger.disabled = isDisabled;
    root.classList.toggle("is-disabled", isDisabled);
    root.classList.toggle("is-open", openState);
    trigger.setAttribute("aria-expanded", openState ? "true" : "false");

    for (const [val, btn] of cardButtons.entries()) {
      const active = val === currentValue;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-selected", active ? "true" : "false");
    }
  }

  function positionPopover() {
    if (!openState) return;
    const rect = trigger.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) {
      close();
      return;
    }
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const margin = 12;
    const targetW = Math.min(Math.max(rect.width, 540), Math.max(280, vw - margin * 2));
    popover.style.width = `${Math.round(targetW)}px`;

    // 测量实际高度后决定向下或向上展开
    const popRect = popover.getBoundingClientRect();
    const popH = popRect.height || 180;
    const spaceBelow = vh - rect.bottom - margin;
    const spaceAbove = rect.top - margin;

    let top = rect.bottom + 4;
    if (spaceBelow < popH && spaceAbove > spaceBelow) {
      top = Math.max(margin, rect.top - popH - 4);
    }
    let left = rect.left;
    if (left + targetW > vw - margin) {
      left = Math.max(margin, vw - margin - targetW);
    }
    popover.style.left = `${Math.round(left)}px`;
    popover.style.top = `${Math.round(top)}px`;
  }

  function onDocPointerDown(e) {
    if (!openState) return;
    if (root.contains(e.target) || popover.contains(e.target)) return;
    close();
  }

  function onDocKeyDown(e) {
    if (!openState) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
      trigger.focus();
    }
  }

  function onViewportChange() {
    if (openState) positionPopover();
  }

  function open() {
    if (isDisabled || openState) return;
    closeAllTaskParadigmDropdowns();
    openState = true;
    OPEN_INSTANCES.add(controller);
    popover.classList.remove("hidden");
    syncVisual();
    positionPopover();
    document.addEventListener("pointerdown", onDocPointerDown, true);
    document.addEventListener("keydown", onDocKeyDown, true);
    window.addEventListener("resize", onViewportChange);
    window.addEventListener("scroll", onViewportChange, true);
  }

  function close() {
    if (!openState) return;
    openState = false;
    OPEN_INSTANCES.delete(controller);
    popover.classList.add("hidden");
    syncVisual();
    document.removeEventListener("pointerdown", onDocPointerDown, true);
    document.removeEventListener("keydown", onDocKeyDown, true);
    window.removeEventListener("resize", onViewportChange);
    window.removeEventListener("scroll", onViewportChange, true);
  }

  function setValue(nextVal, { silent = true } = {}) {
    const normalized = normalizeTaskParadigm(nextVal);
    currentValue = normalized;
    syncVisual();
    if (!silent && onChange) {
      onChange(normalized);
    }
  }

  function setDisabled(flag) {
    isDisabled = Boolean(flag);
    if (isDisabled && openState) close();
    syncVisual();
  }

  trigger.addEventListener("click", () => {
    if (isDisabled) return;
    if (openState) close();
    else open();
  });

  trigger.addEventListener("keydown", (e) => {
    if (isDisabled) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (!openState) open();
    }
  });

  const controller = {
    getValue: () => currentValue,
    setValue,
    setDisabled,
    open,
    close,
    isOpen: () => openState,
    destroy: () => {
      close();
      popover.remove();
      root.remove();
    },
  };

  syncVisual();
  return controller;
}
