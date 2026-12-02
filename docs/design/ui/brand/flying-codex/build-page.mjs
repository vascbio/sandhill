import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');
const readSvg = (path) => {
  const [, box, content] = read(path).match(/<svg[^>]+viewBox="([^"]+)"[^>]*>([\s\S]+)<\/svg>/);
  return { box, content: content.replace(/<title[^>]*>[\s\S]*?<\/title>/, '').trim() };
};
const art = {
  full: readSvg('crane.svg'),
  small: readSvg('crane-small.svg'),
  todayLight: readSvg('../crane/sandhill-crane-on-light.svg'),
  todayDark: readSvg('../crane/sandhill-crane-on-dark.svg'),
  todaySmall: readSvg('../small/sandhill-mark-64.svg'),
  todayTiny: readSvg('../small/sandhill-mark-16.svg'),
  todayTinyDark: readSvg('../small/sandhill-mark-16-dark.svg'),
  todayMenu: readSvg('../crane/sandhill-crane-template.svg'),
  todayLegacy: readSvg('../app-icon/app-icon-dark.svg'),
  todayLegacySmall: readSvg('../app-icon/app-icon-dark-small.svg'),
};
const todayApp = readFileSync(new URL('../../../../../app/assets/brand/icon.png', import.meta.url));
const navy = '#142844';
const white = '#f5f5f7';

function svg({ box, content }, attrs = '') {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}" ${attrs}>${content}</svg>`;
}

function dataPng(bytes) {
  return `data:image/png;base64,${bytes.toString('base64')}`;
}

const cache = new Map();
function image(key, drawing, size, width = size, label = '', pixelZoom = false) {
  const cacheKey = `${key}-${size}`;
  if (!cache.has(cacheKey)) {
    const source = svg({ box: `0 0 ${size} ${size}`, content: svg(drawing, `width="${size}" height="${size}"`) });
    const png = execFileSync('rsvg-convert', ['-w', size, '-h', size], { input: source });
    cache.set(cacheKey, dataPng(png));
  }
  return `<img class="art${pixelZoom ? ' pixels' : ''}" alt="${label}" width="${width}" height="${width}" src="${cache.get(cacheKey)}">`;
}

const tileBox = '0 0 1024 1024';
function tileDrawing(mode, variant) {
  const today = variant.startsWith('today');
  const small = variant.endsWith('Small') || variant === 'small';
  if (today && mode === 'legacy') return small ? art.todayLegacySmall : art.todayLegacy;

  const bird = today ? art[mode === 'light' ? 'todayLight' : 'todayDark'] : art[variant];
  const legacy = mode === 'legacy';
  const background = legacy ? 'url(#legacy-fill)' : mode === 'light' ? white : navy;
  const fade = legacy ? '<defs><linearGradient id="legacy-fill" x2="0" y2="100%"><stop stop-color="#1f3a5f"/><stop offset="1" stop-color="#142844"/></linearGradient></defs>' : '';
  const span = today ? 665 : small ? 772 : 753;
  const inset = (1024 - span) / 2;
  return {
    box: tileBox,
    content: fade + `<rect x="100" y="100" width="824" height="824" rx="185" fill="${background}"/>` +
      svg(bird, `x="${inset}" y="${inset}" width="${span}" height="${span}"`),
  };
}

function tile(mode, variant, size, width, label) {
  return image(`tile-${mode}-${variant}`, tileDrawing(mode, variant), size, width, label);
}

const themes = (fn) => `<div class="show-dark">${fn('dark')}</div><div class="show-light">${fn('light')}</div>`;
const label = { light: 'Light · macOS 26+', dark: 'Dark · macOS 26+', legacy: 'Navy · older macOS' };
const name = { full: 'Flying crane', today: 'Today’s crane' };
const figure = (artwork, caption) => `<figure>${artwork}<figcaption>${caption}</figcaption></figure>`;

function hero() {
  const full = image('flying-portrait', art.full, 1024, 386, 'A flying teal and white crane with gold feather outlines');
  const current = themes((mode) => image(`today-portrait-${mode}`, art[mode === 'light' ? 'todayLight' : 'todayDark'], 1024, 386, 'Today’s crane'));
  return `<div class="hero-grid">
    <section class="gx-card" data-question="Q567" data-choice="build">
      <h3>Flying crane</h3><div class="drawing-field">${full}</div>
    </section>
    <section class="gx-card">
      <h3>Today’s crane</h3><div class="drawing-field">${current}</div>
    </section>
  </div>`;
}

function dockSamples(mode, variant) {
  const title = `${name[variant]}, ${label[mode]}`;
  const tiny = mode === 'legacy' ? (variant === 'today' ? 'todaySmall' : 'small') : variant;
  return `<div class="dock-sample">
    <h4>${name[variant]}</h4>
    <div class="dock-sizes">
      ${figure(tile(mode, variant, 1024, 168, `${title}, 1024 px master`), '1024 px master')}
      <div class="dock-native">
        ${figure(tile(mode, variant, 128, 128, `${title}, 128 px`), '128 px')}
        ${figure(tile(mode, tiny, 32, 32, `${title}, 32 px`), '32 px')}
      </div>
    </div>
  </div>`;
}

function dockCard(mode) {
  return `<section class="gx-card dock-card"><h3>${label[mode]}</h3>
    ${dockSamples(mode, 'full')}
    ${dockSamples(mode, 'today')}
  </section>`;
}

function todaySmall(mode, size) {
  if (size === 16) return mode === 'light' ? art.todayTiny : art.todayTinyDark;
  if (mode === 'light') return art.todaySmall;
  return { ...art.todaySmall, content: art.todaySmall.content.replaceAll('#142844', white) };
}

function smallMark(today) {
  const strip = (mode) => {
    const mark = (size, scale = 1) => image(today ? `today-mark-${mode}` : 'small-mark', today ? todaySmall(mode, size) : art.small, size, size * scale, scale > 1 ? `16 px enlarged ${scale} times` : `${size} px`, scale > 1);
    return `<div class="mark-strip">
      ${[64, 32, 24, 16].map((size) => figure(mark(size), `${size}`)).join('')}
      ${figure(mark(16, 4), '16 × 4')}
    </div>`;
  };
  return `<section class="gx-card"><h3>${today ? 'Today’s small mark' : 'Flying crane'}</h3>
    ${today ? themes(strip) : strip()}
  </section>`;
}

function appLogo(size, variant) {
  if (variant === 'today') return `<svg class="art" width="${size}" height="${size}" viewBox="0 0 1024 1024" role="img" aria-label="Today’s crane"><use href="#today-app-logo"/></svg>`;
  return tile('legacy', 'small', size * 2, size, 'Flying crane');
}

function inApp(variant, place) {
  const size = { start: 44, quit: 40, settings: 62 }[place];
  const logo = appLogo(size, variant);
  const title = '<div class="app-name">Sandhill <span>0.1.0</span></div>';
  const tagline = '<div class="app-tagline">Elegance in discovery.</div>';
  const content = {
    start: `${logo}<div>${title}${tagline}</div>`,
    quit: `<div>${logo}<strong>Quit Sandhill?</strong></div><p>Nothing is running in the background.</p>`,
    settings: `${logo}${title}${tagline}`,
  };
  return `<div class="app-fragment ${place}">${content[place]}</div>`;
}

function appCard(variant) {
  return `<section class="gx-card app-card"><h3>${name[variant]}</h3><div class="app-places">
    ${figure(inApp(variant, 'start'), 'Start page · 44 pt')}
    ${figure(inApp(variant, 'quit'), 'Quit card · 40 pt')}
    ${figure(inApp(variant, 'settings'), 'Settings sidebar · 62 pt')}
  </div></section>`;
}

function menu(variant, mode) {
  const drawing = variant === 'today' ? art.todayMenu : art.small;
  const tone = mode === 'light' ? '#111111' : white;
  return image(`menu-${variant}-${mode}`, { ...drawing, content: drawing.content.replace(/fill="#[0-9a-f]+"/gi, `fill="${tone}"`) }, 18, 18, name[variant]);
}

const css = read('page.css');
const markup = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="ghostex-page" content="v2">
<title>A flying crane from your picture</title>
<style>
${css}</style>
</head>
<body>
<svg class="definitions" width="0" height="0" aria-hidden="true"><defs>
  <image id="today-app-logo" href="${dataPng(todayApp)}" width="1024" height="1024"/>
</defs></svg>
<gx-questions submit="Send to the coordinator">
  <header>
    <span class="gx-eyebrow">Sandhill · Logo design</span>
    <h1>A flying crane from your picture</h1>
    <p class="gx-lede">The new flying pose in your picture’s colours, shown beside today’s logo and at the sizes Sandhill uses.</p>
  </header>

  <gx-wide>${hero()}</gx-wide>
  <gx-question tag="Q567" title="Should Sandhill use this flying crane in your picture’s colours?" preselect="false">
    <p>I recommend building this crane in the white, teal, gold and red from your picture. It keeps the long flight line and the layered feathers. If a detail needs another pass, choose “Close, but change something” and say what to change in the note.</p>
    <gx-choice value="build" recommended>Yes, build it</gx-choice>
    <gx-choice value="adjust">Close, but change something</gx-choice>
  </gx-question>

  <h2>Dock icons</h2>
  <p class="section-note">The 1024 px masters are shown reduced. The 128 and 32 px tiles are actual size. The fine grain stays in the master. The older navy icon’s 32 px slot uses the simpler drawing, while the macOS 26 previews show the master scaled down.</p>
  <gx-wide><div class="dock-grid">${['light', 'dark', 'legacy'].map(dockCard).join('\n    ')}</div></gx-wide>

  <h2>Small mark at 64 px and under</h2>
  <p class="section-note">The same raised wings, teal neck and trailing legs in solid shapes. The last sample enlarges the 16 px pixels four times.</p>
  <gx-wide><div class="small-grid">${smallMark(false)}${smallMark(true)}</div></gx-wide>

  <h2>The crane inside Sandhill</h2>
  <p class="section-note">These three screens share the navy tile. Switch the page theme to see the artwork on both surfaces.</p>
  <gx-wide><div class="places-list">${appCard('full')}${appCard('today')}</div></gx-wide>

  <h2>Menu bar template</h2>
  <div class="gx-card menu-card">
    <p class="section-note">An 18 pt, one-colour brand asset. Sandhill has no menu bar item using it today.</p>
    ${['full', 'today'].map((variant) => `<div class="menu-row">${themes((mode) => `<div class="menu-sample">${menu(variant, mode)}</div>`)}<span>${name[variant]}</span></div>`).join('')}
  </div>

  <h2>What changes after approval</h2>
  <ul class="build-list">
    <li>Put the new art into the brand generator and regenerate the large, small, transparent and one-colour artwork. Record the approved colours in <code>docs/decisions/look.md</code>.</li>
    <li>Update the macOS 26 icon catalog for Light, Dark, Tinted and Clear, and regenerate the navy <code>icon.icns</code> for older macOS with the small artwork in its 16 and 32 px slots.</li>
    <li>Regenerate the navy image shared by the Start page, Quit card and Settings sidebar.</li>
  </ul>
</gx-questions>
</body>
</html>
`;
writeFileSync(new URL('../crane-flying-codex-page.html', import.meta.url), markup);
