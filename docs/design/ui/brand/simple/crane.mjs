// The simple crane (design step, 2026-12-02): the flying crane of the
// reference picture, its pose and colours, drawn as a few large shapes for
// an app icon. It follows the points measured for the flying crane (the
// bill, head, neck and body outline, the line of each wing, the legs),
// looked at beside the picture and never laid over it, carried here; the big
// feathers are placed by hand along those lines, and every outline is
// written as smooth curves through a few points. Nothing is traced or
// vectorised. Units: an 800 × 800 frame, the bird flying up to the
// left. One drawing serves every size.
//
// crane() returns the parts back to front. Each part has its outline `d`,
// a `fill` (a colour's name in colours.mjs), `part` (which piece of the bird
// it is) and, for the white of each wing, `edge`. Each wing is four big
// feathers along its back, long fingers at its tip (four on the near wing,
// three on the far one) and the white over their roots. The two levels
// (render.mjs, colours.mjs) colour the same shapes:
//   simpler:  one soft teal fade per wing and a gold edge round the white of
//             each wing;
//   simplest: solid fills only.

import { add, sub, mul, unit, perp, smooth, curve, feather, limb } from "./geometry.mjs";

const BILL_TIP = [78, 183];

/**
 * Points along the curve through `pts` that bulge out to its right (seen
 * from its start) in n round lobes, `depth` deep, each fullest `skew` of
 * the way along it (0.5 in the middle; less leans it towards the start).
 */
function lobes(pts, n, depth, { skew = 0.5 } = {}) {
  const C = curve(pts);
  const out = [];
  for (let i = 0; i < n; i++) {
    const s0 = i / n, s1 = (i + 1) / n;
    // the notch between two lobes is a corner; each lobe is a round bulge
    if (i > 0) out.push([...C(s0), 0]);
    for (const [t, k] of [[skew * 0.35, 0.75], [skew, 1], [skew + (1 - skew) * 0.55, 0.72]]) {
      const s = s0 + (s1 - s0) * t;
      const nrm = perp(unit(sub(C(s + 0.005), C(s - 0.005))));
      out.push(add(C(s), mul(nrm, -depth * k)));
    }
  }
  return out;
}

/**
 * A wing: big feathers along its back [root, tip] (inner first, each outer
 * one over the next one in), long fingers at its tip [root, tip], and the
 * white of the leading edge and coverts over their roots: along `top`, then
 * back to the shoulder through `lower` in `scallops` round scallops.
 */
function wing({ backs, backW, fingers, fingerW, top, lower, scallops, wash, side, bend }) {
  const parts = [];
  for (const [root, tip] of backs) {
    parts.push({ d: feather(root, tip, { w: backW, round: 0.85, tipLen: 1.2, rootW: 1, bend }), fill: wash, part: side + "-feathers" });
  }
  for (const [root, tip] of fingers) {
    parts.push({ d: feather(root, tip, { w: fingerW, round: 0.75, tipLen: 1.25, rootW: 1, bend }), fill: wash, part: side + "-feathers" });
  }
  const edge = lobes(lower, scallops, 17, { skew: 0.36 });
  parts.push({ d: smooth([...top.slice(0, -1), [...top.at(-1), 0], ...edge]), fill: "white", part: side + "-white", edge: true });
  return parts;
}

function nearWing() {
  return wing({
    backs: [
      [[262, 366], [344, 430]],
      [[338, 346], [446, 424]],
      [[420, 326], [548, 390]],
      [[506, 298], [640, 334]],
    ],
    backW: 62,
    fingers: [
      [[580, 306], [740, 274]],
      [[588, 290], [752, 224]],
      [[588, 272], [742, 168]],
      [[578, 256], [712, 118]],
    ],
    fingerW: 38,
    top: [[230, 380], [236, 358], [262, 342], [302, 330], [367, 313], [430, 297], [493, 281], [540, 264], [574, 244], [600, 222]],
    lower: [[604, 228], [606, 262], [586, 292], [512, 322], [422, 344], [332, 358], [252, 368]],
    scallops: 4, wash: "nearWash", side: "near", bend: -3,
  });
}

function farWing() {
  return wing({
    backs: [
      [[268, 334], [360, 338]],
      [[288, 294], [390, 290]],
      [[310, 256], [406, 238]],
      [[332, 226], [414, 190]],
    ],
    backW: 46,
    fingers: [
      [[362, 220], [414, 120]],
      [[350, 210], [384, 82]],
      [[336, 206], [344, 58]],
    ],
    fingerW: 32,
    top: [[300, 350], [250, 340], [264, 314], [279, 290], [298, 262], [314, 236], [326, 210], [334, 188]],
    lower: [[340, 190], [358, 220], [364, 258], [352, 302], [334, 344]],
    scallops: 3, wash: "farWash", side: "far", bend: 3,
  });
}

// --- body, neck and head ----------------------------------------------------

// the white of the bird: head, neck and body in one outline
const BODY = [
  [153, 201], [165, 196], [178, 197], [191, 203], [201, 211], [209, 222], [214, 236], [218, 252], [219, 268],
  [218, 285], [218, 302], [224, 316], [240, 328], [266, 336], [304, 348], [370, 372], [420, 402], [436, 438],
  [428, 468], [410, 486], [388, 492], [362, 488], [332, 480], [306, 470], [284, 458], [262, 442], [240, 422],
  [220, 402], [204, 384], [192, 366], [184, 348], [179, 330], [178, 312], [179, 294], [179, 276], [177, 260],
  [170, 246], [160, 235], [152, 225], [148, 213],
];

// the teal of the face and the front of the neck
const THROAT = [
  [148, 200], [160, 195], [169, 199], [175, 210], [181, 222], [190, 234], [198, 248], [202, 264],
  [202, 282], [201, 300], [203, 316], [210, 332], [222, 348], [230, 366], [226, 384], [216, 396],
  [202, 384], [190, 366], [182, 348], [177, 330], [176, 312], [177, 294], [177, 276], [175, 261],
  [168, 247], [158, 236], [150, 226], [146, 213],
];

function circle([cx, cy], r) {
  const k = 0.5523 * r;
  const f = (v) => Math.round(v * 100) / 100;
  return `M${f(cx - r)} ${f(cy)}C${f(cx - r)} ${f(cy - k)} ${f(cx - k)} ${f(cy - r)} ${f(cx)} ${f(cy - r)}C${f(cx + k)} ${f(cy - r)} ${f(cx + r)} ${f(cy - k)} ${f(cx + r)} ${f(cy)}C${f(cx + r)} ${f(cy + k)} ${f(cx + k)} ${f(cy + r)} ${f(cx)} ${f(cy + r)}C${f(cx - k)} ${f(cy + r)} ${f(cx - r)} ${f(cy + k)} ${f(cx - r)} ${f(cy)}Z`;
}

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

function head() {
  return [
    { d: ellipse([193, 215], 28, 14.5, 33), fill: "red" },
    { d: smooth([[...BILL_TIP, 0], [104, 184], [130, 190], [150, 196], [160, 202], [160, 213], [150, 222], [128, 211], [104, 198], [88, 190]]), fill: "bill" },
    { d: circle([180, 222], 6.5), fill: "eyeRing" },
    { d: circle([180.5, 222.5], 3.8), fill: "pupil" },
  ];
}

// --- legs and the feathers over them ----------------------------------------

function legs() {
  const a = limb([[418, 474], [450, 520], [522, 586], [596, 652], [668, 704]], [15, 13, 11, 9, 0]);
  const b = limb([[448, 466], [478, 506], [544, 572], [606, 630], [656, 668]], [15, 13, 11, 9, 0]);
  return [b, a].map((d) => ({ d, fill: "legs", part: "legs" }));
}

// the feathers of the thighs, as one shape pointing down to the legs in three tips
function thighs() {
  return [{
    d: smooth([
      [356, 424], [376, 408], [410, 410], [446, 422, 0.8], [466, 440, 0], [448, 450], [464, 470, 0], [438, 468],
      [440, 488, 0], [414, 476], [388, 464], [364, 446],
    ]),
    fill: "thigh", part: "thighs",
  }];
}

// --- the whole bird ---------------------------------------------------------

export function crane() {
  return [
    ...farWing(),
    ...legs(),
    { d: smooth(BODY), fill: "white", part: "body" },
    { d: smooth(THROAT), fill: "neck", part: "neck" },
    ...head().map((p) => ({ ...p, part: "head" })),
    ...thighs(),
    ...nearWing(),
  ];
}
