import { readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import {
  RAIL_RANGE,
  SCENE_TRUTH,
  STATIONS,
  STATION_START_X,
  STATION_STEP_X,
  formatReadout,
  pipelineStateAt,
} from "./model.mjs";
import { SCREEN_SPEC, buildScreenSvg } from "./screen.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const ANATOMY_DIR = process.env.ANATOMY_DIR || join(homedir(), ".gemini/config/skills/anatomy");

const k = await import(pathToFileURL(join(ANATOMY_DIR, "kit/iso-kit.mjs")).href);
const G = await import(pathToFileURL(join(ANATOMY_DIR, "kit/lathe.mjs")).href);
const { tubePieces, tubeSvg } = await import(pathToFileURL(join(ANATOMY_DIR, "kit/tube.mjs")).href);
const A = await import(pathToFileURL(join(ANATOMY_DIR, "kit/audit.mjs")).href);
const { kitScript } = await import(pathToFileURL(join(ANATOMY_DIR, "scripts/inline-kit.mjs")).href);

const argv = process.argv.slice(2);
const THEME = argv.includes("--light") ? "light" : "dark";

const W = 700;
const H = 386;
const AZIMUTH = 48;
const ELEVATION = 29;

const PLATE = { x: -164, y: -66, w: 334, d: 132, r: 9 };
const PLATE_H = 12;
const FOOT_H = 5;

const P = k.fitProjection(
  [
    ...k.boxCorners(PLATE, -PLATE_H - FOOT_H, 0),
    [-66, -41, 58],
    [-5, -4, 66],
    [117, -44, 73],
    [155, -12, 73],
  ],
  W,
  H,
  { pad: 20, azimuth: AZIMUTH, elevation: ELEVATION },
);

const V = G.viewOf(P);
const KS = G.scaleOf(P);
const at = (pt) => k.iso(pt, P);
const S = (paths, style) => k.solidSvg(paths, style);
const Ln = (d, style) => k.lineSvg(d, style);
const Dots = (pts, style) => k.dotsSvg(pts, style);
const Faded = (list, style) => k.fadedSvg(list, style);
const f2 = (v) => Math.round(v * 100) / 100;
const path3 = (pts, closed = false) => k.pathOf(pts.map(at), closed);
const byDepth = (pts) =>
  [...pts].sort((a, b) => k.depthOf([a[0], a[1], 0], P) - k.depthOf([b[0], b[1], 0], P));

const R = A.recorder(P);
const record = R.solid;

// `slot`: "back" (painted before moving carriage), "front" (painted after carriage),
// or "gantryUpper" (painted inside `[data-part="gantry-upper"]` after carriage for maintenance lift).
function put(name, ref, svg, shapes = [], { slot = "back", bias = 0, ...rest } = {}) {
  return R.put({ name, at: ref, bias, svg, shapes, slot, piece: "bench", ...rest });
}

function box(
  name,
  [x0, y0, z0],
  [x1, y1, z1],
  style = {},
  { r = 0.8, steps = 3, bevel = 0.45, extra = "", inner = "", slot = "back", bias = 0, ground = false } = {},
) {
  const plan = { x: x0, y: y0, w: x1 - x0, d: y1 - y0, r };
  const shape = record(A.slab(plan, z0, z1 - z0, { name, ...(ground ? { ground: true } : {}) }, steps));
  const paths = k.slabOf(plan, z0, z1 - z0, P, steps, bevel);
  put(
    name,
    [(x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2],
    S(paths, { tone: "mid", ...style, inner }) + extra,
    [shape],
    { slot, bias },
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
  { steps = 28, bevel = 0, extra = "", inner = "", slot = "back", bias = 0, ground = false } = {},
) {
  const shape = record(A.cylinder(cx, cy, r, z0, h, { name, ...(ground ? { ground: true } : {}) }));
  const paths = k.cylinder(cx, cy, r, z0, h, P, steps, bevel);
  put(
    name,
    [cx, cy, z0 + h / 2],
    S(paths, { tone: "mid", ...style, inner }) + extra,
    [shape],
    { slot, bias },
  );
  return shape;
}

function turned(
  name,
  F,
  profile,
  style = {},
  { extra = "", inner = "", slot = "back", bias = 0, steps, bevel = 0, owner } = {},
) {
  const opts = { bevel, ...(steps ? { steps } : {}) };
  const paths = G.solidOf(profile, F, P, opts);
  const midS = (profile[0][0] + profile[profile.length - 1][0]) / 2;
  const shape = record(A.solid(F, profile, { name, owner }));
  put(
    name,
    G.add3(F.o, G.mul3(F.a, midS)),
    S(paths, { tone: "mid", ...style, inner }) + extra,
    [shape],
    { slot, bias },
  );
  return shape;
}

function disc(name, F, s0, s1, r, style = {}, options = {}) {
  return turned(name, F, [[s0, r], [s1, r]], style, options);
}

function planeMatrix(o, ex, ey) {
  const p0 = at(o);
  const px = at(G.add3(o, ex));
  const py = at(G.add3(o, ey));
  const v = (x) => x.toFixed(4);
  return `matrix(${v(px[0] - p0[0])} ${v(px[1] - p0[1])} ${v(py[0] - p0[0])} ${v(py[1] - p0[1])} ${p0[0].toFixed(2)} ${p0[1].toFixed(2)})`;
}

function signedArea2(poly) {
  return poly.reduce((acc, [x, y], i) => {
    const [x2, y2] = poly[(i + 1) % poly.length];
    return acc + x * y2 - x2 * y;
  }, 0);
}
const screenOriented = (pts) => (signedArea2(pts) < 0 ? [...pts].reverse() : pts);
function runsOfFlags(flags, want) {
  const count = flags.length;
  const runs = [];
  const start = flags.findIndex((f, i) => f !== flags[(i + count - 1) % count]);
  if (start < 0) return flags[0] === want ? [Array.from({ length: count + 1 }, (_, i) => i % count)] : [];
  let run = null;
  for (let step = 0; step < count; step++) {
    const idx = (start + step) % count;
    if (flags[idx] === want) {
      if (!run) run = [idx];
      run.push((idx + 1) % count);
    } else if (run) {
      runs.push(run);
      run = null;
    }
  }
  if (run) runs.push(run);
  return runs;
}

function prismPaths(F, poly, s0, s1) {
  const ring = signedArea2(poly) > 0 ? poly : [...poly].reverse();
  const n = ring.length;
  const W3 = (s, [x, y]) => [
    F.o[0] + F.a[0] * s + F.u[0] * x + F.v[0] * y,
    F.o[1] + F.a[1] * s + F.u[1] * x + F.v[1] * y,
    F.o[2] + F.a[2] * s + F.u[2] * x + F.v[2] * y,
  ];
  const capNear = G.dot3(F.a, V) > 0;
  const [nearS, farS] = capNear ? [s1, s0] : [s0, s1];
  const near = ring.map((p) => at(W3(nearS, p)));
  const far = ring.map((p) => at(W3(farS, p)));
  const normals = ring.map(([x0, y0], i) => {
    const [x1, y1] = ring[(i + 1) % n];
    return G.unit3(G.add3(G.mul3(F.u, y1 - y0), G.mul3(F.v, -(x1 - x0))));
  });
  const facing = normals.map((m) => G.dot3(m, V) > 1e-9);
  const outline = [];
  const crease = [];
  for (const run of runsOfFlags(facing, false)) outline.push(k.pathOf(run.map((i) => near[i])));
  for (const run of runsOfFlags(facing, true)) {
    crease.push(k.pathOf(run.map((i) => near[i])));
    outline.push(k.pathOf(run.map((i) => far[i])));
  }
  for (let i = 0; i < n; i++) {
    if (facing[(i + n - 1) % n] !== facing[i]) outline.push(k.pathOf([near[i], far[i]]));
  }
  const parts = [k.pathOf(screenOriented(near), true), k.pathOf(screenOriented(far), true)];
  const buckets = [[], [], [], [], []];
  for (let i = 0; i < n; i++) {
    if (!facing[i]) continue;
    const quad = screenOriented([near[i], near[(i + 1) % n], far[(i + 1) % n], far[i]]);
    parts.push(k.pathOf(quad, true));
    buckets[G.toneOf(normals[i], P)].push(k.pathOf(quad, true));
  }
  const capTone = G.toneOf(capNear ? F.a : G.mul3(F.a, -1), P);
  buckets[capTone].push(k.pathOf(screenOriented(near), true));
  return {
    fill: parts.join(""),
    outline: outline.join(""),
    crease: crease.join(""),
    top: buckets[4].join(""),
    shades: buckets.slice(0, 4).map((b) => b.join("")),
  };
}

const ROUTES = [];
function pipeOrCable(
  name,
  points,
  r = 0.75,
  {
    tone = "mid",
    bend = 3.2,
    shells = [true, true],
    rings = null,
    maxLength = 14,
    slot = "back",
    bias = 0.05,
    limp = true,
    touch,
  } = {},
) {
  const route = G.fillet(points, Math.max(bend, r * 2.8), 10, { P, tube: r });
  const total = G.pathLength(route);
  const shellLen = Math.max(1.4, r * 2.2);
  const gaps = [
    ...(shells[0] ? [[0, shellLen]] : []),
    ...(shells[1] ? [[total - shellLen, total]] : []),
  ];
  R.route(name, route, r, {
    gaps,
    limp,
    touch,
    rims: shells.map((on) => (on ? r * 1.65 : r)),
    piece: "bench",
  });
  ROUTES.push(name);
  tubePieces(route, r, P, {
    maxLength,
    spacing: Math.max(0.7, Math.min(1.5, r)),
    gaps,
    ...(rings ? { rings } : {}),
  }).forEach((piece, idx) => {
    put(
      `${name}:${idx}`,
      piece.mid,
      tubeSvg(piece, { tone }),
      [A.tube(piece.points, piece.radii)],
      { slot, bias, route: name, chunk: idx },
    );
  });
  [0, 1].forEach((idx) => {
    const end = idx ? route[route.length - 1] : route[0];
    if (shells[idx]) {
      const tangent = G.tangentAlong(route, idx ? total : 0);
      const F = G.frameAlong(end, tangent);
      const [s0, s1] = idx ? [-shellLen, 0] : [0, shellLen];
      const shape = record(A.disc(F, s0, s1, r * 1.65, { name: `${name}.shell${idx}`, owner: name }));
      put(
        `${name}.shell${idx}`,
        G.add3(end, G.mul3(tangent, (s0 + s1) / 2)),
        S(G.disc(s0, s1, r * 1.65, F, P, { steps: 20, bevel: 0.18 }), { tone: "mid" }),
        [shape],
        { slot, bias: bias + 0.08 },
      );
    } else {
      const dotR = Math.max(0.5, r * KS * 0.9);
      put(
        `${name}.end${idx}`,
        end,
        Dots([at(end)], { size: dotR, tone: "hi" }),
        [A.ball(end, dotR / KS, { name: `${name}.end${idx}`, owner: name })],
        { slot, bias: bias + 0.12 },
      );
    }
  });
  return route;
}

// ============================================================================
// 1. Heavy Cast-Iron Surface Bedplate, 6 Levelled Feet & Rear Cable Trunk
// ============================================================================
const underHalo = `<path class="iso-halo" d="${k.haloOf(PLATE, -PLATE_H - FOOT_H, PLATE_H, P)}"/>`;
for (const [fx, fy] of byDepth([
  [-140, -45],
  [3, -45],
  [146, -45],
  [-140, 45],
  [3, 45],
  [146, 45],
])) {
  cyl(`stand.foot.pad.${fx}.${fy}`, fx, fy, 7.2, -PLATE_H - FOOT_H, 1.6, { tone: "lo" }, { ground: true });
  cyl(`stand.foot.body.${fx}.${fy}`, fx, fy, 5.4, -PLATE_H - FOOT_H + 1.6, FOOT_H - 1.6, { tone: "mid" });
}

const bedScrews = [
  [-153, -55],
  [3, -55],
  [159, -55],
  [-153, 55],
  [3, 55],
  [159, 55],
];
box(
  "stand.bedplate",
  [PLATE.x, PLATE.y, -PLATE_H],
  [PLATE.x + PLATE.w, PLATE.y + PLATE.d, 0],
  { tone: "mid" },
  {
    r: PLATE.r,
    steps: 8,
    bevel: 1.6,
    ground: true,
    inner: Ln(k.sideSeam(PLATE, -4.2, P, 8), { tone: "faint" }),
    extra:
      Ln(k.planOutline(k.insetPlan(PLATE, 4.8), 0, P, 6), { tone: "lo" }) +
      Ln(bedScrews.map(([sx, sy]) => k.ring(sx, sy, 2.2, 0, P, 16)).join(""), { tone: "lo" }) +
      Dots(bedScrews.map(([sx, sy]) => at([sx, sy, 0])), { size: 0.5 }),
  },
);

// Rear cable trunking bus bar running cleanly behind all 8 stations
box("trunk.tray", [-146, -60, 0], [112, -54, 4.2], { tone: "lo" }, {
  r: 1.0,
  steps: 2,
  bevel: 0.3,
  inner: Ln(k.sideSeam({ x: -146, y: -60, w: 258, d: 6, r: 1.0 }, 2.1, P, 2), { tone: "faint" }),
  extra: Dots([-132, -96, -60, -24, 12, 48, 84, 106].map((x) => at([x, -57, 4.2])), { size: 0.42 }),
});

// ============================================================================
// 2. Twin Precision Guide Rails, Stepper Drive Motor & Lead Screw
// ============================================================================
const RAIL_X0 = -144;
const RAIL_X1 = 102;
const LEAD_Z = 4.9;
const LEAD_END = 100;

for (const [tag, ry] of [
  ["rail.rear", -13.0],
  ["rail.front", 8.6],
]) {
  const railScrews = [];
  for (let rx = RAIL_X0 + 8; rx <= RAIL_X1 - 6; rx += 26) railScrews.push(at([rx, ry + 2.2, 3.2]));
  box(tag, [RAIL_X0, ry, 0], [RAIL_X1, ry + 4.4, 3.2], { tone: "mid" }, {
    r: 0.8,
    steps: 2,
    bevel: 0.35,
    extra: Dots(railScrews, { size: 0.38, tone: "lo" }),
  });
}

// Individual rail end-stops (clearing central stepper motor can y in [-4.5, +4.5])
for (const [tag, sy] of [
  ["stop.left.rear", -14.2],
  ["stop.left.front", 7.4],
]) {
  box(tag, [-149, sy, 0], [-144, sy + 6.8, 7.6], { tone: "mid" }, {
    r: 1.0,
    bevel: 0.4,
    extra: Dots([at([-146.5, sy + 3.4, 7.6])], { size: 0.45 }),
  });
}
box("stop.right", [102, -14.2, 0], [107, 14.2, 8.2], { tone: "mid" }, {
  r: 1.1,
  bevel: 0.45,
  extra: Dots([at([104.5, -10.5, 8.2]), at([104.5, 10.5, 8.2])], { size: 0.45 }),
});

// Left Stepper Drive Motor & Coupling
box("motor.saddle", [-158, -5.6, 0], [-146, 5.6, 3.6], { tone: "lo" }, { r: 1.0, bevel: 0.3 });
{
  const MF = G.frameAlong([-158, 0, 8.0], [1, 0, 0]);
  const ribs = G.ribsOf(MF, 2.2, 9.8, 4.4, 22, P, { fade: [0.1, 0.55], seams: true });
  turned(
    "motor.body",
    MF,
    [
      [0, 4.0],
      [2.2, 4.4],
      [9.8, 4.4],
      [9.8, 3.1],
      [12.0, 3.1],
    ],
    { tone: "hi", crease: "lo" },
    { extra: Faded(ribs, { tone: "lo" }) },
  );
  disc("motor.coupling", G.frameAlong([-146, 0, LEAD_Z], [1, 0, 0]), 0, 3.4, 2.1, { tone: "mid" });
}
// Lead screw rod spanning coupling (-142.6) to right stop (102)
disc(
  "lead.screw",
  G.frameAlong([-142.6, 0, LEAD_Z], [1, 0, 0]),
  0,
  244.6,
  1.25,
  { tone: "mid" },
  { steps: 20 },
);

// ============================================================================
// 3. The 8 Physical Pipeline Stations (`01` .. `08`)
// ============================================================================

// --- Station 01 (x = -126): unpack_and_probe — Raw Archive Drum & Collimator ---
box("s1.plinth", [-137, -49, 0], [-115, -22, 4.8], { tone: "lo" }, {
  r: 1.4,
  bevel: 0.4,
  extra: Dots([at([-134.5, -46.5, 4.8]), at([-117.5, -46.5, 4.8])], { size: 0.42 }),
});
box("s1.cradle.l", [-134.5, -41, 4.8], [-130.5, -27, 8.6], { tone: "mid" }, { r: 0.7, bevel: 0.3 });
box("s1.cradle.r", [-121.5, -41, 4.8], [-117.5, -27, 8.6], { tone: "mid" }, { r: 0.7, bevel: 0.3 });
{
  // Raw GF-7 .tar.gz Drum Canister resting tangent on z = 8.6 (center z = 13.8, r = 5.2 -> 13.8 - 5.2 = 8.6)
  const DF = G.frameAlong([-135.5, -34, 13.8], [1, 0, 0]);
  const ribs = G.ribsOf(DF, 2.4, 16.6, 5.2, 20, P, { fade: [0.1, 0.55], seams: true });
  turned(
    "s1.drum",
    DF,
    [
      [0, 5.5],
      [1.4, 5.5],
      [1.4, 5.2],
      [17.6, 5.2],
      [17.6, 5.5],
      [19.0, 5.5],
    ],
    { tone: "hi", crease: "lo" },
    { extra: Faded(ribs, { tone: "lo" }) },
  );
}
cyl("s1.col", -126, -45.5, 2.4, 4.8, 22.2, { tone: "mid" }, {
  inner: Ln(k.sideArc(-126, -45.5, 2.4, 16, P, 16), { tone: "faint" }),
});
// Overhead collimator arm reaching over y = -16 (z = 27..31, slot = "front")
box("s1.arm", [-130.5, -48, 27], [-121.5, -15, 31], { tone: "hi" }, {
  r: 1.2,
  bevel: 0.45,
  slot: "front",
  extra: Dots([at([-126, -45.5, 31]), at([-126, -18.5, 31])], { size: 0.45 }),
});
cyl("s1.lens", -126, -18.5, 2.5, 24.2, 2.8, { tone: "mid" }, { slot: "front" });

// --- Station 02 (x = -96): load_dem — COP30 DEM & EGM2008 Geoid Vessels ---
box("s2.plinth", [-107, -49, 0], [-85, -22, 4.8], { tone: "lo" }, { r: 1.4, bevel: 0.4 });
cyl("s2.cop30.base", -101, -40, 5.4, 4.8, 2.2, { tone: "lo" });
cyl("s2.cop30.tank", -101, -40, 4.8, 7.0, 21.0, { tone: "hi" }, {
  bevel: 0.5,
  inner: Ln([13, 21].map((z) => k.sideArc(-101, -40, 4.8, z, P, 24)).join(""), { tone: "faint" }),
  extra:
    Ln(k.ring(-101, -40, 2.8, 28.0, P, 20), { tone: "lo" }) +
    Dots(G.dotsOf(G.frameOf([-101, -40, 0], [0, 0, 1], [1, 0, 0], [0, 1, 0]), 28.0, 3.6, 6, P, { all: true }), {
      size: 0.4,
    }),
});
cyl("s2.egm.base", -90.5, -40, 4.6, 4.8, 2.2, { tone: "lo" });
cyl("s2.egm.tank", -90.5, -40, 4.0, 7.0, 16.5, { tone: "mid" }, {
  bevel: 0.45,
  inner: Ln(k.sideArc(-90.5, -40, 4.0, 15, P, 20), { tone: "faint" }),
  extra: Ln(k.ring(-90.5, -40, 2.2, 23.5, P, 18), { tone: "lo" }),
});
// 3-stepped terrain elevation profile gauge block (-5.7m .. +26.2m)
box("s2.relief.1", [-104.5, -31, 4.8], [-87.5, -23.5, 7.4], { tone: "mid" }, { r: 0.8, bevel: 0.3 });
box("s2.relief.2", [-102.5, -30.2, 7.4], [-89.5, -24.2, 10.0], { tone: "hi" }, { r: 0.7, bevel: 0.3 });
box("s2.relief.3", [-99.5, -29.5, 10.0], [-92.5, -25.0, 12.4], { tone: "hi" }, { r: 0.6, bevel: 0.25 });

// --- Station 03 (x = -66): auto_coregister — Comparator & Live RMSE Dial Micrometer ---
const DIAL_X = -66;
const DIAL_Y = -16.5;
const DIAL_R = 12.6;
const DIAL_Z = 40.0;
const DIAL_H = 7.6;
const DIAL_TOP = DIAL_Z + DIAL_H;

// Precision Ground Reference Anvil Block on bedplate directly under dial plunger (y = -19.5 .. -13.5, z = 0 .. 11.4)
box("s3.anvil", [-70.2, -19.5, 0], [-61.8, -13.5, 11.4], { tone: "lo" }, {
  r: 0.9,
  bevel: 0.3,
  extra: Ln(k.ring(DIAL_X, DIAL_Y, 2.5, 11.4, P, 18), { tone: "faint" }),
});

box("s3.mag.low", [-77, -49, 0], [-55, -24, 7.0], { tone: "mid" }, { r: 1.8, bevel: 0.5 });
box("s3.mag.hi", [-76, -48, 7.0], [-56, -25, 13.6], { tone: "mid" }, {
  r: 1.6,
  bevel: 0.55,
  inner: Ln(k.planOutline(k.insetPlan({ x: -76, y: -48, w: 20, d: 23, r: 1.6 }, 2.2), 13.6, P, 3), {
    tone: "faint",
  }),
});
cyl("s3.mag.knob", -60.5, -29.5, 3.6, 13.6, 3.2, { tone: "hi" }, {
  extra:
    Ln(k.knurl(-60.5, -29.5, 3.6, 13.6, 16.8, 22, P), { tone: "lo" }) +
    Dots([at([-60.5, -29.5, 16.8])], { size: 0.45, tone: "hi" }),
});
cyl("s3.post.collar", -66, -41, 4.2, 13.6, 3.2, { tone: "lo" });
cyl("s3.post.lower", -66, -41, 2.6, 16.8, 24.2, { tone: "mid", crease: "none" }, {
  inner: Ln([25, 34].map((z) => k.sideArc(-66, -41, 2.6, z, P, 16)).join(""), { tone: "faint" }),
});
box("s3.clamp", [-71, -46, 41.0], [-61, -36, 49.5], { tone: "mid" }, { r: 1.5, bevel: 0.5, slot: "front" });
cyl("s3.post.upper", -66, -41, 2.6, 49.5, 6.5, { tone: "mid", crease: "none" }, { slot: "front" });
cyl("s3.post.cap", -66, -41, 3.2, 56.0, 1.8, { tone: "hi" }, { slot: "front", bevel: 0.3 });
// Knurled thumb screw on +x side of clamp
box("s3.thumb.neck", [-61, -42.2, 43.8], [-58.6, -39.8, 46.6], { tone: "mid" }, { r: 0.4, slot: "front" });
cyl("s3.thumb.head", -57.2, -41, 1.4, 42.6, 5.2, { tone: "hi" }, {
  slot: "front",
  extra: Ln(k.knurl(-57.2, -41, 1.4, 42.6, 47.8, 14, P), { tone: "lo" }),
});
// Cantilever arm reaching forward to y = -24.5 (flush with dial puck rim DIAL_Y - DIAL_R = -24.5)
box("s3.arm", [-68.8, -36, 43.0], [-63.2, DIAL_Y - DIAL_R, 47.0], { tone: "mid" }, {
  r: 1.0,
  bevel: 0.4,
  slot: "front",
  extra: Dots([at([-66, -32, 47.0]), at([-66, -26.5, 47.0])], { size: 0.42 }),
});
// Dial Micrometer Gauge Puck (face up at z = 47.6)
{
  const ticks = k.radialTicks(DIAL_X, DIAL_Y, DIAL_R - 2.3, 40, 5, DIAL_TOP, [1.1, 2.4], P);
  cyl("s3.dial.sleeve", DIAL_X, DIAL_Y, 2.3, 31.0, 9.0, { tone: "mid" }, {
    slot: "front",
    inner: Ln(k.sideArc(DIAL_X, DIAL_Y, 2.3, 35.0, P, 14), { tone: "faint" }),
  });
  cyl("s3.dial.puck", DIAL_X, DIAL_Y, DIAL_R, DIAL_Z, DIAL_H, { tone: "hi", crease: "lo" }, {
    steps: 60,
    bevel: 0.7,
    slot: "front",
    inner: Ln(k.sideArc(DIAL_X, DIAL_Y, DIAL_R, DIAL_TOP - 2.8, P, 36), { tone: "faint" }),
    extra:
      Ln(k.knurl(DIAL_X, DIAL_Y, DIAL_R, DIAL_TOP - 2.8, DIAL_TOP, 72, P, 0.28), { tone: "lo" }) +
      Ln(k.ring(DIAL_X, DIAL_Y, DIAL_R - 2.0, DIAL_TOP, P, 56), { tone: "lo" }) +
      Ln(ticks.minor, { tone: "lo" }) +
      Ln(ticks.major, { tone: "mid" }) +
      Ln(k.ring(DIAL_X, DIAL_Y, 1.5, DIAL_TOP, P, 16), { tone: "mid" }),
  });
  // Crown stem on +x rim of dial puck
  disc(
    "s3.dial.crown",
    G.frameAlong([DIAL_X + DIAL_R, DIAL_Y, DIAL_Z + 3.8], [1, 0, 0]),
    0,
    3.2,
    1.8,
    { tone: "mid" },
    { slot: "front" },
  );
}

// --- Station 04 (x = -36): fit_pan_fusion — 4-Band BGRN Spectral Prism Combiner ---
box("s4.plinth", [-47, -49, 0], [-25, -21, 4.8], { tone: "lo" }, { r: 1.4, bevel: 0.4 });
box("s4.bank", [-45.5, -48, 4.8], [-26.5, -40.5, 19.0], { tone: "mid" }, {
  r: 1.0,
  bevel: 0.4,
  inner: Ln(k.sideSeam({ x: -45.5, y: -48, w: 19, d: 7.5, r: 1.0 }, 11.8, P, 3), { tone: "faint" }),
});
box("s4.prism", [-44.0, -33.5, 4.8], [-28.0, -21.5, 24.0], { tone: "hi" }, {
  r: 1.2,
  bevel: 0.55,
  inner: Ln(k.sideSeam({ x: -44.0, y: -33.5, w: 16, d: 12, r: 1.2 }, 14.5, P, 3), { tone: "faint" }),
  extra:
    // RGBN spectral inlay stripes inside a closed top optical window
    Ln(k.planOutline({ x: -41.6, y: -31.2, w: 11.2, d: 7.2, r: 0.8 }, 24.0, P, 2), { tone: "lo" }) +
    Ln(k.lineOnTop([-39.8, -31.2], [-39.8, -24.0], 24.0, P), { tone: "blue" }) +
    Ln(k.lineOnTop([-37.3, -31.2], [-37.3, -24.0], 24.0, P), { tone: "green" }) +
    Ln(k.lineOnTop([-34.8, -31.2], [-34.8, -24.0], 24.0, P), { tone: "red" }) +
    Ln(k.lineOnTop([-32.3, -31.2], [-32.3, -24.0], 24.0, P), { tone: "hi" }),
});
cyl("s4.thimble.col", -36, -44.2, 3.0, 19.0, 2.2, { tone: "lo" });
cyl("s4.thimble.knob", -36, -44.2, 2.4, 21.2, 4.8, { tone: "hi" }, {
  extra: Ln(k.knurl(-36, -44.2, 2.4, 21.2, 26.0, 18, P), { tone: "lo" }),
});
// 4 straight optical waveguide barrels bridging bank (-40.5) to prism (-33.5)
[-41.4, -37.8, -34.2, -30.6].forEach((wx, idx) => {
  disc(
    `s4.waveguide.${idx}`,
    G.frameAlong([wx, -40.5, 13.5], [0, 1, 0]),
    0,
    7.0,
    0.9,
    { tone: "hi" },
    { steps: 16 },
  );
});

// --- Station 05 (x = -6): ortho_and_fuse — Water-Cooled wgpu GPU Portal Gantry ---
box("s5.chiller", [-17.5, -50, 0], [5.5, -24, 13.5], { tone: "mid" }, {
  r: 1.6,
  bevel: 0.55,
  inner: Ln(k.sideSeam({ x: -17.5, y: -50, w: 23, d: 26, r: 1.6 }, 7.0, P, 3), { tone: "faint" }),
  extra: Dots(k.dotGrid(-13.5, -46.5, 6, 4, 2.8, 13.5, P), { size: 0.36, tone: "lo" }),
});
// Rear portal pillars standing on chiller top (z = 13.5 .. 42.0)
box("s5.col.rl", [-16.0, -28.5, 13.5], [-11.5, -24.0, 42.0], { tone: "mid" }, { r: 0.8, bevel: 0.35 });
box("s5.col.rr", [1.0, -28.5, 13.5], [5.5, -24.0, 42.0], { tone: "mid" }, { r: 0.8, bevel: 0.35 });
// Front portal pillars standing on bedplate in front of front rail (y = 14.6 .. 19.1, slot = "front")
box("s5.col.fl", [-16.0, 14.6, 0], [-11.5, 19.1, 42.0], { tone: "mid" }, {
  r: 0.8,
  bevel: 0.35,
  slot: "front",
  inner: Ln(k.sideSeam({ x: -16.0, y: 14.6, w: 4.5, d: 4.5, r: 0.8 }, 21.0, P, 3), { tone: "faint" }),
});
box("s5.col.fr", [1.0, 14.6, 0], [5.5, 19.1, 42.0], { tone: "mid" }, {
  r: 0.8,
  bevel: 0.35,
  slot: "front",
  inner: Ln(k.sideSeam({ x: 1.0, y: 14.6, w: 4.5, d: 4.5, r: 0.8 }, 21.0, P, 3), { tone: "faint" }),
});
// Overhead Portal Bridge & GPU Compute Heatsink (slot = "gantryUpper" so Spacebar lifts it smoothly!)
{
  const finSlots = [-11.5, -8.5, -5.5, -2.5, 0.5]
    .map((fx) => k.planOutline({ x: fx, y: -13.5, w: 1.4, d: 18.0, r: 0.4 }, 57.0, P, 2))
    .join("");
  box("s5.bridge", [-17.0, -29.5, 42.0], [6.5, 20.0, 49.0], { tone: "hi" }, {
    r: 1.4,
    bevel: 0.7,
    slot: "gantryUpper",
    extra: Dots(
      [
        at([-13.8, -26.2, 49.0]),
        at([3.2, -26.2, 49.0]),
        at([-13.8, 16.8, 49.0]),
        at([3.2, 16.8, 49.0]),
      ],
      { size: 0.48 },
    ),
  });
  box("s5.heatsink", [-13.5, -16.5, 49.0], [3.0, 7.5, 57.0], { tone: "mid" }, {
    r: 1.1,
    bevel: 0.5,
    slot: "gantryUpper",
    extra: Ln(finSlots, { tone: "lo" }),
  });
  cyl("s5.actuator", -5.25, -4.5, 4.4, 57.0, 8.5, { tone: "hi" }, {
    bevel: 0.45,
    slot: "gantryUpper",
    inner: Ln(k.sideArc(-5.25, -4.5, 4.4, 61.5, P, 24), { tone: "faint" }),
    extra: Ln(k.ring(-5.25, -4.5, 2.4, 65.5, P, 20), { tone: "lo" }),
  });
}

// Twin braided GPU coolant hoses connecting rear chiller top (z = 13.5) to rear portal manifold block
box("s5.manifold", [-11.5, -28.5, 36.0], [1.0, -24.0, 42.0], { tone: "lo" }, { r: 0.6, bevel: 0.25 });
pipeOrCable(
  "pipe.coolant.in",
  [
    [-9.5, -41.0, 13.5],
    [-9.5, -41.0, 39.0],
    [-9.5, -28.5, 39.0],
  ],
  0.95,
  {
    tone: "hi",
    bend: 4.0,
    shells: [true, true],
    rings: { pitch: 1.6, twist: 1.2, cross: true, fade: [0.1, 0.55] },
  },
);
pipeOrCable(
  "pipe.coolant.out",
  [
    [-1.0, -41.0, 13.5],
    [-1.0, -41.0, 39.0],
    [-1.0, -28.5, 39.0],
  ],
  0.95,
  {
    tone: "mid",
    bend: 4.0,
    shells: [true, true],
    rings: { pitch: 1.6, twist: 1.2, cross: true, fade: [0.1, 0.55] },
  },
);

// --- Station 06 (x = +24): radiometric_and_gpu_overviews — Filter Turret & CANGLING Tag Stamper ---
box("s6.plinth", [13, -49, 0], [35, -22, 9.0], { tone: "mid" }, {
  r: 1.4,
  bevel: 0.45,
  inner: Ln(k.sideSeam({ x: 13, y: -49, w: 22, d: 27, r: 1.4 }, 4.5, P, 3), { tone: "faint" }),
});
// 4-step physical GPU pyramid die block (1/2 .. 1/64)
[0, 1, 2, 3].forEach((lvl) => {
  const s = lvl * 1.1;
  box(
    `s6.pyr.${lvl}`,
    [14.8 + s, -34.5 + s * 0.7, 9.0 + lvl * 2.1],
    [23.6 - s, -24.5 - s * 0.7, 9.0 + (lvl + 1) * 2.1],
    { tone: lvl === 3 ? "hi" : "mid" },
    { r: 0.5, bevel: 0.2 },
  );
});
// Rotary 3-lens Auto-DOS filter turret wheel
cyl("s6.turret.stem", 29.2, -29.5, 2.0, 9.0, 6.2, { tone: "lo" });
cyl("s6.turret.wheel", 29.2, -29.5, 5.2, 15.2, 2.2, { tone: "hi" }, {
  bevel: 0.35,
  extra:
    Ln(
      [0, 1, 2]
        .map((i) => {
          const a = (i * Math.PI * 2) / 3 + 0.3;
          return k.ring(29.2 + Math.cos(a) * 2.7, -29.5 + Math.sin(a) * 2.7, 1.25, 17.4, P, 16);
        })
        .join(""),
      { tone: "lo" },
    ) + Dots([at([29.2, -29.5, 17.4])], { size: 0.45 }),
});
// Rear column & overhead pneumatic CANGLING Tag Stamper arm reaching over y = -3
cyl("s6.col", 24.0, -43.5, 2.6, 9.0, 29.0, { tone: "mid" }, {
  inner: Ln(k.sideArc(24.0, -43.5, 2.6, 23.0, P, 16), { tone: "faint" }),
});
box("s6.arm", [19.8, -46.5, 38.0], [28.2, -1.0, 42.5], { tone: "hi" }, {
  r: 1.2,
  bevel: 0.5,
  slot: "gantryUpper",
  extra: Dots([at([24.0, -43.5, 42.5]), at([24.0, -5.0, 42.5])], { size: 0.45 }),
});
cyl("s6.stamper.cyl", 24.0, -5.0, 3.6, 42.5, 9.0, { tone: "hi" }, {
  bevel: 0.4,
  slot: "gantryUpper",
  inner: Ln(k.sideArc(24.0, -5.0, 3.6, 47.0, P, 20), { tone: "faint" }),
  extra: Ln(k.ring(24.0, -5.0, 2.0, 51.5, P, 16), { tone: "lo" }),
});

// --- Station 07 (x = +54): encode_cog_and_quicklook — Dual-Spool ZSTD COG Coiler & HTML Platen ---
box("s7.tower", [43, -49, 0], [65, -35, 31.0], { tone: "mid" }, {
  r: 1.5,
  bevel: 0.55,
  inner: Ln(k.sideSeam({ x: 43, y: -49, w: 22, d: 14, r: 1.5 }, 16.0, P, 3), { tone: "faint" }),
  extra: Dots([at([46, -46, 31.0]), at([62, -46, 31.0]), at([46, -38, 31.0]), at([62, -38, 31.0])], {
    size: 0.45,
  }),
});
// Upper Spool: 16-bit analytic_cog.tif (ZSTD PREDICTOR=2)
{
  const SF1 = G.frameAlong([49.0, -35.0, 22.5], [0, 1, 0]);
  turned(
    "s7.spool.u16",
    SF1,
    [
      [0, 5.2],
      [1.0, 5.2],
      [1.0, 3.7],
      [4.2, 3.7],
      [4.2, 5.2],
      [5.2, 5.2],
      [5.2, 1.8],
      [6.4, 1.8],
    ],
    { tone: "hi", crease: "lo" },
  );
  // Lower Spool: 8-bit visual_cog.tif (RGBA8 ZSTD)
  const SF2 = G.frameAlong([59.2, -35.0, 13.5], [0, 1, 0]);
  turned(
    "s7.spool.u8",
    SF2,
    [
      [0, 4.6],
      [1.0, 4.6],
      [1.0, 3.1],
      [4.0, 3.1],
      [4.0, 4.6],
      [5.0, 4.6],
      [5.0, 1.6],
      [6.1, 1.6],
    ],
    { tone: "hi", crease: "lo" },
  );
}
// Front single-page HTML Accuracy Report & Quicklook platen tray
box("s7.platen", [45, -35, 0], [63, -21, 5.2], { tone: "lo" }, { r: 1.0, bevel: 0.35 });
box("s7.report.sheet", [47.2, -32.8, 5.2], [60.8, -22.8, 6.1], { tone: "hi" }, {
  r: 0.6,
  bevel: 0.2,
  extra: Ln(
    [9.2, 6.4, 8.0]
      .map((len, i) => k.lineOnTop([49.2, -30.4 + i * 2.4], [49.2 + len, -30.4 + i * 2.4], 6.12, P))
      .join(""),
    { tone: "lo", free: true },
  ),
});

// --- Station 08 (x = +84 pickup -> Right Console x = 114..158): S3 / PostGIS cc_* & 3857 Tiles ---
box("s8.coupler", [75, -48, 0], [93, -22, 15.0], { tone: "mid" }, {
  r: 1.5,
  bevel: 0.5,
  inner: Ln(k.sideSeam({ x: 75, y: -48, w: 18, d: 26, r: 1.5 }, 7.5, P, 3), { tone: "faint" }),
  extra:
    Ln(k.planOutline({ x: 78.5, y: -44.5, w: 11, d: 19, r: 1.0 }, 15.0, P, 3), { tone: "lo" }) +
    Dots([at([84, -35, 15.0])], { size: 0.55, tone: "hi" }),
});

// Right-hand S3 & PostGIS `cc_*` 3-Drawer Vault Cabinet (slot = "front")
box("vault.cabinet", [114, -52, 0], [158, -4, 34.0], { tone: "mid" }, {
  r: 2.0,
  steps: 4,
  bevel: 0.9,
  slot: "front",
  inner: Ln(
    [11.5, 22.5].map((z) => k.sideSeam({ x: 114, y: -52, w: 44, d: 48, r: 2.0 }, z, P, 4)).join(""),
    { tone: "faint" },
  ),
});
// 3 Pull-Out Storage Drawers on +y face (cc_imagery_items, S3 cog/*, cangling-tile L2)
[3.2, 13.6, 24.0].forEach((dz, idx) => {
  box(`vault.drawer.${idx}`, [118, -4.0, dz], [154, -1.8, dz + 7.2], { tone: "hi" }, {
    r: 0.8,
    bevel: 0.35,
    slot: "front",
    extra: Dots([at([121.5, -1.8, dz + 3.6]), at([150.5, -1.8, dz + 3.6])], { size: 0.44 }),
  });
  // Machined drawer pull handle posts & crossbar
  box(`vault.pull.l.${idx}`, [129, -1.8, dz + 2.8], [131, 0.2, dz + 4.4], { tone: "lo" }, {
    r: 0.3,
    slot: "front",
  });
  box(`vault.pull.r.${idx}`, [141, -1.8, dz + 2.8], [143, 0.2, dz + 4.4], { tone: "lo" }, {
    r: 0.3,
    slot: "front",
  });
  box(`vault.pull.bar.${idx}`, [129, 0.2, dz + 2.8], [143, 1.6, dz + 4.4], { tone: "mid" }, {
    r: 0.5,
    bevel: 0.2,
    slot: "front",
  });
});

// Armored S3 Multipart Trunk Pipe from Station 8 Coupler (+x face x=93) into Vault Cabinet (-x face x=114)
pipeOrCable(
  "pipe.s3.trunk",
  [
    [93, -35, 9.5],
    [114, -35, 9.5],
  ],
  1.45,
  {
    tone: "hi",
    bend: 4.0,
    shells: [true, true],
    slot: "front",
    rings: { pitch: 1.8, twist: 1.1, cross: true, fade: [0.1, 0.55] },
  },
);

// Rear telemetry harness bus pipes connecting stations cleanly into the rear cable trunk
[
  ["cable.s1", [-126, -49, 2.4], [-126, -54, 2.4]],
  ["cable.s2", [-103, -49, 2.4], [-103, -54, 2.4]],
  ["cable.s3", [-66, -49, 2.4], [-66, -54, 2.4]],
  ["cable.s4", [-36, -49, 2.4], [-36, -54, 2.4]],
  ["cable.s6", [24, -49, 2.4], [24, -54, 2.4]],
  ["cable.s7", [54, -49, 2.4], [54, -54, 2.4]],
  ["cable.s8", [84, -48, 2.4], [84, -54, 2.4]],
].forEach(([cname, p0, p1]) => {
  pipeOrCable(cname, [p0, p1], 0.65, { tone: "lo", bend: 2.0, shells: [false, false] });
});
pipeOrCable(
  "cable.vault.bus",
  [
    [112, -57, 2.4],
    [126, -57, 2.4],
    [126, -52, 2.4],
  ],
  0.95,
  { tone: "mid", bend: 3.0, shells: [false, true], slot: "front" },
);

// ============================================================================
// 4. Tilted Live Inspection Monitor Atop the Vault Cabinet (x = 117..155, z = 34..72)
// ============================================================================
box("mon.pedestal", [124, -42, 34.0], [148, -18, 38.0], { tone: "lo" }, {
  r: 1.2,
  bevel: 0.35,
  slot: "front",
});
{
  // Monitor housing extruded along X (x = 117 .. 155), with its screen face tilted toward (+y, +z) viewer!
  const XF = G.frameOf([0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]);
  // Profile in (y, z): flat base on pedestal z=38, rear wall y=-44, top hood, tilted front bezel from (-12, 40) to (-23, 71)
  const B_BOT = [-12.0, 40.0];
  const B_TOP = [-23.0, 71.0];
  const MON_POLY = [
    [-42.0, 38.0],
    [-16.0, 38.0],
    B_BOT,
    B_TOP,
    [-30.0, 73.0],
    [-44.0, 68.0],
  ];
  const monShape = record(A.prism(XF, MON_POLY, 117.0, 155.0, { name: "mon.chassis" }));
  put(
    "mon.chassis",
    [136.0, -29.0, 55.0],
    S(prismPaths(XF, MON_POLY, 117.0, 155.0), { tone: "mid" }),
    [monShape],
    { slot: "front", bias: 0.2 },
  );

  // Build double-clipped recessed glass opening in the tilted bezel plane
  // Screen local axes: +u along +x (right across monitor face), +w down the tilted face from B_TOP to B_BOT
  const faceVec = G.sub3([0, B_BOT[0], B_BOT[1]], [0, B_TOP[0], B_TOP[1]]);
  const faceLen = G.len3(faceVec);
  const ew = G.unit3(faceVec); // down the screen face
  // Outward normal of tilted face: cross([1,0,0], ew) -> points toward (+y, +z) viewer!
  let nOut = G.unit3(G.cross3([1, 0, 0], ew));
  if (G.dot3(nOut, V) < 0) nOut = G.mul3(nOut, -1);
  const C_MON = [136.0, (B_TOP[0] + B_BOT[0]) / 2, (B_TOP[1] + B_BOT[1]) / 2];

  const monPt = (u, w, depthOff = 0) =>
    G.add3(G.add3(G.add3(C_MON, [u, 0, 0]), G.mul3(ew, w)), G.mul3(nOut, depthOff));

  const OPEN_U = 16.2;
  const OPEN_W = 12.2;
  const OPEN_R = 1.6;
  const RECESS_D = -1.6;
  const openRing = k.roundedPlan({ x: -OPEN_U, y: -OPEN_W, w: OPEN_U * 2, d: OPEN_W * 2, r: OPEN_R }, 4);

  const recessQuads = [];
  for (let i = 0; i < openRing.length; i++) {
    const a = openRing[i];
    const b = openRing[(i + 1) % openRing.length];
    const mid = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
    const inward = G.unit3(G.add3(G.mul3([1, 0, 0], -mid[0]), G.mul3(ew, -mid[1])));
    const along = G.unit3(G.add3(G.mul3([1, 0, 0], b[0] - a[0]), G.mul3(ew, b[1] - a[1])));
    let wallN = G.cross3(along, nOut);
    if (G.dot3(wallN, inward) < 0) wallN = G.mul3(wallN, -1);
    if (G.dot3(wallN, V) <= 0) continue;
    const quad = [monPt(a[0], a[1], 0.04), monPt(b[0], b[1], 0.04), monPt(b[0], b[1], RECESS_D), monPt(a[0], a[1], RECESS_D)];
    recessQuads.push({ tone: G.toneOf(wallN, P), d: path3(quad, true) });
  }

  const openClipD = path3(openRing.map(([u, w]) => monPt(u, w, 0.04)), true);
  const innerClipD = path3(openRing.map(([u, w]) => monPt(u * 0.97, w * 0.97, RECESS_D)), true);
  const scrOrigin = monPt(-OPEN_U * 0.96, -OPEN_W * 0.96, RECESS_D);
  const scrEx = G.mul3([1, 0, 0], (OPEN_U * 1.92) / SCREEN_SPEC.W);
  const scrEy = G.mul3(ew, (OPEN_W * 1.92) / SCREEN_SPEC.H);
  const scrMat = planeMatrix(scrOrigin, scrEx, scrEy);

  const flatRingD =
    "M" + openRing.map(([u, w]) => `${f2(u)} ${f2(w)}`).join("L") + "Z";
  const bezelMat = planeMatrix(monPt(0, 0, 0.05), [1, 0, 0], ew);
  const halfH = faceLen * 0.48;
  const bezelPlateD = `M-18.4 ${f2(-halfH)}H18.4V${f2(halfH)}H-18.4Z` +
    "M" + [...openRing].reverse().map(([u, w]) => `${f2(u)} ${f2(w)}`).join("L") + "Z";

  const glareD = path3(
    [
      monPt(-12, -OPEN_W + 1, 0.08),
      monPt(-4, -OPEN_W + 1, 0.08),
      monPt(10, OPEN_W - 1, 0.08),
      monPt(2, OPEN_W - 1, 0.08),
    ],
    true,
  );

  const screenAssembly = [
    `<defs><clipPath id="cp-mon-open"><path d="${openClipD}"/></clipPath><clipPath id="cp-mon-face"><path d="${innerClipD}"/></clipPath></defs>`,
    `<g clip-path="url(#cp-mon-open)">`,
    `<g clip-path="url(#cp-mon-face)"><g transform="${scrMat}">${buildScreenSvg()}</g></g>`,
    ...recessQuads.map((q) => `<path class="iso-shade" data-shade="${Math.min(3, q.tone)}" d="${q.d}"/>`),
    `</g>`,
    `<g transform="${bezelMat}"><path class="cp-bezel-face" fill-rule="evenodd" d="${bezelPlateD}"/><path class="iso-line" data-tone="lo" d="${flatRingD}"/></g>`,
    `<path class="cp-glare" d="${glareD}"/>`,
  ].join("");

  const bezelShape = record(
    A.prism(
      G.frameOf(C_MON, [1, 0, 0], nOut, ew),
      [
        [0, -halfH],
        [0.2, -halfH],
        [0.2, halfH],
        [0, halfH],
      ],
      -18.5,
      18.5,
      { name: "mon.bezel" },
    ),
  );
  put("mon.bezel", monPt(0, 0, 0.2), screenAssembly, [bezelShape], { slot: "front", bias: 1.2 });
}

// Front-Right `EPSG:3857` 2x2 Quadtree Tile Dispenser Tray (x = 116..156, y = 8..46)
box("tiles.tray", [116, 8, 0], [156, 46, 5.2], { tone: "lo" }, {
  r: 2.0,
  bevel: 0.55,
  slot: "front",
  inner: Ln(k.planOutline({ x: 119, y: 11, w: 34, d: 32, r: 1.2 }, 5.2, P, 3), { tone: "faint" }),
});
// 3 parent Z17 WebP tiles + 1 subdivided 2x2 Z18 quadtree tile group!
box("tiles.q0", [120.5, 12.5, 5.2], [135.0, 26.0, 7.6], { tone: "hi" }, { r: 0.7, bevel: 0.3, slot: "front" });
box("tiles.q1", [137.0, 12.5, 5.2], [151.5, 26.0, 7.6], { tone: "hi" }, { r: 0.7, bevel: 0.3, slot: "front" });
box("tiles.q2", [120.5, 28.0, 5.2], [135.0, 41.5, 7.6], { tone: "mid" }, { r: 0.7, bevel: 0.3, slot: "front" });
for (const [si, sx, sy] of [
  [0, 137.0, 28.0],
  [1, 144.6, 28.0],
  [2, 137.0, 35.1],
  [3, 144.6, 35.1],
]) {
  box(`tiles.q3.${si}`, [sx, sy, 5.2], [sx + 6.9, sy + 6.4, 8.2], { tone: "hi" }, {
    r: 0.45,
    bevel: 0.22,
    slot: "front",
  });
}

// ============================================================================
// 5. Front Control Apron (y = 23 .. 58): Ruler Strip, 8 Station LEDs, Nameplate & Handwheel
// ============================================================================
const STRIP = { x: -132, y: 49, w: 224, d: 7.2, r: 1.0 };
{
  const ticks = k.topTicks(STRIP.x + 4, STRIP.x + STRIP.w - 4, 4, 5, STRIP.y + 0.3, 0.8, [2.0, 3.8], P);
  box("apron.ruler", [STRIP.x, STRIP.y, 0], [STRIP.x + STRIP.w, STRIP.y + STRIP.d, 0.8], { tone: "lo", crease: "none" }, {
    r: 1.0,
    steps: 2,
    bevel: 0,
    slot: "front",
    extra:
      Ln(ticks.minor, { tone: "lo" }) +
      Ln(ticks.major, { tone: "mid" }) +
      Dots([at([STRIP.x + 2.2, STRIP.y + 3.6, 0.8]), at([STRIP.x + STRIP.w - 2.2, STRIP.y + 3.6, 0.8])], {
        size: 0.42,
      }),
  });
}

// 8 Station Detent Index Bar & Status Turrets
box("apron.detent.bar", [-132, 39, 0], [92, 45.2, 1.4], { tone: "lo" }, {
  r: 1.0,
  steps: 2,
  bevel: 0.25,
  slot: "front",
});
STATIONS.forEach((st, idx) => {
  const [lx, ly] = at([st.x, 42.1, 2.7]);
  cyl(`apron.detent.${idx}`, st.x, 42.1, 2.0, 1.4, 1.3, { tone: "mid" }, {
    steps: 18,
    slot: "front",
    extra: `<circle class="cp-station-led" data-station-led="${idx}" data-on="${idx === 0 ? "1" : "0"}" cx="${f2(lx)}" cy="${f2(ly)}" r="1.25"/>`,
  });
});

// Engraved Nameplate (1 tiny engraved label allowed on machine face + 3 free text-rule lines)
const LABEL_PLAN = { x: -152, y: 23, w: 34, d: 13, r: 1.2 };
box(
  "apron.nameplate",
  [LABEL_PLAN.x, LABEL_PLAN.y, 0],
  [LABEL_PLAN.x + LABEL_PLAN.w, LABEL_PLAN.y + LABEL_PLAN.d, 0.9],
  { tone: "lo", crease: "none" },
  {
    r: 1.2,
    steps: 3,
    bevel: 0,
    slot: "front",
    extra:
      Ln(k.planOutline(k.insetPlan(LABEL_PLAN, 1.4), 0.9, P, 3), { tone: "faint" }) +
      Ln(
        [18, 12, 15]
          .map((len, i) =>
            k.lineOnTop(
              [LABEL_PLAN.x + 3.8, LABEL_PLAN.y + 3.4 + i * 2.8],
              [LABEL_PLAN.x + 3.8 + len, LABEL_PLAN.y + 3.4 + i * 2.8],
              0.92,
              P,
            ),
          )
          .join(""),
        { tone: "lo", free: true },
      ) +
      k.faceTextSvg(k.topMatrix([LABEL_PLAN.x + 27.2, LABEL_PLAN.y + 7.2], 0.92, P, "x"), "CL-2", {
        size: 2.6,
        tone: "mid",
        anchor: "middle",
      }) +
      Dots(
        [
          at([LABEL_PLAN.x + LABEL_PLAN.w - 2.4, LABEL_PLAN.y + 2.4, 0.9]),
          at([LABEL_PLAN.x + LABEL_PLAN.w - 2.4, LABEL_PLAN.y + LABEL_PLAN.d - 2.4, 0.9]),
        ],
        { size: 0.42 },
      ),
  },
);

// Manual Vernier Station-Indexing Handwheel Knob
const KNOB_X = -96;
const KNOB_Y = 29.5;
const KNOB_R = 5.4;
const KNOB_TOP = 9.0;
box("apron.knob.ped", [-107, 23, 0], [-85, 36, 3.2], { tone: "mid" }, {
  r: 1.6,
  bevel: 0.4,
  slot: "front",
  extra: Dots([at([-104.2, 25.5, 3.2]), at([-87.8, 25.5, 3.2])], { size: 0.42 }),
});
cyl("apron.knob.col", KNOB_X, KNOB_Y, 6.2, 3.2, 1.4, { tone: "lo" }, { slot: "front" });
cyl("apron.knob.drum", KNOB_X, KNOB_Y, KNOB_R, 4.6, KNOB_TOP - 4.6, { tone: "hi" }, {
  steps: 36,
  bevel: 0.4,
  slot: "front",
  extra:
    Ln(k.knurl(KNOB_X, KNOB_Y, KNOB_R, 4.6, KNOB_TOP, 36, P), { tone: "lo" }) +
    Ln(k.ring(KNOB_X, KNOB_Y, 1.3, KNOB_TOP, P, 16), { tone: "mid" }),
});

// Maintenance Gantry Lift Push-Button Station on front-right apron
box("apron.lift.ped", [66, 23, 0], [90, 36, 3.2], { tone: "mid" }, {
  r: 1.6,
  bevel: 0.4,
  slot: "front",
  extra: Dots([at([68.8, 25.5, 3.2]), at([87.2, 25.5, 3.2])], { size: 0.42 }),
});
cyl("apron.lift.guard", 78, 29.5, 4.4, 3.2, 1.6, { tone: "lo" }, { slot: "front" });
cyl("apron.lift.btn", 78, 29.5, 3.0, 4.8, 2.2, { tone: "hi" }, { bevel: 0.35, slot: "front" });

// ============================================================================
// 6. Settle True 3D Depth Order & Build Moving Sub-Assemblies
// ============================================================================
A.settle(R, P);
R.items.sort((a, b) => a.key - b.key);

// Build the moving Satellite-Wafer Optical Carriage at local x = 0 (translated to `cx` at runtime)
function buildMovingCarriageSvg() {
  const out = [];
  const sled = { x: -12.5, y: -14.0, w: 25.0, d: 28.0, r: 2.0 };
  out.push(
    `<path class="iso-halo" d="${k.haloOf(k.insetPlan(sled, 2), 3.2, 0.2, P)}" style="filter:blur(3.5px)"/>`,
  );
  // 4 corner linear-bearing bushings riding flush on the twin rails (z = 3.2 .. 6.6)
  for (const [bx, by] of byDepth([
    [-11.2, -13.3],
    [6.2, -13.3],
    [-11.2, 8.3],
    [6.2, 8.3],
  ])) {
    out.push(S(k.slabOf({ x: bx, y: by, w: 5.0, d: 5.0, r: 0.8 }, 3.2, 3.4, P, 2, 0.25), { tone: "lo" }));
  }
  // Main carriage table sled (z = 6.6 .. 10.0, clearing lead screw z = 4.9 +- 1.25)
  out.push(
    S(k.slabOf(sled, 6.6, 3.4, P, 4, 0.55), {
      tone: "mid",
      inner: Ln(k.planOutline(k.insetPlan(sled, 2.0), 10.0, P, 3), { tone: "faint" }),
    }),
  );
  // Rear RMSE precision calibration cam bar
  out.push(S(k.slabOf({ x: -10.5, y: -13.5, w: 21.0, d: 2.6, r: 0.6 }, 10.0, 1.4, P, 2, 0.2), { tone: "hi" }));
  // Front knurled operator grab handle
  out.push(S(k.slabOf({ x: -2.0, y: 14.0, w: 4.0, d: 2.4, r: 0.6 }, 7.2, 2.2, P, 2), { tone: "mid" }));
  out.push(
    S(G.disc(0, 3.2, 2.1, G.frameAlong([0, 16.4, 8.3], [0, 1, 0]), P, { steps: 18, bevel: 0.2 }), {
      tone: "hi",
    }),
  );

  // THE LIT SUBJECT: Tilted-Swath GF-7 Satellite Imagery Wafer (exact 4 right-angle corners!)
  const waferRing = [
    [-7.4, -8.8],
    [8.8, -6.6],
    [6.8, 7.8],
    [-9.4, 5.6],
  ];
  out.push(S(k.extrude(waferRing, 10.0, 1.9, P, { bevel: 0.35 }), { tone: "hi", lit: true }));
  // Closed inner PAN ∩ MSS valid-domain frame & 4 corner clamping pins
  const innerSwath = [
    [-5.8, -6.8],
    [6.8, -5.1],
    [5.3, 5.8],
    [-7.3, 4.1],
  ];
  out.push(Ln(k.onTop(innerSwath, 11.92, P, true), { tone: "lo" }));
  out.push(
    Dots(
      [
        at([-9.2, -9.2, 10.0]),
        at([9.4, -7.2, 10.0]),
        at([7.6, 8.4, 10.0]),
        at([-9.8, 6.4, 10.0]),
      ],
      { size: 0.44, tone: "mid" },
    ),
  );
  return out.join("");
}

function buildDynamicHeads() {
  // 1. Station 3 RMSE Dial Micrometer sliding plunger tip (under sleeve z = 31.0)
  const plungerSvg =
    S(k.cylinder(DIAL_X, DIAL_Y, 1.2, 13.0, 18.0, P, 16), { tone: "hi", lit: true, crease: "none" }) +
    S(k.cylinder(DIAL_X, DIAL_Y, 2.1, 11.4, 1.6, P, 20), { tone: "hi", lit: true });

  // 2. Station 5 GPU Ortho Press Head suspended under portal crossbeam (z = 35.5 .. 42.0)
  const gpuRamSvg =
    S(k.slabOf({ x: -12.5, y: -11.5, w: 14.5, d: 19.0, r: 1.2 }, 35.5, 4.5, P, 3, 0.45), { tone: "hi" }) +
    S(k.cylinder(-5.25, -2.0, 2.6, 40.0, 3.0, P, 20), { tone: "mid" });

  // 3. Station 6 Pneumatic CANGLING Tag Stamper Head suspended under arm (z = 31.5 .. 38.0)
  const stamperSvg =
    S(k.slabOf({ x: 20.5, y: -8.5, w: 7.0, d: 7.0, r: 0.9 }, 31.5, 3.2, P, 3, 0.35), { tone: "hi" }) +
    S(k.cylinder(24.0, -5.0, 1.6, 34.7, 4.0, P, 18), { tone: "mid" });

  // 4. True `G.rodOut` telescoping chrome inner guide rods (`craft.md` §3) clipped at each column's top gland face!
  // At rest (lift = 0) zero rod shows below the column top; as Spacebar lifts `gantry-upper` by +13, each rod slides smoothly out of its column top.
  const teleSpecs = [
    ["tele-rl", -13.75, -26.25, 42.0, 1.45],
    ["tele-rr", 3.25, -26.25, 42.0, 1.45],
    ["tele-fl", -13.75, 16.85, 42.0, 1.45],
    ["tele-fr", 3.25, 16.85, 42.0, 1.45],
    ["tele-s6", 24.0, -43.5, 38.0, 1.65],
  ];
  const telePillarsSvg = teleSpecs
    .map(([id, tx, ty, zTop, r]) => {
      const F = G.frameOf([tx, ty, 0], [0, 0, 1], [1, 0, 0], [0, 1, 0]);
      const rod = G.rodOut(F, zTop, zTop + 0.2, r, P, { stroke: 13.5, steps: 20 });
      return `<clipPath id="cp-${id}"><path data-hold d="${rod.clip}"/></clipPath><g clip-path="url(#cp-${id})">${S(rod.paths, { tone: "hi", crease: "none" })}</g>`;
    })
    .join("");

  return { plungerSvg, gpuRamSvg, stamperSvg, telePillarsSvg };
}

const startState = pipelineStateAt(STATIONS[0].x);
const initCoil = k.coil(STATIONS[0].x + 13.5, LEAD_END, [0, LEAD_Z], 2.5, 9, "x", P);
const initPlungerDz = ((startState.rmseM - 2.25) / (4.6 - 2.25)) * 2.6;
const initNeedleAngle = (-0.72 + ((startState.rmseM - 1.5) / 3.7) * 1.44) * Math.PI;
const initNeedleD = k.lineOnTop(
  [DIAL_X - Math.sin(initNeedleAngle) * 2.8, DIAL_Y + Math.cos(initNeedleAngle) * 2.8],
  [DIAL_X + Math.sin(initNeedleAngle) * (DIAL_R - 3.6), DIAL_Y - Math.cos(initNeedleAngle) * (DIAL_R - 3.6)],
  DIAL_TOP + 0.18,
  P,
);
const initShare = (STATIONS[0].x - RAIL_RANGE[0]) / (RAIL_RANGE[1] - RAIL_RANGE[0]);
const initKnobAngle = (-0.75 + initShare * 1.5) * Math.PI;
const initKnobPtrD = k.lineOnTop(
  [KNOB_X, KNOB_Y],
  [KNOB_X + Math.sin(initKnobAngle) * (KNOB_R - 0.7), KNOB_Y - Math.cos(initKnobAngle) * (KNOB_R - 0.7)],
  KNOB_TOP + 0.12,
  P,
);

const { plungerSvg, gpuRamSvg, stamperSvg, telePillarsSvg } = buildDynamicHeads();

const backItems = R.items.filter((it) => it.slot === "back").map((it) => `<g class="it" data-name="${it.name}">${it.svg}</g>`);
const gantryUpperItems = R.items
  .filter((it) => it.slot === "gantryUpper")
  .map((it) => `<g class="it" data-name="${it.name}">${it.svg}</g>`);
const frontItems = R.items.filter((it) => it.slot === "front").map((it) => `<g class="it" data-name="${it.name}">${it.svg}</g>`);

// Assemble the complete SVG in exact painter's order:
// under-base halo -> back static bed/rails/stations (with back half of return spring inserted before lead.screw)
// -> moving wafer carriage -> front coil half -> overhead liftable gantry heads -> front static console/dial/apron -> live dial needle & knob pointer
const leadIdx = R.items.filter((it) => it.slot === "back").findIndex((it) => it.name === "lead.screw");
const backBeforeScrew = backItems.slice(0, Math.max(0, leadIdx));
const backFromScrew = backItems.slice(Math.max(0, leadIdx));

const LABEL_TEXT =
  "ImageBot 遥感自动化预处理与编目流水线三维光学导轨工作台：左侧原始 L1A 归档圆筒经双导轨丝杠滑台依次通过 DEM/EGM2008 高程修正双罐、基准 DOM 光学配准与千分表（RMSE 由 4.60 m 降至 2.25 m）、四波段 BGRN 分色棱镜、水冷 wgpu 正射融合龙门压机、Auto-DOS 滤光转塔与 CANGLING 扩展 TAG 冲印头、双轴 ZSTD COG 卷带机，最终汇入右侧三抽屉 S3/PostGIS 编目柜、倾斜实时透视监控屏与 EPSG:3857 四叉树瓦片托盘。";

const svg = k.figureSvg({
  width: W,
  height: H,
  label: LABEL_TEXT,
  body: [
    underHalo,
    ...backBeforeScrew,
    `<path data-part="coil-back" class="iso-line" data-tone="lo" d="${initCoil.back}"/>`,
    ...backFromScrew,
    `<g data-part="carriage" transform="${k.translateAlong(P, [STATIONS[0].x, 0, 0])}">${buildMovingCarriageSvg()}</g>`,
    `<path data-part="coil-front" class="iso-line" data-tone="mid" d="${initCoil.front}"/>`,
    `<g data-part="rmse-plunger" transform="${k.translateAlong(P, [0, 0, initPlungerDz])}">${plungerSvg}</g>`,
    `<g data-part="gantry-upper">${telePillarsSvg}<g data-part="gpu-ram">${gpuRamSvg}</g><g data-part="tag-stamper">${stamperSvg}</g>${gantryUpperItems.join("")}</g>`,
    ...frontItems,
    `<path data-part="rmse-needle" class="iso-line" data-tone="lit" data-free="" d="${initNeedleD}" style="stroke-width:1.15"/>`,
    `<path data-part="knob-ptr" class="iso-line" data-tone="hi" data-free="" d="${initKnobPtrD}" style="stroke-width:1.0"/>`,
  ],
});

const DATA = {
  P,
  width: W,
  height: H,
  stations: STATIONS,
  stationStartX: STATION_START_X,
  stationStepX: STATION_STEP_X,
  railRange: RAIL_RANGE,
  railScreen0: at([RAIL_RANGE[0], -2.0, 8.0]),
  railScreen1: at([RAIL_RANGE[1], -2.0, 8.0]),
  leadEnd: LEAD_END,
  leadZ: LEAD_Z,
  dial: [DIAL_X, DIAL_Y, DIAL_TOP],
  dialR: DIAL_R,
  knob: [KNOB_X, KNOB_Y, KNOB_TOP],
  knobR: KNOB_R,
};

const CSS = readFileSync(join(HERE, "pipeline.css"), "utf8");
const LIVE = readFileSync(join(HERE, "live.js"), "utf8").replace("__DATA__", JSON.stringify(DATA));

const plate =
  `<style>${CSS}</style>` +
  k.plateHtml({
    fig: "Fig 1 · Pipeline",
    title: "ImageBot 遥感正射与编目自动流水线",
    hint: "拖动导轨滑台 · ← → 或 1–8 切工位 · 空格抬升检修",
    readout: formatReadout(startState, false),
    keys: [
      { mark: "lit", label: "受检高分景晶圆滑台（PAN ∩ MSS 直角有效域）与配准 RMSE 千分表指针" },
      { mark: "raised", label: "八道物理流水线工位：解包 → DEM/EGM2008 → 亚像素配准 → 光谱拟合 → GPU 正射 → 金字塔/TAG → 双轨 COG → S3 编目与四叉树瓦片" },
      { mark: "blue", label: "B1 蓝光 485nm / B2 绿光 555nm / B3 红光 660nm / B4 近红外 830nm 四通道分色波导" },
    ],
    caption: `对应 cangling-data v0.1.7 → cangling-catalog v0.2.0 生产流水线（以商河 ${SCENE_TRUTH.satellite} ${SCENE_TRUTH.panGsdM} m 实测景为例）：原始 ${SCENE_TRUTH.rawBytesGb} GB L1A 归档包在工位 01 解包提取 90 项 RPC00B 系数；工位 02 融合 ${SCENE_TRUTH.demName} 与 ${SCENE_TRUTH.geoidName} 大地水准面（高程 ${SCENE_TRUTH.elevMinM}..${SCENE_TRUTH.elevMaxM} m）；工位 03 与 ${SCENE_TRUTH.refDomName} 匹配 ${SCENE_TRUTH.ransacInliers}/${SCENE_TRUTH.tieCandidates} 个 RANSAC 内点，千分表读数由原始 ${SCENE_TRUTH.rmseBeforeM.toFixed(2)} m 锁死至 ${SCENE_TRUTH.rmseAfterM.toFixed(2)} m（${SCENE_TRUTH.rmseAfterPx} px）；工位 04–06 经四波段 GS 拟合、wgpu 1024px 瓦片流正射融合、Auto-DOS 去雾与 Level-0 四角吸附后将 ${SCENE_TRUTH.canglingJsonBytes} B CANGLING_JSON 压入 TIFF 42112 头部；工位 07–08 单遍写出 ${SCENE_TRUTH.cogBytesGb.toFixed(2)} GB 双轨 ZSTD COG 与单页 HTML 精度报告，归档至 S3 / PostGIS cc_* 并由 cangling-tile 以 ${SCENE_TRUTH.warmTileMs} ms 热缓存分发 EPSG:3857 透明 WebP 瓦片。`,
    body: `<div class="iso-stage cp-stage" tabindex="0" role="slider" aria-label="ImageBot 遥感自动化流水线三维导轨台：左右方向键或数字 1 至 8 切换八个流水线工位，空格键抬升 GPU 与冲印龙门架" aria-valuemin="1" aria-valuemax="8" aria-valuenow="1" aria-valuetext="工位 01 盯盘解包与 RPC 探查">${svg}<span class="cp-sr" role="status" aria-live="polite" data-status></span></div>`,
  });

const page = k.pageHtml({
  title: "ImageBot 遥感正射与编目自动流水线 — 3D Anatomy",
  theme: THEME,
  body: plate,
  script: kitScript() + LIVE,
  width: 740,
});

const outName = THEME === "light" ? "pipeline-anatomy-light.html" : "pipeline-anatomy.html";
const outPath = join(HERE, outName);
writeFileSync(outPath, page);
console.log(
  `wrote ${outName} · ${(page.length / 1024).toFixed(0)} KB · ${R.solids.length} solids · ${R.items.length} sorted items · ${ROUTES.length} pipes/cables · scale ${KS.toFixed(3)}`,
);

// Additional swept-envelope clearance check ensuring the moving carriage never hits any static solid
if (argv.includes("--audit")) {
  for (const cx of STATIONS.map((s) => s.x)) {
    for (const sample of [
      [cx, 0, 8.5],
      [cx - 11, -12, 8.5],
      [cx + 11, 12, 8.5],
      [cx, 0, 11.8],
    ]) {
      for (const s of R.solids) {
        if (s.name === "lead.screw") continue;
        const d = A.sdf(s, sample);
        if (d < -0.05) {
          console.error(`swept carriage collision at x=${cx} against ${s.name}: sdf=${d.toFixed(2)}`);
          process.exitCode = 1;
        }
      }
    }
  }
  A.auditOrExit(R, P, {});
}
