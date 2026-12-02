// Builds the drawings of the crane from the reference picture and their Live
// page (design step only):
//
//   node docs/design/ui/brand/picture/build-page.mjs
//
// Writes picture/svg/ (each colouring as a Dock tile in light, dark and for
// older macOS, the mark on clear, the small marks and the menu bar
// template) and ../crane-from-picture-page.html. Needs rsvg-convert for the
// pixel previews. It changes no app file and none of the generated brand
// files; build.py stays as it is until a drawing is chosen.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { crane, ORDER } from "./crane.mjs";
import { bbox } from "./geometry.mjs";
import { COLOURINGS, TILES, NAVY, WHITE, TEAL, RED } from "./colours.mjs";
import { tileSVG, markSVG, place, gapWidth, edgeWidth, MIRROR_X } from "./render.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const brand = join(here, "..");
const r2 = (v) => Math.round(v * 100) / 100;

// ---- the recommendations, used wherever the page shows one version
const REC = { colouring: "picture", style: "brush", small: "bust", facing: "left" };
const OPTIONS = [
  { id: "picture", letter: "A", choice: "Your picture’s colours" },
  { id: "sandhill", letter: "B", choice: "A grey sandhill crane" },
  { id: "settled", letter: "C", choice: "Navy, teal and red: teal on the wing" },
  { id: "settledPlumes", letter: "D", choice: "Navy, teal and red: teal plumes" },
];

// ---- the drawing, once per style and size, coloured by CSS variables
const KINDS = [["brush", "large"], ["flat", "large"], ["flat", "bust"], ["flat", "whole"]];
const GAP_PARTS = [...new Set(Object.values(COLOURINGS).flatMap((c) => [...(c.light.gap || []), ...(c.dark.gap || [])]))];
const EDGE_PARTS = [...new Set(Object.values(COLOURINGS).flatMap((c) => [...(c.light.edge?.parts || []), ...(c.dark.edge?.parts || [])]))];
const BOX = {};
let defs = "";
for (const [style, size] of KINDS) {
  const P = crane({ style, size });
  const k = `${style}-${size}`;
  BOX[k] = bbox(Object.values(P).flat());
  let uses = "";
  for (const part of ORDER) {
    if (!P[part]) continue;
    defs += `<g id="g-${k}-${part}">${P[part].map((d) => `<path d="${d}"/>`).join("")}</g>`;
    if (GAP_PARTS.includes(part)) uses += `<use href="#g-${k}-${part}" class="gap" style="stroke-width:${gapWidth(size)}"/>`;
    if (EDGE_PARTS.includes(part)) uses += `<use href="#g-${k}-${part}" class="edge" style="fill:var(--e-${part},none);stroke:var(--e-${part},none);stroke-width:${edgeWidth(size)}"/>`;
    uses += `<use href="#g-${k}-${part}" style="fill:var(--c-${part},none)"/>`;
  }
  defs += `<g id="cr-${k}" fill-rule="evenodd">${uses}</g>`;
}

// today's crane, from the files build.py wrote (not redrawn)
function todaysPaths(file) {
  const svg = readFileSync(join(brand, file), "utf8");
  return [...svg.matchAll(/<path fill="([^"]+)" d="([^"]+)"\/>/g)].map((m) => m[2]);
}
const today = todaysPaths("crane/sandhill-crane-on-light.svg");
const todaySmall = todaysPaths("small/sandhill-mark-32.svg");
const todayG = (id, [k, t, r]) => `<g id="${id}"><path style="fill:var(--k)" d="${k}"/><path style="fill:var(--t)" d="${t}"/><path style="fill:var(--r)" d="${r}"/></g>`;
defs += todayG("cr-today-large", today) + todayG("cr-today-small", todaySmall);

// ---- colours as CSS: one class per colouring and tile, and one that follows the page's theme
const vars = (c, bg) => ORDER.map((p) => `--c-${p}:${c[p] ?? "none"}`).join(";") + `;--gap:${c.gap ? bg : "none"};` +
  EDGE_PARTS.map((p) => `--e-${p}:${c.edge?.parts.includes(p) ? c.edge.colour : "none"}`).join(";");
let colourCSS = "";
for (const [id, c] of Object.entries(COLOURINGS)) {
  colourCSS += `.k-${id}-light{${vars(c.light, WHITE)}}\n.k-${id}-dark{${vars(c.dark, NAVY)}}\n`;
  // marks on Sandhill's own surfaces: the dark colouring in Dark, the light one in Light
  colourCSS += `.kf-${id}{${vars(c.dark, "#1e1e1e")}}\n[data-gx-theme=light] .kf-${id}{${vars(c.light, "#ffffff")}}\n`;
}

// ---- pictures: inline SVG for the large sizes (the browser draws them), pixels for 32 px and under
function placed(style, size, facing, span) {
  let box = BOX[`${style}-${size}`];
  if (facing === "right") box = [MIRROR_X - box[2], box[1], MIRROR_X - box[0], box[3]];
  const { s, tx, ty } = place(box, span);
  const flip = facing === "right" ? `<g transform="translate(${MIRROR_X} 0) scale(-1 1)">` : "<g>";
  return { open: `<g transform="translate(${r2(tx)} ${r2(ty)}) scale(${r2(s * 1e4) / 1e4})">${flip}`, close: "</g></g>" };
}
function tile(id, tileKind, { px, style = REC.style, size = "large", facing = REC.facing, older = false, label, cls = "", view = "0 0 1024 1024" } = {}) {
  const { open, close } = placed(style, size, facing, size === "large" ? 740 : 800);
  const fill = older ? "url(#gOld)" : TILES[tileKind];
  const k = older ? `k-${id}-dark` : `k-${id}-${tileKind}`;
  return `<svg class="tile ${k} ${cls}" viewBox="${view}" width="${px}" height="${px}" role="img" aria-label="${label || COLOURINGS[id].name}">` +
    `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#${older ? "shadow" : "softshadow"})"/>` +
    `<rect x="100" y="100" width="824" height="824" rx="185" fill="${fill}"/>${open}<use href="#cr-${style}-${size}"/>${close}</svg>`;
}
function mark(id, { px, size = REC.small, facing = REC.facing, cls = "" } = {}) {
  let [x0, y0, x1, y1] = BOX[`flat-${size}`];
  if (facing === "right") [x0, x1] = [MIRROR_X - x1, MIRROR_X - x0];
  const side = Math.max(x1 - x0, y1 - y0) * 1.04;
  const vb = [(x0 + x1) / 2 - side / 2, (y0 + y1) / 2 - side / 2, side, side].map(r2).join(" ");
  const flip = facing === "right" ? `<g transform="translate(${MIRROR_X} 0) scale(-1 1)">` : "<g>";
  return `<svg class="mk kf-${id} ${cls}" viewBox="${vb}" width="${px}" height="${px}" role="img" aria-label="${COLOURINGS[id].name}">${flip}<use href="#cr-flat-${size}"/></g></svg>`;
}
function todayTile(tileKind, px, { older = false } = {}) {
  const s = 0.7, tx = 512 - 535 * s, ty = 512 - 491 * s;
  const st = tileKind === "light" && !older ? `--k:${NAVY};--t:${TEAL};--r:${RED}` : `--k:${WHITE};--t:${TEAL};--r:${RED}`;
  const fill = older ? "url(#gOld)" : TILES[tileKind];
  return `<svg class="tile" viewBox="0 0 1024 1024" width="${px}" height="${px}" style="${st}" role="img" aria-label="Today’s crane">` +
    `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#${older ? "shadow" : "softshadow"})"/><rect x="100" y="100" width="824" height="824" rx="185" fill="${fill}"/>` +
    `<g transform="translate(${r2(tx)} ${r2(ty)}) scale(${s})"><use href="#cr-today-large"/></g></svg>`;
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
// pixels: the Dock tile at 32 (small drawing), the mark at 16/24/32 on a theme, the menu bar template
const px32Tile = (id, kind, { size = REC.small, older = false } = {}) =>
  png(tileSVG({ colouring: id, tile: older ? "dark" : kind, style: "flat", size, facing: REC.facing }, { older, shadow: false }), 32);
const pxMark = (id, kind, px, size = REC.small) => {
  const c = COLOURINGS[id][kind];
  const bg = kind === "light" ? "#ffffff" : "#1e1e1e";
  return png(markSVG({ colouring: { ...c, bg }, size, style: "flat", facing: REC.facing }), px);
};
const template = (ink, bar) => {
  const c = Object.fromEntries(ORDER.map((p) => [p, ["haloL", "haloR", "haloP", "haloN", "shaftL", "shaftR", "shade", "neckLight", "cheek", "forehead", "eye", "pupil"].includes(p) ? null : ink]));
  return png(markSVG({ colouring: { ...c, gap: ["covertR", "plumes", "plumes2", "neck", "head", "bill"], bg: bar }, size: REC.small, style: "flat", facing: REC.facing }), 18);
};
const TEMPLATE = { light: template("#000000", "#ececec"), dark: template("#ffffff", "#2b2b2b") };

// ---- drawings written out as files (the sources the page shows)
const svgDir = join(here, "svg");
mkdirSync(svgDir, { recursive: true });
for (const { id } of OPTIONS) {
  const name = id.replace(/[A-Z]/g, (m) => "-" + m.toLowerCase());
  for (const style of ["flat", "brush"]) {
    writeFileSync(join(svgDir, `crane-${name}-${style}-tile-light.svg`), tileSVG({ colouring: id, tile: "light", style }, { shadow: false }));
    writeFileSync(join(svgDir, `crane-${name}-${style}-tile-dark.svg`), tileSVG({ colouring: id, tile: "dark", style }, { shadow: false }));
  }
  for (const size of ["bust", "whole"]) {
    writeFileSync(join(svgDir, `crane-${name}-small-${size}-light.svg`), markSVG({ colouring: id, tile: "light", size }));
    writeFileSync(join(svgDir, `crane-${name}-small-${size}-dark.svg`), markSVG({ colouring: id, tile: "dark", size }));
  }
}

// ---- the page's parts
const pair = (id, { px = 108, style = REC.style, facing = REC.facing } = {}) =>
  `<div class="pair">${tile(id, "light", { px, style, facing })}${tile(id, "dark", { px, style, facing })}</div>`;
const s16 = (id, size = REC.small) =>
  `<div class="s16">${mark(id, { px: 16, size })}${img(pxMark(id, "light", 16, size), 64, "lt")}${img(pxMark(id, "dark", 16, size), 64, "dk")}<span>16 px: real, ×4</span></div>`;

function dockTable(id, { style = REC.style } = {}) {
  const row = (title, sub, kind, older) =>
    `<div class="dk-l"><b>${title}</b><small>${sub}</small></div>` +
    `<div class="dk-c">${tile(id, kind, { px: 168, style, older })}</div>` +
    `<div class="dk-c">${tile(id, kind, { px: 128, style, older })}</div>` +
    `<div class="dk-c"><span class="real">${tile(id, kind, { px: 32, style: "flat", size: REC.small, older })}</span>${img(px32Tile(id, kind, { older }), 128)}</div>`;
  return `<div class="gx-frame"><div class="dock"><div></div><div class="dk-h">1024 drawing</div><div class="dk-h">128</div><div class="dk-h">32, and its pixels ×4</div>` +
    row("Light", "macOS 26 and later", "light", false) + row("Dark", "macOS 26 and later", "dark", false) + row("Older macOS", "icon.icns, navy", "dark", true) + `</div></div>`;
}
function smallRow(id, size = REC.small) {
  const real = [16, 24, 32].map((px) => `<figure>${mark(id, { px, size })}<figcaption>${px}</figcaption></figure>`).join("");
  const pix = [[16, 4], [24, 4], [32, 3]].map(([px, k]) =>
    `<figure>${img(pxMark(id, "light", px, size), px * k, "lt")}${img(pxMark(id, "dark", px, size), px * k, "dk")}<figcaption>${px} px, pixels ×${k}</figcaption></figure>`).join("");
  return `<div class="gx-frame"><div class="sx small"><div class="real-row">${real}</div><div class="pix-row">${pix}</div></div></div>`;
}
const brandText = `<div><div class="bt"><span class="nm">Sandhill</span><span class="ver">0.1.0</span></div><div class="tag">Elegance in discovery.</div></div>`;
function places(id, { follow = false, facing = REC.facing } = {}) {
  // icon.png is the navy tile (older macOS); "follow" shows the white tile in Light
  const icon = (px) => follow
    ? `<span class="dk">${tile(id, "dark", { px, older: true, facing })}</span><span class="lt">${tile(id, "light", { px, facing })}</span>`
    : tile(id, "dark", { px, older: true, facing });
  return `<div class="sx start"><div class="brand">${icon(44)}${brandText}</div></div>` +
    `<div class="sx quitwrap"><div class="quit"><div class="qrow">${icon(40)}<span class="qt">Quit Sandhill?</span></div><div class="qm">Nothing is running in the background.</div></div></div>` +
    `<div class="sx side"><div class="sbrand">${icon(62)}<div class="bt"><span class="nm2">Sandhill</span><span class="ver">0.1.0</span></div><div class="tag">Elegance in discovery.</div></div></div>`;
}
function menuBar() {
  return `<div class="gx-frame"><div class="mbars"><div class="mbar light"><span class="sp"></span>${img(TEMPLATE.light, 18)}<span class="sp2"></span></div>` +
    `<div class="mbar dark"><span class="sp"></span>${img(TEMPLATE.dark, 18)}<span class="sp2"></span></div>` +
    `<div class="mbig">${img(TEMPLATE.light, 72, "lt")}${img(TEMPLATE.dark, 72, "dk")}</div></div></div>`;
}
function smallCompare(size) {
  const rows = ["picture", "settled"].map((id) => {
    const real = [16, 24, 32, 64].map((px) => mark(id, { px, size })).join("");
    return `<div class="cmp"><div class="reals">${real}</div>${img(pxMark(id, "light", 16, size), 64, "lt")}${img(pxMark(id, "dark", 16, size), 64, "dk")}` +
      `${img(px32Tile(id, "light", { size }), 96, "lt")}${img(px32Tile(id, "dark", { size }), 96, "dk")}</div>`;
  }).join("");
  return `<div class="gx-frame"><div class="sx small col">${rows}<div class="cap">16, 24, 32 and 64, real; 16 px pixels ×4; the Dock tile at 32 px, pixels ×3</div></div></div>`;
}
// a close look at the plumes and the near wing, at twice the 1024 drawing's scale
// (the box is in drawing units around the lower neck, the breast, the wing's lowest feathers and the plumes)
function closeUp(id, kind, style) {
  const { s, tx, ty } = place(BOX[`${style}-large`], 740);
  const [cx, cy, half] = [318, 560, 200];
  const view = [tx + (cx - half) * s, ty + (cy - half) * s, 2 * half * s, 2 * half * s].map(r2).join(" ");
  return tile(id, kind, { px: 200, style, view, label: "Close up", cls: "close" });
}

// ---- the page
const css = readFileSync(join(here, "page.css"), "utf8");
const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="ghostex-page" content="v2">
<title>Sandhill’s crane, drawn from your picture</title>
<style>
${css}
${colourCSS}</style>
</head>
<body>
<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs><filter id="shadow" x="-10%" y="-10%" width="120%" height="125%"><feDropShadow dx="0" dy="10" stdDeviation="10" flood-color="#000" flood-opacity=".3"/></filter>
  <filter id="softshadow" x="-10%" y="-10%" width="120%" height="125%"><feDropShadow dx="0" dy="8" stdDeviation="9" flood-color="#000" flood-opacity=".18"/></filter>
  <linearGradient id="gOld" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1f3a5f"/><stop offset="1" stop-color="#142844"/></linearGradient>${defs}</defs></svg>
<gx-questions submit="Send to the coordinator">
  <header>
    <span class="gx-eyebrow">Sandhill · the crane</span>
    <h1>Sandhill’s crane, drawn from your picture</h1>
    <p class="gx-lede">Your picture’s crane made into the app’s logo: standing on one leg, both wings raised with long separate feathers, the S-curved neck, the long bill, the red crown and the drooping plumes. Every line is drawn new; your picture was only the guide for the pose and proportions.</p>
    <div class="gx-chips"><span class="gx-chip"><b>4</b> colourings</span><span class="gx-chip">flat or brush-and-ink</span><span class="gx-chip"><b>2</b> small marks</span><span class="gx-chip">today’s beside it</span><span class="gx-chip"><b>5</b> questions</span><span class="gx-chip">design only: no app files changed</span></div>
  </header>

  <h2>Today’s crane and the new one</h2>
  <div class="gx-grid" style="--gx-grid-min:300px">
    <div class="gx-card"><h3>Today’s crane</h3><p class="how">As the app has it: the Dock tile in Light and Dark, and the 16 px mark.</p>
      <div class="pair">${todayTile("light", 108)}${todayTile("dark", 108)}</div>
      <div class="s16"><svg class="mk-today" viewBox="60 16 950 950" width="16" height="16" role="img" aria-label="Today’s crane"><use href="#cr-today-small"/></svg>${img(png(readFileSync(join(brand, "small/sandhill-mark-16.svg"), "utf8"), 16), 64, "lt")}${img(png(readFileSync(join(brand, "small/sandhill-mark-16-dark.svg"), "utf8"), 16), 64, "dk")}<span>16 px: real, ×4</span></div></div>
    <div class="gx-card"><h3>The crane from your picture</h3><p class="how">With the recommendations below: your picture’s colours, brush-and-ink, and the raised wings and head at 16 px.</p>
      ${pair("picture")}
      ${s16("picture")}</div>
  </div>

  <h2>1. The colouring</h2>
  <p class="how">The same drawing in four colourings, on the Dock’s white tile (Light) and navy tile (Dark; older macOS uses a navy tile too). The tiles stay as settled.</p>
  <gx-wide><div class="gx-options" style="--gx-option-min:250px">
    ${OPTIONS.map(({ id, letter, choice }) => `<section data-question="Q558" data-choice="${choice}">${id === REC.colouring ? '<span class="gx-ribbon">Recommended</span>' : ""}
      <h3>${letter}. ${choice}</h3>
      <p class="how">${{
        picture: "White body, ink-dark neck and plumes, red crown, golden bill and legs, grey ink on the wing feathers. The closest to your picture.",
        sandhill: "Grey all over, darker wing tips, a red forehead and a pale cheek, like the sandhill crane the app is named after. Quieter: the S of the neck shows less.",
        settled: "Sandhill’s settled colours: one navy crane (white on the dark tile), a band of teal feathers on the near wing, the red crown. The clearest at small sizes; the white body and dark neck become one colour.",
        settledPlumes: "The same navy crane with the drooping plumes in teal instead of a band on the wing: a bolder second colour.",
      }[id]}</p>
      ${pair(id)}
      ${s16(id)}
    </section>`).join("\n    ")}
  </div></gx-wide>
  <gx-question tag="Q558" title="The crane’s colours: which colouring should the logo use?">
    <p>Pick one: the crane has one colouring everywhere. Recommended: A, your picture’s colours. You chose this picture, and its white body with the dark S-neck and plumes is what makes it this crane; it also holds up at 16 px. C is the clearest at the smallest sizes and keeps the settled navy, teal and red. Choosing A or B changes that settled decision (<code>docs/decisions/look.md</code>: navy, a teal feather and a red crown), and with A the teal leaves the logo.</p>
    ${OPTIONS.map(({ id, choice }) => `<gx-choice value="${choice}"${id === REC.colouring ? " recommended" : ""}>${choice}</gx-choice>`).join("\n    ")}
  </gx-question>

  <h2>2. Flat or brush-and-ink</h2>
  <p class="how">The same drawing two ways, in your picture’s colours. Each shows the Dock tile in Light and Dark and a close look at the plumes and the near wing.</p>
  <gx-wide><div class="gx-options" style="--gx-option-min:380px">
    <section data-question="Q559" data-choice="Flat">
      <h3>A. Flat</h3>
      <p class="how">Smooth, even shapes, one tone for each part, with the thin ink outline both looks share (around the white parts on the white tile, around the dark ones on navy).</p>
      <div class="trio">${tile("picture", "light", { px: 112, style: "flat" })}${tile("picture", "dark", { px: 112, style: "flat" })}${closeUp("picture", "light", "flat")}</div>
    </section>
    <section data-question="Q559" data-choice="Brush-and-ink">
      <span class="gx-ribbon">Recommended</span>
      <h3>B. Brush-and-ink</h3>
      <p class="how">The same shapes as brush strokes: each feather starts blunt and lifts to a point, its width a little uneven; a paler rim softens the edges of the dark plumes, the neck and the feathers; a darker stroke runs along each long feather; the plumes take two inks.</p>
      <div class="trio">${tile("picture", "light", { px: 112, style: "brush" })}${tile("picture", "dark", { px: 112, style: "brush" })}${closeUp("picture", "light", "brush")}</div>
    </section>
  </div></gx-wide>
  <gx-question tag="Q559" title="The crane’s look: flat, or brush-and-ink?">
    <p>Recommended: brush-and-ink. Up close it has your picture’s ink-painting feel, which flat lacks: feathers that start blunt and lift to a point, uneven widths, a darker stroke along each long feather, two inks in the plumes and soft pale rims. Both are plain shapes with no blur, so the Dock shows the brush look as sharp as the flat one; at 128 px the two look almost the same. With the navy, teal and red colourings there is little difference, since they have no paler inks. The small mark (64 px and under) is flat either way.</p>
    <gx-choice value="Flat">Flat</gx-choice>
    <gx-choice value="Brush-and-ink" recommended>Brush-and-ink</gx-choice>
  </gx-question>

  <h2>3. The small mark (64 px and under)</h2>
  <p class="how">At these sizes a simpler drawing reads better: fewer, broader feathers, a thicker neck and a bigger crown. Shown in your picture’s colours and in navy, teal and red; the marks follow this page’s Light and Dark switch.</p>
  <gx-wide><div class="gx-options" style="--gx-option-min:440px">
    <section data-question="Q560" data-choice="The raised wings and head">
      <span class="gx-ribbon">Recommended</span>
      <h3>A. The raised wings and head</h3>
      <p class="how">Both wings, the S-neck, the head with its red crown and long bill, and the breast. It fills the square, so it is drawn larger.</p>
      ${smallCompare("bust")}
    </section>
    <section data-question="Q560" data-choice="The whole crane, drawn thicker">
      <h3>B. The whole crane, drawn thicker</h3>
      <p class="how">The whole bird on one leg, with five feathers to a wing, five plumes and thicker legs. Taller than wide, so it is drawn smaller.</p>
      ${smallCompare("whole")}
    </section>
  </div></gx-wide>
  <gx-question tag="Q560" title="The small mark: the raised wings and head, or the whole crane?">
    <p>Recommended: the raised wings and head. At 16 px the whole crane is only about 9 pixels wide and its legs become a line; the wings and head use the whole square, so the red crown, the dark neck and both raised wings still show. From 64 px the whole crane reads well too: if you would rather keep the whole bird at 64 and use the wings and head only at 32 and under, say so in the note.</p>
    <gx-choice value="The raised wings and head" recommended>The raised wings and head</gx-choice>
    <gx-choice value="The whole crane, drawn thicker">The whole crane, drawn thicker</gx-choice>
  </gx-question>

  <h2>4. Which way it faces</h2>
  <p class="how">Your picture’s crane faces left; today’s crane flies right. The Start page shows the icon to the left of the name.</p>
  <gx-wide><div class="gx-options" style="--gx-option-min:360px">
    <section data-question="Q561" data-choice="Facing left, as in your picture">
      <span class="gx-ribbon">Recommended</span>
      <h3>A. Facing left, as in your picture</h3>
      <p class="how">The crane as you chose it; on the Start page it faces away from the name.</p>
      <div class="facing">${tile("picture", "light", { px: 108, facing: "left" })}<div class="gx-frame"><div class="sx start sm"><div class="brand">${tile("picture", "dark", { px: 44, older: true, facing: "left" })}${brandText}</div></div></div></div>
    </section>
    <section data-question="Q561" data-choice="Facing right, toward the name">
      <h3>B. Facing right, toward the name</h3>
      <p class="how">Mirrored: it looks toward the name on the Start page, as today’s crane flies right.</p>
      <div class="facing">${tile("picture", "light", { px: 108, facing: "right" })}<div class="gx-frame"><div class="sx start sm"><div class="brand">${tile("picture", "dark", { px: 44, older: true, facing: "right" })}${brandText}</div></div></div></div>
    </section>
  </div></gx-wide>
  <gx-question tag="Q561" title="The crane’s direction: facing left as in your picture, or mirrored to face right?">
    <p>Recommended: facing left, as in your picture, since that is the crane you chose. Mirroring changes nothing else in the drawing.</p>
    <gx-choice value="Facing left, as in your picture" recommended>Facing left, as in your picture</gx-choice>
    <gx-choice value="Facing right, toward the name">Facing right, toward the name</gx-choice>
  </gx-question>

  <h2>Every place, for each colouring</h2>
  <p class="how">With the recommendations above: brush-and-ink, the raised wings and head at 64 px and under (the 32 px tiles and the small marks here), facing left. The Dock tiles at 1024, 128 and 32 in Light, Dark and on older macOS; the small mark; the Start page, the Quit card and the Settings sidebar; the menu bar template. Pixel pictures are rendered at their real size and enlarged without smoothing. The small marks and the Start page follow this page’s Light and Dark switch.</p>
  <gx-wide><gx-tabs>
    ${OPTIONS.map(({ id, letter, choice }) => `<section data-tab="${letter}. ${choice}">
    <h3>Dock icon</h3>
    ${dockTable(id)}
    <h3>Small mark (16, 24 and 32)</h3>
    ${smallRow(id)}
    <h3>Start page, Quit card and the Settings window</h3>
    <p class="how">All three show <code>icon.png</code>, the navy tile: the Start page at 44 points, the Quit card at 40 and the foot of the Settings window’s sidebar at 62.</p>
    <div class="gx-frame"><div class="places">${places(id)}</div></div>
    <h3>Menu bar template (18 points)</h3>
    <p class="how">One colour on clear; macOS colours it. The file exists, but no menu bar item uses it today. It is the same for every colouring.</p>
    ${menuBar()}
  </section>`).join("\n    ")}
  </gx-tabs></gx-wide>

  <h2>5. The Start page’s tile</h2>
  <p class="how">The Dock follows the theme on macOS 26, but the Start page, the Quit card and the Settings sidebar always show the navy tile (<code>app/assets/brand/icon.png</code>). Switch this page to Light to see the difference. Shown with your picture’s colours. It was asked with the first redraw; it is asked again because the new crane bears on it.</p>
  <gx-wide><div class="gx-options" style="--gx-option-min:440px">
    <section data-question="Q562" data-choice="The navy tile in both themes">
      <span class="gx-ribbon">Recommended</span>
      <h3>A. The navy tile in both themes</h3>
      <p class="how">As today: one picture, and the white crane stands out on navy on a white page.</p>
      <div class="gx-frame"><div class="sx start"><div class="brand">${tile("picture", "dark", { px: 44, older: true })}${brandText}</div></div></div>
    </section>
    <section data-question="Q562" data-choice="Follow the theme, as the Dock does">
      <h3>B. Follow the theme, as the Dock does</h3>
      <p class="how">The white tile in Light, the navy one in Dark. Needs a second picture in the app.</p>
      <div class="gx-frame"><div class="sx start"><div class="brand"><span class="dk">${tile("picture", "dark", { px: 44, older: true })}</span><span class="lt">${tile("picture", "light", { px: 44 })}</span>${brandText}</div></div></div>
    </section>
  </div></gx-wide>
  <gx-question tag="Q562" title="The Start page, Quit card and Settings sidebar: keep the navy tile, or follow the theme like the Dock?">
    <p>Recommended: keep the navy tile. The white crane is clearest on navy, and on a white page the white tile would leave a white bird on white. Following the theme matches the Dock on macOS 26.</p>
    <gx-choice value="The navy tile in both themes" recommended>The navy tile in both themes</gx-choice>
    <gx-choice value="Follow the theme, as the Dock does">Follow the theme, as the Dock does</gx-choice>
  </gx-question>

  <h2>What building the chosen crane changes</h2>
  <div class="gx-callout">
    <ul class="why">
      <li><b>docs/design/ui/brand/build.py:</b> the new crane replaces today’s paths. Today’s crane is three layers (crane, feather, crown); the new one is one layer per colour: for your picture’s colours about nine (white body and wings, pale and mid-grey feathers, the paler ink rims, dark neck and plumes, a second plume ink, red crown, gold bill and legs, the eye), for navy, teal and red three (crane, teal, crown) as today. Every shape stays a plain path with one solid fill, no blur or masks, as Icon Composer needs; the thin gaps that keep the navy crane’s neck, wing and plumes apart become real cuts in the shapes.</li>
      <li><b>The brand files it writes:</b> crane/ (light, dark, clear, one-colour, template), small/ (16 to 64), app-icon/ and their PNGs; the brand README and its boards.</li>
      <li><b>macOS 26 and later:</b> <code>app/assets/icon/Sandhill.icon</code> gets the new layers, each with its light, dark and tinted colours, then <code>make.mjs</code> compiles <code>Assets.car</code>. In the tinted and clear looks macOS draws the icon from brightness, so with your picture’s colours the white body and dark neck turn into light and dark tints of the user’s colour.</li>
      <li><b>Older macOS:</b> <code>source.svg</code> and <code>source-small.svg</code>, then <code>icon.icns</code> (16 and 32 from the small drawing) and <code>app/assets/brand/icon.png</code>, which the Start page, the Quit card and the Settings sidebar show.</li>
      <li><b>docs/decisions/look.md:</b> the crane entry records the new drawing and these answers; with your picture’s colours or the grey crane, its settled colours (navy, a teal feather, a red crown) change. No Rust code changes; the app takes the new pictures at its next build.</li>
    </ul>
  </div>
</gx-questions>
</body>
</html>
`;
writeFileSync(join(brand, "crane-from-picture-page.html"), html);
console.log(`page: ${(html.length / 1024).toFixed(0)} KiB`);
