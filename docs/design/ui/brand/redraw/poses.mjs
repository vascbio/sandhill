// The crane redraw's options, each a large drawing (128 px and up) and a
// small one (64 px and under) of the same pose. Units: a 1024 canvas.
// Layers, front to back: crown (red), cheek (white), feather (teal), crane.
import { smooth, taper, wing, limb } from "./geometry.mjs";
import { craneHead } from "./head.mjs";

function parts({ crane = [], feather = [], cheek = [], crown = [] }) {
  return { crane, feather, cheek, crown };
}

// The flying crane's line: head, neck, a heavy body and the legs held
// straight out behind, the whole a little higher at the head (angle -7).
function flyingLine(s, { dy = 0 } = {}) {
  const y = (p) => [p[0], p[1] + dy];
  const h = craneHead({ at: y(s ? [818, 392] : [832, 395]), angle: -7, k: s ? 1.55 : 1.05, small: s, bill: s ? 0.9 : 1 });
  const neck = taper(y(s ? [640, 462] : [650, 462]), y(s ? [800, 402] : [815, 400]), s ? 110 : 78, s ? 92 : 44);
  const body = smooth([
    [700, 440], [610, 424], [505, 430], [405, 452], [330, 480], [290, 500, 0.6],
    [300, 518], [420, 550], [540, 562], [640, 538], [700, 486],
  ].map((p) => [p[0], p[1] + dy, ...p.slice(2)]));
  const legs = s
    ? [limb([y([450, 540]), y([280, 566]), y([120, 590])], [66, 62, 58])]
    : [taper(y([468, 514]), y([128, 556]), 24, 20), taper(y([452, 548]), y([100, 590]), 26, 22)];
  return { h, neck, body, legs };
}

// ---- A. Straight flight: neck out in front, legs out behind, the body level
// between them, the near wing raised with its fingers spread.
function poseA(s) {
  const { h, neck, body, legs } = flyingLine(s);
  const w = s
    ? wing({ at: [512, 468], angle: -134, span: 610, chord: 240, fingers: 3, fw: 84, spread: 56, lead: 2, lengths: [0.26, 0.26, 0.22], bend: 4, rootBack: 40, tipw: 0.8 })
    : wing({ at: [508, 466], angle: -132, span: 590, chord: 200, fingers: 5, fw: 46, spread: 50, rootBack: 40 });
  return parts({
    crane: [body, neck, h.head, h.bill, ...legs, w.arm, ...w.fingers],
    feather: s ? [] : [w.inner],
    cheek: s ? [] : [h.cheek],
    crown: [h.crown],
  });
}

// ---- B. Mid-stroke, seen from the side: the far wing up behind the body,
// the near wing swept down in front of it, both broad, fingers spread.
function poseB(s) {
  const { h, neck, body, legs } = flyingLine(s, { dy: 20 });
  const far = s
    ? wing({ at: [560, 470], angle: -122, span: 450, chord: 210, fingers: 2, fw: 84, spread: 34, lengths: [0.3, 0.26], rootBack: 20, tipw: 0.8 })
    : wing({ at: [565, 470], angle: -121, span: 450, chord: 170, fingers: 5, fw: 38, spread: 46, rootBack: 20 });
  const near = s
    ? wing({ at: [520, 500], angle: 140, span: 540, chord: 240, fingers: 3, fw: 84, spread: 56, lengths: [0.26, 0.26, 0.22], flip: true, rootBack: 20, tipw: 0.8 })
    : wing({ at: [520, 500], angle: 140, span: 560, chord: 200, fingers: 5, fw: 46, spread: 50, flip: true, rootBack: 20 });
  return parts({
    crane: [far.arm, ...far.fingers, body, neck, h.head, h.bill, ...legs, near.arm, ...near.fingers],
    feather: s ? [] : [near.inner],
    cheek: s ? [] : [h.cheek],
    crown: [h.crown],
  });
}

// ---- C. Standing: a tall crane facing right, neck up, the drooping
// feathers of the bustle over the tail, long legs.
function poseC(s) {
  const h = craneHead({ at: s ? [660, 186] : [672, 172], angle: 6, k: s ? 1.8 : 1.35, small: s, bill: s ? 0.85 : 1 });
  const neck = taper(s ? [618, 480] : [622, 470], s ? [650, 212] : [662, 196], s ? 140 : 92, s ? 108 : 54, s ? -8 : -12);
  const body = smooth([
    [705, 500], [668, 430], [585, 400], [480, 405], [390, 440], [330, 500],
    [330, 560], [400, 610], [520, 632], [632, 604], [692, 556],
  ]);
  // The bustle: long tertials drooping over the tail, ending in rounded lobes.
  const bustle = s
    ? smooth([[520, 420], [410, 430], [320, 480], [262, 570], [262, 670, 0.7], [320, 650], [390, 640], [470, 600]])
    : smooth([
        [520, 418], [420, 424], [330, 466], [278, 530], [254, 610], [262, 690, 0.5], [300, 652],
        [338, 684, 0.5], [372, 630], [450, 598],
      ]);
  const legs = s
    ? [limb([[520, 590], [520, 930], [602, 936]], [68, 60, 44], undefined, [1, 0.25, 1])]
    : [
        limb([[478, 590], [466, 792], [472, 944], [540, 950]], [38, 34, 28, 16], undefined, [1, 0.5, 0.25, 1]),
        limb([[548, 594], [558, 792], [548, 944], [624, 950]], [38, 34, 28, 16], undefined, [1, 0.5, 0.25, 1]),
      ];
  const feather = s ? [] : [smooth([[660, 480], [560, 462], [450, 474], [360, 520], [450, 528], [560, 516], [664, 500, 0]])];
  return parts({
    crane: [...legs, body, bustle, neck, h.head, h.bill],
    feather,
    cheek: s ? [] : [h.cheek],
    crown: [h.crown],
  });
}

// ---- D. The head: a slender neck that widens to the breast, the red
// forehead and crown, the pale cheek, the dagger bill.
function poseD(s) {
  const h = craneHead({ at: s ? [392, 296] : [400, 300], angle: -4, k: s ? 3.5 : 3.3, small: s, bill: s ? 0.95 : 1 });
  const neck = smooth(
    s
      ? [[300, 330], [424, 362], [404, 470], [396, 580], [420, 690], [480, 796], [548, 884], [575, 934, 0], [400, 950], [232, 934, 0], [222, 830], [218, 720], [226, 600], [244, 470]]
      : [[300, 340], [418, 368], [384, 470], [372, 580], [394, 690], [452, 796], [516, 884], [540, 934, 0], [396, 950], [250, 934, 0], [238, 830], [232, 720], [240, 600], [256, 470]],
  );
  return parts({
    crane: [neck, h.head, h.bill],
    cheek: s ? [] : [h.cheek],
    crown: [h.crown],
  });
}

export const POSES = {
  a: { name: "Straight flight", large: poseA(false), small: poseA(true) },
  b: { name: "Wings mid-stroke", large: poseB(false), small: poseB(true) },
  c: { name: "Standing, with the bustle", large: poseC(false), small: poseC(true) },
  d: { name: "The head", large: poseD(false), small: poseD(true) },
};
