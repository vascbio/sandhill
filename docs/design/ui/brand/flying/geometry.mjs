// Drawing helpers for the flying crane (design step, 2026-12-02). Every
// shape is a smooth closed outline of cubic Bézier curves.

export const r1 = (v) => Math.round(v * 10) / 10;
const fmt = ([x, y]) => `${r1(x)} ${r1(y)}`;

export const add = (a, b) => [a[0] + b[0], a[1] + b[1]];
export const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
export const mul = (a, k) => [a[0] * k, a[1] * k];
export const len = (a) => Math.hypot(a[0], a[1]);
export const unit = (a) => mul(a, 1 / (len(a) || 1));
export const perp = (a) => [-a[1], a[0]];
export const lerp = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
export const smoothstep = (t) => {
  const x = Math.max(0, Math.min(1, t));
  return x * x * (3 - 2 * x);
};

/**
 * A smooth outline through `points` as cubic Béziers. Each point's tangent
 * runs along the line between its neighbours and each handle is a third of
 * its own segment, so points need not be evenly spaced.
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
    const seg = len(sub(p2, p1));
    const c1 = add(p1, mul(unit(sub(p2, p0)), (seg * tension(p1)) / 3));
    const c2 = sub(p2, mul(unit(sub(p3, p1)), (seg * tension(p2)) / 3));
    d += `C${fmt(c1)} ${fmt(c2)} ${fmt(p2)}`;
  }
  return closed ? d + "Z" : d;
}

/**
 * A smooth open curve through `points`, as a function of s in [0, 1] that
 * moves along it at an even speed (Catmull-Rom, re-spaced by length).
 */
export function curve(points) {
  const n = points.length;
  const at = (i) => points[Math.max(0, Math.min(n - 1, i))];
  const raw = (s) => {
    const x = s * (n - 1);
    const i = Math.min(n - 2, Math.floor(x));
    const t = x - i;
    const p0 = at(i - 1), p1 = at(i), p2 = at(i + 1), p3 = at(i + 2);
    const t2 = t * t, t3 = t2 * t;
    const f = (k) =>
      0.5 * (2 * p1[k] + (-p0[k] + p2[k]) * t + (2 * p0[k] - 5 * p1[k] + 4 * p2[k] - p3[k]) * t2 + (-p0[k] + 3 * p1[k] - 3 * p2[k] + p3[k]) * t3);
    return [f(0), f(1)];
  };
  const M = 400;
  const table = [0];
  let prev = raw(0);
  for (let i = 1; i <= M; i++) {
    const p = raw(i / M);
    table.push(table[i - 1] + len(sub(p, prev)));
    prev = p;
  }
  const total = table[M];
  const f = (s) => {
    const target = Math.max(0, Math.min(1, s)) * total;
    let lo = 0, hi = M;
    while (hi - lo > 1) {
      const mid = (lo + hi) >> 1;
      if (table[mid] < target) lo = mid;
      else hi = mid;
    }
    const span = table[hi] - table[lo] || 1;
    return raw((lo + (target - table[lo]) / span) / M);
  };
  f.length_ = total;
  return f;
}

/** A point on the quadratic curve from a to b that bows sideways by `bend` at its middle. */
export function bow(a, b, bend) {
  const n = perp(unit(sub(b, a)));
  const c = add(lerp(a, b, 0.5), mul(n, 2 * bend));
  return (t) => {
    const u = 1 - t;
    return [u * u * a[0] + 2 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2 * u * t * c[1] + t * t * b[1]];
  };
}

/**
 * A feather from `root` to `tip`, `w` wide: it starts a little narrower
 * (rootW of its width), reaches its full width a third of the way along and
 * ends in a rounded tip that takes `tipLen` widths of its length.
 *   round: 0.5 a fully round tip, 1 a softly pointed one, more a sharper point;
 *   bend:  how far the feather bows sideways at its middle;
 *   hook:  how far its tip turns aside (in widths), as a real feather's does.
 */
export function feather(root, tip, { w, bend = 0, rootW = 0.75, tipLen = 1.1, round = 0.7, hook = 0 }) {
  const spine = bow(root, tip, bend);
  const L = len(sub(tip, root));
  const tz = Math.min(0.7, (tipLen * w) / L);
  const hw = (t) => {
    if (t >= 1) return 0;
    const body = rootW + (1 - rootW) * smoothstep(t / 0.35);
    if (t <= 1 - tz) return (w / 2) * body;
    const u = (t - (1 - tz)) / tz;
    return (w / 2) * body * Math.pow(1 - u * u, round);
  };
  const normalAt = (t) => perp(unit(sub(spine(Math.min(1, t + 0.005)), spine(Math.max(0, t - 0.005)))));
  // the tip turns aside: the middle line drifts sideways towards the end
  const off = (t) => mul(normalAt(t), hook * w * smoothstep((t - 0.45) / 0.55));
  const ts = [];
  // a few points along the body, more round the tip, closer together towards it
  const nb = 4, nt = 7;
  for (let i = 0; i < nb; i++) ts.push(((1 - tz) * i) / nb);
  for (let i = 0; i < nt; i++) ts.push(1 - tz + tz * Math.sin((Math.PI / 2) * (i / nt)));
  const Lp = [], Rp = [];
  for (const t of ts) {
    const c = add(spine(t), off(t)), n = normalAt(t), h = hw(t);
    Lp.push(add(c, mul(n, h)));
    Rp.push(sub(c, mul(n, h)));
  }
  const end = add(spine(1), off(1));
  const d0 = unit(sub(spine(0), spine(0.02)));
  const cap = add(root, mul(d0, (w * rootW) / 2.4));
  const tipPt = round < 0.9 ? [...end] : [...end, 0.4];
  return smooth([...Lp, tipPt, ...Rp.reverse(), [...cap, 0.9]]);
}

/** A limb through `pts`, each point with its own width, with round ends (or a point where the end width is 0). */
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
