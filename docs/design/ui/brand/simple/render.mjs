// Puts the simple crane together as SVG: a level on a tile, or the crane
// alone. Used by build-page.mjs; nothing here touches the app's files.

import { crane } from "./crane.mjs";
import { bbox } from "./geometry.mjs";
import { LEVELS, TILES, PURE } from "./colours.mjs";

/** Where each wing's soft teal sits: an ellipse (centre, half-length, half-width, angle). */
export const WASHES = {
  nearWash: { c: [330, 400], along: 470, across: 120, angle: -34 },
  farWash: { c: [355, 318], along: 200, across: 70, angle: -96 },
};

/** The gold edge's width, in the drawing's units (an 800 frame). */
export const EDGE = 3;

const r2 = (v) => Math.round(v * 100) / 100;

/**
 * The crane's paths, coloured, with the box around them.
 *   level: "simpler" (a gold edge round the white of each wing) or
 *          "simplest" (solid fills only);  tile: "light" or "dark";
 *   pure: keep the crane's white pure white on the light tile too;
 *   prefix: keeps ids apart when several drawings share a page;
 *   shapes: on a page that defines the outlines once (shapeDefs), the id of
 *        outline i, so each level only refers to them.
 */
export function art({ level = "simpler", tile = "light", pure = false, prefix = "c", shapes = null } = {}) {
  const c = pure ? { ...LEVELS[level][tile], white: PURE } : LEVELS[level][tile];
  const parts = crane();
  let defs = "";
  for (const [name, w] of Object.entries(WASHES)) {
    if (!c.fades?.[name]) continue;
    const t = `translate(${r2(w.c[0])} ${r2(w.c[1])}) rotate(${w.angle}) scale(${w.along} ${w.across})`;
    defs += `<radialGradient id="${prefix}-${name}" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="${t}">` +
      c.fades[name].map(([o, col]) => `<stop offset="${o}" stop-color="${col}"/>`).join("") + `</radialGradient>`;
  }
  const fill = (p) => (c.fades?.[p.fill] ? `url(#${prefix}-${p.fill})` : c[p.fill]);
  const edges = level === "simpler";
  const body = parts.map((p, i) => {
    const edge = edges && p.edge ? ` stroke="${c.line}" stroke-width="${EDGE}" stroke-linejoin="round"` : "";
    return shapes ? `<use href="#${shapes(i)}" fill="${fill(p)}"${edge}/>` : `<path d="${p.d}" fill="${fill(p)}"${edge}/>`;
  }).join("");
  const box = bbox(parts.map((p) => p.d));
  // the same box for both levels, so they sit in the same place on the tile
  const pad = EDGE / 2;
  return { defs, markup: body, box: [box[0] - pad, box[1] - pad, box[2] + pad, box[3] + pad] };
}

/** The outlines alone, each with an id, for a page that colours them several ways. */
export function shapeDefs(id) {
  return crane().map((p, i) => `<path id="${id(i)}" d="${p.d}"/>`).join("");
}

/** Where a drawing sits on Apple's 1024 grid: its longer side `span` units, centred. */
export function place(box, span) {
  const [x0, y0, x1, y1] = box;
  const s = span / Math.max(x1 - x0, y1 - y0);
  return { s, tx: 512 - ((x0 + x1) / 2) * s, ty: 512 - ((y0 + y1) / 2) * s };
}

/** The Dock tile: the 824 px rounded tile (radius 185) with the crane on it. */
export function tileSVG(opts, { older = false, shadow = true, px, span = 730 } = {}) {
  const p = opts.prefix ?? "c";
  const { defs, markup, box } = art(opts);
  const { s, tx, ty } = place(box, span);
  const fill = older ? `url(#${p}-old)` : TILES[opts.tile];
  const oldDef = older
    ? `<linearGradient id="${p}-old" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1f3a5f"/><stop offset="1" stop-color="#142844"/></linearGradient>`
    : "";
  const sh = shadow ? `<filter id="${p}-sh" x="-10%" y="-10%" width="120%" height="125%"><feDropShadow dx="0" dy="8" stdDeviation="9" flood-color="#000" flood-opacity=".18"/></filter>` : "";
  const wh = px ? ` width="${px}" height="${px}"` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"${wh}><defs>${oldDef}${sh}${defs}</defs>` +
    (shadow ? `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#${p}-sh)"/>` : "") +
    `<rect x="100" y="100" width="824" height="824" rx="185" fill="${fill}"/>` +
    `<g transform="translate(${r2(tx)} ${r2(ty)}) scale(${r2(s * 10000) / 10000})">${markup}</g></svg>\n`;
}

/** The crane alone on a clear background, in a square box around it. */
export function markSVG(opts, { px, pad = 0.03 } = {}) {
  const { defs, markup, box } = art(opts);
  const [x0, y0, x1, y1] = box;
  const side = Math.max(x1 - x0, y1 - y0) * (1 + pad);
  const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
  const vb = [cx - side / 2, cy - side / 2, side, side].map(r2).join(" ");
  const wh = px ? ` width="${px}" height="${px}"` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}"${wh}><defs>${defs}</defs>${markup}</svg>\n`;
}

/** The crane in the drawing's own 800 frame, for comparing beside the reference. */
export function frameSVG(opts, { px = 1024, bg = "#FFFFFF" } = {}) {
  const { defs, markup } = art(opts);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 800" width="${px}" height="${px}"><defs>${defs}</defs><rect width="800" height="800" fill="${bg}"/>${markup}</svg>\n`;
}
