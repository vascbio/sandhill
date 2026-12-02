// The flying crane's colourings, each on Sandhill's light tile (white
// #F5F5F7) and dark tile (navy #142844); older macOS uses the dark one.
// A colouring names a colour for each fill in crane.mjs, the colour of the
// thin lines, and the stops of each fade (offset, colour): the two wing
// washes run outwards from their centre in crane.mjs; the others run along
// the part they fill. `fadesSmall` keeps more teal in the small drawing.

export const NAVY = "#142844", WHITE = "#F5F5F7", TEAL = "#67B7A4", RED = "#FC6A5D";
export const TILES = { light: WHITE, dark: NAVY };

// 1. The picture's own colours: a white crane drawn in thin gold lines, teal
// shading under each wing that fades to white towards the tips, a teal face and
// throat, a red crown, a golden bill and near-black legs.
const GOLD = "#EEA02A";
const picture = {
  line: GOLD,
  white: "#FFFEFD", red: "#DE3034", bill: "#F9D98C", bill2: "#F1BC58",
  pupil: "#161112", legs: "#21171A",
  fades: {
    nearWash: [[0, "#2A5456"], [0.35, "#2E5B5D"], [0.6, "#5C8586"], [0.8, "#B7CACC"], [1, "#FFFEFD"]],
    farWash: [[0, "#2C585A"], [0.3, "#3B6869"], [0.5, "#7D9D9E"], [0.68, "#C4D3D4"], [0.85, "#FFFEFD"]],
    fadeDown: [[0, "#B4C7C9"], [0.3, "#7C9C9D"], [0.62, "#44706F"], [1, "#2C585A"]],
    belly: [[0, "#FFFEFD"], [0.55, "#FFFEFD"], [1, "#EFE8E5"]],
    throat: [[0, "#2B5759"], [0.45, "#3B6A6C"], [0.75, "#527E7F"], [1, "#9DB6B7"]],
  },
};

// 2. Sandhill's navy and teal: the same drawing with navy lines in place of
// gold, Sandhill's teal for the shading, its red for the crown, and a navy
// bill and legs.
const sandhill = {
  line: NAVY,
  white: "#FFFFFF", red: RED, bill: "#3C5272", bill2: NAVY,
  pupil: NAVY, legs: NAVY,
  fades: {
    nearWash: [[0, "#3E8F7D"], [0.35, "#4A9A87"], [0.6, "#7DBFAE"], [0.8, "#C4E3DA"], [1, "#FFFFFF"]],
    farWash: [[0, "#4A9A87"], [0.3, "#5AA894"], [0.5, "#8CC6B7"], [0.68, "#CDE7E0"], [0.85, "#FFFFFF"]],
    fadeDown: [[0, "#BFE2D8"], [0.3, "#8CC6B7"], [0.62, "#5AA894"], [1, "#3E8F7D"]],
    belly: [[0, "#FFFFFF"], [0.55, "#FFFFFF"], [1, "#ECEFF3"]],
    throat: [[0, "#3E8F7D"], [0.5, "#4E9F8C"], [0.82, "#93CBBC"], [1, "#EEF7F4"]],
  },
};

export const COLOURINGS = {
  picture: { name: "Your picture’s colours", light: picture, dark: picture },
  // on the navy tile the navy lines, bill and legs would vanish: a light slate there
  sandhill: { name: "Sandhill’s navy and teal", light: sandhill, dark: { ...sandhill, line: "#9DB0C9", bill: "#C9D5E4", bill2: "#9DB0C9", legs: "#6F84A3", pupil: NAVY } },
};
