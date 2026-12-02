// Builds the drawings of the flying crane and their Live page (design step
// only):
//
//   node docs/design/ui/brand/flying/build-page.mjs
//
// Writes flying/svg/ (each colouring on the Dock tiles, the small drawing,
// the crane alone) and ../crane-flying-page.html. Needs rsvg-convert for the
// pixel previews. It changes no app file and none of the generated brand
// files; build.py stays as it is until a drawing is chosen.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { COLOURINGS, TILES, NAVY, WHITE, TEAL, RED } from "./colours.mjs";
import { art, shapeDefs, place, tileSVG, markSVG } from "./render.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const brand = join(here, "..");
const r2 = (v) => Math.round(v * 100) / 100;

const REC = "picture";
const OPTIONS = [
  { id: "picture", letter: "A", choice: "Your picture’s colours" },
  { id: "sandhill", letter: "B", choice: "Sandhill’s navy and teal" },
];
const Q_CRANE = "Q569", Q_COLOUR = "Q570";
// the small drawing's solid gold edge, by size (drawing units)
const RIM = { 16: 26, 24: 24, 32: 22, 64: 15 };
const SPAN = { large: 730, small: 800 };

// ---- the outlines once, then each colouring of them once, as <use>
let defs = shapeDefs({ small: false }, (i) => `L${i}`) + shapeDefs({ small: true }, (i) => `S${i}`);
const BOX = {};
function variant(id, tile, { small = false, grain = false, rim = RIM[32] } = {}) {
  const key = `${id}-${tile}-${small ? `s${rim}` : "l"}${grain ? "-g" : ""}`;
  if (!BOX[key]) {
    const a = art({ colouring: id, tile, small, grain, lines: small ? 0 : 1, rim: small ? rim : 0, prefix: key, shapes: (i) => (small ? `S${i}` : `L${i}`) });
    defs += a.defs + `<g id="v-${key}">${a.markup}</g>`;
    BOX[key] = a.box;
  }
  return key;
}

// today's crane, from the files build.py wrote (not redrawn)
function todaysPaths(file) {
  const svg = readFileSync(join(brand, file), "utf8");
  return [...svg.matchAll(/<path fill="([^"]+)" d="([^"]+)"\/>/g)].map((m) => m[2]);
}
const [tk, tt, tr] = todaysPaths("crane/sandhill-crane-on-light.svg");
defs += `<g id="cr-today"><path style="fill:var(--k)" d="${tk}"/><path style="fill:var(--t)" d="${tt}"/><path style="fill:var(--r)" d="${tr}"/></g>`;

// ---- pictures: inline SVG (the browser draws them) for 40 px and up, pixels for 32 and under
function tile(id, kind, { px, small = false, older = false, grain = false, rim, view = "0 0 1024 1024", cls = "", label } = {}) {
  const key = variant(id, older ? "dark" : kind, { small, grain, rim });
  const { s, tx, ty } = place(BOX[key], SPAN[small ? "small" : "large"]);
  const fill = older ? "url(#gOld)" : TILES[kind];
  return `<svg class="tile ${cls}" viewBox="${view}" width="${px}" height="${px}" role="img" aria-label="${label || COLOURINGS[id].name}">` +
    `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#${older ? "shadow" : "softshadow"})"/>` +
    `<rect x="100" y="100" width="824" height="824" rx="185" fill="${fill}"/>` +
    `<g transform="translate(${r2(tx)} ${r2(ty)}) scale(${r2(s * 1e4) / 1e4})"><use href="#v-${key}"/></g></svg>`;
}
/** A close look inside the 1024 tile: a square of `half` drawing units each way round `c`. */
function closeView(id, kind, [cx, cy], half, opts = {}) {
  const key = variant(id, kind, opts);
  const { s, tx, ty } = place(BOX[key], SPAN.large);
  return [tx + (cx - half) * s, ty + (cy - half) * s, 2 * half * s, 2 * half * s].map(r2).join(" ");
}
/** The small drawing alone, following this page's Light and Dark switch. */
function mark(id, px) {
  const one = (kind, cls) => {
    const key = variant(id, kind, { small: true, rim: RIM[px] ?? RIM[32] });
    const [x0, y0, x1, y1] = BOX[key];
    const side = Math.max(x1 - x0, y1 - y0) * 1.06;
    const vb = [(x0 + x1) / 2 - side / 2, (y0 + y1) / 2 - side / 2, side, side].map(r2).join(" ");
    return `<svg class="mk ${cls}" viewBox="${vb}" width="${px}" height="${px}" role="img" aria-label="${COLOURINGS[id].name}"><use href="#v-${key}"/></svg>`;
  };
  return one("dark", "dk") + one("light", "lt");
}
function todayTile(kind, px, { older = false } = {}) {
  const s = 0.7, tx = 512 - 535 * s, ty = 512 - 491 * s;
  const st = kind === "light" && !older ? `--k:${NAVY};--t:${TEAL};--r:${RED}` : `--k:${WHITE};--t:${TEAL};--r:${RED}`;
  const fill = older ? "url(#gOld)" : TILES[kind];
  return `<svg class="tile" viewBox="0 0 1024 1024" width="${px}" height="${px}" style="${st}" role="img" aria-label="Today’s crane">` +
    `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#${older ? "shadow" : "softshadow"})"/><rect x="100" y="100" width="824" height="824" rx="185" fill="${fill}"/>` +
    `<g transform="translate(${r2(tx)} ${r2(ty)}) scale(${s})"><use href="#cr-today"/></g></svg>`;
}

const pngCache = new Map();
function png(svg, px) {
  const key = px + svg;
  if (!pngCache.has(key)) {
    const out = execFileSync("rsvg-convert", ["-w", String(px), "-h", String(px)], { input: svg });
    pngCache.set(key, "data:image/png;base64," + out.toString("base64"));
  }
  return pngCache.get(key);
}
const img = (src, w, cls = "") => `<img class="px ${cls}" src="${src}" width="${w}" height="${w}" alt="">`;
// the Dock tile as pixels: macOS 26 draws the one drawing at every size; older macOS's icon.icns takes 16 and 32 from the small drawing
const pxTile = (id, kind, px, { older = false } = {}) => older
  ? png(tileSVG({ colouring: id, tile: "dark", small: true, lines: 0, rim: RIM[px] }, { older: true, shadow: false, span: SPAN.small }), px)
  : png(tileSVG({ colouring: id, tile: kind }, { shadow: false, span: SPAN.large }), px);
const pxMark = (id, kind, px) => png(markSVG({ colouring: id, tile: kind, small: true, lines: 0, rim: RIM[px] }, { pad: 0.06 }), px);

// ---- drawings written out as files (the sources the page shows)
const svgDir = join(here, "svg");
mkdirSync(svgDir, { recursive: true });
for (const { id } of OPTIONS) {
  const out = (name, text) => writeFileSync(join(svgDir, `crane-${id}-${name}.svg`), text);
  out("alone", markSVG({ colouring: id, tile: "light" }));
  out("tile-light", tileSVG({ colouring: id, tile: "light" }, { shadow: false }));
  out("tile-dark", tileSVG({ colouring: id, tile: "dark" }, { shadow: false }));
  out("tile-older-macos", tileSVG({ colouring: id, tile: "dark" }, { older: true, shadow: false }));
  out("small-tile-older-macos", tileSVG({ colouring: id, tile: "dark", small: true, lines: 0, rim: RIM[32] }, { older: true, shadow: false, span: SPAN.small }));
  out("small-light", markSVG({ colouring: id, tile: "light", small: true, lines: 0, rim: RIM[32] }, { pad: 0.06 }));
  out("small-dark", markSVG({ colouring: id, tile: "dark", small: true, lines: 0, rim: RIM[32] }, { pad: 0.06 }));
}
writeFileSync(join(svgDir, "crane-picture-grain-tile-light.svg"), tileSVG({ colouring: "picture", tile: "light", grain: true }, { shadow: false }));

// ---- the page's parts
const pair = (id, px = 108) => `<div class="pair">${tile(id, "light", { px })}${tile(id, "dark", { px })}</div>`;
const s16 = (id) => `<div class="s16">${mark(id, 16)}${img(pxTile(id, "dark", 16, { older: true }), 64)}${img(pxMark(id, "light", 16), 64, "lt")}${img(pxMark(id, "dark", 16), 64, "dk")}<span>16 px: real, then ×4 on the navy tile and alone</span></div>`;

function dockTable(id) {
  const row = (title, sub, kind, older) =>
    `<div class="dk-l"><b>${title}</b><small>${sub}</small></div>` +
    `<div class="dk-c">${tile(id, kind, { px: 168, older })}</div>` +
    `<div class="dk-c">${tile(id, kind, { px: 128, older })}</div>` +
    `<div class="dk-c"><span class="real">${tile(id, kind, { px: 32, older, small: older })}</span>${img(pxTile(id, kind, 32, { older }), 128)}</div>`;
  return `<div class="gx-frame"><div class="dock"><div></div><div class="dk-h">1024 drawing</div><div class="dk-h">128</div><div class="dk-h">32, and its pixels ×4</div>` +
    row("Light", "macOS 26 and later", "light", false) + row("Dark", "macOS 26 and later", "dark", false) +
    row("Older macOS", "icon.icns, navy; 32 from the small drawing", "dark", true) + `</div></div>`;
}
function smallRow(id) {
  const real = [16, 24, 32].map((px) => `<figure>${mark(id, px)}<figcaption>${px}</figcaption></figure>`).join("");
  const pix = [[16, 4], [24, 4], [32, 3]].map(([px, k]) =>
    `<figure>${img(pxMark(id, "light", px), px * k, "lt")}${img(pxMark(id, "dark", px), px * k, "dk")}<figcaption>${px} px, pixels ×${k}</figcaption></figure>`).join("");
  const navy = [[16, 4], [32, 3]].map(([px, k]) => `<figure>${img(pxTile(id, "dark", px, { older: true }), px * k)}<figcaption>${px} px tile, ×${k}</figcaption></figure>`).join("");
  return `<div class="gx-frame"><div class="sx small"><div class="real-row">${real}</div><div class="pix-row">${pix}${navy}</div></div></div>`;
}
const brandText = `<div><div class="bt"><span class="nm">Sandhill</span><span class="ver">0.1.0</span></div><div class="tag">Elegance in discovery.</div></div>`;
function places(id) {
  // all three show icon.png: the navy tile with the 1024 drawing
  const icon = (px) => tile(id, "dark", { px, older: true });
  return `<div class="sx start"><div class="brand">${icon(44)}${brandText}</div></div>` +
    `<div class="sx quitwrap"><div class="quit"><div class="qrow">${icon(40)}<span class="qt">Quit Sandhill?</span></div><div class="qm">Nothing is running in the background.</div></div></div>` +
    `<div class="sx side"><div class="sbrand">${icon(62)}<div class="bt"><span class="nm2">Sandhill</span><span class="ver">0.1.0</span></div><div class="tag">Elegance in discovery.</div></div></div>`;
}

// the large view: both tiles, and a close look at the near wing at the 1024 drawing's own size
const hero = `<div class="gx-frame"><div class="hero">` +
  `<figure>${tile(REC, "light", { px: 300 })}<figcaption>Light</figcaption></figure>` +
  `<figure>${tile(REC, "dark", { px: 300 })}<figcaption>Dark</figcaption></figure>` +
  `<figure>${tile(REC, "light", { px: 300, view: closeView(REC, "light", [505, 330], 135), cls: "close", label: "Close up" })}<figcaption>Close up, as large as in the 1024 drawing</figcaption></figure>` +
  `</div></div>`;
const grainView = closeView(REC, "light", [470, 392], 62);
const grainPair = `<div class="gx-frame"><div class="grain">` +
  `<figure>${tile(REC, "light", { px: 280, view: grainView, cls: "close", label: "Flat" })}<figcaption>Flat (the icon)</figcaption></figure>` +
  `<figure>${tile(REC, "light", { px: 280, grain: true, view: closeView(REC, "light", [470, 392], 62, { grain: true }), cls: "close", label: "With the grain" })}<figcaption>With the grain</figcaption></figure>` +
  `</div></div>`;

// ---- the page
const css = readFileSync(join(here, "page.css"), "utf8");
const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="ghostex-page" content="v2">
<title>Sandhill’s crane, flying, from your picture</title>
<style>
${css}</style>
</head>
<body>
<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs><filter id="shadow" x="-10%" y="-10%" width="120%" height="125%"><feDropShadow dx="0" dy="10" stdDeviation="10" flood-color="#000" flood-opacity=".3"/></filter>
  <filter id="softshadow" x="-10%" y="-10%" width="120%" height="125%"><feDropShadow dx="0" dy="8" stdDeviation="9" flood-color="#000" flood-opacity=".18"/></filter>
  <linearGradient id="gOld" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1f3a5f"/><stop offset="1" stop-color="#142844"/></linearGradient>__DEFS__</defs></svg>
<gx-questions submit="Send to the coordinator">
  <header>
    <span class="gx-eyebrow">Sandhill · the crane</span>
    <h1>Sandhill’s crane, flying, from your picture</h1>
    <p class="gx-lede">The crane from your new picture, made into the app’s logo: flying up to the left on one long line from the bill to the toes, the wings raised in a wide V, every feather its own rounded shape in a thin gold line, the teal fading to white towards the tips. Every outline is drawn new; your picture was the guide for the pose, proportions, feathers and colours.</p>
    <div class="gx-chips"><span class="gx-chip"><b>1</b> crane</span><span class="gx-chip"><b>2</b> colourings</span><span class="gx-chip">a small drawing for 64 px and under</span><span class="gx-chip">today’s beside it</span><span class="gx-chip"><b>2</b> questions</span><span class="gx-chip">design only: no app files changed</span></div>
  </header>

  <h2>The new crane</h2>
  <p class="how">In your picture’s colours on the Dock’s white tile (Light) and navy tile (Dark), and a close look at the near wing: long feathers in rows, each over the next, the gold line round every one, and one teal wash under each wing that fades to white at the tips.</p>
  <gx-wide>${hero}</gx-wide>

  <h2>Today’s crane and the new one</h2>
  <div class="gx-grid" style="--gx-grid-min:300px">
    <div class="gx-card"><h3>Today’s crane</h3><p class="how">As the app has it: the Dock tile in Light and Dark, and the 16 px mark.</p>
      <div class="pair">${todayTile("light", 108)}${todayTile("dark", 108)}</div>
      <div class="s16"><svg class="mk-today" viewBox="60 16 950 950" width="16" height="16" role="img" aria-label="Today’s crane"><use href="#cr-today"/></svg>${img(png(readFileSync(join(brand, "small/sandhill-mark-16.svg"), "utf8"), 16), 64, "lt")}${img(png(readFileSync(join(brand, "small/sandhill-mark-16-dark.svg"), "utf8"), 16), 64, "dk")}<span>16 px: real, ×4</span></div></div>
    <div class="gx-card"><h3>The flying crane</h3><p class="how">In your picture’s colours; at 64 px and under, the small drawing.</p>
      ${pair(REC)}
      ${s16(REC)}</div>
  </div>

  <h2>1. Is this the crane?</h2>
  <div class="gx-options" style="--gx-option-min:300px">
    <section data-question="${Q_CRANE}" data-choice="Yes, build it">
      <span class="gx-ribbon">Recommended</span>
      <h3>A. Yes, build it</h3>
      <p class="how">This drawing becomes the Dock icon, the Start page’s, Quit card’s and Settings sidebar’s icon and the brand files, in the colouring you pick below.</p>
    </section>
    <section data-question="${Q_CRANE}" data-choice="Close, but change something">
      <h3>B. Close, but change something</h3>
      <p class="how">Say what in the note: for example the feathers, the teal, the weight of the gold lines, or the crane mirrored to fly right, as today’s does.</p>
    </section>
  </div>
  <gx-question tag="${Q_CRANE}" title="The flying crane: is this the logo, or close but with changes?">
    <p>Recommended: yes. It keeps what makes your picture: the one line from bill to toes, the layered feathers in thin gold lines and the teal fading to white. If something should change, pick “Close” and say what in the note; a second round can follow.</p>
    <gx-choice value="Yes, build it" recommended>Yes, build it</gx-choice>
    <gx-choice value="Close, but change something">Close, but change something</gx-choice>
  </gx-question>

  <h2>2. The colouring</h2>
  <p class="how">The same drawing in two colourings, on the Dock’s white tile (Light) and navy tile (Dark; older macOS uses a navy tile too). The tiles stay as settled.</p>
  <div class="gx-options" style="--gx-option-min:300px">
    ${OPTIONS.map(({ id, letter, choice }) => `<section data-question="${Q_COLOUR}" data-choice="${choice}">${id === REC ? '<span class="gx-ribbon">Recommended</span>' : ""}
      <h3>${letter}. ${choice}</h3>
      <p class="how">${{
        picture: "As in your picture: a white crane in thin gold lines, a deep teal fading to white on the wings and down the neck, a red crown, a golden bill, near-black legs.",
        sandhill: "Sandhill’s settled colours on the same drawing: navy lines in place of gold, Sandhill’s lighter teal, its red for the crown, a navy bill and legs (a light slate on the navy tile).",
      }[id]}</p>
      ${pair(id)}
      ${s16(id)}
    </section>`).join("\n    ")}
  </div>
  <gx-question tag="${Q_COLOUR}" title="The flying crane’s colours: your picture’s gold and teal, or Sandhill’s navy and teal?">
    <p>Recommended: A, your picture’s colours. The gold lines and the deep teal fading to white are what give your picture its quality; with navy lines the crane looks more like a drawing than a painting. B is a little crisper at the smallest sizes. Choosing A changes a settled decision (<code>docs/decisions/look.md</code>: a navy crane with a teal feather and a red crown on white): the logo becomes white, gold and teal with the red crown, and its teal is your picture’s deeper teal, not Sandhill’s.</p>
    ${OPTIONS.map(({ id, choice }) => `<gx-choice value="${choice}"${id === REC ? " recommended" : ""}>${choice}</gx-choice>`).join("\n    ")}
  </gx-question>

  <h2>Every place, for each colouring</h2>
  <p class="how">The Dock tiles at 1024, 128 and 32 in Light, Dark and on older macOS; the small drawing at 16, 24 and 32; the Start page, the Quit card and the Settings sidebar. Pixel pictures are drawn at their real size and enlarged without smoothing. The small marks and the app’s surfaces follow this page’s Light and Dark switch.</p>
  <gx-wide><gx-tabs>
    ${OPTIONS.map(({ id, letter, choice }) => `<section data-tab="${letter}. ${choice}">
    <h3>Dock icon</h3>
    <p class="how">macOS 26 and later draws the one drawing at every size, so its 32 px is the full crane made small: the gold lines fade out and the crane is paler on the white tile. Older macOS takes its 16 and 32 px from the small drawing.</p>
    ${dockTable(id)}
    <h3>The small drawing (16, 24 and 32)</h3>
    <p class="how">For 64 px and under: the same flying crane with fewer, broader feathers, no thin lines, a solid gold edge, a larger crown and one line for the legs.</p>
    ${smallRow(id)}
    <h3>Start page, Quit card and the Settings window</h3>
    <p class="how">All three show <code>icon.png</code>, the navy tile with the full drawing: the Start page at 44 points, the Quit card at 40 and the foot of the Settings window’s sidebar at 62.</p>
    <div class="gx-frame"><div class="places">${places(id)}</div></div>
  </section>`).join("\n    ")}
  </gx-tabs></gx-wide>

  <h2>The fine grain</h2>
  <p class="how">Your picture has a fine grain over its colours. I tried it: it shows only when the icon is drawn large, about 512 px and up; at 256 px and under, where the Dock draws it, it disappears. It would also have to be baked into the icon’s pictures, since it is a texture rather than shapes. So the icon is drawn flat. Shown here at twice the 1024 drawing’s size.</p>
  <gx-wide>${grainPair}</gx-wide>

  <h2>What building it changes</h2>
  <div class="gx-callout">
    <ul class="why">
      <li><b>The drawing’s source:</b> the outlines, gold lines and teal washes are written by the code in <code>docs/design/ui/brand/flying/</code>. Building moves it in beside <code>docs/design/ui/brand/build.py</code> (or into it), and the rejected rounds (<code>picture/</code>, <code>redraw/</code> and their pages) are cleared.</li>
      <li><b>macOS 26 and later:</b> <code>app/assets/icon/Sandhill.icon</code> gets new layers in place of today’s three one-colour shapes (crane, feather, crown). The gold lines are drawn as strokes and become filled shapes; the teal washes are gradients, so the white, teal and gold go in as layers in their own colours, with the tile white in Light and navy in Dark as today. <code>make.mjs</code> then compiles <code>Assets.car</code>. In the tinted and clear looks macOS draws the icon from its brightness, so the white crane stays light and the teal and gold become darker tints of the user’s colour.</li>
      <li><b>Older macOS:</b> <code>source.svg</code> (the drawing on the navy tile) and <code>source-small.svg</code> (the small drawing), then <code>icon.icns</code> (16 and 32 px from the small drawing) and <code>app/assets/brand/icon.png</code>, which the Start page, the Quit card and the Settings sidebar show.</li>
      <li><b>The brand files <code>build.py</code> writes:</b> <code>crane/</code>, <code>small/</code>, <code>app-icon/</code> and their PNGs, and the brand README and its boards.</li>
      <li><b>docs/decisions/look.md:</b> the crane entry records the flying crane and these answers; with your picture’s colours, its settled colours change. No Rust code changes; the app takes the new pictures at its next build. The grain is not built.</li>
    </ul>
  </div>
</gx-questions>
</body>
</html>
`.replace("__DEFS__", () => defs);
writeFileSync(join(brand, "crane-flying-page.html"), html);
console.log(`page: ${(html.length / 1024).toFixed(0)} KiB`);
