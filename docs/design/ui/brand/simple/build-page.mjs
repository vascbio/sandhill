// Builds the drawings of the simple crane and their Live page (design step
// only):
//
//   node docs/design/ui/brand/simple/build-page.mjs
//
// Writes simple/svg/ (each level on the Dock tiles and alone) and
// ../crane-simple-page.html. Needs rsvg-convert for the pixel previews. It
// changes no app file and none of the generated brand files; build.py stays
// as it is until a drawing is chosen.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { LEVELS, TILES, NAVY, WHITE } from "./colours.mjs";
import { art, shapeDefs, place, tileSVG, markSVG } from "./render.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const brand = join(here, "..");
const app = join(brand, "..", "..", "..", "..", "app");
const r2 = (v) => Math.round(v * 100) / 100;

const REC = "simplest";
const OPTIONS = [
  { id: "simpler", letter: "A", choice: "Simpler" },
  { id: "simplest", letter: "B", choice: "Simplest" },
];
const Q_WHICH = "Q572", Q_WHITE = "Q573";
const SPAN = 730;
const TEAL = "#67B7A4", RED = "#FC6A5D";

// ---- the outlines once, then each level's colouring of them once, as <use>
let defs = shapeDefs((i) => `P${i}`);
const BOX = {};
function variant(level, tile, { pure = false } = {}) {
  const key = `${level}-${tile}${pure ? "-pure" : ""}`;
  if (!BOX[key]) {
    const a = art({ level, tile, pure, prefix: key, shapes: (i) => `P${i}` });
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
const [sk, st, sr] = todaysPaths("small/sandhill-mark-32.svg");
defs += `<g id="cr-today-small"><path style="fill:var(--k)" d="${sk}"/><path style="fill:var(--t)" d="${st}"/><path style="fill:var(--r)" d="${sr}"/></g>`;
const t16 = todaysPaths("small/sandhill-mark-16.svg");
// the 16 px mark has no feather: the crane and its crown
defs += `<g id="cr-today-16"><path style="fill:var(--k)" d="${t16[0]}"/><path style="fill:var(--r)" d="${t16[1]}"/></g>`;

// ---- pictures: inline SVG (the browser draws them) for 40 px and up, pixels for 32 and under
function tile(level, kind, { px, older = false, pure = false, label } = {}) {
  const key = variant(level, older ? "dark" : kind, { pure });
  const { s, tx, ty } = place(BOX[key], SPAN);
  const fill = older ? "url(#gOld)" : TILES[kind];
  return `<svg class="tile" viewBox="0 0 1024 1024" width="${px}" height="${px}" role="img" aria-label="${label || LEVELS[level].name}">` +
    `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#${older ? "shadow" : "softshadow"})"/>` +
    `<rect x="100" y="100" width="824" height="824" rx="185" fill="${fill}"/>` +
    `<g transform="translate(${r2(tx)} ${r2(ty)}) scale(${r2(s * 1e4) / 1e4})"><use href="#v-${key}"/></g></svg>`;
}
/** The crane alone, following this page's Light and Dark switch. */
function mark(level, px) {
  const one = (kind, cls) => {
    const key = variant(level, kind);
    const [x0, y0, x1, y1] = BOX[key];
    const side = Math.max(x1 - x0, y1 - y0) * 1.06;
    const vb = [(x0 + x1) / 2 - side / 2, (y0 + y1) / 2 - side / 2, side, side].map(r2).join(" ");
    return `<svg class="mk ${cls}" viewBox="${vb}" width="${px}" height="${px}" role="img" aria-label="${LEVELS[level].name}"><use href="#v-${key}"/></svg>`;
  };
  return one("dark", "dk") + one("light", "lt");
}
const TODAY_PLACE = { s: 0.7, x: 535, y: 491 };
function todayTile(kind, px, { older = false } = {}) {
  const { s } = TODAY_PLACE, tx = 512 - TODAY_PLACE.x * s, ty = 512 - TODAY_PLACE.y * s;
  const vars = kind === "light" && !older ? `--k:${NAVY};--t:${TEAL};--r:${RED}` : `--k:${WHITE};--t:${TEAL};--r:${RED}`;
  const fill = older ? "url(#gOld)" : TILES[kind];
  return `<svg class="tile" viewBox="0 0 1024 1024" width="${px}" height="${px}" style="${vars}" role="img" aria-label="Today’s crane">` +
    `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#${older ? "shadow" : "softshadow"})"/><rect x="100" y="100" width="824" height="824" rx="185" fill="${fill}"/>` +
    `<g transform="translate(${r2(tx)} ${r2(ty)}) scale(${s})"><use href="#cr-today"/></g></svg>`;
}
function todayMark(px) {
  const g = px <= 16 ? "cr-today-16" : "cr-today-small";
  return `<svg class="mk-today" viewBox="60 16 950 950" width="${px}" height="${px}" role="img" aria-label="Today’s crane"><use href="#${g}"/></svg>`;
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
// the Dock tile as pixels: one drawing at every size, on macOS 26 and on older macOS alike
const pxTile = (level, kind, px, { older = false, pure = false } = {}) =>
  png(tileSVG({ level, tile: older ? "dark" : kind, pure }, { older, shadow: false, span: SPAN }), px);
const pxMark = (level, kind, px) => png(markSVG({ level, tile: kind }, { pad: 0.06 }), px);
// today's, as the app draws it: the large drawing on macOS 26; older macOS's 16 and 32 from source-small.svg
function todaySVG(kind) {
  const { s } = TODAY_PLACE, tx = 512 - TODAY_PLACE.x * s, ty = 512 - TODAY_PLACE.y * s;
  const k = kind === "light" ? NAVY : WHITE;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><rect x="100" y="100" width="824" height="824" rx="185" fill="${TILES[kind]}"/>` +
    `<g transform="translate(${r2(tx)} ${r2(ty)}) scale(${s})"><path fill="${k}" d="${tk}"/><path fill="${TEAL}" d="${tt}"/><path fill="${RED}" d="${tr}"/></g></svg>`;
}
const pxToday = (kind, px, { older = false } = {}) =>
  png(older ? readFileSync(join(app, "assets", "icon", px <= 32 ? "source-small.svg" : "source.svg"), "utf8") : todaySVG(kind), px);
const pxTodayMark = (kind, px) => {
  const file = px <= 16 ? (kind === "dark" ? "small/sandhill-mark-16-dark.svg" : "small/sandhill-mark-16.svg") : `small/sandhill-mark-${px}.svg`;
  let svg = readFileSync(join(brand, file), "utf8");
  if (kind === "dark" && px > 16) svg = svg.replaceAll(`fill="${NAVY}"`, `fill="${WHITE}"`);
  return png(svg, px);
};

// ---- drawings written out as files (the sources the page shows)
const svgDir = join(here, "svg");
mkdirSync(svgDir, { recursive: true });
for (const { id } of OPTIONS) {
  const out = (name, text) => writeFileSync(join(svgDir, `crane-${id}-${name}.svg`), text);
  out("alone-light", markSVG({ level: id, tile: "light" }));
  out("alone-dark", markSVG({ level: id, tile: "dark" }));
  out("tile-light", tileSVG({ level: id, tile: "light" }, { shadow: false }));
  out("tile-light-pure-white", tileSVG({ level: id, tile: "light", pure: true }, { shadow: false }));
  out("tile-dark", tileSVG({ level: id, tile: "dark" }, { shadow: false }));
  out("tile-older-macos", tileSVG({ level: id, tile: "dark" }, { older: true, shadow: false }));
}

// ---- the page's parts
const pair = (level, px = 108) => `<div class="pair">${tile(level, "light", { px })}${tile(level, "dark", { px })}</div>`;

/** One row of the size-by-size table: the 1024 drawing, 128, 32 and 16, each small size real and enlarged. */
function cmpRow(title, sub, { big, mid, p32, p16 }) {
  return `<div class="dk-l"><b>${title}</b><small>${sub}</small></div>` +
    `<div class="dk-c">${big}</div><div class="dk-c">${mid}</div>` +
    `<div class="dk-c">${img(p32, 32)}${img(p32, 128)}</div>` +
    `<div class="dk-c">${img(p16, 16)}${img(p16, 64)}</div>`;
}
function cmpTable(kind) {
  const older = kind === "older";
  const k = older ? "dark" : kind;
  const head = `<div></div><div class="dk-h">1024 drawing</div><div class="dk-h">128</div><div class="dk-h">32, and ×4</div><div class="dk-h">16, and ×4</div>`;
  const today = cmpRow("Today’s", older ? "16 and 32 from its small drawing" : "the app now", {
    big: todayTile(k, 150, { older }), mid: todayTile(k, 128, { older }), p32: pxToday(k, 32, { older }), p16: pxToday(k, 16, { older }),
  });
  const rows = OPTIONS.map(({ id, letter, choice }) => cmpRow(`${letter}. ${choice}`, "one drawing at every size", {
    big: tile(id, k, { px: 150, older }), mid: tile(id, k, { px: 128, older }), p32: pxTile(id, k, 32, { older }), p16: pxTile(id, k, 16, { older }),
  }));
  return `<div class="gx-frame"><div class="cmp">${head}${today}${rows.join("")}</div></div>`;
}

function dockTable(level) {
  const row = (title, sub, kind, older) =>
    `<div class="dk-l"><b>${title}</b><small>${sub}</small></div>` +
    `<div class="dk-c">${tile(level, kind, { px: 168, older })}</div>` +
    `<div class="dk-c">${tile(level, kind, { px: 128, older })}</div>` +
    `<div class="dk-c"><span class="real">${img(pxTile(level, kind, 32, { older }), 32)}</span>${img(pxTile(level, kind, 32, { older }), 128)}</div>`;
  return `<div class="gx-frame"><div class="dock"><div></div><div class="dk-h">1024 drawing</div><div class="dk-h">128</div><div class="dk-h">32, and its pixels ×4</div>` +
    row("Light", "macOS 26 and later", "light", false) + row("Dark", "macOS 26 and later", "dark", false) +
    row("Older macOS", "icon.icns, navy", "dark", true) + `</div></div>`;
}
function todayDockTable() {
  const row = (title, sub, kind, older) =>
    `<div class="dk-l"><b>${title}</b><small>${sub}</small></div>` +
    `<div class="dk-c">${todayTile(kind, 168, { older })}</div>` +
    `<div class="dk-c">${todayTile(kind, 128, { older })}</div>` +
    `<div class="dk-c"><span class="real">${img(pxToday(kind, 32, { older }), 32)}</span>${img(pxToday(kind, 32, { older }), 128)}</div>`;
  return `<div class="gx-frame"><div class="dock"><div></div><div class="dk-h">1024 drawing</div><div class="dk-h">128</div><div class="dk-h">32, and its pixels ×4</div>` +
    row("Light", "macOS 26 and later", "light", false) + row("Dark", "macOS 26 and later", "dark", false) +
    row("Older macOS", "icon.icns, navy; 32 from its small drawing", "dark", true) + `</div></div>`;
}
function smallRow(level) {
  const real = [16, 24, 32].map((px) => `<figure>${level ? mark(level, px) : todayMark(px)}<figcaption>${px}</figcaption></figure>`).join("");
  const pix = [[16, 4], [24, 4], [32, 3]].map(([px, k]) => {
    const lt = level ? pxMark(level, "light", px) : pxTodayMark("light", px);
    const dk = level ? pxMark(level, "dark", px) : pxTodayMark("dark", px);
    return `<figure>${img(lt, px * k, "lt")}${img(dk, px * k, "dk")}<figcaption>${px} px, pixels ×${k}</figcaption></figure>`;
  }).join("");
  return `<div class="gx-frame"><div class="sx small"><div class="real-row">${real}</div><div class="pix-row">${pix}</div></div></div>`;
}
const brandText = `<div><div class="bt"><span class="nm">Sandhill</span><span class="ver">0.1.0</span></div><div class="tag">Elegance in discovery.</div></div>`;
function places(level) {
  // all three show icon.png: the navy tile with the 1024 drawing
  const icon = (px) => (level ? tile(level, "dark", { px, older: true }) : todayTile("dark", px, { older: true }));
  return `<div class="sx start"><div class="brand">${icon(44)}${brandText}</div></div>` +
    `<div class="sx quitwrap"><div class="quit"><div class="qrow">${icon(40)}<span class="qt">Quit Sandhill?</span></div><div class="qm">Nothing is running in the background.</div></div></div>` +
    `<div class="sx side"><div class="sbrand">${icon(62)}<div class="bt"><span class="nm2">Sandhill</span><span class="ver">0.1.0</span></div><div class="tag">Elegance in discovery.</div></div></div>`;
}
function everyPlace(level, letter, choice) {
  const name = level ? `${letter}. ${choice}` : "Today’s crane";
  return `<section data-tab="${name}">
    <h3>Dock icon</h3>
    <p class="how">${level
      ? "One drawing at every size, so the 32 px is the same crane made small, here and on older macOS."
      : "macOS 26 and later draws today’s one drawing at every size; older macOS takes its 16 and 32 px from a small drawing."}</p>
    ${level ? dockTable(level) : todayDockTable()}
    <h3>The crane alone (16, 24 and 32)</h3>
    <p class="how">${level
      ? "The same drawing again, with no tile: in Light its white is the pale grey-teal, in Dark pure white."
      : "Today’s small mark: one leg, a larger crown, no feather at 16 px."}</p>
    ${smallRow(level)}
    <h3>Start page, Quit card and the Settings window</h3>
    <p class="how">All three show <code>icon.png</code>, the navy tile with the drawing: the Start page at 44 points, the Quit card at 40 and the foot of the Settings window’s sidebar at 62.</p>
    <div class="gx-frame"><div class="places">${places(level)}</div></div>
  </section>`;
}

// the large view: each level on both tiles
const hero = `<div class="gx-frame"><div class="hero">` +
  OPTIONS.map(({ id, letter, choice }) =>
    `<figure>${tile(id, "light", { px: 232 })}<figcaption><b>${letter}. ${choice}</b> · Light</figcaption></figure>` +
    `<figure>${tile(id, "dark", { px: 232 })}<figcaption><b>${letter}. ${choice}</b> · Dark</figcaption></figure>`).join("") +
  `</div></div>`;

// the white on the white tile, two ways, for the recommended level
const whites = (pure) => `<div class="whites">${tile(REC, "light", { px: 128, pure })}${img(pxTile(REC, "light", 32, { pure }), 32)}${img(pxTile(REC, "light", 32, { pure }), 128)}</div>`;

// ---- the page
const css = readFileSync(join(here, "page.css"), "utf8");
const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="ghostex-page" content="v2">
<title>Sandhill’s crane, made simple</title>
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
    <h1>Sandhill’s crane, made simple</h1>
    <p class="gx-lede">Your picture’s flying crane again, drawn as a few large shapes for the app icon: the one line from bill to toes, the wings raised in a V, white, teal, the red crown and the golden bill. Two levels of simple, so you can pick how far to go. One drawing serves every size, from the 1024 Dock tile down to 16 px.</p>
    <div class="gx-chips"><span class="gx-chip"><b>2</b> levels</span><span class="gx-chip">one drawing for every size</span><span class="gx-chip">today’s beside them</span><span class="gx-chip"><b>2</b> questions</span><span class="gx-chip">design only: no app files changed</span></div>
  </header>

  <h2>The two levels</h2>
  <p class="how"><b>A. Simpler:</b> each wing is four long feathers along its back, long fingers at its tip (four on the near wing, three on the far one) and the white over their roots; one soft teal fade per wing, from deep teal by the body to pale teal at the tips, and one thin gold edge round the white of each wing. <b>B. Simplest:</b> the same shapes in solid colours, with no lines and no fades: white body and wings, teal wing feathers, a teal neck, the red crown, the golden bill and dark legs. On the white tile the crane’s white is a pale grey-teal so the bird shows (question 2); on the navy tile the legs are grey-teal so they don’t vanish.</p>
  <gx-wide>${hero}</gx-wide>

  <h2>Size by size, beside today’s crane</h2>
  <p class="how">Today’s crane and the two levels at the Dock’s sizes. Pixel pictures are drawn at their real size and enlarged without smoothing. Today’s solid navy crane is still the boldest at 16 px; of the new two, Simplest reads more clearly at 32 and 16, because its wing tips stay solid teal where Simpler’s fade to pale.</p>
  <gx-wide><gx-tabs>
    <section data-tab="Light (white tile)">${cmpTable("light")}</section>
    <section data-tab="Dark (navy tile)">${cmpTable("dark")}</section>
    <section data-tab="Older macOS">${cmpTable("older")}</section>
  </gx-tabs></gx-wide>

  <h2>1. Which one?</h2>
  <div class="gx-options" style="--gx-option-min:260px">
    ${OPTIONS.map(({ id, letter, choice }) => `<section data-question="${Q_WHICH}" data-choice="${choice}">${id === REC ? '<span class="gx-ribbon">Recommended</span>' : ""}
      <h3>${letter}. ${choice}</h3>
      <p class="how">${{
        simpler: "Big feathers, one soft teal fade on each wing and a thin gold edge round the white. Closest to your picture’s gold lines and shading; paler at 32 px on the white tile.",
        simplest: "The same shapes in solid colours: no lines, no fades. Clearest at 32 and 16 px, and the easiest to build, as one solid colour per layer like today’s icon.",
      }[id]}</p>
      ${pair(id)}
    </section>`).join("\n    ")}
    <section data-question="${Q_WHICH}" data-choice="Still not right">
      <h3>C. Still not right</h3>
      <p class="how">Say what in the note: for example simpler still, a different pose, the crane mirrored to fly right as today’s does, or fewer colours.</p>
    </section>
  </div>
  <gx-question tag="${Q_WHICH}" title="The simple crane: Simpler, Simplest, or still not right?">
    <p>Recommended: B, Simplest. You found the last two too complex, and both were pale at 32 px on the white tile; Simplest has the fewest parts and reads most clearly at 32 and 16 px. Its gold is only in the bill. If you miss the gold lines, A keeps one thin gold edge on each wing.</p>
    <gx-choice value="Simplest" recommended>Simplest</gx-choice>
    <gx-choice value="Simpler">Simpler</gx-choice>
    <gx-choice value="Still not right">Still not right</gx-choice>
  </gx-question>

  <h2>2. The crane’s white on the white tile</h2>
  <p class="how">In Light the Dock tile is white (<code>#F5F5F7</code>) and the crane is white too, so at 32 px only its teal, red and gold show. A pale grey-teal white, like the soft shading in your picture, lets the whole bird show. Each look below is Simplest at 128 px and at 32 px (real, then ×4); Simpler works the same way. In Dark the crane stays pure white on navy.</p>
  <div class="gx-options" style="--gx-option-min:260px">
    <section data-question="${Q_WHITE}" data-choice="Pale grey-teal on the white tile">
      <span class="gx-ribbon">Recommended</span>
      <h3>A. Pale grey-teal on the white tile</h3>
      <p class="how">The crane’s white is <code>#DCE6E5</code> in Light only. The body and wings show against the tile at 128 and 32 px; at 16 px the crane is a soft teal-grey bird.</p>
      ${whites(false)}
    </section>
    <section data-question="${Q_WHITE}" data-choice="Pure white, as in your picture">
      <h3>B. Pure white, as in your picture</h3>
      <p class="how">The crane is pure white in Light too. It looks closest to your picture up close, but on the white tile only the teal, red, gold and legs show.</p>
      ${whites(true)}
    </section>
    <section data-question="${Q_WHITE}" data-choice="Navy tile in Light too">
      <h3>C. Navy tile in Light too</h3>
      <p class="how">The Dock tile stays navy in both looks, as on older macOS, and the crane stays pure white. This changes a settled decision (<code>docs/decisions/look.md</code>: a white tile in Light).</p>
      <div class="whites">${tile(REC, "dark", { px: 128 })}${img(pxTile(REC, "dark", 32), 32)}${img(pxTile(REC, "dark", 32), 128)}</div>
    </section>
  </div>
  <gx-question tag="${Q_WHITE}" title="The crane on the white Light tile: pale grey-teal white, pure white, or a navy tile?">
    <p>Recommended: A. It keeps the white tile you chose for Light and lets the whole crane show at 32 px; up close it reads as a white bird with soft shading. B is truer to your picture but faint on the white tile. C is the clearest but changes the settled Light tile.</p>
    <gx-choice value="Pale grey-teal on the white tile" recommended>Pale grey-teal on the white tile</gx-choice>
    <gx-choice value="Pure white, as in your picture">Pure white, as in your picture</gx-choice>
    <gx-choice value="Navy tile in Light too">Navy tile in Light too</gx-choice>
  </gx-question>

  <h2>Every place</h2>
  <p class="how">The Dock tiles at 1024, 128 and 32 in Light, Dark and on older macOS; the crane alone at 16, 24 and 32; the Start page, the Quit card and the Settings sidebar. The crane alone and the app’s surfaces follow this page’s Light and Dark switch. The last tab is today’s crane in the same places.</p>
  <gx-wide><gx-tabs>
    ${OPTIONS.map(({ id, letter, choice }) => everyPlace(id, letter, choice)).join("\n    ")}
    ${everyPlace(null)}
  </gx-tabs></gx-wide>

  <h2>What building it changes</h2>
  <div class="gx-callout">
    <ul class="why">
      <li><b>The drawing’s source:</b> the outlines and colours are written by the code in <code>docs/design/ui/brand/simple/</code>. Building moves it in beside <code>docs/design/ui/brand/build.py</code> (or into it), and the rejected rounds (<code>picture/</code>, <code>redraw/</code>, <code>flying/</code> and their pages) are cleared.</li>
      <li><b>macOS 26 and later:</b> <code>app/assets/icon/Sandhill.icon</code> gets new layers in place of today’s three (crane, feather, crown). Simplest is solid colours only, so it goes in as today’s does: one layer per colour (the white, the eye’s white ring, three teals, the red, the bill, the pupil and the legs), with a Light and a Dark colour where they differ (the white, the legs) and the tile white in Light and navy in Dark. Simpler’s teal fades and gold edges would go in as the drawing’s own colours, which Icon Composer has not been tried with. <code>make.mjs</code> then compiles <code>Assets.car</code>.</li>
      <li><b>Older macOS:</b> <code>source.svg</code> and <code>source-small.svg</code> both get the one drawing on the navy tile, so <code>make.mjs</code> needs no change; then <code>icon.icns</code> and <code>app/assets/brand/icon.png</code>, which the Start page, the Quit card and the Settings sidebar show.</li>
      <li><b>The brand files <code>build.py</code> writes:</b> <code>crane/</code> (the menu bar’s black template becomes the new crane’s outline), <code>small/</code>, <code>app-icon/</code> and their PNGs, and the brand README and its boards.</li>
      <li><b>docs/decisions/look.md:</b> the crane entry records the new crane and these answers. Its colours become your picture’s white, teal, red and gold in place of the navy crane with a teal feather. No Rust code changes; the app takes the new pictures at its next build.</li>
    </ul>
  </div>
</gx-questions>
</body>
</html>
`.replace("__DEFS__", () => defs);
writeFileSync(join(brand, "crane-simple-page.html"), html);
console.log(`page: ${(html.length / 1024).toFixed(0)} KiB`);
