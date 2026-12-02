// Drawing helpers for the crane drawn from the reference picture (design step,
// 2026-12-02). Every shape is a plain closed path filled with one colour: no
// masks, clips, strokes, gradients or filters, so a chosen drawing can go into
// Icon Composer's layers as it is.

export const r1 = (v) => Math.round(v * 10) / 10;
const fmt = ([x, y]) => `${r1(x)} ${r1(y)}`;

export const add = (a, b) => [a[0] + b[0], a[1] + b[1]];
export const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
export const mul = (a, k) => [a[0] * k, a[1] * k];
export const len = (a) => Math.hypot(a[0], a[1]);
export const unit = (a) => mul(a, 1 / (len(a) || 1));
export const perp = (a) => [-a[1], a[0]];
export const lerp = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
const smoothstep = (t) => t * t * (3 - 2 * t);

/** A repeatable stream of numbers in [0, 1), so the brush's unevenness is the same on every build. */
export function seeded(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/**
 * A smooth closed outline through `points` (Catmull-Rom as cubic Béziers).
 * A point written [x, y, 0] is a corner; [x, y, t] loosens or tightens its handles.
 */
export function smooth(points, closed = true) {
  const n = points.length;
  const at = (i) => points[closed ? (i + n) % n : Math.max(0, Math.min(n - 1, i))];
  const tension = (p) => (p.length > 2 ? p[2] : 1);
  let d = `M${fmt(at(0))}`;
  const last = closed ? n : n - 1;
  for (let i = 0; i < last; i++) {
    const p0 = at(i - 1), p1 = at(i), p2 = at(i + 1), p3 = at(i + 2);
    const c1 = add(p1, mul(sub(p2, p0), tension(p1) / 6));
    const c2 = sub(p2, mul(sub(p3, p1), tension(p2) / 6));
    d += `C${fmt(c1)} ${fmt(c2)} ${fmt(p2)}`;
  }
  return closed ? d + "Z" : d;
}

/** A point on the quadratic curve from a to b that bows sideways by `bend` at its middle. */
function bow(a, b, bend) {
  const n = perp(unit(sub(b, a)));
  const c = add(lerp(a, b, 0.5), mul(n, 2 * bend));
  return (t) => {
    const u = 1 - t;
    return [u * u * a[0] + 2 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2 * u * t * c[1] + t * t * b[1]];
  };
}

/**
 * A feather or plume: a blade from `root` to `tip`, `w` wide at its widest.
 * It starts blunt (rootW of the width, a round end), is widest at `peak`
 * and lifts off to a point. Brush options:
 *   jitter: uneven width along it (0 to 0.4), from `seed`;
 *   split:  the tip parts in two, that far back (0 to 0.25);
 *   dry:    [[from, to, side, width], ...] thin streaks left unpainted inside
 *           it (dry brush), as fractions of its length and half-width.
 * Returns one path; its holes need fill-rule evenodd.
 */
export function blade(root, tip, { w, bend = 0, rootW = 0.7, peak = 0.32, fall = 1.5, jitter = 0, seed = 1, split = 0, dry = [] }) {
  const at = bow(root, tip, bend);
  const N = 10;
  const rnd = seeded(seed);
  const wob = Array.from({ length: N + 1 }, () => 1 + jitter * (rnd() - 0.5) * 2);
  // smooth the wobble so the edge waves rather than shakes
  const wobS = wob.map((v, i) => (wob[Math.max(0, i - 1)] + 2 * v + wob[Math.min(N, i + 1)]) / 4);
  const width = (t, i) => {
    const base = t < peak ? rootW + (1 - rootW) * smoothstep(t / peak) : 1 - Math.pow((t - peak) / (1 - peak), fall);
    return Math.max(0, w * base * (i === undefined ? 1 : wobS[i]));
  };
  const normalAt = (t) => perp(unit(sub(at(Math.min(1, t + 0.01)), at(Math.max(0, t - 0.01)))));
  const end = split > 0 ? 1 - split : 1;
  const L = [], R = [];
  for (let i = 0; i <= N; i++) {
    const t = (i / N) * (split > 0 ? end : 0.94);
    const p = at(t), n = normalAt(t), hw = width(t, i) / 2;
    L.push(add(p, mul(n, hw)));
    R.push(sub(p, mul(n, hw)));
  }
  const d0 = unit(sub(at(0), at(0.02)));
  const cap = add(root, mul(d0, (w * rootW) / 2.2));
  let ring;
  if (split > 0) {
    // two prongs: the outer one runs to the tip, the inner one stops short
    const n1 = normalAt(1);
    const tipA = add(at(1), mul(n1, w * 0.06));
    const tipB = sub(at(1 - split * 0.45), mul(normalAt(1 - split * 0.45), w * 0.22));
    const notch = at(end + split * 0.12);
    ring = [...L, [...tipA, 0], [...notch, 0], [...tipB, 0], ...R.reverse(), [...cap, 0.9]];
  } else {
    ring = [...L, [...tip, 0], ...R.reverse(), [...cap, 0.9]];
  }
  let d = smooth(ring);
  for (const [from, to, side, dw] of dry) {
    const pts = [];
    const M = 6;
    const s0 = [], s1 = [];
    for (let i = 0; i <= M; i++) {
      const t = from + ((to - from) * i) / M;
      const p = at(t), n = normalAt(t), hw = width(t) / 2;
      const c = add(p, mul(n, side * hw));
      const k = Math.sin((Math.PI * i) / M) * dw * hw;
      s0.push(add(c, mul(n, k)));
      s1.push(sub(c, mul(n, k)));
    }
    pts.push(...s0.map((p, i) => (i === 0 || i === M ? [...p, 0] : p)), ...s1.slice(1, M).reverse());
    d += smooth(pts);
  }
  return d;
}

/**
 * A limb through `pts` (a neck, a leg with its joint, a toe), each point with
 * its own width, as one smooth outline with round ends (or a point where the
 * end width is 0).
 */
export function limb(pts, widths, tension = []) {
  const n = pts.length;
  const normals = pts.map((p, i) => {
    const a = pts[Math.max(0, i - 1)], b = pts[Math.min(n - 1, i + 1)];
    return perp(unit(sub(b, a)));
  });
  const t = (i) => tension[i] ?? 1;
  const left = pts.map((p, i) => [...add(p, mul(normals[i], widths[i] / 2)), t(i)]);
  const right = pts.map((p, i) => [...sub(p, mul(normals[i], widths[i] / 2)), t(i)]).reverse();
  const dEnd = unit(sub(pts[n - 1], pts[n - 2]));
  const dStart = unit(sub(pts[0], pts[1]));
  const capEnd = add(pts[n - 1], mul(dEnd, widths[n - 1] / 2));
  const capStart = add(pts[0], mul(dStart, widths[0] / 2));
  const ring = [...left, [...capEnd, widths[n - 1] > 0 ? 0.8 : 0], ...right, [...capStart, widths[0] > 0 ? 0.8 : 0]];
  return smooth(ring);
}

/** The box around every point written in a list of paths (control points included). */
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
