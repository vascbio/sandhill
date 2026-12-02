// The sandhill crane's head, shared by every pose: a straight dagger bill,
// red bare skin over the forehead, lores and crown (part of the head's own
// outline, not a cap above it), the eye at the red's lower back edge, and
// a pale cheek and throat. Local units: the head is about 100 long, facing +x.
import { path, frame } from "./geometry.mjs";

// The head outline as cubic segments, so the red can follow it exactly.
const B0 = [40, -12]; // bill base, top
const OUT = [
  [B0, [32, -22], [24, -31], [10, -34]], // forehead
  [[10, -34], [-4, -37], [-24, -36], [-36, -28]], // crown
  [[-36, -28], [-46, -20], [-50, -6], [-46, 6]], // back of the head
  [[-46, 6], [-40, 18], [-22, 26], [-2, 25]], // throat
  [[-2, 25], [16, 24], [32, 16], [42, 6]], // chin to the gape
];

// de Casteljau: the first part of a cubic, up to t.
function head(seg, t) {
  const [p0, p1, p2, p3] = seg;
  const l = (a, b) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
  const a = l(p0, p1), b = l(p1, p2), c = l(p2, p3);
  const d = l(a, b), e = l(b, c);
  return [p0, a, d, l(d, e)];
}

/**
 * The head's shapes in canvas units.
 * at: the head's centre; angle: where the bill points (0 = right, -10 = a little up);
 * k: scale; small: the drawing for 64 px and under (more red, thicker bill, no cheek or eye).
 */
export function craneHead({ at, angle = 0, k = 1, small = false, bill = 1 }) {
  const tf = frame(at, angle, k);
  const outline = [["M", B0], ...OUT.map(([, c1, c2, p]) => ["C", c1, c2, p]), ["Z"]];

  // Bill: straight, a little longer than the head is long.
  const bl = 40 + 112 * bill; // tip x
  const thick = small ? 1.3 : 1;
  const billPath = path(
    [
      ["M", [34, -12 * thick]],
      ["C", [64, -11 * thick], [100, -6 * thick], [bl, -1.4 * thick]],
      ["C", [bl + 1.5, -1], [bl + 1.5, 0.6], [bl, 1]],
      ["C", [100, 4 * thick], [64, 6 * thick], [34, 6.5 * thick]],
      ["Z"],
    ],
    tf,
  );

  // Red: forehead, lores and crown, down to the eye.
  const crownBack = head(OUT[1], small ? 0.95 : 0.88);
  const end = crownBack[3];
  const low = small ? 5 : 0; // the small red reaches lower
  const red = [
    ["M", B0],
    ["C", OUT[0][1], OUT[0][2], OUT[0][3]],
    ["C", crownBack[1], crownBack[2], end],
    ["C", [end[0] + 6, -20 + low], [-18, -12 + low], [-8, -8 + low]],
    ["C", [6, -5 + low], [24, -3 + low], [41, -2 + low]],
    ["Z"],
  ];
  // The eye: a dot left open at the red's lower back edge (the head shows through).
  // Wound against the red, so it cuts under either fill rule.
  const eye = small ? [] : circle([-10, -15], 4.2);
  const crownPath = path(red, tf) + (eye.length ? path(eye, tf) : "");

  // Pale cheek and throat, below the red, with a rim of the head's colour.
  const cheekPath = small
    ? ""
    : path(
        [
          ["M", [40, 3]],
          ["C", [26, 0.5], [6, -2.5], [-8, -4.5]],
          ["C", [-18, -6], [-26, -6], [-30, 0]],
          ["C", [-33, 7], [-28, 15], [-18, 18]],
          ["C", [-4, 21], [14, 19], [26, 14]],
          ["C", [32, 11], [37, 7], [40, 3]],
          ["Z"],
        ],
        tf,
      );

  return { head: path(outline, tf), bill: billPath, crown: crownPath, cheek: cheekPath };
}

/** A circle as four cubics; `reverse` winds it the other way, to cut a hole. */
export function circle([cx, cy], r, reverse = false) {
  const k = 0.5523 * r;
  const c = [
    ["M", [cx + r, cy]],
    ["C", [cx + r, cy + k], [cx + k, cy + r], [cx, cy + r]],
    ["C", [cx - k, cy + r], [cx - r, cy + k], [cx - r, cy]],
    ["C", [cx - r, cy - k], [cx - k, cy - r], [cx, cy - r]],
    ["C", [cx + k, cy - r], [cx + r, cy - k], [cx + r, cy]],
    ["Z"],
  ];
  if (!reverse) return c;
  return [
    ["M", [cx + r, cy]],
    ["C", [cx + r, cy - k], [cx + k, cy - r], [cx, cy - r]],
    ["C", [cx - k, cy - r], [cx - r, cy - k], [cx - r, cy]],
    ["C", [cx - r, cy + k], [cx - k, cy + r], [cx, cy + r]],
    ["C", [cx + k, cy + r], [cx + r, cy + k], [cx + r, cy]],
    ["Z"],
  ];
}
