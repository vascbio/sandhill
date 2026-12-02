// Drawing helpers for the crane redraw (design step, 2026-12-02).
// Every shape is a plain closed path; no masks, clips or strokes, so the
// chosen drawing can go into Icon Composer's layers as it is.

export const r1 = (v) => Math.round(v * 10) / 10;
const fmt = ([x, y]) => `${r1(x)} ${r1(y)}`;

export const add = (a, b) => [a[0] + b[0], a[1] + b[1]];
export const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
export const mul = (a, k) => [a[0] * k, a[1] * k];
export const len = (a) => Math.hypot(a[0], a[1]);
export const unit = (a) => mul(a, 1 / (len(a) || 1));
export const perp = (a) => [-a[1], a[0]];
export const lerp = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
export const deg = (d) => (d * Math.PI) / 180;
export const dir = (angle) => [Math.cos(deg(angle)), Math.sin(deg(angle))];

/** A transform: rotate by `angle` degrees, scale by `k`, then move to `at`. */
export function frame(at, angle = 0, k = 1, flipY = false) {
  const c = Math.cos(deg(angle));
  const s = Math.sin(deg(angle));
  return ([x, y]) => {
    const yy = flipY ? -y : y;
    return [at[0] + k * (x * c - yy * s), at[1] + k * (x * s + yy * c)];
  };
}

/** A path from commands [['M', p], ['C', p1, p2, p], ['L', p], ['Z']], points mapped by `tf`. */
export function path(cmds, tf = (p) => p) {
  return cmds
    .map(([op, ...pts]) => op + pts.map((p) => fmt(tf(p))).join(" "))
    .join("");
}

/**
 * A smooth closed outline through `points` (Catmull-Rom as cubic Béziers).
 * A point written [x, y, 0] is a corner: the curve meets it without a tangent.
 * A point written [x, y, t] with t in (0, 1] loosens or tightens its handles.
 */
export function smooth(points, tf = (p) => p, closed = true) {
  const n = points.length;
  const at = (i) => points[closed ? (i + n) % n : Math.max(0, Math.min(n - 1, i))];
  const tension = (p) => (p.length > 2 ? p[2] : 1);
  const cmds = [["M", at(0)]];
  const last = closed ? n : n - 1;
  for (let i = 0; i < last; i++) {
    const p0 = at(i - 1), p1 = at(i), p2 = at(i + 1), p3 = at(i + 2);
    const t1 = tension(p1), t2 = tension(p2);
    const c1 = add(p1, mul(sub(p2, p0), t1 / 6));
    const c2 = sub(p2, mul(sub(p3, p1), t2 / 6));
    cmds.push(["C", c1, c2, [p2[0], p2[1]]]);
  }
  if (closed) cmds.push(["Z"]);
  return path(cmds, tf);
}

/**
 * A tapered stroke from a (width wa) to b (width wb) as a closed shape,
 * with a round end at each side whose width is over 0 (a point where it is 0).
 * `bend` curves it sideways by that many units at its middle.
 */
export function taper(a, b, wa, wb, bend = 0, tf = (p) => p) {
  const d = unit(sub(b, a));
  const n = perp(d);
  const mid = add(lerp(a, b, 0.5), mul(n, bend));
  const ha = wa / 2, hb = wb / 2;
  const a1 = add(a, mul(n, ha)), a2 = sub(a, mul(n, ha));
  const b1 = add(b, mul(n, hb)), b2 = sub(b, mul(n, hb));
  const m1 = add(mid, mul(n, (ha + hb) / 2)), m2 = sub(mid, mul(n, (ha + hb) / 2));
  // sides as quadratic-ish cubics through the bent middle
  const q = (p0, pm, p1) => {
    const c = sub(mul(pm, 2), mul(add(p0, p1), 0.5)); // control so the curve passes pm
    return [lerp(p0, c, 2 / 3), lerp(p1, c, 2 / 3)];
  };
  const [s1, s2] = q(a1, m1, b1);
  const [t1, t2] = q(b2, m2, a2);
  const k = 0.5523;
  const cmds = [["M", a1], ["C", s1, s2, b1]];
  if (hb > 0) {
    const tip = add(b, mul(d, hb));
    cmds.push(["C", add(b1, mul(d, hb * k)), add(tip, mul(n, hb * k)), tip]);
    cmds.push(["C", sub(tip, mul(n, hb * k)), add(b2, mul(d, hb * k)), b2]);
  }
  cmds.push(["C", t1, t2, a2]);
  if (ha > 0) {
    const tail = sub(a, mul(d, ha));
    cmds.push(["C", sub(a2, mul(d, ha * k)), sub(tail, mul(n, ha * k)), tail]);
    cmds.push(["C", add(tail, mul(n, ha * k)), sub(a1, mul(d, ha * k)), a1]);
  }
  cmds.push(["Z"]);
  return path(cmds, tf);
}

/** Every number in a list of path strings, as points, for a bounding box (control points included). */
export function bbox(paths) {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const d of paths) {
    const nums = d.match(/-?\d+(\.\d+)?/g).map(Number);
    for (let i = 0; i + 1 < nums.length; i += 2) {
      x0 = Math.min(x0, nums[i]); x1 = Math.max(x1, nums[i]);
      y0 = Math.min(y0, nums[i + 1]); y1 = Math.max(y1, nums[i + 1]);
    }
  }
  return [x0, y0, x1, y1];
}

/**
 * A crane's wing in its own frame: x along the span from the root (0) to the
 * longest finger (span), y across it, leading edge at +y. The arm is broad;
 * the outer primaries spread as `fingers` separate feathers.
 * at, angle, k: where the root is and which way the wing points (see frame).
 * spread: the fan of the fingers in degrees; fw: a finger's width.
 * Returns { arm, fingers: [paths], inner: the teal band along the secondaries }.
 */
export function wing({ at, angle, k = 1, span = 560, chord = 185, fingers = 5, fw = 40, spread = 46, lead = 4, lengths, bend = 6, flip = false, rootBack = 60, tipw = 0.5 }) {
  const tf = frame(at, angle, k, flip);
  const L = span, C = chord;
  const arm = smooth([
    [-rootBack, 0.48 * C], [0.15 * L, 0.52 * C], [0.4 * L, 0.5 * C], [0.58 * L, 0.4 * C],
    [0.72 * L, 0.24 * C], [0.76 * L, 0.04 * C], [0.72 * L, -0.2 * C], [0.62 * L, -0.38 * C],
    [0.44 * L, -0.48 * C], [0.2 * L, -0.52 * C], [-rootBack, -0.48 * C],
  ], tf);
  const n = fingers;
  const ls = lengths || Array.from({ length: n }, (_, i) => [0.25, 0.27, 0.26, 0.24, 0.21, 0.19][Math.round((i * 5) / Math.max(1, n - 1))]);
  const out = [];
  for (let i = 0; i < n; i++) {
    const t = n === 1 ? 0 : i / (n - 1);
    const base = lerp([0.7 * L, 0.22 * C], [0.6 * L, -0.34 * C], t);
    const a = lead - spread * t;
    const tip = add(base, mul(dir(a), ls[i] * L));
    out.push(taper(base, tip, fw, fw * tipw, bend, tf));
  }
  const inner = smooth([
    [0.04 * L, -0.24 * C], [0.22 * L, -0.34 * C], [0.44 * L, -0.38 * C], [0.56 * L, -0.34 * C, 0],
    [0.42 * L, -0.24 * C], [0.2 * L, -0.16 * C],
  ], tf);
  return { arm, fingers: out, inner };
}

/**
 * A limb through `pts` (a leg with its joint, a toe), each point with its
 * own width, as one smooth outline with round ends: no seams at the joints.
 */
export function limb(pts, widths, tf = (p) => p, tension = []) {
  const n = pts.length;
  const normals = pts.map((p, i) => {
    const a = pts[Math.max(0, i - 1)], b = pts[Math.min(n - 1, i + 1)];
    return perp(unit(sub(b, a)));
  });
  const left = pts.map((p, i) => add(p, mul(normals[i], widths[i] / 2)));
  const right = pts.map((p, i) => sub(p, mul(normals[i], widths[i] / 2)));
  const dEnd = unit(sub(pts[n - 1], pts[n - 2]));
  const dStart = unit(sub(pts[0], pts[1]));
  const capEnd = add(pts[n - 1], mul(dEnd, widths[n - 1] / 2));
  const capStart = add(pts[0], mul(dStart, widths[0] / 2));
  const t = (i) => (tension[i] ?? 1);
  const L = left.map((p, i) => [...p, t(i)]);
  const R = right.map((p, i) => [...p, t(i)]).reverse();
  const ring = [...L, [...capEnd, 0.8], ...R, [...capStart, 0.8]];
  return smooth(ring, tf);
}
