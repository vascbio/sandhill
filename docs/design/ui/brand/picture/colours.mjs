// The three colourings of the crane, each on Sandhill's light tile (white
// #F5F5F7) and dark tile (navy #142844), as the Dock shows them on macOS 26
// and later; older macOS uses the dark one. A colour of null leaves that
// part out. `gap` names the parts cut free of what lies behind them by a
// thin line of the tile's colour (one-colour drawings need it to keep the
// neck, the near wing and the plumes apart).

export const NAVY = "#142844", WHITE = "#F5F5F7", TEAL = "#67B7A4", RED = "#FC6A5D";
export const TILES = { light: WHITE, dark: NAVY };

// 1. The picture's own colours: a white crane, an ink-dark neck and plumes,
// a red crown, golden bill and legs, and grey ink on the wing feathers.
const picture = {
  haloL: "#E2E5E8", wingL: "#AEB5BC", shaftL: "#8C949C", wingL2: "#D3D7DC", covertL: "#FFFFFF",
  haloR: "#E2E5E8", wingR: "#AEB5BC", shaftR: "#8C949C", wingR2: "#D3D7DC", covertR: "#FFFFFF",
  legs: "#B97A33", body: "#FFFFFF", shade: "#CDD2D7",
  haloP: "#8E9399", plumes: "#33373B", plumes2: "#464B51",
  haloN: "#8E9399", neck: "#2F3337", neckLight: "#565C63", head: "#2F3337",
  bill: "#C99A4B", crown: "#E5483C", eye: "#D9B45A", pupil: "#1A1C1E",
};

// 2. A sandhill crane: grey all over, darker grey wing tips, a red
// forehead, a pale cheek, a dark bill and legs.
const sandhill = {
  haloL: "#D3D7DB", wingL: "#626A72", shaftL: "#4B5259", wingL2: "#8E969E", covertL: "#C4C9CE",
  haloR: "#D3D7DB", wingR: "#626A72", shaftR: "#4B5259", wingR2: "#8E969E", covertR: "#C4C9CE",
  legs: "#3B4046", body: "#B8BEC4", shade: "#959CA3",
  haloP: "#A7ADB3", plumes: "#7B838B", plumes2: "#8A9299",
  haloN: "#C8CDD1", neck: "#99A0A7", neckLight: "#ADB3B9", head: "#99A0A7", cheek: "#F1F2F3",
  bill: "#3B4046", forehead: "#D8463B", eye: "#E58A3A", pupil: "#1A1C1E",
};

// 3. Sandhill's settled colours: a one-colour crane (navy on the light
// tile, white on the dark one) with a teal feather band and a red crown.
function settled(crane, tile, teal = "wing") {
  const c = {
    haloL: null, wingL: crane, shaftL: null, wingL2: crane, covertL: crane,
    haloR: null, wingR: crane, shaftR: null, wingR2: teal === "wing" ? TEAL : crane, covertR: crane,
    legs: crane, body: crane, shade: null,
    haloP: null, plumes: teal === "plumes" ? TEAL : crane, plumes2: teal === "plumes" ? TEAL : crane,
    haloN: null, neck: crane, neckLight: null, head: crane,
    bill: crane, crown: RED, eye: tile, pupil: null,
  };
  return { ...c, gap: ["covertR", "plumes", "plumes2", "neck", "head", "bill"] };
}

// `edge` draws a thin ink line around some parts, under their fill: on a white
// ground the white body and wings need it to show at all, and on a dark ground
// the ink-dark neck and plumes do, as the picture outlines its white wings
// with grey.
const pictureLight = { ...picture, edge: { colour: "#C3C8CE", parts: ["covertL", "covertR", "body"] } };
const pictureDark = { ...picture, edge: { colour: "#6B7178", parts: ["neck", "head", "plumes", "plumes2"] } };

export const COLOURINGS = {
  picture: { name: "Your picture’s colours", light: pictureLight, dark: pictureDark },
  // on navy, the dark bill and legs would vanish: a lighter slate there
  sandhill: { name: "A grey sandhill crane", light: sandhill, dark: { ...sandhill, legs: "#69717A", bill: "#69717A" } },
  settled: { name: "Sandhill’s navy, teal and red", light: settled(NAVY, WHITE), dark: settled(WHITE, NAVY) },
  settledPlumes: { name: "Navy, with teal plumes", light: settled(NAVY, WHITE, "plumes"), dark: settled(WHITE, NAVY, "plumes") },
};
