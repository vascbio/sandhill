import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');
function readSvg(path) {
  const [, box, content] = read(path).match(/<svg[^>]+viewBox="([^"]+)"[^>]*>([\s\S]+)<\/svg>/);
  return { box, content: content.replace(/<title[^>]*>[\s\S]*?<\/title>/, '').trim() };
}
const art = {
  simpler: readSvg('simpler.svg'),
  simplest: readSvg('simplest.svg'),
  todayLight: readSvg('../crane/sandhill-crane-on-light.svg'),
  todayDark: readSvg('../crane/sandhill-crane-on-dark.svg'),
  todaySmall: readSvg('../small/sandhill-mark-64.svg'),
  todayTiny: readSvg('../small/sandhill-mark-16.svg'),
  todayTinyDark: readSvg('../small/sandhill-mark-16-dark.svg'),
  todayMenu: readSvg('../crane/sandhill-crane-template.svg'),
  todayLegacy: readSvg('../app-icon/app-icon-dark.svg'),
  todayLegacySmall: readSvg('../app-icon/app-icon-dark-small.svg'),
};
const currentApp = readFileSync(new URL('../../../../../app/assets/brand/icon.png', import.meta.url));
const variants = ['simpler', 'simplest', 'today'];
const names = { simpler: 'Simpler', simplest: 'Simplest', today: 'Today’s crane' };
const navy = '#142844';
const white = '#f5f5f7';

const svg = ({ box, content }, attrs = '') => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}" ${attrs}>${content}</svg>`;
const dataPng = (bytes) => `data:image/png;base64,${bytes.toString('base64')}`;
const themes = (render) => `<div class="dark-only">${render('dark')}</div><div class="light-only">${render('light')}</div>`;
const figure = (image, caption) => `<figure>${image}<figcaption>${caption}</figcaption></figure>`;

const cache = new Map();
function image(key, drawing, size, width, label, pixelZoom = false) {
  const cacheKey = `${key}-${size}`;
  if (!cache.has(cacheKey)) {
    const source = svg({ box: `0 0 ${size} ${size}`, content: svg(drawing, `width="${size}" height="${size}"`) });
    const png = execFileSync('rsvg-convert', ['-w', size, '-h', size], { input: source });
    cache.set(cacheKey, dataPng(png));
  }
  return `<img class="art${pixelZoom ? ' pixels' : ''}" alt="${label}" width="${width}" height="${width}" src="${cache.get(cacheKey)}">`;
}

const tileBox = '0 0 1024 1024';
const tileNames = { light: 'Light · macOS 26+', dark: 'Dark · macOS 26+', legacy: 'Navy · older macOS' };

function drawing(variant, mode) {
  return variant === 'today' ? art[mode === 'light' ? 'todayLight' : 'todayDark'] : art[variant];
}

function tileDrawing(variant, mode, size) {
  const today = variant === 'today';
  if (today && mode === 'legacy') return size <= 32 ? art.todayLegacySmall : art.todayLegacy;
  const legacy = mode === 'legacy';
  const background = legacy ? 'url(#legacy-fill)' : mode === 'light' ? white : navy;
  const fade = legacy ? '<defs><linearGradient id="legacy-fill" x2="0" y2="100%"><stop stop-color="#1f3a5f"/><stop offset="1" stop-color="#142844"/></linearGradient></defs>' : '';
  const span = today ? 665 : 772;
  const inset = (1024 - span) / 2;
  return {
    box: tileBox,
    content: fade + `<rect x="100" y="100" width="824" height="824" rx="185" fill="${background}"/>` +
      svg(drawing(variant, mode), `x="${inset}" y="${inset}" width="${span}" height="${span}"`),
  };
}

function tile(variant, mode, size, width) {
  return image(`tile-${variant}-${mode}`, tileDrawing(variant, mode, size), size, width,
    `${names[variant]}, ${tileNames[mode]}, ${size} px`);
}

function hero(variant) {
  const caption = {
    simpler: 'Four long feather tips on the near wing and three on the far wing, with a soft teal fade on each.',
    simplest: 'Two broad tips on each wing, with solid white and teal shapes.',
    today: 'The crane currently used by Sandhill.',
  }[variant];
  const portrait = (mode) => image(`portrait-${variant}-${mode}`, drawing(variant, mode), 1024, 300, names[variant]);
  const content = `<h3>${names[variant]}</h3><div class="drawing-field">${variant === 'today' ? themes(portrait) : portrait('light')}</div><p>${caption}</p>`;
  if (variant === 'today') return `<aside class="current-card">${content}</aside>`;
  const ribbon = variant === 'simplest' ? '<span class="gx-ribbon">Recommended</span>' : '';
  return `<section data-question="Q571" data-choice="${variant}">${ribbon}${content}</section>`;
}

function dockCard(mode) {
  const rows = variants.map((variant) => `<section class="dock-sample"><h4>${names[variant]}</h4><div class="dock-sizes">
    ${figure(tile(variant, mode, 1024, 168), '1024 px master')}
    <div class="dock-native">
      ${figure(tile(variant, mode, 128, 128), '128 px')}
      ${figure(tile(variant, mode, 32, 32), '32 px')}
    </div></div></section>`).join('\n');
  return `<section class="gx-card dock-card"><h3>${tileNames[mode]}</h3>${rows}</section>`;
}

function currentMark(mode, size) {
  if (size === 16) return mode === 'light' ? art.todayTiny : art.todayTinyDark;
  if (mode === 'light') return art.todaySmall;
  return { ...art.todaySmall, content: art.todaySmall.content.replaceAll('#142844', white) };
}

function markCard(variant) {
  const strip = (mode) => {
    const mark = (size, scale = 1) => image(`mark-${variant}-${mode}`,
      variant === 'today' ? currentMark(mode, size) : art[variant], size, size * scale,
      scale > 1 ? `${names[variant]} at 16 px, enlarged four times` : `${names[variant]} at ${size} px`, scale > 1);
    return `<div class="mark-strip">${[64, 32, 24, 16].map((size) => figure(mark(size), `${size}`)).join('')}${figure(mark(16, 4), '16 × 4')}</div>`;
  };
  return `<section class="gx-card"><h3>${names[variant]}</h3>${variant === 'today' ? themes(strip) : strip('light')}</section>`;
}

function appLogo(size, variant) {
  if (variant === 'today') return `<svg class="art" width="${size}" height="${size}" viewBox="0 0 1024 1024" role="img" aria-label="Today’s crane"><use href="#current-app-logo"/></svg>`;
  return image(`tile-${variant}-legacy`, tileDrawing(variant, 'legacy', size * 2), size * 2, size, names[variant]);
}

function appCard(variant) {
  const title = '<div class="app-name">Sandhill <span>0.1.0</span></div>';
  const tagline = '<div class="app-tagline">Elegance in discovery.</div>';
  const fragments = [
    ['start', `${appLogo(44, variant)}<div>${title}${tagline}</div>`, 'Start page · 44 pt'],
    ['quit', `<div>${appLogo(40, variant)}<strong>Quit Sandhill?</strong></div><p>Nothing is running in the background.</p>`, 'Quit card · 40 pt'],
    ['settings', `${appLogo(62, variant)}${title}${tagline}`, 'Settings sidebar · 62 pt'],
  ];
  return `<section class="gx-card app-card"><h3>${names[variant]}</h3><div class="app-places">
    ${fragments.map(([place, content, caption]) => figure(`<div class="app-fragment ${place}">${content}</div>`, caption)).join('\n')}
  </div></section>`;
}

function menu(variant, mode) {
  const source = variant === 'today' ? art.todayMenu : art[variant];
  const tone = mode === 'light' ? '#111111' : white;
  const shape = source.content.replace(/(fill|stroke)="(?:#[\da-f]+|url\(#[\w-]+\))"/gi, `$1="${tone}"`);
  return image(`menu-${variant}-${mode}`, { ...source, content: shape }, 18, 18, names[variant]);
}

const css = read('page.css');
const markup = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="ghostex-page" content="v2">
<title>Sandhill’s flying crane, simplified</title>
<style>
${css}</style>
</head>
<body>
<svg class="definitions" width="0" height="0" aria-hidden="true"><defs>
  <image id="current-app-logo" href="${dataPng(currentApp)}" width="1024" height="1024"/>
</defs></svg>
<gx-questions submit="Send to the coordinator">
  <header>
    <span class="gx-eyebrow">Sandhill · Logo design</span>
    <h1>Sandhill’s flying crane, simplified</h1>
    <p class="gx-lede">Two ways to keep the raised wings and the long line from bill to toes in your picture’s colours.</p>
  </header>

  <gx-wide><div class="hero-grid">
    <div class="gx-options" style="--gx-option-min:260px">${variants.slice(0, 2).map(hero).join('\n')}
    </div>
    ${hero('today')}
  </div></gx-wide>
  <gx-question tag="Q571" title="Which simplified flying crane should Sandhill use?" preselect="false">
    <p>I recommend Simplest. The broad white and teal shapes stay distinct on the 32 px light tile. Choosing a drawing also approves the picture’s white, teal, gold and red. If the crane still needs work, say what to change in the note.</p>
    <gx-choice value="simpler">Simpler</gx-choice>
    <gx-choice value="simplest" recommended>Simplest</gx-choice>
    <gx-choice value="revise">Still not right</gx-choice>
  </gx-question>

  <h2>Dock icons</h2>
  <p class="section-note">The 1024 px masters are shown reduced. The 128 and 32 px tiles are actual size. Each proposal uses the same drawing at every size.</p>
  <gx-wide><div class="dock-grid">${['light', 'dark', 'legacy'].map(dockCard).join('\n')}</div></gx-wide>

  <h2>Small marks</h2>
  <p class="section-note">Actual sizes in pixels. The last image shows the same 16 px mark enlarged four times.</p>
  <gx-wide><div class="mark-grid">${variants.map(markCard).join('\n')}</div></gx-wide>

  <h2>The crane inside Sandhill</h2>
  <p class="section-note">The three screens share a navy icon. Switch the page theme to see it on Light and Dark surfaces.</p>
  <gx-wide><div class="places-list">${variants.map(appCard).join('\n')}</div></gx-wide>

  <h2>Menu bar template</h2>
  <div class="gx-card menu-card">
    <p class="section-note">An 18 pt, one-colour brand asset. Sandhill has no menu bar item using it today.</p>
    ${variants.map((variant) => `<div class="menu-row">${themes((mode) => `<div class="menu-sample">${menu(variant, mode)}</div>`)}<span>${names[variant]}</span></div>`).join('\n')}
  </div>

  <h2>What changes after approval</h2>
  <ul class="build-list">
    <li>Update the brand artwork and record the selected crane and colours.</li>
    <li>Regenerate the macOS 26 Dock appearances and the older navy icon, and check the selected crane at its native sizes.</li>
    <li>Regenerate the navy image shared by Start, Quit and Settings.</li>
  </ul>
</gx-questions>
</body>
</html>
`;
writeFileSync(new URL('../crane-simple-codex-page.html', import.meta.url), markup);
