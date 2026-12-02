// Puts the flying crane together as SVG: a colouring on a tile, or the
// crane alone. Used by build-page.mjs; nothing here touches the app's files.

import { crane, WASHES } from "./crane.mjs";
import { bbox } from "./geometry.mjs";
import { COLOURINGS, TILES } from "./colours.mjs";

/** The thin lines' width in the drawing's units (an 800 frame), before `lines` scales it. */
export const LINE = 2.7;

const r2 = (v) => Math.round(v * 100) / 100;

/**
 * The grain: pale specks over the darker colours only, as fine as the
 * picture's, so the whites stay clean. `id` names the filter.
 */
export function grainFilter(id, { scale = 1 } = {}) {
  return `<filter id="${id}" x="0" y="0" width="800" height="800" filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB">` +
    `<feTurbulence type="fractalNoise" baseFrequency="${r2(0.75 / scale)}" numOctaves="2" seed="7" result="noise"/>` +
    // specks: the brightest few of the noise, white
    `<feColorMatrix in="noise" type="matrix" values="0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 3.2 0 -1.75" result="specks"/>` +
    // how dark the drawing is under each speck
    `<feColorMatrix in="SourceGraphic" type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  -0.55 -0.6 -0.35 0 1.05" result="dark"/>` +
    `<feComposite in="specks" in2="dark" operator="arithmetic" k1="0.75" k2="0" k3="0" k4="0" result="lit"/>` +
    `<feComposite in="lit" in2="SourceGraphic" operator="in" result="litIn"/>` +
    `<feMerge><feMergeNode in="SourceGraphic"/><feMergeNode in="litIn"/></feMerge></filter>`;
}

/**
 * The crane's paths, coloured, with the box around them.
 *   colouring: a name from COLOURINGS;  tile: "light" or "dark";
 *   lines: how much wider than LINE the thin lines are (0 leaves them out);
 *   legLines: the same for the legs' edges, which carry dark legs on the navy tile;
 *   grain: draw the fine grain;  small: the drawing for 64 px and under;
 *   rim: a solid edge in the line colour round the whole crane, this many
 *        units wide (the small drawing's stand-in for the thin lines);
 *   prefix: keeps ids apart when several drawings share a page;
 *   shapes: on a page that defines the outlines once (shapeDefs), the id of
 *        outline i, so each colouring only refers to them.
 */
export function art({ colouring = "picture", tile = "light", lines = 1, legLines = lines, grain = false, small = false, rim = 0, prefix = "c", shapes = null } = {}) {
  const c = COLOURINGS[colouring][tile];
  const parts = crane({ small });
  let defs = "";
  // each linear fade's stops once; a part with its own fade points one along it below
  const fades = small && c.fadesSmall ? { ...c.fades, ...c.fadesSmall } : c.fades;
  for (const [name, stops] of Object.entries(fades)) {
    if (name in WASHES) continue;
    defs += `<linearGradient id="${prefix}-${name}">${stops.map(([o, col]) => `<stop offset="${o}" stop-color="${col}"/>`).join("")}</linearGradient>`;
  }
  // each wing's wash once, shared by all its flight feathers
  for (const [name, w] of Object.entries(WASHES)) {
    const t = `translate(${r2(w.c[0])} ${r2(w.c[1])}) rotate(${w.angle}) scale(${w.along} ${w.across})`;
    defs += `<radialGradient id="${prefix}-${name}" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="${t}">` +
      fades[name].map(([o, col]) => `<stop offset="${o}" stop-color="${col}"/>`).join("") + `</radialGradient>`;
  }
  let body = "";
  parts.forEach((p, i) => {
    let fill;
    if (p.fill === "none") fill = "none";
    else if (typeof p.fill === "string") fill = c[p.fill];
    else if (p.fill.shared) fill = `url(#${prefix}-${p.fill.grad})`;
    else {
      const id = `${prefix}-g${i}`;
      const [x1, y1] = p.fill.from, [x2, y2] = p.fill.to;
      defs += `<linearGradient id="${id}" href="#${prefix}-${p.fill.grad}" gradientUnits="userSpaceOnUse" x1="${r2(x1)}" y1="${r2(y1)}" x2="${r2(x2)}" y2="${r2(y2)}"/>`;
      fill = `url(#${id})`;
    }
    const k = p.part === "legs" ? legLines : lines;
    const stroke = p.line && k > 0 ? ` stroke="${c.line}" stroke-width="${r2(LINE * k * (p.lw ?? 1))}" stroke-linejoin="round"` : "";
    body += shapes ? `<use href="#${shapes(i)}" fill="${fill}"${stroke}/>` : `<path d="${p.d}" fill="${fill}"${stroke}/>`;
  });
  if (rim > 0) {
    // the whole crane widened, behind it: an edge of one colour round its outline
    const all = parts.map((p, i) => [p, i]).filter(([p]) => p.fill !== "none").map(([p, i]) => (shapes ? `<use href="#${shapes(i)}"/>` : `<path d="${p.d}"/>`)).join("");
    body = `<g fill="${c.line}" stroke="${c.line}" stroke-width="${r2(rim)}" stroke-linejoin="round">${all}</g>` + body;
  }
  if (grain) {
    defs += grainFilter(`${prefix}-grain`);
    body = `<g filter="url(#${prefix}-grain)">${body}</g>`;
  }
  const box = bbox(parts.map((p) => p.d));
  const pad = Math.max(LINE * lines, rim) / 2;
  return { defs, markup: body, box: [box[0] - pad, box[1] - pad, box[2] + pad, box[3] + pad] };
}

/** The outlines alone, each with an id, for a page that colours them several ways. */
export function shapeDefs({ small = false } = {}, id) {
  return crane({ small }).map((p, i) => `<path id="${id(i)}" d="${p.d}"/>`).join("");
}

/** The box around the drawing, as art() gives it. */
export function artBox(opts) {
  return art(opts).box;
}

/** Where a drawing sits on Apple's 1024 grid: its longer side `span` units, centred. */
export function place(box, span) {
  const [x0, y0, x1, y1] = box;
  const s = span / Math.max(x1 - x0, y1 - y0);
  return { s, tx: 512 - ((x0 + x1) / 2) * s, ty: 512 - ((y0 + y1) / 2) * s };
}

/** The Dock tile: the 824 px rounded tile (radius 185) with the crane on it. */
export function tileSVG(opts, { older = false, shadow = true, px, span = 730 } = {}) {
  const { defs, markup, box } = art(opts);
  const { s, tx, ty } = place(box, span);
  const fill = older ? `url(#${opts.prefix ?? "c"}-old)` : TILES[opts.tile];
  const oldDef = older
    ? `<linearGradient id="${opts.prefix ?? "c"}-old" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1f3a5f"/><stop offset="1" stop-color="#142844"/></linearGradient>`
    : "";
  const sh = shadow ? `<filter id="${opts.prefix ?? "c"}-sh" x="-10%" y="-10%" width="120%" height="125%"><feDropShadow dx="0" dy="8" stdDeviation="9" flood-color="#000" flood-opacity=".18"/></filter>` : "";
  const wh = px ? ` width="${px}" height="${px}"` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"${wh}><defs>${oldDef}${sh}${defs}</defs>` +
    (shadow ? `<rect x="100" y="100" width="824" height="824" rx="185" filter="url(#${opts.prefix ?? "c"}-sh)"/>` : "") +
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

/** The crane in the drawing's own 800 frame on white, for comparing beside the reference. */
export function frameSVG(opts, { px = 1024, bg = "#FFFFFF" } = {}) {
  const { defs, markup } = art(opts);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 800" width="${px}" height="${px}"><defs>${defs}</defs><rect width="800" height="800" fill="${bg}"/>${markup}</svg>\n`;
}
