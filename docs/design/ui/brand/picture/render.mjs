// Puts the crane together as SVG: a colouring on a tile, in one style and
// size. Used by build-page.mjs; nothing here touches the app's files.

import { crane, ORDER } from "./crane.mjs";
import { bbox } from "./geometry.mjs";
import { COLOURINGS, TILES } from "./colours.mjs";

/** How wide the line of tile colour around a cut-free part is, in drawing units. */
export const gapWidth = (size) => (size === "large" ? 18 : 40);
/** How wide an ink edge is, in drawing units (half of it shows outside the part). */
export const edgeWidth = (size) => (size === "large" ? 7 : 26);

/** Mirror a drawing so the crane faces right (the drawing faces left). */
export const MIRROR_X = 600;

/**
 * The crane's paths in its drawing units, coloured, with the box around them.
 * colouring: a name from COLOURINGS, or an object of part colours (with
 * `gap` and `bg` for one-colour drawings such as the menu bar template).
 */
export function art({ colouring = "picture", tile = "light", style = "flat", size = "large", facing = "left" }) {
  const P = crane({ style, size });
  const c = typeof colouring === "string" ? COLOURINGS[colouring][tile] : colouring;
  const bg = c.bg ?? TILES[tile];
  const gapW = gapWidth(size);
  let out = "";
  const used = [];
  for (const part of ORDER) {
    if (!P[part] || !c[part]) continue;
    used.push(...P[part]);
    const paths = P[part].map((d) => `<path d="${d}"/>`).join("");
    if (c.gap && c.gap.includes(part)) {
      // a line of the tile's colour around the part, under its own fill
      out += `<g fill="${bg}" stroke="${bg}" stroke-width="${gapW}" stroke-linejoin="round">${paths}</g>`;
    }
    if (c.edge && c.edge.parts.includes(part)) {
      // a thin ink line around the part, under its own fill
      out += `<g fill="${c.edge.colour}" stroke="${c.edge.colour}" stroke-width="${edgeWidth(size)}" stroke-linejoin="round">${paths}</g>`;
    }
    out += `<g fill="${c[part]}" fill-rule="evenodd">${paths}</g>`;
  }
  const box = bbox(used);
  if (facing === "right") {
    return { markup: `<g transform="translate(${MIRROR_X} 0) scale(-1 1)">${out}</g>`, box: [MIRROR_X - box[2], box[1], MIRROR_X - box[0], box[3]] };
  }
  return { markup: out, box };
}

/** Where a drawing sits on Apple's 1024 grid: its longer side `span` units, centred. */
export function place(box, span) {
  const [x0, y0, x1, y1] = box;
  const s = span / Math.max(x1 - x0, y1 - y0);
  return { s, tx: 512 - ((x0 + x1) / 2) * s, ty: 512 - ((y0 + y1) / 2) * s };
}

const r2 = (v) => Math.round(v * 100) / 100;

/** The Dock tile: the 824 px rounded tile (radius 185) with the crane on it. */
export function tileSVG(opts, { older = false, shadow = true, px } = {}) {
  const { markup, box } = art(opts);
  const span = opts.size === "large" ? 740 : 800;
  const { s, tx, ty } = place(box, span);
  const fill = older ? "url(#gOld)" : TILES[opts.tile];
  const defs = older
    ? '<defs><linearGradient id="gOld" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1f3a5f"/><stop offset="1" stop-color="#142844"/></linearGradient></defs>'
    : "";
  const sh = shadow ? '<filter id="sh" x="-10%" y="-10%" width="120%" height="125%"><feDropShadow dx="0" dy="8" stdDeviation="9" flood-color="#000" flood-opacity=".18"/></filter>' : "";
  const wh = px ? ` width="${px}" height="${px}"` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"${wh}>${defs}${sh ? `<defs>${sh}</defs><rect x="100" y="100" width="824" height="824" rx="185" filter="url(#sh)"/>` : ""}` +
    `<rect x="100" y="100" width="824" height="824" rx="185" fill="${fill}"/>` +
    `<g transform="translate(${r2(tx)} ${r2(ty)}) scale(${r2(s * 10000) / 10000})">${markup}</g></svg>\n`;
}

/** The crane alone on a clear background, in a square box around it. */
export function markSVG(opts, { px, pad = 0.04 } = {}) {
  const { markup, box } = art(opts);
  const [x0, y0, x1, y1] = box;
  const side = Math.max(x1 - x0, y1 - y0) * (1 + pad);
  const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
  const vb = [cx - side / 2, cy - side / 2, side, side].map(r2).join(" ");
  const wh = px ? ` width="${px}" height="${px}"` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}"${wh}>${markup}</svg>\n`;
}
