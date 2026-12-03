// The simple crane's colours: the reference picture's white, teal, gold, red
// crown and golden bill, on Sandhill's light tile (white #F5F5F7) and dark
// tile (navy #142844); older macOS uses the dark one. Each level names a
// colour for each fill in crane.mjs; `fades` are the soft teal of each wing
// (offset outwards from the wash's centre, colour), used by the simpler level.

export const NAVY = "#142844", WHITE = "#F5F5F7";
export const TILES = { light: WHITE, dark: NAVY };

const GOLD = "#EEA02A";
const base = {
  line: GOLD,
  white: "#FFFEFD", red: "#DE3034", bill: "#F2B64C", eyeRing: "#FFFEFD", pupil: "#161112",
  neck: "#2B5759", thigh: "#3A6B6C", legs: "#21171A",
};

// 1. Simpler: one soft teal fade under each wing, from the deep teal by the
// body to a pale teal at the tips, and the gold edges.
const simpler = {
  ...base,
  fades: {
    nearWash: [[0, "#2A5456"], [0.38, "#2E5B5D"], [0.66, "#527F80"], [0.88, "#8DADAD"], [1, "#A9C2C2"]],
    farWash: [[0, "#2C585A"], [0.32, "#386768"], [0.58, "#638C8C"], [0.85, "#9DB9B9"], [1, "#B3C9C9"]],
  },
};

// 2. Simplest: flat colours only, a teal for each wing's feathers.
const simplest = { ...base, nearWash: "#386A6B", farWash: "#336566" };

// On the white tile the crane's white takes the faint grey-teal of the
// shading in the picture, so the bird shows against the tile at 32 px
// (`pure: true` in render.mjs keeps it white there, for comparison).
export const PALE = "#DCE6E5", PURE = base.white;
// on the navy tile the near-black legs would vanish: a grey-teal there
const LEGS_ON_NAVY = "#62797D";

export const LEVELS = {
  simpler: { name: "Simpler", light: { ...simpler, white: PALE }, dark: { ...simpler, legs: LEGS_ON_NAVY } },
  simplest: { name: "Simplest", light: { ...simplest, white: PALE }, dark: { ...simplest, legs: LEGS_ON_NAVY } },
};
