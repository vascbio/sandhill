import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');
const readSvg = (path) => {
  const [, viewBox, content] = read(path).match(/<svg[^>]+viewBox="([^"]+)"[^>]*>([\s\S]+)<\/svg>/);
  return { viewBox, content: content.replace(/<title[^>]*>[\s\S]*?<\/title>/, '').trim() };
};
const designs = {
  full: readSvg('crane.svg'),
  small: readSvg('crane-small.svg'),
  wings: readSvg('crane-small-wings.svg'),
  today: readSvg('../crane/sandhill-crane-on-light.svg'),
  'today-dark': readSvg('../crane/sandhill-crane-on-dark.svg'),
  'today-small': readSvg('../small/sandhill-mark-16.svg'),
  'today-small-dark': readSvg('../small/sandhill-mark-16-dark.svg'),
  'today-small-teal': readSvg('../small/sandhill-mark-64.svg'),
  'today-menu': readSvg('../crane/sandhill-crane-template.svg'),
  'today-legacy': readSvg('../app-icon/app-icon-dark.svg'),
  'today-legacy-small': readSvg('../app-icon/app-icon-dark-small.svg'),
};
const todayAppIcon = readFileSync(new URL('../../../../../app/assets/brand/icon.png', import.meta.url));
const navy = '#142844';
const white = '#f5f5f7';
const teal = '#67b7a4';
const red = '#fc6a5d';

const palettes = {
  picture: {
    light: {
      body: '#fbfaf4', wing: '#eef0e9', edge: '#879498', 'outline-width': '5.6', shade: '#c4cfd0', glint: '#f6f5ee',
      far: '#d5ddda', 'far-shade': '#acb9bd', 'far-glint': '#f5f3ec', accent: '#becacb',
      plume: '#2d333a', 'plume-edge': '#38414a', 'plume-shade': '#4c575f', 'plume-light': '#819097',
      neck: '#262b31', 'neck-light': '#555c61', cheek: '#e3ddcb', eye: '#202732',
      crown: '#be3c3d', 'crown-light': '#e16859', bill: '#b77e38', 'bill-light': '#e2b06c',
      leg: '#9a6229', 'leg-light': '#d09b58', ink: '#9ba9ad',
    },
    dark: {
      body: '#fbfaf4', edge: '#c2cbcc', shade: '#d5dede', glint: '#e9e9e4',
      far: '#cdd7d7', 'far-shade': '#9facb5', 'far-glint': '#e7edeb', accent: '#b2c3c8',
      plume: '#333d48', 'plume-edge': '#71808d', 'plume-shade': '#5b6771', 'plume-light': '#87959c',
      neck: '#394451', 'neck-light': '#73808a', cheek: '#e4dfce', eye: '#202732',
      crown: '#f16459', 'crown-light': '#ff9074', bill: '#d69a4e', 'bill-light': '#ffd07c',
      leg: '#ce934d', 'leg-light': '#ffd083', ink: '#899da9',
    },
  },
  grey: {
    light: {
      body: '#a9aaa6', edge: '#757d82', shade: '#828b8f', glint: '#bec0b7',
      far: '#8c9294', 'far-shade': '#707b81', 'far-glint': '#afb2ae', accent: '#c1c0b3',
      plume: '#646a6b', 'plume-edge': '#555e65', 'plume-shade': '#838a88', 'plume-light': '#a2a9a4',
      neck: '#787e7c', 'neck-light': '#9c9d91', cheek: '#d1cec1', eye: '#262c30',
      crown: '#b53539', 'crown-light': '#e96052', bill: '#605d52', 'bill-light': '#8c8773',
      leg: '#615e55', 'leg-light': '#968a77', ink: '#65777d',
    },
    dark: {
      body: '#b8bab4', edge: '#a6adad', shade: '#909b9f', glint: '#c9ccc3',
      far: '#9aa3a5', 'far-shade': '#77878f', 'far-glint': '#bcc4c3', accent: '#d3d2c6',
      plume: '#778083', 'plume-edge': '#8e9a9e', 'plume-shade': '#9aa7a6', 'plume-light': '#b1b9b5',
      neck: '#9b9f98', 'neck-light': '#b4b4a6', cheek: '#dbd9cc', eye: '#262c30',
      crown: '#fb695c', 'crown-light': '#ff9a82', bill: '#aeaa96', 'bill-light': '#d0c9ad',
      leg: '#b4ad96', 'leg-light': '#d1c5ae', ink: '#788c95',
    },
  },
  brand: {
    light: {
      body: navy, edge: navy, shade: '#3d5169', glint: '#304865',
      far: '#2b425f', 'far-shade': '#4a6077', 'far-glint': '#60738a', accent: teal,
      plume: '#1b304d', 'plume-edge': '#1b304d', 'plume-shade': '#485e76', 'plume-light': '#73899c',
      neck: navy, 'neck-light': '#3d5570', cheek: '#a7b6c2', eye: navy,
      crown: red, 'crown-light': '#ff9a86', bill: navy, 'bill-light': '#657d93',
      leg: navy, 'leg-light': '#647a8e', ink: '#6b859a',
    },
    dark: {
      body: white, edge: '#d5dee8', shade: '#aebecb', glint: '#cdd8e2',
      far: '#c1ced9', 'far-shade': '#94a8b9', 'far-glint': '#ebeff4', accent: teal,
      plume: '#e1e7ee', 'plume-edge': '#e1e7ee', 'plume-shade': '#9fb0c1', 'plume-light': '#eef2f6',
      neck: white, 'neck-light': '#b9c9d7', cheek: '#d0d9e1', eye: navy,
      crown: red, 'crown-light': '#ffa08d', bill: white, 'bill-light': '#aebfce',
      leg: white, 'leg-light': '#97afc4', ink: '#a0b7c8',
    },
  },
};

const svg = (viewBox, content, attrs = '') =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox}" ${attrs}>${content}</svg>`;

function wash(id, colours, light) {
  const gradient = (role, points, stops) => {
    const [x1, y1, x2, y2] = points;
    let markup = `<linearGradient id="${id}-${role}" gradientUnits="userSpaceOnUse" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}">`;
    for (const [at, colour, opacity = 1] of stops) {
      markup += `<stop offset="${at}" stop-color="${colour}" stop-opacity="${opacity}"/>`;
    }
    markup += '</linearGradient>';
    return markup;
  };
  const fade = (role, points) => gradient(role, points, [[0, colours[role], .2], [.66, colours[role], .82], [1, colours[role], .45]]);
  const gradients = [
    gradient('body', [482, 75, 205, 494], [[0, colours.glint], [.35, colours.body], [.64, colours.body], [1, colours.shade]]),
    gradient('far', [159, 70, 257, 416], [[0, colours['far-glint']], [.44, colours.far], [1, colours['far-shade']]]),
    gradient('plume', [331, 453, 439, 609], [[0, colours['plume-shade']], [.41, colours.plume], [1, colours.plume]]),
    gradient('neck', [195, 261, 168, 404], [[0, colours.neck], [.68, colours.neck], [1, colours['neck-light']]]),
    gradient('accent', [363, 284, 274, 431], [[0, colours.accent, .54], [.41, colours.accent, .97], [1, colours.accent, .18]]),
    fade('far-shade', [210, 131, 251, 413]), fade('shade', [517, 189, 322, 473]),
    fade('glint', [410, 294, 274, 454]), fade('plume-shade', [316, 456, 437, 588]),
    fade('plume-light', [289, 473, 449, 546]), fade('ink', [540, 180, 243, 446]),
  ];
  const roles = ['body', 'far', 'plume', 'neck', 'accent', 'far-shade', 'shade', 'glint', 'plume-shade', 'plume-light', 'ink'];
  const fills = Object.fromEntries(roles.map((role) => [role, `url(#${id}-${role})`]));
  fills.wing = fills.body;
  // A translucent edge keeps ivory feathers visible on the light tile.
  fills.edge = light && colours.body !== navy ? `${colours.edge}a8` : colours.edge;
  return { fills, definitions: `<defs>${gradients.join('')}</defs>` };
}

function bird({ palette, mode, variant = 'full', brush = false, mono = false }) {
  const dark = mode !== 'light';
  if (palette === 'today') {
    if (mono) {
      const tone = dark ? white : '#111111';
      return { ...designs['today-menu'], content: designs['today-menu'].content.replaceAll('#000', tone) };
    }
    if (variant === 'small-teal') {
      const drawing = designs['today-small-teal'];
      return dark ? { ...drawing, content: drawing.content.replaceAll('#142844', white) } : drawing;
    }
    return designs[`today${variant === 'full' ? '' : '-small'}${dark ? '-dark' : ''}`];
  }
  const design = designs[variant];
  const colours = palettes[palette][dark ? 'dark' : 'light'];
  let fill = { wing: colours.body, 'outline-width': '2.6', ...colours, 'neck-edge': colours.neck, 'ink-opacity': '0' };
  let definitions = '';
  if (brush) {
    const ink = wash(`wash-${palette}-${mode}`, colours, !dark);
    fill = { ...fill, ...ink.fills, 'ink-opacity': '.75' };
    definitions = ink.definitions;
  }
  if (mono) {
    fill = Object.fromEntries(Object.keys(fill).map((role) => [role, dark ? white : '#111111']));
    fill['outline-width'] = '2.6';
    fill['ink-opacity'] = '0';
  } else if (variant !== 'full' && palette === 'picture') {
    // A lighter outline carries the dark neck through on the navy tile.
    fill.neck = dark ? '#485567' : '#272e36';
    fill['neck-edge'] = dark ? '#a9b7c1' : fill.neck;
    fill.body = dark ? white : '#d3d9db';
    fill.far = dark ? '#c0cdd5' : '#acb8bd';
  }
  const content = design.content.replace(/var\(--([\w-]+), [^)]+\)/g, (_, role) => {
    if (!(role in fill)) throw new Error(`No ${role} in the ${palette} palette`);
    return fill[role];
  });
  return { viewBox: design.viewBox, content: definitions + content };
}

function dock(options) {
  const { palette, mode, variant = 'full' } = options;
  if (palette === 'today' && mode === 'legacy') {
    return designs[variant === 'full' ? 'today-legacy' : 'today-legacy-small'];
  }
  const art = bird(options);
  const light = mode === 'light';
  const legacy = mode === 'legacy';
  const background = legacy ? 'url(#legacy-tile)' : light ? white : navy;
  const gradient = legacy ? '<defs><linearGradient id="legacy-tile" x2="0" y2="100%"><stop stop-color="#1f3a5f"/><stop offset="1" stop-color="#142844"/></linearGradient></defs>' : '';
  const [,, artWidth, artHeight] = art.viewBox.split(' ').map(Number);
  // Keep the tile on the current Mac icon grid. Give the heavier small art more of the tile.
  const longSide = palette === 'today' ? 665 : variant === 'full' ? 670 : 720;
  const side = Math.max(artWidth, artHeight);
  const width = longSide * artWidth / side;
  const height = longSide * artHeight / side;
  return {
    viewBox: '0 0 1024 1024',
    content: `${gradient}<rect x="100" y="100" width="824" height="824" rx="185" fill="${background}"/>` +
      `<svg x="${(1024 - width) / 2}" y="${(1024 - height) / 2}" width="${width}" height="${height}" viewBox="${art.viewBox}">${art.content}</svg>`,
  };
}

const symbols = new Map();
const rasters = new Map();
function picture(options, size, label, { tile = false, zoom = 1 } = {}) {
  const key = [options.palette, options.mode, options.variant || 'full', options.brush ? 'ink' : 'flat', options.mono ? 'mono' : 'colour', tile ? 'tile' : 'mark'].join('-');
  const { viewBox, content } = tile ? dock(options) : bird(options);
  if (size > 128) {
    if (!symbols.has(key)) {
      // A definition can occur in both a tile and a transparent mark.
      const uniqueContent = content.replaceAll('wash-', `${key}-wash-`).replaceAll('legacy-tile', `${key}-legacy-tile`);
      symbols.set(key, `<g id="${key}">${uniqueContent}</g>`);
    }
    return svg(viewBox, `<use href="#${key}"/>`, `class="art" width="${size}" height="${size}" role="img" aria-label="${label}"`);
  }
  const rasterKey = `${key}-${size}`;
  if (!rasters.has(rasterKey)) {
    const native = svg(`0 0 ${size} ${size}`, svg(viewBox, content, `width="${size}" height="${size}"`));
    const raster = execFileSync('rsvg-convert', ['-w', size, '-h', size], { input: native });
    rasters.set(rasterKey, raster.toString('base64'));
  }
  return `<img class="art${zoom > 1 ? ' pixels' : ''}" width="${size * zoom}" height="${size * zoom}" alt="${label}" src="data:image/png;base64,${rasters.get(rasterKey)}">`;
}

const tile = (options, size, label, zoom = 1) => picture(options, size, label, { tile: true, zoom });
const themes = (render) => `<div class="only-dark">${render('dark')}</div><div class="only-light">${render('light')}</div>`;
const paletteLabels = { picture: 'Red-crowned crane', grey: 'Grey sandhill crane', brand: 'Sandhill colours', today: 'Today’s crane' };
const paletteNotes = {
  picture: 'The white body, ink-dark neck and plumes, red crown and golden bill and feet from your picture.',
  grey: 'A grey body and red forehead tie the drawing to the crane Sandhill is named for.',
  brand: 'The established navy, white, teal feather and red crown, with the new standing pose.',
  today: 'The flying crane currently used by the app.',
};
const ribbon = '<span class="gx-ribbon">Recommended</span>';

function paletteCard(palette) {
  const label = paletteLabels[palette];
  const info = `<h3>${label}</h3>
    <div class="portrait">${themes((mode) => picture({ palette, mode }, 224, label))}</div>
    <p class="caption">${paletteNotes[palette]}</p>`;
  if (palette === 'today') return `<aside class="current-card">${info}</aside>`;
  return `<section data-question="Q554" data-choice="${palette}">${palette === 'brand' ? ribbon : ''}${info}</section>`;
}

function finishCard(brush) {
  const label = brush ? 'Brush-and-ink' : 'Flat';
  const art = (size, palette) => themes((mode) => tile({ palette, mode, brush }, size, `${label}, ${paletteLabels[palette]}, ${size} px`));
  return `<section data-question="Q555" data-choice="${brush ? 'ink' : 'flat'}">
    ${brush ? '' : ribbon}<h3>${label}</h3>
    <div class="finish"><figure class="finish-main">${art(206, 'picture')}<figcaption>Picture colours</figcaption></figure><div class="finish-scale">
      <figure>${art(128, 'brand')}<figcaption>Sandhill · 128 px</figcaption></figure>
      <figure>${art(32, 'brand')}<figcaption>32 px</figcaption></figure>
    </div></div>
    <p class="caption">${brush ? 'Soft washes across the feather tips, wing and neck.' : 'Solid fills, with clear feather divisions as the tile shrinks.'}</p>
  </section>`;
}

function markStrip(variant, palette = 'brand') {
  const render = (mode, size) => picture({ palette, mode, variant: palette === 'today' && size > 16 ? 'small-teal' : variant }, size, `${size} px mark`);
  return themes((mode) => `<div class="mark-strip">
    ${[64, 32, 24, 16].map((size) => `<figure>${render(mode, size)}<figcaption>${size}</figcaption></figure>`).join('')}
    <figure>${picture({ palette, mode, variant }, 16, '16 px mark, enlarged four times', { zoom: 4 })}<figcaption>16 × 4</figcaption></figure>
  </div>`);
}

function smallCard(variant, label, note) {
  return `<section data-question="Q556" data-choice="${variant}">
    ${variant === 'small' ? ribbon : ''}<h3>${label}</h3>${markStrip(variant)}<p class="caption">${note}</p>
  </section>`;
}

function dockProof(palette, mode, label) {
  const art = { palette, mode };
  const small = { ...art, variant: mode === 'legacy' ? 'small' : 'full' };
  return `<figure class="dock-proof"><figcaption>${label}</figcaption><div class="dock-pair">
    <figure class="master">${tile(art, 174, `${label}, 1024 px master`)}<figcaption>1024 master</figcaption></figure>
    <div class="dock-sizes"><figure>${tile(art, 128, `${label}, 128 px`)}<figcaption>128 px</figcaption></figure>
    <figure>${tile(small, 32, `${label}, 32 px`)}<figcaption>32 px</figcaption></figure></div>
  </div></figure>`;
}

function dockRow(palette) {
  return `<section class="gx-card dock-row"><h3>${paletteLabels[palette]}</h3><div class="dock-proofs">
    ${dockProof(palette, 'light', 'Light · macOS 26+')}
    ${dockProof(palette, 'dark', 'Dark · macOS 26+')}
    ${dockProof(palette, 'legacy', 'Navy · older macOS')}
  </div></section>`;
}

function inApp(palette, place, theme) {
  const sizes = { start: 44, quit: 40, settings: 62 };
  const size = sizes[place];
  const logo = palette === 'today'
    ? `<img class="art" width="${size}" height="${size}" alt="Today’s crane" src="data:image/png;base64,${todayAppIcon.toString('base64')}">`
    : theme ? themes((mode) => tile({ palette, mode, variant: 'small' }, size, paletteLabels[palette]))
    : tile({ palette, mode: 'legacy', variant: 'small' }, size, paletteLabels[palette]);
  const name = '<div class="app-name">Sandhill <span>0.1.0</span></div>';
  const tagline = '<div class="app-tagline">Elegance in discovery.</div>';
  const markup = {
    start: `${logo}<div>${name}${tagline}</div>`,
    quit: `<div>${logo}<strong>Quit Sandhill?</strong></div><p>Nothing is running in the background.</p>`,
    settings: `${logo}${name}${tagline}`,
  };
  return `<div class="app-fragment ${place}">${markup[place]}</div>`;
}

function appRow(palette, theme = false) {
  return `<div class="app-places">
    ${[['start', 'Start page', 44], ['quit', 'Quit card', 40], ['settings', 'Settings sidebar', 62]].map(([place, label, size]) =>
      `<figure>${inApp(palette, place, theme)}<figcaption>${label} · ${size} pt</figcaption></figure>`).join('')}
  </div>`;
}

function appCard(theme) {
  return `<section data-question="Q557" data-choice="${theme ? 'theme' : 'navy'}">
    ${theme ? '' : ribbon}<h3>${theme ? 'Follow Light and Dark' : 'Keep the navy tile'}</h3>
    ${inApp('brand', 'start', theme)}
    <p class="caption">${theme ? 'The three in-app tiles switch with the Dock.' : 'A visible edge on white surfaces, with one picture for both themes.'}</p>
  </section>`;
}

function menuRow(palette, variant, label) {
  return `<div class="menu-row">${themes((mode) => `<div class="menu-sample">
    ${picture({ palette, mode, variant, mono: true }, 18, label)}<span aria-hidden="true"></span>
  </div>`)}<span>${label}</span></div>`;
}

const body = `
<gx-questions submit="Send to the coordinator">
  <header>
    <span class="gx-eyebrow">Sandhill · Logo design</span>
    <h1>A crane from your picture</h1>
    <p class="gx-lede">One foot planted, the other folded, with two feathered wings lifted high. The same hand-drawn pose in three palettes, beside today’s crane.</p>
  </header>

  <gx-wide><div class="comparison-row portrait-comparison">
    <div class="gx-options portraits" style="--gx-option-min:220px">${['picture', 'grey', 'brand'].map(paletteCard).join('\n    ')}</div>
    ${paletteCard('today')}
  </div></gx-wide>
  <gx-question tag="Q554" title="Which palette should Sandhill’s crane use?">
    <p>I recommend Sandhill colours. The navy and white keep the feathers legible in both Dock themes. The red-crowned palette is closest to your picture, with the softest contrast on the light Dock tile.</p>
    <gx-choice value="picture">Red-crowned crane</gx-choice>
    <gx-choice value="grey">Grey sandhill crane</gx-choice>
    <gx-choice value="brand" recommended>Sandhill colours</gx-choice>
  </gx-question>

  <h2>Flat and brush-and-ink</h2>
  <gx-wide><div class="gx-options treatments" style="--gx-option-min:380px">
    ${finishCard(false)}
    ${finishCard(true)}
  </div></gx-wide>
  <gx-question tag="Q555" title="Should the crane have a flat or brush-and-ink finish?">
    <p>I recommend flat. The wing shapes stay clearer as the Dock tile shrinks. The brush-and-ink option keeps the outline crisp with soft shading inside.</p>
    <gx-choice value="flat" recommended>Flat</gx-choice>
    <gx-choice value="ink">Brush-and-ink</gx-choice>
  </gx-question>

  <h2>The mark at 64 px and under</h2>
  <gx-wide><div class="comparison-row mark-comparison"><div class="gx-options" style="--gx-option-min:310px">
    ${smallCard('small', 'Whole crane', 'Heavier neck and legs, fewer feathers, one foot forward.')}
    ${smallCard('wings', 'Head and raised wings', 'More room for the bill and feathers with the feet left out.')}
  </div><aside class="current-card"><h3>Today’s small mark</h3>${markStrip('small', 'today')}</aside>
  </div></gx-wide>
  <gx-question tag="Q556" title="Should the small crane keep its one-legged pose?">
    <p>I recommend the whole crane. The planted foot and the forward bend of the raised leg carry the pose from your picture down to the small mark.</p>
    <gx-choice value="small" recommended>Whole crane</gx-choice>
    <gx-choice value="wings">Head and raised wings</gx-choice>
  </gx-question>
  <h2>Dock icons</h2>
  <p class="section-note">The 1024 px masters are shown reduced, beside the 128 and 32 px tiles at their actual size. macOS 26 scales the master down to 32 px. The older navy icon uses the small drawing at 32 px.</p>
  <gx-wide><div class="dock-rows">
    ${['brand', 'picture', 'grey', 'today'].map(dockRow).join('\n    ')}
  </div></gx-wide>

  <h2>The crane inside Sandhill</h2>
  <p class="section-note">The Start page, Quit card and Settings sidebar share one navy icon today. The proposals use the small drawing at these sizes. Switch the page theme to compare the surfaces.</p>
  <gx-wide><div class="gx-options" style="--gx-option-min:300px">
    ${appCard(false)}
    ${appCard(true)}
  </div></gx-wide>
  <gx-question tag="Q557" title="Should the in-app crane tile stay navy or follow the theme?">
    <p>I recommend navy. It remains easy to see in the white Start page and Quit card. The Dock still follows the system theme on macOS 26 and later.</p>
    <gx-choice value="navy" recommended>Keep the navy tile</gx-choice>
    <gx-choice value="theme">Follow Light and Dark</gx-choice>
  </gx-question>
  <gx-wide><div class="places-list">
    ${['brand', 'picture', 'grey', 'today'].map((palette) => `<section class="gx-card"><h3>${paletteLabels[palette]}</h3>${appRow(palette)}</section>`).join('\n    ')}
  </div></gx-wide>

  <h2>Menu bar template</h2>
  <div class="gx-card menu-card">
    <p class="section-note">An 18 pt, one-colour brand asset. Sandhill has no menu bar item using it today.</p>
    ${menuRow('brand', 'small', 'Whole crane')}
    ${menuRow('brand', 'wings', 'Head and raised wings')}
    ${menuRow('today', 'small', 'Today’s crane')}
  </div>

  <h2>What changes after approval</h2>
  <ul class="build-list">
    <li>Put the chosen drawing, finish and small mark in <code>build.py</code> and regenerate the brand SVGs and PNGs, including the transparent, one-colour and menu bar versions.</li>
    <li>Update the macOS 26 icon catalog for Light, Dark and the system’s Tinted and Clear looks. Regenerate the older navy <code>icon.icns</code>, with a separate small drawing at 16 and 32 px.</li>
    <li>Replace the shared navy image used in Start, Quit and Settings. Choosing theme matching adds a light image and theme selection to those three places.</li>
    <li>Record the choices in <code>docs/decisions/look.md</code>.</li>
  </ul>
</gx-questions>`;

const styles = read('page.css');
const definitions = `<svg width="0" height="0" aria-hidden="true" class="definitions">${[...symbols.values()].join('\n')}</svg>`;
const page = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="ghostex-page" content="v2">
<title>A crane from your picture</title>
<style>
${styles}</style>
</head>
<body>
${definitions}
${body}
</body>
</html>
`;
writeFileSync(new URL('../crane-from-picture-codex-page.html', import.meta.url), page);
