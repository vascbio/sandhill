// Builds the crane redraw's drawings and its Live page (design step only):
//
//   node docs/design/ui/brand/redraw/build-page.mjs
//
// Writes redraw/svg/ (each option as a mark, a small mark, the three Dock
// tiles and the menu bar template) and ../crane-redraw-page.html. Needs
// rsvg-convert for the pixel previews. It changes no app file and none of
// the generated brand files; build.py stays as it is until an option is chosen.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { POSES } from "./poses.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const brand = join(here, "..");
const NAVY = "#142844", WHITE = "#F5F5F7", TEAL = "#67B7A4", RED = "#FC6A5D";

// ---- today's crane, from the files build.py wrote (not redrawn)
function todaysPaths(file) {
  const svg = readFileSync(join(brand, file), "utf8");
  return [...svg.matchAll(/<path fill="([^"]+)" d="([^"]+)"\/>/g)].map((m) => m[2]);
}
const [tCrane, tFeather, tCrown] = todaysPaths("crane/sandhill-crane-on-light.svg");
const [tsCrane, tsFeather, tsCrown] = todaysPaths("small/sandhill-mark-32.svg");

const OPTIONS = [
  { id: "today", letter: "", name: "Today’s crane", large: { crane: [tCrane], feather: [tFeather], cheek: [], crown: [tCrown] },
    small: { crane: [tsCrane], feather: [tsFeather], cheek: [], crown: [tsCrown] }, today: true },
  ...Object.entries(POSES).map(([id, p], i) => ({ id, letter: "ABCD"[i], ...p })),
];

// ---- a tight box around the drawn curves (sampled), for placing each pose
function bounds(ds) {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  const ext = ([x, y]) => { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); };
  for (const d of ds) {
    const tok = d.match(/[MLCZ]|-?\d*\.?\d+/gi);
    let i = 0, cmd = "M", cur = [0, 0], start = [0, 0];
    const num = () => +tok[i++];
    while (i < tok.length) {
      if (/^[MLCZ]$/i.test(tok[i])) { cmd = tok[i++].toUpperCase(); if (cmd === "Z") { cur = start; continue; } }
      if (cmd === "M") { cur = start = [num(), num()]; ext(cur); cmd = "L"; }
      else if (cmd === "L") { cur = [num(), num()]; ext(cur); }
      else if (cmd === "C") {
        const p1 = [num(), num()], p2 = [num(), num()], p3 = [num(), num()];
        for (let s = 1; s <= 24; s++) {
          const t = s / 24, u = 1 - t;
          ext([u * u * u * cur[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t * t * t * p3[0],
            u * u * u * cur[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t * t * t * p3[1]]);
        }
        cur = p3;
      } else i++;
    }
  }
  return [x0, y0, x1, y1];
}

// Where each drawing sits: a square box around it (marks), and a transform
// onto Apple's 1024 grid with its 824 tile (Dock). Today's keeps build.py's.
for (const o of OPTIONS) {
  for (const size of ["large", "small"]) {
    const p = o[size];
    const all = [...p.crane, ...p.crown];
    const [x0, y0, x1, y1] = bounds(all);
    const side = Math.max(x1 - x0, y1 - y0) * 1.04;
    const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
    p.box = [cx - side / 2, cy - side / 2, side, side];
    if (o.today) {
      const s = size === "large" ? 0.7 : 0.78;
      p.tile = { s, tx: 512 - 535 * s, ty: 512 - 491 * s };
      p.box = [60, 16, 950, 950];
    } else if (o.id === "d") {
      // The head is a portrait: its neck runs off the tile's bottom edge.
      const s = (size === "large" ? 610 : 700) / (x1 - x0);
      p.tile = { s, tx: 512 - cx * s, ty: (size === "large" ? 235 : 190) - y0 * s, clip: true };
    } else {
      const target = size === "large" ? 680 : 740;
      const s = target / Math.max(x1 - x0, y1 - y0);
      p.tile = { s, tx: 512 - cx * s, ty: 512 - cy * s };
    }
  }
}

// ---- drawing
const r2 = (v) => Math.round(v * 100) / 100;
const COLOURS = {
  light: { k: NAVY, t: TEAL, w: WHITE, r: RED },
  dark: { k: WHITE, t: TEAL, w: WHITE, r: RED },
  black: { k: "#000", t: "#000", w: "#000", r: "#000" },
};
/** The layers with fixed colours (for files and pixel renders). */
function layers(p, c, { feather = true } = {}) {
  const one = (fill, ds) => ds.filter(Boolean).map((d) => `<path fill="${fill}" fill-rule="evenodd" d="${d}"/>`).join("");
  return one(c.k, p.crane) + (feather ? one(c.t, p.feather) : "") + one(c.w, p.cheek) + one(c.r, p.crown);
}
/** The layers coloured by CSS variables, for the page's shared drawings. */
function varLayers(p) {
  const one = (v, ds) => ds.filter(Boolean).map((d) => `<path style="fill:var(--${v});fill-rule:evenodd" d="${d}"/>`).join("");
  return one("k", p.crane) + one("t", p.feather) + one("w", p.cheek) + one("r", p.crown);
}
const tileRect = (kind, ids = "") => {
  if (kind === "light") return `<rect x="100" y="100" width="824" height="824" rx="185" fill="${WHITE}"${ids}/>`;
  if (kind === "dark") return `<rect x="100" y="100" width="824" height="824" rx="185" fill="${NAVY}"${ids}/>`;
  return `<rect x="100" y="100" width="824" height="824" rx="185" fill="url(#gOld)"${ids}/>`;
};
const SHADOW = '<filter id="shadow" x="-10%" y="-10%" width="120%" height="125%"><feDropShadow dx="0" dy="10" stdDeviation="10" flood-color="#000" flood-opacity=".3"/></filter>';
const CLIP = '<clipPath id="tileclip"><rect x="100" y="100" width="824" height="824" rx="185"/></clipPath>';
const OLD_GRAD = '<linearGradient id="gOld" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1f3a5f"/><stop offset="1" stop-color="#142844"/></linearGradient>';
const tileColours = { light: COLOURS.light, dark: COLOURS.dark, old: COLOURS.dark };

/** A standalone Dock tile (1024 grid): light and dark as macOS 26 draws them (flat), old as icon.icns. */
function tileSVG(o, kind, size = "large", { teal = true } = {}) {
  const p = o[size];
  const c = { ...tileColours[kind] };
  if (!teal) c.t = c.k;
  const { s, tx, ty } = p.tile;
  const shadow = `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#shadow)"/>`;
  const g = `<g transform="translate(${r2(tx)} ${r2(ty)}) scale(${r2(s * 10000) / 10000})">${layers(p, c, { feather: size === "large" })}</g>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs>${SHADOW}${OLD_GRAD}${p.tile.clip ? CLIP : ""}</defs>${shadow}${tileRect(kind)}` +
    (p.tile.clip ? `<g clip-path="url(#tileclip)">${g}</g>` : g) + `</svg>\n`;
}
/** A standalone mark on transparent: navy (light), white (dark) or black (the menu bar template). */
function markSVG(o, colours, size = "large", px = null, { feather = true } = {}) {
  const p = o[size];
  const wh = px ? ` width="${px}" height="${px}"` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${p.box.map(r2).join(" ")}"${wh}>${layers(p, colours, { feather })}</svg>\n`;
}

// ---- files: the options' drawings, as sources to review (today's stay where they are)
const svgDir = join(here, "svg");
mkdirSync(svgDir, { recursive: true });
for (const o of OPTIONS.filter((o) => !o.today)) {
  const f = (name, text) => writeFileSync(join(svgDir, `crane-${o.id}-${name}.svg`), text);
  f("on-light", markSVG(o, COLOURS.light));
  f("on-dark", markSVG(o, COLOURS.dark));
  f("small", markSVG(o, COLOURS.light, "small", 32, { feather: false }));
  f("tile-light", tileSVG(o, "light"));
  f("tile-dark", tileSVG(o, "dark"));
  f("tile-older-macos", tileSVG(o, "old"));
  f("tile-older-macos-small", tileSVG(o, "old", "small"));
  f("template", markSVG(o, COLOURS.black, "small", 18, { feather: false }));
}

// ---- pixel renders (rsvg-convert, through a pipe), as data URIs
function png(svg, px) {
  const out = execFileSync("rsvg-convert", ["-w", String(px), "-h", String(px)], { input: svg.replace(/ width="\d+" height="\d+"/, "") });
  return "data:image/png;base64," + out.toString("base64");
}
const PX = {};
for (const o of OPTIONS) {
  PX[o.id] = {};
  for (const [kind] of Object.entries(tileColours)) PX[o.id][`tile-${kind}-32`] = png(tileSVG(o, kind, "small"), 32);
  for (const px of [16, 24, 32]) {
    PX[o.id][`mark-light-${px}`] = png(markSVG(o, COLOURS.light, "small", null, { feather: px > 16 && o.today }), px);
    PX[o.id][`mark-dark-${px}`] = png(markSVG(o, COLOURS.dark, "small", null, { feather: px > 16 && o.today }), px);
  }
  PX[o.id]["template-black-18"] = png(markSVG(o, COLOURS.black, "small"), 18);
  PX[o.id]["template-white-18"] = png(markSVG(o, { k: "#fff", t: "#fff", w: "#fff", r: "#fff" }, "small"), 18);
}

// ---- the page's shared drawings: each pose once, coloured where it is used
const defs = OPTIONS.map((o) => ["large", "small"].map((size) => `<g id="cr-${o.id}-${size}">${varLayers(o[size])}</g>`).join("")).join("");
const use = (o, size, place) => {
  const p = o[size];
  if (place === "tile") {
    const g = `<g transform="translate(${r2(p.tile.tx)} ${r2(p.tile.ty)}) scale(${r2(p.tile.s * 10000) / 10000})"><use href="#cr-${o.id}-${size}"/></g>`;
    return p.tile.clip ? `<g clip-path="url(#tileclip)">${g}</g>` : g;
  }
  return `<use href="#cr-${o.id}-${size}"/>`;
};
const vars = (c, { teal = true, feather = true } = {}) => `--k:${c.k};--t:${teal && feather ? c.t : c.k};--w:${c.w};--r:${c.r}`;
/** A Dock tile on the page at `px` CSS pixels. */
function tile(o, kind, px, { size = "large", teal = true, label = "" } = {}) {
  const c = tileColours[kind];
  const sh = kind === "old" ? `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#shadow)"/>` : `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#softshadow)"/>`;
  return `<svg class="tile" viewBox="0 0 1024 1024" width="${px}" height="${px}" style="${vars(c, { teal, feather: size === "large" })}" role="img" aria-label="${label || o.name}">${sh}${tileRect(kind)}${use(o, size, "tile")}</svg>`;
}
/** A mark on the page in the page's theme colour (navy in Light, white in Dark). */
function mark(o, px, { size = "small", teal = true, feather = true } = {}) {
  const p = o[size];
  return `<svg class="mk" viewBox="${p.box.map(r2).join(" ")}" width="${px}" height="${px}" style="--t:${teal && feather ? TEAL : "var(--k)"}" role="img" aria-label="${o.name}">${use(o, size)}</svg>`;
}
const pix = (o, key, px, k = 4, cls = "") => `<img class="px ${cls}" src="${PX[o.id][key]}" width="${px * k}" height="${px * k}" alt="">`;

const A = OPTIONS.find((o) => o.id === "a");
const D = OPTIONS.find((o) => o.id === "d");
const TODAY = OPTIONS[0];

// ---- page parts
function dockTable(o) {
  const row = (kind, name, note) => `<div class="dk-l"><b>${name}</b><small>${note}</small></div>` +
    `<div class="dk-c">${tile(o, kind, 168)}</div><div class="dk-c">${tile(o, kind, 128)}</div>` +
    `<div class="dk-c"><span class="real">${tile(o, kind, 32, { size: "small" })}</span>${pix(o, `tile-${kind}-32`, 32, 4)}</div>`;
  return `<div class="dock"><div></div><div class="dk-h">1024 drawing</div><div class="dk-h">128</div><div class="dk-h">32, and its pixels ×4</div>` +
    row("light", "Light", "macOS 26 and later") + row("dark", "Dark", "macOS 26 and later") + row("old", "Older macOS", "icon.icns, navy") + `</div>`;
}
function smallMarks(o) {
  const pxs = [16, 24, 32];
  const today = o.today;
  return `<div class="sx small"><div class="real-row">${pxs.map((px) => `<figure>${mark(o, px, { feather: today && px > 16 })}<figcaption>${px}</figcaption></figure>`).join("")}</div>` +
    `<div class="pix-row">${pxs.map((px) => `<figure>${pix(o, `mark-light-${px}`, px, px === 32 ? 3 : 4, "lt")}${pix(o, `mark-dark-${px}`, px, px === 32 ? 3 : 4, "dk")}<figcaption>${px} px, pixels ×${px === 32 ? 3 : 4}</figcaption></figure>`).join("")}</div></div>`;
}
function startPage(o, { follow = false } = {}) {
  const icon = (px) => follow
    ? `<span class="lt">${tile(o, "light", px)}</span><span class="dk">${tile(o, "old", px)}</span>`
    : tile(o, "old", px);
  return `<div class="sx start"><div class="brand">${icon(44)}<div><div class="bt"><span class="nm">Sandhill</span><span class="ver">0.1.0</span></div><div class="tag">Elegance in discovery.</div></div></div></div>`;
}
function quitCard(o) {
  return `<div class="sx quitwrap"><div class="quit"><div class="qrow">${tile(o, "old", 40)}<span class="qt">Quit Sandhill?</span></div><div class="qm">Nothing is running in the background.</div></div></div>`;
}
function settingsSidebar(o) {
  return `<div class="sx side"><div class="sbrand">${tile(o, "old", 62)}<div class="bt"><span class="nm2">Sandhill</span><span class="ver">0.1.0</span></div><div class="tag">Elegance in discovery.</div></div></div>`;
}
function menuBar(o) {
  return `<div class="mbars"><div class="mbar light"><span class="sp"></span>${pix(o, "template-black-18", 18, 1)}<span class="sp2"></span></div>` +
    `<div class="mbar dark"><span class="sp"></span>${pix(o, "template-white-18", 18, 1)}<span class="sp2"></span></div>` +
    `<div class="mbig">${pix(o, "template-black-18", 18, 4, "lt")}${pix(o, "template-white-18", 18, 4, "dk")}</div></div>`;
}
function detail(o) {
  return `<section data-tab="${o.today ? "Today" : `${o.letter}. ${o.name}`}">
    <h3>Dock icon</h3>
    <div class="gx-frame">${dockTable(o)}</div>
    <h3>Small mark (16, 24 and 32)</h3>
    <div class="gx-frame">${smallMarks(o)}</div>
    <h3>Start page, Quit card and the Settings window</h3>
    <p class="how">All three show <code>icon.png</code>, the navy tile: the Start page at 44 points, the Quit card at 40 and the foot of the Settings window’s sidebar at 62.</p>
    <div class="gx-frame"><div class="places">${startPage(o)}${quitCard(o)}${settingsSidebar(o)}</div></div>
    <h3>Menu bar template (18 points)</h3>
    <p class="how">Black on clear; macOS colours it. The file exists, but no menu bar item uses it today.</p>
    <div class="gx-frame">${menuBar(o)}</div>
  </section>`;
}
function optionCard(o, how, rec = false) {
  return `<section data-question="Q549" data-choice="${o.letter}. ${o.name}">
      ${rec ? '<span class="gx-ribbon">Recommended</span>' : ""}
      <h3>${o.letter}. ${o.name}</h3>
      <p class="how">${how}</p>
      <div class="pair">${tile(o, "light", 108)}${tile(o, "dark", 108)}</div>
      <div class="s16">${mark(o, 16)}${pix(o, "mark-light-16", 16, 4, "lt")}${pix(o, "mark-dark-16", 16, 4, "dk")}<span>16 px: real, ×4</span></div>
    </section>`;
}

const HOW = {
  a: "Neck straight out in front, legs straight out behind, the heavy body level between them. One broad wing raised, its outer feathers spread like fingers. Closest to today’s crane flying right.",
  b: "The same straight line, caught mid-stroke: the far wing up behind the body, the near wing swept down in front. Both wings show their full breadth and fingers.",
  c: "A tall crane standing, neck up, the drooping “bustle” over the tail, long legs. The most like a field-guide portrait; taller than wide.",
  d: "Only the head and neck: red bare skin on the forehead and crown, the eye at its edge, the pale cheek and throat, the dagger bill. Biggest red at small sizes.",
};

const page = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="ghostex-page" content="v2">
<title>Sandhill’s crane redrawn: four options</title>
<style>
  .how { margin: 2px 0 10px; font-size: 14px; line-height: 1.5; color: var(--gx-muted); }
  .how b { color: var(--gx-fg); font-weight: 600; }
  .why { margin: 0; padding-left: 18px; } .why li { margin: 4px 0; }
  .lt { display: none !important; }
  [data-gx-theme=light] .dk { display: none !important; }
  [data-gx-theme=light] .lt { display: inline-block !important; }
  svg.tile { display: block; flex: none; }
  img.px { image-rendering: pixelated; image-rendering: crisp-edges; display: block; flex: none; }
  .pair { display: flex; gap: 6px; justify-content: center; margin: 4px 0 8px; }
  .s16 { display: flex; align-items: center; gap: 12px; justify-content: center; font-size: 12px; color: var(--gx-muted); }
  .s16 span { min-width: 0; }
  .s16 img.px { border-radius: 4px; }
  /* marks follow the page: navy in Light, white in Dark */
  svg.mk { --k: ${WHITE}; --w: ${WHITE}; --r: ${RED}; display: block; flex: none; }
  [data-gx-theme=light] svg.mk { --k: ${NAVY}; }
  .today { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 300px), 1fr)); gap: 14px; align-items: center; }
  .today .pair { justify-content: flex-start; }
  .today .s16 { justify-content: flex-start; }

  /* The Dock table: three tiles at three sizes */
  .dock { width: 640px; display: grid; grid-template-columns: 104px 176px 136px 1fr; gap: 10px 12px; align-items: center; }
  .dk-h { font-size: 12px; color: var(--gx-muted); }
  .dk-l b { display: block; font-size: 14px; color: var(--gx-fg); font-weight: 600; } .dk-l small { font-size: 12px; color: var(--gx-muted); }
  .dk-c { display: flex; align-items: center; gap: 14px; }
  .dk-c .real { display: inline-flex; flex: none; }

  /* Sandhill's own surfaces, as look.rs gives them (dark first, light under the switch) */
  .sx { --bg: #1e1e1e; --text: #fafafa; --mu: #a3a3a3; --line: #262626; --float: #1c1c1c;
    --fsh: 0 0 0 .5px rgba(0,0,0,.85), 0 12px 32px rgba(0,0,0,.5); --fedge: rgba(255,255,255,.09);
    color: var(--text); font: 14px/19px -apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", system-ui, sans-serif; text-align: left; }
  [data-gx-theme=light] .sx { --bg: #ffffff; --text: #0a0a0a; --mu: #737373; --line: #e5e5e5; --float: #ffffff;
    --fsh: 0 0 0 .5px rgba(0,0,0,.05), 0 12px 32px rgba(10,10,10,.14); --fedge: rgba(0,0,0,.08); }
  .sx.small { width: max-content; display: flex; gap: 28px; align-items: flex-end; padding: 16px 18px; border-radius: 10px; background: var(--bg); box-shadow: 0 0 0 1px var(--line); }
  .sx.small figure { margin: 0; display: flex; flex-direction: column; align-items: center; gap: 6px; }
  .sx.small figcaption { font-size: 12px; color: var(--mu); white-space: nowrap; }
  .real-row { display: flex; gap: 18px; align-items: flex-end; }
  .pix-row { display: flex; gap: 18px; align-items: flex-end; }
  .places { width: max-content; display: flex; gap: 16px; align-items: flex-end; }
  .sx.side { --side: #2b2b2d; width: 260px; height: 200px; display: flex; flex-direction: column; justify-content: flex-end; border-radius: 10px 0 0 10px; background: var(--side); box-shadow: inset -1px 0 0 var(--line), 0 0 0 1px var(--line); }
  [data-gx-theme=light] .sx.side { --side: #ececee; }
  .sbrand { padding: 20px; display: flex; flex-direction: column; align-items: center; gap: 6px; }
  .sbrand .bt { display: flex; align-items: flex-end; gap: 5px; }
  .sbrand .nm2 { font-weight: 600; }
  .sbrand .ver, .sbrand .tag { color: var(--mu); } .sbrand .tag { font-size: 12px; line-height: 16px; }
  .sx.start { width: 300px; padding: 28px; border-radius: 10px; background: var(--bg); box-shadow: 0 0 0 1px var(--line); }
  .brand { display: flex; align-items: center; gap: 12px; }
  .brand .bt { display: flex; align-items: flex-end; gap: 5px; }
  .brand .nm { font-size: 17px; line-height: 22px; font-weight: 600; }
  .brand .ver { font-size: 13px; line-height: 18px; color: var(--mu); }
  .brand .tag { font-size: 12px; line-height: 16px; color: var(--mu); }
  .sx.quitwrap { width: 344px; padding: 14px 0; display: flex; justify-content: center; border-radius: 10px; background: color-mix(in srgb, var(--bg) 70%, #000 30%); box-shadow: 0 0 0 1px var(--line); }
  .quit { width: 300px; padding: 20px; border-radius: 12px; background: var(--float); box-shadow: var(--fsh); display: flex; flex-direction: column; gap: 12px; }
  .qrow { display: flex; align-items: center; gap: 8px; }
  .qt { font-size: 17px; line-height: 22px; font-weight: 600; }
  .qm { color: var(--mu); }
  .mbars { width: 520px; display: flex; gap: 14px; align-items: center; }
  .mbar { width: 150px; height: 24px; border-radius: 6px; display: flex; align-items: center; gap: 10px; padding: 0 10px; }
  .mbar.light { background: #ececec; box-shadow: 0 0 0 1px rgba(0,0,0,.08); }
  .mbar.dark { background: #2b2b2b; box-shadow: 0 0 0 1px rgba(255,255,255,.08); }
  .mbar .sp { flex: 1; } .mbar .sp2 { width: 24px; height: 6px; border-radius: 3px; background: rgba(128,128,128,.35); }
  .mbig img { border-radius: 6px; background: var(--gx-surface); }
  .cmp { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
  .cmp .s16 { justify-content: flex-start; }
  .opt-small { display: flex; gap: 14px; align-items: flex-end; flex-wrap: wrap; }
  .opt-small figure { margin: 0; display: flex; flex-direction: column; align-items: center; gap: 4px; font-size: 12px; color: var(--gx-muted); }
</style>
</head>
<body>
<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs>${SHADOW}
  <filter id="softshadow" x="-10%" y="-10%" width="120%" height="125%"><feDropShadow dx="0" dy="8" stdDeviation="9" flood-color="#000" flood-opacity=".18"/></filter>
  ${OLD_GRAD}${CLIP}${defs}</defs></svg>
<gx-questions submit="Send to the coordinator">
  <header>
    <span class="gx-eyebrow">Sandhill · the crane</span>
    <h1>Sandhill’s crane redrawn: four options</h1>
    <p class="gx-lede">Today’s logo reads as a mosquito: two narrow wings straight up, two hairline legs, a needle beak, a small body. These four are drawn from what makes a sandhill crane: neck and legs held straight in flight, broad wings with fingered tips, a heavy body, a dagger bill, red bare skin on the forehead and crown, pale cheeks, and the bustle when it stands.</p>
    <div class="gx-chips"><span class="gx-chip"><b>4</b> options</span><span class="gx-chip">today’s beside them</span><span class="gx-chip"><b>4</b> questions</span><span class="gx-chip">navy, teal, red on white</span><span class="gx-chip">design only: no app files changed</span></div>
  </header>

  <h2>Today’s crane</h2>
  <div class="gx-card today">
    <div><p class="how">For comparison, as the app has it: the Dock tiles in Light and Dark, and the 16 px mark.</p>
    <div class="pair">${tile(TODAY, "light", 116)}${tile(TODAY, "dark", 116)}</div></div>
    <div class="s16">${mark(TODAY, 16)}${pix(TODAY, "mark-light-16", 16, 4, "lt")}${pix(TODAY, "mark-dark-16", 16, 4, "dk")}<span>16 px, real and ×4</span></div>
  </div>

  <h2>Four cranes</h2>
  <gx-wide><div class="gx-options" style="--gx-option-min:260px">
    ${optionCard(OPTIONS[1], HOW.a, true)}
    ${optionCard(OPTIONS[2], HOW.b)}
    ${optionCard(OPTIONS[3], HOW.c)}
    ${optionCard(OPTIONS[4], HOW.d)}
  </div></gx-wide>
  <gx-question tag="Q549" title="The crane: which drawing should Sandhill use?">
    <p>Each tab below shows one option everywhere the crane appears. Recommended: A. It is the plainest sandhill in flight (the straight neck and legs, the broad fingered wing), it keeps today’s crane flying right, and it still reads as a bird at 16 px. C is the strongest field-guide likeness but loses the bustle at 16 px; B is busier at small sizes; D gives the biggest red but no longer shows the bird. A mix is welcome in the note (for example A’s wing on C).</p>
    <gx-choice value="A. ${OPTIONS[1].name}" recommended>A. ${OPTIONS[1].name}</gx-choice>
    <gx-choice value="B. ${OPTIONS[2].name}">B. ${OPTIONS[2].name}</gx-choice>
    <gx-choice value="C. ${OPTIONS[3].name}">C. ${OPTIONS[3].name}</gx-choice>
    <gx-choice value="D. ${OPTIONS[4].name}">D. ${OPTIONS[4].name}</gx-choice>
  </gx-question>

  <h2>Every place, for each option</h2>
  <p class="how">The Dock tiles at 1024, 128 and 32 (32 and under use the small drawing), the small mark, the Start page and Quit card, and the menu bar template. Pixel pictures are rendered at their real size and enlarged without smoothing. The Start page and the small marks follow this page’s Light and Dark switch.</p>
  <gx-wide><gx-tabs>
    ${OPTIONS.slice(1).map(detail).join("\n    ")}
    ${detail(TODAY)}
  </gx-tabs></gx-wide>

  <h2>The teal feather</h2>
  <p class="how">The decision keeps a teal feather. A real crane has none, so the new drawings put it where a feather band would be: along the wing’s inner feathers (A, B) or the folded wing (C). D has no wing, so it has no teal. Shown with A; the small drawings (64 px and under) leave the teal out either way.</p>
  <gx-wide><div class="gx-options" style="--gx-option-min:300px">
    <section data-question="Q550" data-choice="keep teal">
      <span class="gx-ribbon">Recommended</span>
      <h3>A. Keep the teal band</h3>
      <p class="how">Navy, teal and red, as the decision names them, on white.</p>
      <div class="pair">${tile(A, "light", 140)}${tile(A, "dark", 140)}</div>
    </section>
    <section data-question="Q550" data-choice="no teal">
      <h3>B. No teal</h3>
      <p class="how">Navy and red only (white in Dark). Plainer and truer to the bird.</p>
      <div class="pair">${tile(A, "light", 140, { teal: false })}${tile(A, "dark", 140, { teal: false })}</div>
    </section>
  </div></gx-wide>
  <gx-question tag="Q550" title="The teal feather: keep it on the new crane?">
    <p>Recommended: keep it. It is the palette’s teal (the file icons’ and Xcode’s), and the band sits on the wing like a feather, not as a separate leaf. Without it the crane is plainer and the change in docs/decisions/look.md would also drop the teal.</p>
    <gx-choice value="keep teal" recommended>A. Keep the teal band</gx-choice>
    <gx-choice value="no teal">B. No teal</gx-choice>
  </gx-question>

  <h2>The smallest sizes</h2>
  <p class="how">At 64 px and under every option uses a thicker drawing of itself: wider neck and legs, three or fewer fingers, a bigger red and no cheek or teal. The other way is to use D’s head there whatever the large crane is. Shown with A.</p>
  <gx-wide><div class="gx-options" style="--gx-option-min:300px">
    <section data-question="Q551" data-choice="same crane">
      <span class="gx-ribbon">Recommended</span>
      <h3>A. The same crane, drawn thicker</h3>
      <p class="how">One bird everywhere, from the Dock to 16 px.</p>
      <div class="opt-small">${[16, 24, 32].map((px) => `<figure>${pix(A, `mark-light-${px}`, px, 3, "lt")}${pix(A, `mark-dark-${px}`, px, 3, "dk")}${px} px</figure>`).join("")}</div>
    </section>
    <section data-question="Q551" data-choice="head at small sizes">
      <h3>B. D’s head at 64 px and under</h3>
      <p class="how">The most red at 16 px, but a different picture from the Dock’s.</p>
      <div class="opt-small">${[16, 24, 32].map((px) => `<figure>${pix(D, `mark-light-${px}`, px, 3, "lt")}${pix(D, `mark-dark-${px}`, px, 3, "dk")}${px} px</figure>`).join("")}</div>
    </section>
  </div></gx-wide>
  <gx-question tag="Q551" title="The small mark (64 px and under): the same crane, or only its head?">
    <p>Recommended: the same crane, drawn thicker, so the Dock and the small sizes show one bird. If you pick D above, both are the head.</p>
    <gx-choice value="same crane" recommended>A. The same crane, drawn thicker</gx-choice>
    <gx-choice value="head at small sizes">B. D’s head at 64 px and under</gx-choice>
  </gx-question>

  <h2>The Start page’s icon</h2>
  <p class="how">The Dock follows the theme on macOS 26, but the Start page, the Quit card and the Settings sidebar always show the navy tile (<code>app/assets/brand/icon.png</code>). Switch this page to Light to see the difference. Shown with A.</p>
  <gx-wide><div class="gx-options" style="--gx-option-min:440px">
    <section data-question="Q552" data-choice="navy always">
      <span class="gx-ribbon">Recommended</span>
      <h3>A. The navy tile in both themes</h3>
      <p class="how">As today: one picture, always clear on a white page.</p>
      <div class="gx-frame">${startPage(A)}</div>
    </section>
    <section data-question="Q552" data-choice="follow the theme">
      <h3>B. Follow the theme, as the Dock does</h3>
      <p class="how">The white tile in Light, the navy one in Dark. Needs a second picture in the app.</p>
      <div class="gx-frame">${startPage(A, { follow: true })}</div>
    </section>
  </div></gx-wide>
  <gx-question tag="Q552" title="The Start page, Quit card and Settings sidebar: keep the navy tile, or follow the theme like the Dock?">
    <p>Recommended: keep the navy tile. On a white page the white tile is faint, and one picture is simpler. Following the theme matches the Dock on macOS 26.</p>
    <gx-choice value="navy always" recommended>A. The navy tile in both themes</gx-choice>
    <gx-choice value="follow the theme">B. Follow the theme, as the Dock does</gx-choice>
  </gx-question>

  <h2>What building the chosen crane changes</h2>
  <div class="gx-callout">
    <ul class="why">
      <li><b>docs/design/ui/brand/build.py:</b> the chosen crane’s paths replace today’s (wings, body, legs, feather, crown), with a new white cheek layer; its seven shapes become four layers (crane, feather, cheek, crown). The eye is a hole in the red, so the head shows through. Every shape is a plain path (no masks), as Icon Composer needs; D’s neck, cropped by the tile in these drawings, would be cut at the tile’s edge.</li>
      <li><b>The brand files it writes:</b> crane/ (light, dark, clear, one-colour, template), small/ (16 to 64), app-icon/ and their PNGs; the README and its boards.</li>
      <li><b>macOS 26 and later:</b> <code>app/assets/icon/Sandhill.icon</code> gets the new crane and a fourth layer for the cheek (white; it disappears into the white crane in Dark and tinted looks), then <code>make.mjs</code> compiles <code>Assets.car</code>.</li>
      <li><b>Older macOS:</b> <code>source.svg</code> and <code>source-small.svg</code>, then <code>icon.icns</code> (16 and 32 from the small drawing) and <code>app/assets/brand/icon.png</code>, which the Start page, the Quit card and the Settings sidebar show.</li>
      <li><b>Linux:</b> the package renders the same <code>source.svg</code> and <code>source-small.svg</code>, so it follows without changes.</li>
      <li><b>docs/decisions/look.md:</b> the crane entry records the new drawing and the answers to these questions. No Rust code changes; the app takes the new pictures at its next build.</li>
    </ul>
  </div>
</gx-questions>
</body>
</html>
`;
writeFileSync(join(brand, "crane-redraw-page.html"), page);
console.log("page:", (page.length / 1024).toFixed(0), "KiB;", OPTIONS.length - 1, "options drawn into", svgDir);
