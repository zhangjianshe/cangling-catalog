import { writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const ANATOMY_DIR = process.env.ANATOMY_DIR || join(homedir(), ".gemini/config/skills/anatomy");

const k = await import(pathToFileURL(join(ANATOMY_DIR, "kit/iso-kit.mjs")).href);
const G = await import(pathToFileURL(join(ANATOMY_DIR, "kit/lathe.mjs")).href);
const A = await import(pathToFileURL(join(ANATOMY_DIR, "kit/audit.mjs")).href);

const W = 124;
const H = 104;

function createRigBuilder({ azimuth = 44, elevation = 30, plate, topBounds = [] }) {
  const PLATE_H = 8;
  const FOOT_H = 3.2;
  const P = k.fitProjection(
    [
      ...k.boxCorners(plate, -PLATE_H - FOOT_H, 0),
      ...topBounds,
    ],
    W,
    H,
    { pad: 2.2, azimuth, elevation }
  );

  const R = A.recorder(P);
  const record = R.solid;
  const byDepth = (pts) =>
    [...pts].sort((a, b) => k.depthOf([a[0], a[1], 0], P) - k.depthOf([b[0], b[1], 0], P));

  function put(name, ref, svg, shapes = [], { slot = "main", ...rest } = {}) {
    return R.put({ name, at: ref, svg, shapes, slot, ...rest });
  }

  function box(
    name,
    [x0, y0, z0],
    [x1, y1, z1],
    style = {},
    { r = 0.8, steps = 4, bevel = 0.45, extra = "", inner = "", slot = "main", ground = false } = {}
  ) {
    const plan = { x: x0, y: y0, w: x1 - x0, d: y1 - y0, r };
    const shape = record(
      A.slab(plan, z0, z1 - z0, { name, ...(ground ? { ground: true } : {}) }, steps)
    );
    const paths = k.slabOf(plan, z0, z1 - z0, P, steps, bevel);
    put(
      name,
      [(x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2],
      k.solidSvg(paths, { tone: "mid", ...style, inner }) + extra,
      [shape],
      { slot }
    );
    return { plan, shape };
  }

  function cyl(
    name,
    cx,
    cy,
    r,
    z0,
    h,
    style = {},
    { steps = 28, bevel = 0, extra = "", inner = "", slot = "main", ground = false } = {}
  ) {
    const shape = record(
      A.cylinder(cx, cy, r, z0, h, { name, ...(ground ? { ground: true } : {}) })
    );
    const paths = k.cylinder(cx, cy, r, z0, h, P, steps, bevel);
    put(
      name,
      [cx, cy, z0 + h / 2],
      k.solidSvg(paths, { tone: "mid", ...style, inner }) + extra,
      [shape],
      { slot }
    );
    return shape;
  }

  function turned(
    name,
    F,
    profile,
    style = {},
    { extra = "", inner = "", slot = "main", steps = 28, bevel = 0 } = {}
  ) {
    const paths = G.solidOf(profile, F, P, { steps, bevel });
    const midS = (profile[0][0] + profile[profile.length - 1][0]) / 2;
    const shape = record(A.solid(F, profile, { name }));
    put(
      name,
      G.add3(F.o, G.mul3(F.a, midS)),
      k.solidSvg(paths, { tone: "mid", ...style, inner }) + extra,
      [shape],
      { slot }
    );
    return shape;
  }

  // Standard machined baseplate with 4 feet, inset groove, 4 corner screws, front ruler & label plate
  function buildBase() {
    const footPts = byDepth(k.corners(plate, 11));
    footPts.forEach(([fx, fy], idx) => {
      cyl(`foot.flange.${idx}`, fx, fy, 4.4, -PLATE_H - FOOT_H, 1.1, { tone: "lo" }, { steps: 22, ground: true });
      cyl(`foot.body.${idx}`, fx, fy, 3.3, -PLATE_H - FOOT_H + 1.1, FOOT_H - 1.1, { tone: "mid" }, { steps: 22 });
    });

    const grooveD = k.planOutline(k.insetPlan(plate, 3.4), 0, P, 5);
    const screwPts = k.corners(plate, 6.2);
    const screwRings = screwPts.map(([sx, sy]) => k.ring(sx, sy, 1.55, 0, P, 14)).join(" ");
    const screwDots = k.dotsSvg(k.pointsAt(screwPts.map(([sx, sy]) => [sx, sy, 0]), P), {
      size: 0.48,
      tone: "mid",
    });
    const baseSeam = k.sideSeam(plate, -PLATE_H * 0.45, P, 6);

    box(
      "base.plate",
      [plate.x, plate.y, -PLATE_H],
      [plate.x + plate.w, plate.y + plate.d, 0],
      { tone: "lo", crease: "lo" },
      {
        r: plate.r,
        steps: 6,
        bevel: 1.1,
        inner: k.lineSvg(baseSeam, { tone: "faint" }),
        extra:
          k.lineSvg(grooveD, { tone: "faint" }) +
          k.lineSvg(screwRings, { tone: "lo" }) +
          screwDots,
      }
    );

    // Front ruler strip with minor & major ticks rooted strictly on edge
    const rulerW = Math.min(plate.w - 22, 54);
    const rx0 = -rulerW / 2;
    const ry0 = plate.y + plate.d - 9.2;
    const rulerPlan = { x: rx0, y: ry0, w: rulerW, d: 4.4, r: 0.6 };
    const ticks = k.topTicks(rx0 + 3, rx0 + rulerW - 3, 3.5, 4, ry0 + 0.2, 0.55, [1.5, 2.7], P);
    box(
      "base.ruler",
      [rulerPlan.x, rulerPlan.y, 0],
      [rulerPlan.x + rulerPlan.w, rulerPlan.y + rulerPlan.d, 0.55],
      { tone: "lo", crease: "faint" },
      {
        r: 0.6,
        steps: 3,
        bevel: 0,
        extra:
          k.lineSvg(ticks.minor, { tone: "lo" }) +
          k.lineSvg(ticks.major, { tone: "mid" }),
      }
    );

    // Engraved label plate on near-left corner with 3 rule lines (free: true)
    const lp = { x: plate.x + 7.5, y: plate.y + plate.d - 18.5, w: 15, d: 7.2, r: 0.7 };
    const lpInset = k.planOutline(k.insetPlan(lp, 1.1), 0.6, P, 3);
    const rules = [
      k.lineOnTop([lp.x + 2.2, lp.y + 2.3], [lp.x + 11.5, lp.y + 2.3], 0.6, P),
      k.lineOnTop([lp.x + 2.2, lp.y + 3.9], [lp.x + 9.2, lp.y + 3.9], 0.6, P),
      k.lineOnTop([lp.x + 2.2, lp.y + 5.4], [lp.x + 12.4, lp.y + 5.4], 0.6, P),
    ].join(" ");
    box(
      "base.nameplate",
      [lp.x, lp.y, 0],
      [lp.x + lp.w, lp.y + lp.d, 0.6],
      { tone: "mid", crease: "faint" },
      {
        r: 0.7,
        steps: 3,
        bevel: 0,
        extra:
          k.lineSvg(lpInset, { tone: "faint" }) +
          k.lineSvg(rules, { tone: "lo", free: true }),
      }
    );

    return `<path class="iso-halo" d="${k.haloOf(plate, -PLATE_H - FOOT_H, PLATE_H, P)}"/>`;
  }

  function finish(haloSvg, label, slotWrapper = null) {
    A.settle(R, P);
    A.auditOrExit(R, P, {});
    const sorted = [...R.items].sort((a, b) => a.key - b.key);
    const parts = [];
    let moveGroupBuf = [];
    const flushMove = () => {
      if (moveGroupBuf.length && slotWrapper) {
        parts.push(slotWrapper(moveGroupBuf.join("")));
        moveGroupBuf = [];
      }
    };
    for (const it of sorted) {
      if (slotWrapper && it.slot === "carriage") {
        moveGroupBuf.push(it.svg);
      } else {
        flushMove();
        parts.push(it.svg);
      }
    }
    flushMove();
    return {
      P,
      solidsCount: R.solids.length,
      svg: `<svg class="iso-svg kpi-anat-svg" viewBox="0 0 ${W} ${H}" aria-hidden="true">${haloSvg}${parts.join("")}</svg>`,
      fullCheckSvg: k.figureSvg({
        width: W,
        height: H,
        label,
        body: [haloSvg, ...parts],
      }),
    };
  }

  return { P, R, box, cyl, turned, byDepth, buildBase, finish };
}

// ============================================================================
// 1. PENDING (待处理): Gravity Magazine Hopper & Spring Escapement Gate
// ============================================================================
function buildPendingFigure() {
  const plate = { x: -44, y: -32, w: 88, d: 64, r: 5.5 };
  const B = createRigBuilder({
    azimuth: 43,
    elevation: 30,
    plate,
    topBounds: [
      ...k.boxCorners({ x: -20.8, y: -17.8, w: 39.6, d: 31.6 }, 0, 34.4),
      [33.5, 6.5, 16.0],
    ],
  });
  const halo = B.buildBase();

  // Magazine cradle bed
  B.box("cradle.plinth", [-20, -17, 0], [18, 13, 3.2], { tone: "mid" }, { r: 1.4, bevel: 0.5 });

  // 4 vertical magazine guide posts at corners of cassette stack
  const postCoords = B.byDepth([
    [-18.5, -15.5],
    [16.5, -15.5],
    [-18.5, 11.5],
    [16.5, 11.5],
  ]);
  postCoords.forEach(([px, py], i) => {
    B.cyl(`mag.collar.${i}`, px, py, 2.5, 3.2, 2.2, { tone: "mid" }, { steps: 18 });
    B.cyl(
      `mag.post.${i}`,
      px,
      py,
      1.55,
      5.4,
      27.0,
      { tone: "mid", crease: "lo" },
      {
        steps: 18,
        inner: k.lineSvg(k.sideArc(px, py, 1.55, 18, B.P, 12), { tone: "faint" }),
      }
    );
    B.cyl(`mag.cap.${i}`, px, py, 2.1, 32.4, 1.8, { tone: "hi" }, { steps: 18, bevel: 0.3 });
  });

  // 3 stacked satellite scene cassettes inside the magazine
  const zLevels = [4.2, 12.6, 21.0];
  zLevels.forEach((z0, idx) => {
    const isTop = idx === 2;
    const cPlan = { x: -15.2, y: -12.6, w: 28.4, d: 21.2, r: 1.5 };
    const waferInset = k.planOutline(k.insetPlan(cPlan, 2.6), z0 + 5.2, B.P, 4);
    const crossA = k.lineOnTop([-12.6, -2.0], [10.6, -2.0], z0 + 5.2, B.P);
    const crossB = k.lineOnTop([-1.0, -10.0], [-1.0, 6.0], z0 + 5.2, B.P);
    const seam = k.sideSeam(cPlan, z0 + 2.6, B.P, 4);
    B.box(
      `cassette.${idx}`,
      [cPlan.x, cPlan.y, z0],
      [cPlan.x + cPlan.w, cPlan.y + cPlan.d, z0 + 5.2],
      isTop ? { tone: "hi", lit: true } : { tone: idx === 1 ? "hi" : "mid" },
      {
        r: 1.5,
        steps: 4,
        bevel: 0.55,
        inner: k.lineSvg(seam, { tone: "faint" }),
        extra:
          k.lineSvg(waferInset, { tone: isTop ? "mid" : "lo" }) +
          (isTop ? k.lineSvg(`${crossA} ${crossB}`, { tone: "lo" }) : ""),
      }
    );
  });

  // Right-hand checksum escapement gate & knurled release knob
  B.box("gate.housing", [20.5, -8.5, 0], [33.5, 6.5, 11.5], { tone: "mid" }, { r: 1.2, bevel: 0.5 });
  B.box("gate.latch", [14.0, -4.2, 6.2], [20.5, 2.2, 9.4], { tone: "hi" }, { r: 0.6, bevel: 0.35 });
  const knobZ = 11.5;
  const knurlD = k.knurl(27.0, -1.0, 4.8, knobZ, knobZ + 4.2, 26, B.P, 0.3);
  const ptrD = k.lineOnTop([27.0, -1.0], [30.4, -1.0], knobZ + 4.2, B.P);
  B.cyl(
    "gate.knob",
    27.0,
    -1.0,
    4.8,
    knobZ,
    4.2,
    { tone: "hi" },
    {
      steps: 28,
      bevel: 0.4,
      inner: k.lineSvg(knurlD, { tone: "lo" }),
      extra:
        k.lineSvg(k.ring(27.0, -1.0, 1.5, knobZ + 4.2, B.P, 14), { tone: "lo" }) +
        k.lineSvg(ptrD, { tone: "hi", free: true }),
    }
  );

  // Left-side queue counter index block
  B.box("idx.block", [-35.5, -10.0, 0], [-24.5, 6.0, 7.5], { tone: "mid" }, { r: 1.1, bevel: 0.45 });
  B.cyl("idx.turret", -30.0, -2.0, 3.4, 7.5, 3.2, { tone: "hi" }, { steps: 22, bevel: 0.3 });

  return B.finish(halo, "待处理队列进料滑槽与弹簧卡簧料匣");
}

// ============================================================================
// 2. PROCESSING (正在处理): Twin-Rail Gantry Orthorectification Scanner
// ============================================================================
function buildProcessingFigure() {
  const plate = { x: -46, y: -32, w: 92, d: 64, r: 5.5 };
  const B = createRigBuilder({
    azimuth: 46,
    elevation: 29,
    plate,
    topBounds: [
      ...k.boxCorners({ x: -6.8, y: -22.5, w: 13.6, d: 43.0 }, 0, 31.6),
      ...k.boxCorners({ x: -5.2, y: -6.2, w: 10.4, d: 10.4 }, 31.5, 36.2),
      [-44.5, -4.8, 7.6],
    ],
  });
  const halo = B.buildBase();

  // Twin linear rails along X
  B.box("rail.back", [-33, -12.5, 0], [33, -8.5, 2.8], { tone: "mid" }, { r: 0.6, bevel: 0.35 });
  B.box("rail.front", [-33, 6.5, 0], [33, 10.5, 2.8], { tone: "mid" }, { r: 0.6, bevel: 0.35 });
  // End stops
  B.box("stop.left", [-36.5, -14.0, 0], [-33.0, 12.0, 6.2], { tone: "mid" }, { r: 0.8, bevel: 0.4 });
  B.box("stop.right", [33.0, -14.0, 0], [36.5, 12.0, 6.2], { tone: "mid" }, { r: 0.8, bevel: 0.4 });

  // Stepper drive motor on left end stop (lathe horizontal drum)
  const motorF = G.frameOf([-36.5, -1.0, 3.6], [-1, 0, 0], [0, 1, 0], [0, 0, 1]);
  B.turned(
    "drive.motor",
    motorF,
    [
      [0, 3.8],
      [6.5, 3.8],
      [6.5, 2.2],
      [8.0, 2.2],
    ],
    { tone: "mid" },
    { steps: 24, bevel: 0.3 }
  );

  // Moving scene wafer carriage (placed in "carriage" slot for smooth rail motion when busy)
  const cPlan = { x: -12.5, y: -11.5, w: 25.0, d: 21.0, r: 1.6 };
  const waferPlan = k.insetPlan(cPlan, 2.8);
  const wOut = k.planOutline(waferPlan, 7.2, B.P, 4);
  const g1 = k.lineOnTop([waferPlan.x, -4.5], [waferPlan.x + waferPlan.w, -4.5], 7.2, B.P);
  const g2 = k.lineOnTop([waferPlan.x, 1.5], [waferPlan.x + waferPlan.w, 1.5], 7.2, B.P);
  const g3 = k.lineOnTop([-3.5, waferPlan.y], [-3.5, waferPlan.y + waferPlan.d], 7.2, B.P);
  const g4 = k.lineOnTop([3.5, waferPlan.y], [3.5, waferPlan.y + waferPlan.d], 7.2, B.P);
  B.box(
    "wafer.carriage",
    [cPlan.x, cPlan.y, 2.8],
    [cPlan.x + cPlan.w, cPlan.y + cPlan.d, 7.2],
    { tone: "hi", lit: true },
    {
      r: 1.6,
      steps: 4,
      bevel: 0.55,
      slot: "carriage",
      extra:
        k.lineSvg(wOut, { tone: "mid" }) +
        k.lineSvg(`${g1} ${g2} ${g3} ${g4}`, { tone: "lo" }),
    }
  );

  // Overhead gantry columns & crossbeam straddling the rails
  B.box("gantry.col.back", [-5.5, -21.5, 0], [5.5, -15.5, 25.5], { tone: "mid" }, { r: 1.0, bevel: 0.5 });
  B.box("gantry.col.front", [-5.5, 13.5, 0], [5.5, 19.5, 25.5], { tone: "mid" }, { r: 1.0, bevel: 0.5 });
  B.box(
    "gantry.beam",
    [-6.8, -22.5, 25.5],
    [6.8, 20.5, 31.5],
    { tone: "hi" },
    {
      r: 1.2,
      bevel: 0.6,
      inner: k.lineSvg(k.sideSeam({ x: -6.8, y: -22.5, w: 13.6, d: 43.0, r: 1.2 }, 28.5, B.P, 4), {
        tone: "faint",
      }),
    }
  );

  // Optical ortho-scanner head & vertical lens barrel above carriage + top turret
  B.cyl("scanner.collar", 0, -1.0, 5.4, 16.5, 9.0, { tone: "hi" }, {
    steps: 30,
    inner: k.lineSvg(k.knurl(0, -1.0, 5.4, 18.0, 23.5, 28, B.P, 0.3), { tone: "lo" }),
  });
  B.cyl("scanner.nozzle", 0, -1.0, 3.3, 12.5, 4.0, { tone: "mid" }, { steps: 24 });
  B.cyl("scanner.top.cap", 0, -1.0, 5.0, 31.5, 4.5, { tone: "hi" }, {
    steps: 28,
    bevel: 0.45,
    extra: k.lineSvg(k.ring(0, -1.0, 2.4, 36.0, B.P, 18), { tone: "lo" }),
  });

  const dxVec = k.axisVector(B.P, [1, 0, 0]);
  return B.finish(
    halo,
    "正在处理双轨龙门正射扫描台",
    (innerSvg) =>
      `<g class="kpi-anat-carriage" style="--rail-dx:${(dxVec[0] * 7.5).toFixed(2)}px;--rail-dy:${(dxVec[1] * 7.5).toFixed(2)}px">${innerSvg}</g>`
  );
}

// ============================================================================
// 3. NEEDS_REVIEW (待人工审核): Crosshair Vernier Optical Inspection Loupe Stage
// ============================================================================
function buildReviewFigure() {
  const plate = { x: -44, y: -32, w: 88, d: 64, r: 5.5 };
  const B = createRigBuilder({
    azimuth: 42,
    elevation: 31,
    plate,
    topBounds: [
      ...k.boxCorners({ x: -30.5, y: -20.5, w: 8.0, d: 8.0 }, 0, 36.4),
      ...k.boxCorners({ x: -14.5, y: -13.5, w: 23.0, d: 23.0 }, 19.5, 28.2),
      [26.2, 1.5, 9.4],
    ],
  });
  const halo = B.buildBase();

  // XY micrometer stage base & upper slide table
  B.box("xy.lower", [-22, -16, 0], [16, 12, 4.0], { tone: "mid" }, { r: 1.2, bevel: 0.45 });
  const stPlan = { x: -19, y: -13.5, w: 32, d: 23, r: 1.3 };
  const sheetPlan = k.insetPlan(stPlan, 3.4);
  const sheetOut = k.planOutline(sheetPlan, 7.6, B.P, 4);
  const chX = k.lineOnTop([sheetPlan.x, -2.0], [sheetPlan.x + sheetPlan.w, -2.0], 7.6, B.P);
  const chY = k.lineOnTop([-3.0, sheetPlan.y], [-3.0, sheetPlan.y + sheetPlan.d], 7.6, B.P);
  const targetRing = k.ring(-3.0, -2.0, 4.2, 7.6, B.P, 22);
  B.box(
    "xy.upper",
    [stPlan.x, stPlan.y, 4.0],
    [stPlan.x + stPlan.w, stPlan.y + stPlan.d, 7.6],
    { tone: "hi" },
    {
      r: 1.3,
      steps: 4,
      bevel: 0.5,
      extra:
        k.lineSvg(sheetOut, { tone: "lo" }) +
        k.lineSvg(`${chX} ${chY}`, { tone: "mid" }) +
        k.lineSvg(targetRing, { tone: "hi" }),
    }
  );

  // X-axis micrometer drum on +x face of XY stage
  const micXF = G.frameOf([13.0, -2.0, 5.8], [1, 0, 0], [0, 1, 0], [0, 0, 1]);
  B.turned(
    "micrometer.x",
    micXF,
    [
      [0, 1.9],
      [3.5, 1.9],
      [3.5, 3.4],
      [10.5, 3.4],
      [10.5, 2.1],
      [13.0, 2.1],
    ],
    { tone: "hi" },
    { steps: 24, bevel: 0.3 }
  );

  // Rear-left vertical column, collar, clamp block & thumb screw
  const colX = -26.5;
  const colY = -16.5;
  B.cyl("stand.collar", colX, colY, 5.2, 0, 3.8, { tone: "mid" }, { steps: 26, bevel: 0.35 });
  B.cyl(
    "stand.post",
    colX,
    colY,
    3.0,
    3.8,
    30.5,
    { tone: "mid", crease: "lo" },
    {
      steps: 24,
      inner: k.lineSvg(k.sideArc(colX, colY, 3.0, 14.0, B.P, 16), { tone: "faint" }),
    }
  );
  B.cyl("stand.cap", colX, colY, 3.6, 34.3, 2.0, { tone: "hi" }, { steps: 24, bevel: 0.3 });

  // Clamp block + cantilever arm reaching over the XY stage center (-3, -2)
  B.box("clamp.block", [colX - 5.2, colY - 5.2, 20.5], [colX + 5.2, colY + 5.2, 28.5], { tone: "mid" }, { r: 1.4, bevel: 0.5 });
  B.box("cantilever.arm", [colX + 5.2, colY - 2.8, 23.0], [-9.5, -4.8, 27.2], { tone: "mid" }, { r: 0.9, bevel: 0.45 });

  // Optical inspection dial / reticle loupe puck centered at (-3, -2)
  const lx = -3.0;
  const ly = -2.0;
  const lR = 11.2;
  const lz0 = 19.5;
  const lTop = 28.0;
  const bezelKnurl = k.knurl(lx, ly, lR, lTop - 3.2, lTop, 52, B.P, 0.3);
  const bezelSeam = k.sideArc(lx, ly, lR, lTop - 3.2, B.P, 36);
  const innerRing = k.ring(lx, ly, lR - 2.1, lTop, B.P, 48);
  const radTicks = k.radialTicks(lx, ly, lR - 2.6, 36, 3, lTop, [1.2, 2.4], B.P);
  const retX = k.lineOnTop([lx - (lR - 2.1), ly], [lx + (lR - 2.1), ly], lTop, B.P);
  const retY = k.lineOnTop([lx, ly - (lR - 2.1)], [lx, ly + (lR - 2.1)], lTop, B.P);
  const hubRing = k.ring(lx, ly, 1.8, lTop, B.P, 16);

  B.cyl(
    "loupe.head",
    lx,
    ly,
    lR,
    lz0,
    lTop - lz0,
    { tone: "hi", lit: true, crease: "lo" },
    {
      steps: 48,
      bevel: 0.65,
      inner:
        k.lineSvg(bezelKnurl, { tone: "lo" }) +
        k.lineSvg(bezelSeam, { tone: "faint" }),
      extra:
        k.lineSvg(innerRing, { tone: "mid" }) +
        k.lineSvg(radTicks.minor, { tone: "lo" }) +
        k.lineSvg(radTicks.major, { tone: "mid" }) +
        k.lineSvg(`${retX} ${retY}`, { tone: "lo" }) +
        k.lineSvg(hubRing, { tone: "hi" }),
    }
  );

  return B.finish(halo, "待人工审核十字游标检视显微镜台");
}

// ============================================================================
// 4. COMPLETED (已标准化入库): Three-Drawer COG Archive Vault & Index Seal Turret
// ============================================================================
function buildCompletedFigure() {
  const plate = { x: -44, y: -32, w: 88, d: 64, r: 5.5 };
  const B = createRigBuilder({
    azimuth: 44,
    elevation: 30,
    plate,
    topBounds: [
      ...k.boxCorners({ x: -24.0, y: -20.0, w: 46.0, d: 34.0 }, 0, 28.0),
      ...k.boxCorners({ x: -13.2, y: -14.6, w: 31.8, d: 15.2 }, 27.8, 34.6),
      ...k.boxCorners({ x: -21.0, y: 14.0, w: 40.0, d: 8.0 }, 8.0, 19.0),
    ],
  });
  const halo = B.buildBase();

  // Main vault cabinet carcass (recessed slightly at front +y so 3 drawer fronts sit flush/proud)
  const cabPlan = { x: -22.5, y: -20.5, w: 45.0, d: 27.5, r: 1.8 };
  const cabSeam1 = k.sideSeam(cabPlan, 9.5, B.P, 5);
  const cabSeam2 = k.sideSeam(cabPlan, 18.5, B.P, 5);
  B.box(
    "vault.carcass",
    [cabPlan.x, cabPlan.y, 0],
    [cabPlan.x + cabPlan.w, cabPlan.y + cabPlan.d, 27.8],
    { tone: "mid" },
    {
      r: 1.8,
      steps: 5,
      bevel: 0.7,
      inner: k.lineSvg(`${cabSeam1} ${cabSeam2}`, { tone: "faint" }),
    }
  );

  // 3 stacked COG archive drawer fronts on the +y face (middle drawer pulled forward +5.5 along +y revealing sealed COG wafer!)
  const drawerSpecs = [
    { idx: 0, z0: 1.4, z1: 8.8, pullOut: 0, lit: false },
    { idx: 1, z0: 10.3, z1: 17.7, pullOut: 6.2, lit: true },
    { idx: 2, z0: 19.2, z1: 26.6, pullOut: 0, lit: false },
  ];

  for (const d of drawerSpecs) {
    const frontY0 = 7.0 + d.pullOut;
    const frontY1 = frontY0 + 3.0;
    if (d.pullOut > 0) {
      // Exposed drawer tray & archived COG tile inside
      const trayPlan = { x: -19.5, y: 7.0, w: 39.0, d: d.pullOut, r: 0.6 };
      const cogInset = k.planOutline({ x: -15.5, y: 7.8, w: 31.0, d: d.pullOut - 1.4, r: 0.5 }, d.z0 + 4.6, B.P, 3);
      B.box(
        `drawer.tray.${d.idx}`,
        [trayPlan.x, trayPlan.y, d.z0 + 0.6],
        [trayPlan.x + trayPlan.w, trayPlan.y + trayPlan.d, d.z0 + 4.6],
        { tone: "hi", lit: true },
        {
          r: 0.6,
          steps: 3,
          bevel: 0.35,
          extra: k.lineSvg(cogInset, { tone: "mid" }),
        }
      );
    }

    // Drawer face plate
    B.box(
      `drawer.front.${d.idx}`,
      [-20.5, frontY0, d.z0],
      [20.5, frontY1, d.z1],
      d.lit ? { tone: "hi", lit: true } : { tone: "hi" },
      { r: 0.9, steps: 3, bevel: 0.45 }
    );

    // Machined drawer handle (2 standoffs + crossbar)
    const hMidZ = (d.z0 + d.z1) / 2;
    B.box(`drawer.lugL.${d.idx}`, [-7.5, frontY1, hMidZ - 0.9], [-5.5, frontY1 + 2.0, hMidZ + 0.9], { tone: "mid" }, { r: 0.3, steps: 2, bevel: 0 });
    B.box(`drawer.lugR.${d.idx}`, [5.5, frontY1, hMidZ - 0.9], [7.5, frontY1 + 2.0, hMidZ + 0.9], { tone: "mid" }, { r: 0.3, steps: 2, bevel: 0 });
    B.box(`drawer.bar.${d.idx}`, [-8.2, frontY1 + 2.0, hMidZ - 1.0], [8.2, frontY1 + 3.5, hMidZ + 1.0], { tone: "hi" }, { r: 0.45, steps: 3, bevel: 0.25 });
  }

  // Top-mounted precision index seal gauge & status turret on cabinet roof
  const gx = -5.5;
  const gy = -7.0;
  B.cyl("vault.seal.base", gx, gy, 9.2, 27.8, 3.2, { tone: "mid" }, { steps: 36, bevel: 0.45 });
  const sealTop = 34.4;
  const sTicks = k.radialTicks(gx, gy, 6.4, 24, 4, sealTop, [1.0, 2.1], B.P);
  const sPtr = k.lineOnTop([gx - 1.5, gy + 1.2], [gx + 4.8, gy - 3.6], sealTop, B.P);
  B.cyl(
    "vault.seal.dial",
    gx,
    gy,
    7.4,
    31.0,
    3.4,
    { tone: "hi" },
    {
      steps: 36,
      bevel: 0.45,
      inner: k.lineSvg(k.knurl(gx, gy, 7.4, 31.4, sealTop, 32, B.P, 0.25), { tone: "lo" }),
      extra:
        k.lineSvg(sTicks.minor, { tone: "lo" }) +
        k.lineSvg(sTicks.major, { tone: "mid" }) +
        k.lineSvg(k.ring(gx, gy, 1.5, sealTop, B.P, 14), { tone: "mid" }) +
        k.lineSvg(sPtr, { tone: "lit", free: true }),
    }
  );

  // Auxiliary index lock pin turret on top-right of cabinet roof
  B.box("vault.lock.pad", [8.5, -13.5, 27.8], [18.5, -3.5, 29.8], { tone: "mid" }, { r: 1.0, bevel: 0.35 });
  B.cyl("vault.lock.pin", 13.5, -8.5, 2.8, 29.8, 4.4, { tone: "hi" }, {
    steps: 22,
    bevel: 0.35,
    extra: k.lineSvg(k.ring(13.5, -8.5, 1.2, 34.2, B.P, 12), { tone: "lo" }),
  });

  return B.finish(halo, "已标准化入库三抽屉归档柜与定位密封盘");
}

const pending = buildPendingFigure();
const processing = buildProcessingFigure();
const review = buildReviewFigure();
const completed = buildCompletedFigure();

const outJson = {
  pending: pending.svg,
  processing: processing.svg,
  review: review.svg,
  completed: completed.svg,
};

writeFileSync(join(HERE, "kpi-icons.json"), JSON.stringify(outJson, null, 2));

// Also write standalone dark & light audit pages to run scripts/lines.mjs!
for (const theme of ["dark", "light"]) {
  const gridHtml = `
    <div style="display:grid;grid-template-columns:1fr 1fr;gap:16px;padding:24px">
      <div>${pending.fullCheckSvg}</div>
      <div>${processing.fullCheckSvg}</div>
      <div>${review.fullCheckSvg}</div>
      <div>${completed.fullCheckSvg}</div>
    </div>
  `;
  const page = k.pageHtml({
    title: "KPI Anatomy Figures Audit",
    theme,
    body: gridHtml,
    script: "",
    width: 620,
  });
  writeFileSync(
    join(HERE, theme === "light" ? "kpi-anatomy-light.html" : "kpi-anatomy.html"),
    page
  );
}

console.log(
  `built & audited 4 KPI figures · solids: pending=${pending.solidsCount}, processing=${processing.solidsCount}, review=${review.solidsCount}, completed=${completed.solidsCount}`
);
