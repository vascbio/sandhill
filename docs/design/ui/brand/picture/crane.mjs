// The crane drawn from the reference picture chosen on 2026-12-02 (design
// step). Its pose was read by eye from that picture: about twenty landmarks
// (bill tip, crown, eye, the S of the neck, breast, the roots and tips of each
// wing's feathers and of the drooping plumes, the knee, ankle and toes of each
// leg). Every outline below is drawn here from those points; nothing is
// traced, vectorised or cut out of the picture.
//
// Units: a 600 x 1000 drawing frame, the bird facing left.

import { blade, limb, smooth, add, sub, mul, lerp, unit, perp } from "./geometry.mjs";


// ---- the skeleton: where each part sits (shared by every version)
const HEAD = [[146, 320], [154, 306], [173, 299], [194, 304], [206, 318], [209, 334], [192, 343], [167, 341], [150, 333]];
const BILL = { top: [152, 309], tip: [52, 368], bottom: [155, 336] };
const CROWN = [[143, 317, 0], [147, 302], [161, 292], [181, 290], [196, 296], [203, 308, 0], [186, 307], [164, 309]];
// a sandhill's red runs from the bill over the forehead to the crown
const FOREHEAD = [[148, 330, 0], [145, 310], [155, 297], [175, 291], [194, 296], [202, 309, 0], [186, 312], [170, 320], [160, 330]];
const CHEEK = [[158, 336], [176, 328], [198, 327], [210, 336], [196, 346], [170, 345]];
const EYE = [164, 316];
const NECK = { pts: [[182, 322], [194, 339], [202, 360], [202, 384], [191, 407], [174, 426], [156, 444], [138, 462], [124, 482], [117, 500]],
  w: [44, 42, 37, 33, 34, 39, 42, 34, 18, 0] };
const BODY = [[152, 448], [126, 468], [112, 500], [114, 538], [130, 573], [157, 602], [194, 625], [238, 639], [286, 641], [334, 628],
  [374, 604], [402, 576], [410, 545], [398, 512], [368, 486], [330, 464], [285, 448], [240, 440], [196, 441]];
const SHADE = { pts: [[121, 486], [115, 512], [118, 542], [131, 572], [156, 598], [192, 619], [236, 632], [274, 635]],
  w: [0, 9, 12, 13, 13, 12, 9, 0] };

// Wings: each is a fan of long grey primaries from the arm, shorter pale
// secondaries over them and short white coverts over those, as the
// picture's wings go from white at the body to grey streaks at the tips.
// A smooth leading edge covers the arm.
const WING_R = {
  roots: [[354, 250], [364, 266], [372, 284], [376, 306], [375, 330], [370, 356], [362, 382], [351, 410], [337, 440], [320, 470]],
  tips: [[440, 94], [484, 112], [517, 148], [536, 195], [538, 246], [526, 297], [505, 346], [476, 393], [442, 436], [404, 474]],
  edge: [[262, 452], [267, 410], [283, 360], [305, 312], [329, 276], [348, 250], [362, 236], [374, 241], [380, 262], [377, 300], [367, 342], [352, 384], [334, 424], [312, 462], [288, 484]],
};
const WING_L = {
  roots: [[212, 348], [224, 332], [238, 316], [251, 302], [264, 290], [277, 280], [290, 272]],
  tips: [[116, 128], [137, 103], [168, 90], [203, 95], [233, 112], [258, 137], [279, 170]],
  bend: 13, second: 0.5,
  edge: [[206, 428], [199, 384], [204, 342], [220, 308], [246, 283], [273, 268], [297, 266], [306, 296], [298, 338], [282, 380], [260, 420], [233, 448]],
};

// the drooping plumes over the tail: roots along the tail, tips fanned below
const P_TIPS = [[226, 646], [254, 672], [281, 704], [307, 742], [337, 720], [367, 750], [398, 738], [425, 742], [451, 720], [473, 690], [490, 654]];
const P_BASE = [[234, 606], [246, 584], [276, 566], [318, 555], [362, 555], [398, 565], [420, 583], [426, 606], [398, 616], [340, 614], [284, 617], [248, 615]];
// legs: the standing one straight down, the other raised with its foot curled
const LEG_STAND = { pts: [[277, 630], [273, 688], [271, 714], [269, 800], [267, 878]], w: [17, 15, 19, 14, 14] };
const TOES_STAND = [
  { pts: [[267, 880], [240, 891], [206, 902]], w: [15, 12, 9] },
  { pts: [[266, 884], [250, 900], [233, 916]], w: [14, 11, 8] },
  { pts: [[268, 884], [291, 895], [313, 905]], w: [13, 10, 7] },
];
const LEG_RAISED = { pts: [[305, 630], [302, 684], [252, 721], [209, 751]], w: [17, 19, 14, 13] };
const TOES_RAISED = [
  { pts: [[209, 751], [195, 763], [190, 781], [197, 796]], w: [13, 11, 9, 7] },
  { pts: [[212, 755], [219, 772], [216, 790]], w: [12, 9, 7] },
];

/** One wing: { halo, primary, shaft, secondary, covert } path lists. */
function wing(W, { small, brush, seed, side }) {
  const out = { primary: [], secondary: [], covert: [], shaft: [], halo: [] };
  const n = W.tips.length;
  const sgn = side === "R" ? 1 : -1;
  const idx = small ? (side === "R" ? [0, 2, 4, 6, 9] : [0, 3, 6]) : W.tips.map((_, i) => i);
  const fw = small ? 52 : 30;
  const feather = { rootW: 0.7, peak: 0.25, fall: 2.1 };
  idx.forEach((i) => {
    const root = W.roots[i], tip = W.tips[i];
    const bend = sgn * ((W.bend ?? 8) + 4 * Math.sin(i * 1.3));
    const opts = { ...feather, w: fw * (0.94 + 0.08 * Math.sin(i * 2.1)), bend, jitter: brush ? 0.12 : 0, seed: seed + i };
    const d = unit(sub(tip, root));
    if (brush && !small) out.halo.push(blade(sub(root, mul(d, 4)), add(tip, mul(d, 8)), { ...opts, w: opts.w * 1.32, jitter: 0.1 }));
    out.primary.push(blade(root, tip, opts));
    if (brush && !small) out.shaft.push(blade(add(root, mul(perp(d), -sgn * 5)), lerp(root, tip, 0.84), { w: opts.w * 0.2, bend: bend * 0.8, rootW: 1, peak: 0.1, fall: 1.2 }));
  });
  if (!small) {
    // secondaries between the primaries, shorter and paler
    for (let i = 0; i < n - 1; i++) {
      const root = lerp(W.roots[i], W.roots[i + 1], 0.5);
      const tip = lerp(root, lerp(W.tips[i], W.tips[i + 1], 0.5), W.second ?? 0.62);
      out.secondary.push(blade(root, tip, { ...feather, w: 32, bend: sgn * 6, jitter: brush ? 0.1 : 0, seed: seed + 20 + i }));
    }
  }
  // white coverts over the roots, short, with pointed tips
  const cov = small ? [1, Math.floor(n / 2), n - 2] : W.tips.map((_, i) => i);
  cov.forEach((i) => {
    const root = W.roots[i];
    const tip = lerp(root, W.tips[i], small ? 0.46 : 0.36);
    out.covert.push(blade(lerp(root, W.tips[i], -0.08), tip, { ...feather, w: small ? 66 : 40, bend: sgn * 4, rootW: 0.9, peak: 0.35, jitter: brush ? 0.08 : 0, seed: seed + 40 + i }));
  });
  // the smooth leading edge over the arm
  out.covert.push(smooth(W.edge));
  return out;
}

const scaleW = (o, k) => o.w.map((v) => v * k);
const grow = (pts, about, k) => pts.map(([x, y, t]) => {
  const p = add(about, mul(sub([x, y], about), k));
  return t === undefined ? p : [...p, t];
});

/**
 * The crane's parts as { part: [paths] }; ORDER gives the drawing order.
 * style: "flat" (smooth, even outlines, one tone per part) or "brush" (each
 * feather starts blunt and lifts to a point with uneven widths; a paler
 * rim under the dark plumes and feathers stands in for soft ink edges; a
 * darker shaft stroke on each long feather).
 * size: "large" (128 px and up), "whole" (the whole bird for 64 px and
 * under: fewer, broader feathers, thicker neck and legs) or "bust" (the
 * raised wings, neck and head only, for 64 px and under).
 */
export function crane({ style = "flat", size = "large" } = {}) {
  const brush = style === "brush";
  const small = size !== "large";
  const P = {};
  const put = (part, d) => (P[part] ||= []).push(d);
  const putAll = (part, list) => list.forEach((d) => put(part, d));

  // ---- left (far) wing, then the right (near) wing over it
  const L = wing(WING_L, { small, brush, seed: 40, side: "L" });
  putAll("haloL", L.halo); putAll("wingL", L.primary); putAll("shaftL", L.shaft); putAll("wingL2", L.secondary);
  putAll("covertL", L.covert);
  const R = wing(WING_R, { small, brush, seed: 10, side: "R" });
  putAll("haloR", R.halo); putAll("wingR", R.primary); putAll("shaftR", R.shaft); putAll("wingR2", R.secondary);
  putAll("covertR", R.covert);

  if (size !== "bust") {
    // ---- legs (behind the plumes)
    const k = small ? 1.8 : 1;
    put("legs", limb(LEG_STAND.pts, scaleW(LEG_STAND, k)));
    for (const t of small ? [TOES_STAND[0], TOES_STAND[2]] : TOES_STAND) put("legs", limb(t.pts, scaleW(t, k)));
    put("legs", limb(LEG_RAISED.pts, scaleW(LEG_RAISED, k)));
    for (const t of small ? [TOES_RAISED[0]] : TOES_RAISED) put("legs", limb(t.pts, scaleW(t, k)));
  }

  // ---- body
  if (size === "bust") {
    // only the breast, so the crop reads as a crane's raised wings, not a swan's floating body
    put("body", smooth([[152, 448], [126, 468], [112, 498], [117, 528], [140, 547], [176, 552], [216, 540], [252, 516], [282, 488], [292, 462], [270, 446], [236, 440], [196, 441]]));
  } else {
    put("body", smooth(BODY));
    if (!small) put("shade", limb(SHADE.pts, SHADE.w));
  }

  // ---- plumes
  if (size !== "bust") {
    const n = P_TIPS.length;
    const idx = small ? [0, 3, 5, 8, 10] : P_TIPS.map((_, i) => i);
    const pw = small ? 52 : 31;
    put("plumes", smooth(P_BASE));
    idx.forEach((i) => {
      const tip = P_TIPS[i];
      const root = add(lerp([252, 592], [406, 596], i / (n - 1)), [0, -6 * Math.sin((Math.PI * i) / (n - 1))]);
      const opts = { w: pw * (0.9 + 0.12 * Math.cos(i * 2.3)), bend: (i % 2 ? 6 : -4) + (i - 5) * 1.1, rootW: 0.95, peak: 0.22, fall: 1.3, jitter: brush ? 0.18 : 0, seed: 70 + i };
      if (brush && !small) put("haloP", blade(add(root, [0, -4]), add(tip, mul(unit(sub(tip, root)), 9)), { ...opts, w: opts.w * 1.32, jitter: 0.1 }));
      put(brush && !small && i % 2 ? "plumes2" : "plumes", blade(root, tip, opts));
    });
  }

  // ---- neck and head
  const nk = small ? 1.4 : 1;
  if (brush && !small) put("haloN", limb(NECK.pts.slice(0, -1), NECK.w.slice(0, -1).map((v) => v + 10)));
  put("neck", limb(NECK.pts, NECK.w.map((v) => v * nk)));
  if (brush && !small) {
    // a paler stroke down the back of the neck, as the brush leaves it
    put("neckLight", blade([206, 352], [178, 425], { w: 9, bend: 7, rootW: 0.6, peak: 0.4, fall: 1.4 }));
  }
  put("head", smooth(HEAD));
  put("cheek", smooth(CHEEK));
  put("bill", smooth([[...BILL.top, 0], lerp(BILL.top, BILL.tip, 0.5), [...BILL.tip, 0], add(lerp(BILL.bottom, BILL.tip, 0.5), [0, 3]), [...BILL.bottom, 0]]));
  const ck = small ? 1.3 : 1;
  put("crown", smooth(grow(CROWN, [180, 312], ck)));
  put("forehead", smooth(grow(FOREHEAD, [175, 315], ck)));
  if (!small) {
    const disc = (c, r) => smooth([add(c, [-r, 0]), add(c, [0, -r]), add(c, [r, 0]), add(c, [0, r])]);
    put("eye", disc(EYE, 5));
    put("pupil", disc(EYE, 2.5));
  }
  return P;
}

/** Draw order, back to front. */
export const ORDER = [
  "haloL", "wingL", "shaftL", "wingL2", "covertL",
  "haloR", "wingR", "shaftR", "wingR2", "covertR",
  "legs", "body", "shade", "haloP", "plumes", "plumes2",
  "haloN", "neck", "neckLight", "head", "cheek", "bill", "forehead", "crown", "eye", "pupil",
];
