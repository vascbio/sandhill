// The flying crane (design step, 2026-12-02). Its proportions come from the
// reference picture, looked at beside the drawing, never laid over it: the
// neck, head, throat and belly were measured at a dozen sample rows and
// columns (where each edge and each colour starts and ends), and the wings,
// legs and toes from landmarks read by eye. Every outline is written here
// as smooth curves through those few points, and the feathers are made by
// rule (rows, counts, widths); nothing is traced or vectorised automatically.
// Units: an 800 × 800 frame, the bird flying up to the left.
//
// crane() returns the parts back to front. Each part has its outline `d`,
// a `fill` (a colour's name, one of the wing washes shared by a whole wing,
// or a fade from `from` to `to`), and `line`
// (true: a thin line round it, in the colouring's line colour).

import { add, sub, mul, lerp, unit, perp, smooth, curve, feather, limb, smoothstep } from "./geometry.mjs";

// --- landmarks --------------------------------------------------------------

const BILL_TIP = [78, 183];

// the near wing, from the shoulder (u = 0) to the tip (u = 1): its leading
// edge (v = 0) and its trailing edge (v = 1)
const NEAR_LE = [[236, 356], [266, 342], [302, 330], [367, 313], [430, 297], [493, 281], [545, 264], [600, 234], [650, 200], [692, 168], [722, 135]];
const NEAR_TE = [[272, 414], [335, 424], [400, 415], [470, 398], [535, 374], [592, 344], [640, 308], [680, 268], [708, 222], [722, 135]];

// the far wing, from its root behind the neck to the tip
const FAR_LE = [[250, 336], [277, 292], [298, 262], [320, 232], [337, 200], [347, 160], [352, 115], [353, 68]];
const FAR_TE = [[352, 340], [376, 312], [393, 274], [403, 232], [405, 190], [399, 142], [381, 98], [353, 68]];

// the teal on each wing: one wash under all its flight feathers, darkest low
// on the wing near the body and fading to white towards the tips, so the
// gold lines run over it instead of each feather starting its own shade.
// An ellipse: centre, half-length along the wing, half-width across, angle.
export const WASHES = {
  nearWash: { c: [330, 400], along: 470, across: 120, angle: -34 },
  farWash: { c: [355, 318], along: 200, across: 70, angle: -96 },
};

// --- the wings --------------------------------------------------------------

/** A wing as a patch: u runs from the root to the tip, v from the leading edge (0) to the trailing edge (1). */
function patch(le, te) {
  const L = curve(le), T = curve(te);
  // before the root (u < 0) each edge carries straight on, so feathers can
  // reach in over the body
  const ext = (C, u) => (u >= 0 ? C(u) : add(C(0), mul(sub(C(0), C(0.03)), -u / 0.03)));
  return (u, v) => lerp(ext(L, u), ext(T, u), v);
}

const val = (x, u) => (typeof x === "function" ? x(u) : x);

/**
 * One tier of feathers: `n` feathers whose tips sit at `v` from u0 to u1,
 * each running back along the wing to a root at `rootV`, `sweep` further
 * in. With `outerOnTop` each feather lies over the next one in, so its long
 * lower edge shows across that one and the inner one's tip shows below it;
 * otherwise each lies over the next one out. `fill` is "white" or a wash.
 */
function tier(P, { n, u0, u1, v, rootV, sweep, w, fill, outerOnTop = false, ...shape }) {
  const out = [];
  for (let k = 0; k < n; k++) {
    const i = outerOnTop ? k : n - 1 - k;
    const u = u0 + ((u1 - u0) * i) / Math.max(1, n - 1);
    const tip = P(u, val(v, u));
    const root = P(Math.max(-0.03, u - val(sweep, u)), val(rootV, u));
    const d = feather(root, tip, { w: val(w, u), ...shape });
    out.push({ d, fill: fill === "white" ? "white" : { grad: fill, shared: true }, line: true });
  }
  return out;
}

/**
 * The leading edge: a strip of white along it from u0 to u1 (so the coverts'
 * roots tuck under it) and the thin line along the edge itself.
 */
function edge(P, { u0 = 0, u1, depth, line = u1 + 0.04, lineFrom = u0, shoulder = null }) {
  const top = [], bottom = [];
  const N = 16;
  for (let i = 0; i <= N; i++) {
    const u = u0 + ((u1 - u0) * i) / N;
    top.push(P(u, -0.005));
    bottom.push(P(u, depth * (0.55 + 0.45 * Math.sin((Math.PI * i) / N))));
  }
  const parts = [{ d: smooth([...top, ...bottom.reverse()]), fill: "white", line: false }];
  if (shoulder) {
    // where the wing meets the body: white over the feathers' roots, so
    // their lines start out of it as the picture's do
    const [ua, ub, vb] = shoulder;
    parts.push({ d: smooth([P(ua, -0.01), P((ua + ub) / 2, -0.01), P(ub, -0.005), P(ub - 0.01, vb * 0.5), P((ua + ub) / 2, vb), P(ua, vb * 0.9)]), fill: "white", line: false });
  }
  const lineAt = [];
  for (let i = 0; i <= N; i++) lineAt.push(P(lineFrom + ((line - lineFrom) * i) / N, 0));
  parts.push({ d: smooth(lineAt, false), fill: "none", line: true });
  return parts;
}

function nearWing({ small = false } = {}) {
  const P = patch(NEAR_LE, NEAR_TE);
  const parts = [];
  // flight feathers: the secondaries lie along the trailing edge, their teal
  // bases showing under the coverts; the primaries fan out to the tip, the
  // outermost running along the leading edge
  parts.push(...tier(P, {
    n: small ? 8 : 15, u0: 0.03, u1: 1, v: 1, outerOnTop: true,
    rootV: (u) => 0.32 - 0.2 * smoothstep((u - 0.5) / 0.5),
    sweep: (u) => 0.26 + 0.08 * smoothstep((u - 0.45) / 0.55),
    w: (u) => (small ? 34 : 25) - 8 * smoothstep((u - 0.6) / 0.4),
    fill: "nearWash", round: 1, tipLen: 2.4, hook: 0.05, bend: -4,
  }));
  // coverts: three tiers of broad white feathers lying along the wing, staggered
  const coverts = [
    { n: 5, u0: 0.04, u1: 0.6, v: (u) => 0.62 - 0.1 * smoothstep(u / 0.6), rootV: 0.45, sweep: 0.26, w: 27 },
    { n: 5, u0: 0.03, u1: 0.55, v: (u) => 0.42 - 0.05 * smoothstep(u / 0.6), rootV: 0.24, sweep: 0.25, w: 26 },
    { n: 5, u0: 0.05, u1: 0.58, v: 0.21, rootV: 0.04, sweep: 0.23, w: 24 },
    { n: 3, u0: 0.6, u1: 0.72, v: 0.26, rootV: 0.02, sweep: 0.14, w: 20 },
  ];
  for (const c of small ? coverts.slice(0, 1) : coverts) {
    parts.push(...tier(P, { ...c, fill: "white", round: 0.6, tipLen: 1.05, hook: 0.12, bend: -2 }));
  }
  parts.push(...edge(P, { u1: 0.66, depth: 0.07, line: 0.72, lineFrom: -0.02, shoulder: [-0.035, 0.03, 0.8] }));
  return parts;
}

function farWing({ small = false } = {}) {
  const P = patch(FAR_LE, FAR_TE);
  const parts = [];
  parts.push(...tier(P, {
    n: small ? 5 : 11, u0: 0.03, u1: 1, v: 1, outerOnTop: true,
    rootV: (u) => 0.32 - 0.2 * smoothstep((u - 0.45) / 0.55),
    sweep: (u) => 0.28 + 0.08 * smoothstep((u - 0.4) / 0.6),

    w: (u) => (small ? 26 : 18) - 6 * smoothstep((u - 0.6) / 0.4),
    fill: "farWash", round: 1, tipLen: 2.4, hook: -0.05, bend: 3,
  }));
  const coverts = [
    { n: 3, u0: 0.12, u1: 0.56, v: 0.55, rootV: 0.4, sweep: 0.27, w: 20 },
    { n: 3, u0: 0.05, u1: 0.5, v: 0.36, rootV: 0.2, sweep: 0.26, w: 19 },
    { n: 3, u0: 0.1, u1: 0.55, v: 0.18, rootV: 0.03, sweep: 0.25, w: 17 },
    { n: 2, u0: 0.6, u1: 0.7, v: 0.24, rootV: 0.02, sweep: 0.14, w: 15 },
  ];
  for (const c of small ? [] : coverts) {
    parts.push(...tier(P, { ...c, fill: "white", round: 0.6, tipLen: 1.05, hook: -0.12, bend: 2 }));
  }
  parts.push(...edge(P, { u1: 0.64, depth: 0.08, line: 0.7 }));
  return parts;
}

// --- body, neck and head ----------------------------------------------------

const BODY = [
  [153, 201], [165, 197], [178, 198], [190, 203], [199, 209], [206, 216], [211, 223], [215, 231], [218, 245], [218, 260],
  [216, 275], [214, 290], [214, 304], [220, 317], [236, 327], [262, 334], [300, 346], [370, 370], [420, 400], [436, 436],
  [428, 468], [410, 486], [390, 492], [366, 489], [335, 481], [310, 472], [290, 461], [270, 447], [250, 430], [230, 410],
  [214, 394], [201, 380], [192, 365], [185, 350], [181, 335], [180, 320], [182, 305], [183, 290], [183, 275], [181, 261],
  [173, 247], [162, 236], [155, 228], [150, 219],
];

// the teal of the face and the front of the neck: wide round the bill and
// the eye, a narrow band down the throat, widening again low on the neck
const THROAT = [
  [150, 198], [160, 195], [168, 198], [172, 206], [175, 215], [178, 224], [183, 231], [190, 237], [196, 246], [198, 258],
  [198, 275], [196, 292], [194, 305], [195, 318], [200, 331], [208, 343], [219, 354], [224, 368], [221, 382], [213, 393],
  [201, 383], [191, 367], [184, 351], [179, 336], [178, 320], [180, 305], [181, 290], [181, 275], [179, 262], [171, 248],
  [160, 237], [153, 229], [148, 220], [147, 210],
];

/** An ellipse as a smooth outline: centre, half-length, half-width, angle in degrees. */
function ellipse([cx, cy], a, b, deg, n = 10) {
  const t = (deg * Math.PI) / 180, c = Math.cos(t), s = Math.sin(t);
  const pts = [];
  for (let i = 0; i < n; i++) {
    const f = (2 * Math.PI * i) / n;
    const x = a * Math.cos(f), y = b * Math.sin(f);
    pts.push([cx + x * c - y * s, cy + x * s + y * c]);
  }
  return smooth(pts);
}

function head({ small = false } = {}) {
  if (small) {
    // for 64 px and under: a larger crown, a thicker bill and the eye as a dot
    return [
      { d: ellipse([192, 217], 27, 13.5, 33), fill: "red", line: false },
      { d: smooth([[...BILL_TIP, 0], [100, 183], [126, 189], [146, 195], [156, 199], [160, 210], [153, 223], [130, 212], [105, 198], [88, 190]]), fill: "bill2", line: false },
      { d: circle([180, 223], 4.6), fill: "pupil", line: false },
    ];
  }
  const bill = smooth([[...BILL_TIP, 0], [102, 186], [126, 192], [144, 197], [152, 200], [155, 209], [150, 218], [135, 210], [113, 199], [94, 190]]);
  const billTop = smooth([[...BILL_TIP, 0], [102, 186], [126, 192], [144, 197], [152, 200], [154, 207], [136, 204], [111, 195], [92, 188]]);
  return [
    { d: ellipse([191, 218], 23, 10.5, 33), fill: "red", line: true, lw: 0.6 },
    { d: bill, fill: "bill2", line: true },
    { d: billTop, fill: "bill", line: false },
    { d: circle([182, 223], 5.4), fill: "white", line: true, lw: 0.7 },
    { d: circle([182.4, 223.2], 3), fill: "pupil", line: false },
    { d: circle([181.4, 222.1], 1), fill: "white", line: false },
  ];
}

function circle([cx, cy], r) {
  const k = 0.5523 * r;
  const f = (v) => Math.round(v * 100) / 100;
  return `M${f(cx - r)} ${f(cy)}C${f(cx - r)} ${f(cy - k)} ${f(cx - k)} ${f(cy - r)} ${f(cx)} ${f(cy - r)}C${f(cx + k)} ${f(cy - r)} ${f(cx + r)} ${f(cy - k)} ${f(cx + r)} ${f(cy)}C${f(cx + r)} ${f(cy + k)} ${f(cx + k)} ${f(cy + r)} ${f(cx)} ${f(cy + r)}C${f(cx - k)} ${f(cy + r)} ${f(cx - r)} ${f(cy + k)} ${f(cx - r)} ${f(cy)}Z`;
}

// --- legs and the feathers over them ----------------------------------------

function legs({ small = false } = {}) {
  if (small) {
    // one leg's width for both, as they read at 64 px and under
    return [limb([[425, 470], [470, 515], [560, 600], [660, 690]], [18, 14, 10, 0])].map((d) => ({ d, fill: "legs", line: false }));
  }
  const a = limb([[418, 476], [446, 517], [520, 583], [590, 648]], [10.5, 8.6, 6.4, 5.6]);
  const b = limb([[446, 470], [474, 508], [540, 575], [600, 634]], [10.5, 8.6, 6.4, 5.6]);
  const toes = [
    limb([[588, 646], [630, 677], [672, 703]], [6, 4.4, 0]),
    limb([[588, 646], [626, 683], [660, 700]], [5.4, 4, 0]),
    limb([[598, 632], [625, 653], [648, 671]], [5.4, 4, 0]),
    limb([[598, 632], [610, 636], [619, 637]], [4.6, 3.4, 0]),
  ];
  return [b, ...toes.slice(2), a, ...toes.slice(0, 2)].map((d) => ({ d, fill: "legs", line: true, lw: 0.55 }));
}

// the feathers of the thighs, pointing down to the legs: white wisps at the
// back, teal ones in front [root, tip, width, fill]
const FLANK = [
  [[296, 432], [384, 494], 13, "white"],
  [[318, 440], [408, 499], 14, "white"],
  [[346, 398], [452, 428], 24, "fadeDown"],
  [[350, 404], [466, 446], 24, "fadeDown"],
  [[352, 410], [472, 466], 24, "fadeDown"],
  [[350, 416], [462, 484], 23, "fadeDown"],
  [[344, 420], [446, 494], 21, "fadeDown"],
  [[336, 424], [426, 498], 18, "fadeDown"],
];

function flank({ small = false } = {}) {
  return (small ? FLANK.filter((f) => f[3] !== "white") : FLANK).map(([root, tip, w, fill]) => ({
    d: feather(root, tip, { w, round: 1.5, tipLen: 2.6, hook: 0.2, bend: 4, rootW: fill === "white" ? 0.3 : 0.9 }),
    fill: fill === "white" ? "white" : { grad: fill, from: root, to: tip },
    line: true,
  }));
}

// --- the whole bird ---------------------------------------------------------

export function crane({ small = false } = {}) {
  return [
    ...farWing({ small }).map((p) => ({ ...p, part: "far" })),
    ...legs({ small }).map((p) => ({ ...p, part: "legs" })),
    { part: "body", d: smooth(BODY), fill: { grad: "belly", from: [300, 400], to: [318, 486] }, line: true },
    { part: "throat", d: smooth(THROAT), fill: { grad: "throat", from: [176, 215], to: [222, 404] }, line: false },
    { part: "body", d: smooth(BODY), fill: "none", line: true },
    ...head({ small }).map((p) => ({ ...p, part: "head" })),
    ...flank({ small }).map((p) => ({ ...p, part: "flank" })),
    ...nearWing({ small }).map((p) => ({ ...p, part: "near" })),
  ];
}
