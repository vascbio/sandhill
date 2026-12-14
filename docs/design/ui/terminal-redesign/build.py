"""Drawings for docs/design/terminal-redesign-plan.md (the Terminal's bars and tabs).

Writes, beside this file:

- drawings.html: every mockup at its real size, dark by default, light under
  [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see one
  drawing alone (how the PNGs are made);
- with --png, <id>-light.png and <id>-dark.png for each drawing (two pixels
  to the point), made by a headless Chromium named in the CHROME environment
  variable (a fresh profile folder under PROFILES, a mock keychain and the
  basic password store).

Run it with a plain interpreter: /usr/bin/python3 -I build.py [--png [ids…]]

Sizes and colours are app/src/look.rs's at Interface size 14 and code size
14, Glass off: the pane bar `pane_head()` 30, the Terminal's own tab row
`strip()` 28, a tab `tab_h()` 19 in a track `tab_track()` 23, an icon button
23, the terminal's padding `GAP_6`, a line of code `code_line()` 20, lines
half a point (`HAIRLINE`), the palette's `content`, `text`, `muted`, `line`,
`glass_edge`, `cap_bg`, `cap_on` and `float`. The terminal's colours are the
ones the built Terminal draws (Ghostty's default sixteen).

"now-*" is the Terminal as built, with the measured room above the first
line (measured.json's numbers; the leftover drawn is the one in Juanjose's
picture of 2026-12-14, 9 points). Everything else is proposed and not in the
app. Every name on screen is made up: the user "ana", the server
"lab-server", the project "airway-dexamethasone".
"""
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ICONS = os.path.join(HERE, '..', 'icons', 'system')


def symbol(name):
    s = open(os.path.join(ICONS, name + '.svg'), encoding='utf-8').read()
    inner = s[s.find('>') + 1: s.rfind('</svg>')]
    return f'<symbol id="i-{name}" viewBox="0 0 16 16">{inner}</symbol>'


SYMS = ''.join(symbol(n) for n in ['add', 'close', 'chevron.down', 'globe', 'check'])


def ic(name, cls=''):
    return f'<svg class="ic {cls}" aria-hidden="true"><use href="#i-{name}"/></svg>'


CSS = r'''
  .sh { --content: #1E1E1E; --text: #FAFAFA; --mu: #A3A3A3; --line: rgba(84,84,84,.6); --edge: rgba(38,38,38,.55);
    --cap: rgba(250,250,250,.075); --capon: rgba(250,250,250,.20); --float: #2C2C2C; --ink8: rgba(250,250,250,.08);
    --ink16: rgba(250,250,250,.16); --ink6: rgba(250,250,250,.06); --cursor: rgba(250,250,250,.55);
    --raise: 0 1px 2px rgba(10,10,10,.35); --pop: 0 8px 24px rgba(0,0,0,.45);
    --ty: #f0c674; --tg: #b5bd68; --tc: #8abeb7; --tb: #81a2be;
    font: 13px/1.3 -apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", sans-serif; color: var(--text);
    -webkit-font-smoothing: antialiased; }
  [data-gx-theme=light] .sh { --content: #FFFFFF; --text: #0A0A0A; --mu: #737373; --line: rgba(60,60,60,.29); --edge: rgba(229,229,229,.10);
    --cap: rgba(10,10,10,.055); --capon: #FFFFFF; --float: #FFFFFF; --ink8: rgba(10,10,10,.08); --ink16: rgba(10,10,10,.16);
    --ink6: rgba(10,10,10,.06); --cursor: rgba(10,10,10,.55);
    --raise: 0 0 0 .5px rgba(10,10,10,.06), 0 1px 3px rgba(10,10,10,.10); --pop: 0 8px 24px rgba(0,0,0,.16); }
  .sh * { box-sizing: border-box; }
  .sh svg.ic { width: 14px; height: 14px; flex: none; display: block; }
  /* The middle column: a sliver of the editor, then the pane under it. */
  .col { background: var(--content); display: flex; flex-direction: column; overflow: hidden; position: relative;
    border-radius: 8px; box-shadow: 0 0 0 .5px var(--line), 0 6px 20px rgba(0,0,0,.18); }
  .ed { height: 14px; flex: none; }
  .pane { flex: 1; min-height: 0; display: flex; flex-direction: column; border-top: .5px solid var(--line); }
  /* window.rs console_frame: the pane's bar. */
  .bar { height: 30px; flex: none; display: flex; align-items: center; gap: 4px; padding: 0 6px 0 8px; border-bottom: .5px solid var(--line); overflow: hidden; }
  .track { height: 23px; flex: none; display: flex; align-items: center; gap: 1px; padding: 0 2px; border-radius: 999px; background: var(--cap); }
  .tab { height: 19px; flex: none; display: flex; align-items: center; padding: 0 8px; border-radius: 999px; color: var(--mu); white-space: nowrap; min-width: 0; }
  .tab.on { color: var(--text); background: var(--capon); box-shadow: var(--raise); }
  .tab span { overflow: hidden; text-overflow: ellipsis; }
  .grow { flex: 1; min-width: 0; }
  .ib { width: 23px; height: 23px; flex: none; display: flex; align-items: center; justify-content: center; border-radius: 6px; color: var(--mu); }
  .ib svg.ic.s12 { width: 12px; height: 12px; }
  /* look::close_button: a 16-point circle answering in 20. */
  .x { width: 20px; height: 20px; flex: none; display: flex; align-items: center; justify-content: center; color: var(--mu); }
  .x svg.ic { width: 12px; height: 12px; }
  .div { width: 1px; height: 14px; margin: 0 3px; flex: none; background: var(--ink16); }
  /* terminals.rs pane: the Terminal's own tab row. */
  .strip { height: 28px; flex: none; display: flex; align-items: center; padding: 0 4px; border-bottom: .5px solid var(--edge); }
  .strip.slim { height: 24px; }
  .tabs { display: flex; align-items: center; min-width: 0; overflow: hidden; }
  .tt { display: flex; align-items: center; flex: none; min-width: 0; }
  .tabs.fit .tt { flex: 0 1 auto; }
  /* A picker capsule, as the Console's kernel picker. */
  .pick { height: 19px; display: flex; align-items: center; gap: 4px; padding: 0 6px 0 8px; border-radius: 999px; background: var(--cap); min-width: 0; white-space: nowrap; }
  .pick span { overflow: hidden; text-overflow: ellipsis; }
  .pick svg.ic { width: 12px; height: 12px; color: var(--mu); }
  .pick.open { background: var(--ink16); }
  /* The terminal: GAP_6 around the grid, General's code font, 14 on 20. */
  .term { flex: 1; min-height: 0; padding: 6px; font: 14px/20px "SF Mono", ui-monospace, Menlo, monospace; white-space: pre; overflow: hidden; }
  .term .ln { height: 20px; }
  .term b { font-weight: 700; }
  .term .y { color: var(--ty); } .term .g { color: var(--tg); } .term .c { color: var(--tc); } .term .b { color: var(--tb); } .term .m { color: var(--mu); }
  .term .cur { display: inline-block; width: 8.43px; height: 20px; background: var(--cursor); vertical-align: top; }
  .term svg.ic { display: inline-block; width: 13px; height: 13px; vertical-align: -2px; }
  .note { padding: 8px 12px; font-size: 12px; color: var(--mu); display: flex; align-items: center; gap: 10px; }
  .btn { height: 22px; padding: 0 10px; border-radius: 6px; border: .5px solid var(--line); display: inline-flex; align-items: center; font-size: 12px; color: var(--text); background: var(--ink6); }
  /* look::menu: the floating surface, 6 inside, rows 24. */
  .menu { position: absolute; background: var(--float); border-radius: 12px; box-shadow: 0 0 0 .5px var(--line), var(--pop); padding: 6px; width: 250px; }
  .menu .mi { height: 24px; display: flex; align-items: center; gap: 6px; padding: 0 2px 0 8px; border-radius: 6px; white-space: nowrap; }
  .menu .mi span { overflow: hidden; text-overflow: ellipsis; flex: 1; min-width: 0; }
  .menu .mi.on { background: var(--ink8); }
  .menu .mi svg.ic { width: 12px; height: 12px; color: var(--text); }
  .menu .mi .x svg.ic { color: var(--mu); }
  .menu .mi.new svg.ic { color: var(--mu); width: 14px; height: 14px; }
  .menu .sep { height: .5px; background: var(--line); margin: 5px 0; }
  .tick { width: 12px; flex: none; }
  /* The measured picture: bands beside the built pane's own picture. */
  .ruler { display: flex; align-items: flex-start; background: var(--content); border-radius: 8px; overflow: hidden;
    box-shadow: 0 0 0 .5px var(--line), 0 6px 20px rgba(0,0,0,.18); }
  .ruler .marks { width: 286px; height: 220px; flex: none; position: relative; font-size: 12px; line-height: 14px; }
  .ruler .band { position: absolute; right: 0; width: 8px; }
  .ruler .legend { position: absolute; left: 14px; right: 20px; top: 22px; display: flex; flex-direction: column; gap: 9px; }
  .ruler .lab { display: flex; align-items: center; gap: 7px; white-space: nowrap; color: var(--text); }
  .ruler .lab i { width: 10px; height: 10px; border-radius: 2px; flex: none; }
  .ruler .lab span { flex: 1; min-width: 0; }
  .ruler .lab b { font-weight: 600; font-variant-numeric: tabular-nums; }
  .ruler .lab.sum { color: var(--mu); border-top: .5px solid var(--line); padding-top: 8px; }
  .ruler .lab.sum b { color: var(--text); }
  .ruler .shot { position: relative; width: 720px; height: 220px; flex: none; }
  .ruler .shot img { display: block; width: 720px; height: 220px; }
  .ruler .shot .lt { display: none; } [data-gx-theme=light] .ruler .shot .lt { display: block; } [data-gx-theme=light] .ruler .shot .dk { display: none; }
  .ruler .shot i { position: absolute; left: 0; right: 0; height: 0; border-top: 1px dashed var(--ink16); }
  .k1 { background: #8E8E93; } .k2 { background: #E5484D; } .k3 { background: #F5A524; } .k4 { background: #3E8ED0; } .k5 { background: #8E6BD6; }
'''

BLANK = '<div class="ln"></div>'
GLOBE = ic('globe')


def local_prompt(cmd='', cursor=True):
    cur = '<span class="cur"></span>' if cursor else ''
    return ('<div class="ln"><b class="c">airway-dexamethasone</b></div>'
            f'<div class="ln"><b class="g">❯</b> {cmd}{cur}</div>')


def server_prompt(cmd='', cursor=True, where='rnaseq/counts'):
    cur = '<span class="cur"></span>' if cursor else ''
    return (f'<div class="ln"><b class="y">ana</b> in <b class="g">{GLOBE} lab-server</b> in <b class="c">{where}</b></div>'
            f'<div class="ln"><b class="g">❯</b> {cmd}{cur}</div>')


ONE = BLANK + local_prompt()
SERVER = (BLANK + server_prompt('ls', cursor=False)
          + '<div class="ln">airway_counts.tsv  multiqc_report.html  samples.csv</div>'
          + BLANK + server_prompt())
SSH_ONLY = (BLANK + local_prompt('ssh lab-server', cursor=False)
            + '<div class="ln">Last login: Mon Dec 14 09:12:41 2026</div>'
            + BLANK + server_prompt(where='~'))
NARROW_SERVER = (BLANK + server_prompt('ls', cursor=False)
                 + '<div class="ln">airway_counts.tsv  samples.csv</div>'
                 + BLANK + server_prompt())

# Where the pane is a line shorter (today's two rows, C and A's other way show
# six lines where A and B show seven), the screen has scrolled by one line.
SERVER_6 = SERVER[len(BLANK):]
NARROW_SERVER_6 = NARROW_SERVER[len(BLANK):]

TITLES = ['Terminal', 'ana@lab-server: ~/rnaseq/counts', 'Terminal 3']


def track(picked='Terminal'):
    return '<div class="track">' + ''.join(
        f'<div class="tab{" on" if n == picked else ""}"><span>{n}</span></div>' for n in ['Console', 'Terminal', 'Jobs']) + '</div>'


FOLD = f'<div class="ib">{ic("chevron.down")}</div>'
PLUS = f'<div class="ib">{ic("add")}</div>'


def ttab(name, on=False):
    close = f'<div class="x">{ic("close")}</div>' if on else ''
    return f'<div class="tt"><div class="tab{" on" if on else ""}"><span>{name}</span></div>{close}</div>'


def ttabs(names, picked, fit=False):
    return f'<div class="tabs{" fit" if fit else ""}">' + ''.join(ttab(n, i == picked) for i, n in enumerate(names)) + '</div>'


def term(lines, top=0):
    lead = f'<div style="height:{top}px"></div>' if top else ''
    return f'<div class="term">{lead}{lines}</div>'


def pane(bar, body, w, h, extra=''):
    return (f'<div class="col" style="width:{w}px;height:{h}px"><div class="ed"></div>'
            f'<div class="pane">{bar}{body}</div>{extra}</div>')


def bar(*parts):
    return '<div class="bar">' + ''.join(parts) + '</div>'


def strip(inner, slim=False):
    return f'<div class="strip{" slim" if slim else ""}">{inner}<div class="grow"></div>{PLUS}</div>'


GROW = '<div class="grow"></div>'
DIV = '<div class="div"></div>'
W, H, NW = 720, 214, 360
LEFT = 9   # the leftover height above the first row in Juanjose's picture


def picker(name, open_=False):
    return f'<div class="pick{" open" if open_ else ""}"><span>{name}</span>{ic("chevron.down")}</div>'


def menu(left, top):
    rows = ''
    for i, n in enumerate(TITLES):
        on = i == 1
        tick = ic('check') if on else '<i class="tick"></i>'
        rows += f'<div class="mi{" on" if on else ""}">{tick}<span>{n}</span><div class="x">{ic("close")}</div></div>'
    return (f'<div class="menu" style="left:{left}px;top:{top}px">{rows}<div class="sep"></div>'
            f'<div class="mi new">{ic("add")}<span>New Terminal</span></div></div>')


# What the test app measured (points from the pane's top line; measured.md).
MEASURED = [  # class, height, label (en), label (zh)
    ('k1', 30, 'The Console | Terminal | Jobs bar', 'Console | Terminal | Jobs 这一栏'),
    ('k2', 28, 'The Terminal\'s own tab row', 'Terminal 自己的标签行'),
    ('k3', 6, 'Padding', '内边距'),
    ('k4', 12.5, 'Leftover height (0 to 19.5)', '凑不满一行的余高（0 到 19.5）'),
    ('k5', 20, 'The blank line the prompt prints', '提示符自己打的空行'),
]


def measured(zh=False):
    top = 14.5   # the crop starts 14 points above the pane's top line
    bands = legend = lines = ''
    for cls, h, en, cn in MEASURED:
        bands += f'<i class="band {cls}" style="top:{top}px;height:{h}px"></i>'
        legend += f'<div class="lab"><i class="{cls}"></i><span>{cn if zh else en}</span><b>{h:g}</b></div>'
        top += h
        if cls in ('k1', 'k2', 'k5'):
            lines += f'<i style="top:{top}px"></i>'
    total = sum(m[1] for m in MEASURED)
    legend += (f'<div class="lab sum"><span>{"第一行字上面一共" if zh else "Above the first line, in all"}</span><b>{total:g}</b></div>')
    return (f'<div class="ruler"><div class="marks"><div class="legend">{legend}</div>{bands}</div><div class="shot">'
            f'<img class="dk" src="measured/blankdark.png" alt=""><img class="lt" src="measured/blank.png" alt="">{lines}</div></div>')


def drawings():
    """(id, title, html)"""
    out = []
    # ---- Measured in the test app ----
    out.append(('measured', 'Measured: what stands above the first line (the built Terminal, a plain shell whose prompt prints a blank line)', measured()))
    out.append(('measured-zh', 'The same, with Chinese labels for the page', measured(True)))
    # ---- As built ----
    out.append(('now-one', 'Today: one terminal',
                pane(bar(track(), GROW, FOLD), strip(ttabs(['Terminal'], 0)) + term(ONE, LEFT), W, H)))
    out.append(('now-three', 'Today: three terminals, the second logged in to the server',
                pane(bar(track(), GROW, FOLD), strip(ttabs(TITLES, 1)) + term(SERVER_6, LEFT), W, H)))
    out.append(('now-narrow', 'Today: three terminals in a narrow pane (the tabs scroll sideways)',
                pane(bar(track(), GROW, FOLD), strip(ttabs(TITLES, 1)) + term(NARROW_SERVER_6, LEFT), NW, H)))
    # ---- A: one bar ----
    out.append(('a-one', 'A: one terminal',
                pane(bar(track(), GROW, PLUS, FOLD), term(ONE), W, H)))
    out.append(('a-three', 'A: three terminals, their tabs in the bar',
                pane(bar(track(), DIV, ttabs(TITLES, 1, fit=True), GROW, PLUS, FOLD), term(SERVER), W, H)))
    out.append(('a-narrow', 'A: narrow, the terminals in one picker',
                pane(bar(track(), DIV, picker(TITLES[1]), GROW, PLUS, FOLD), term(NARROW_SERVER), NW, H)))
    out.append(('a-narrow-open', 'A: narrow, the picker open',
                pane(bar(track(), DIV, picker(TITLES[1], True), GROW, PLUS, FOLD), term(NARROW_SERVER), NW, H,
                     extra=menu(100, 14 + 28))))
    out.append(('a-narrow-scroll', 'A: narrow, the tabs scroll sideways in the bar instead',
                pane(bar(track(), DIV, '<div class="grow" style="display:flex;overflow:hidden">' + ttabs(TITLES, 1) + '</div>', PLUS, FOLD),
                     term(NARROW_SERVER), NW, H)))
    # ---- A2: a second row only with two or more ----
    out.append(('a2-three', 'A, other way: with two or more terminals a second row appears',
                pane(bar(track(), GROW, PLUS, FOLD), strip(ttabs(TITLES, 1), slim=True).replace(PLUS, '') + term(SERVER_6), W, H)))
    out.append(('a2-narrow', 'A, other way: narrow',
                pane(bar(track(), GROW, PLUS, FOLD), strip(ttabs(TITLES, 1), slim=True).replace(PLUS, '') + term(NARROW_SERVER_6), NW, H)))
    # ---- B: one terminal, no tabs ----
    out.append(('b-one', 'B: the one terminal',
                pane(bar(track(), GROW, FOLD), term(ONE), W, H)))
    out.append(('b-three', 'B: no second terminal; the server is reached by typing ssh in the one there is',
                pane(bar(track(), GROW, FOLD), term(SSH_ONLY), W, H)))
    out.append(('b-narrow', 'B: narrow',
                pane(bar(track(), GROW, FOLD), term(BLANK + server_prompt(where='~')), NW, H)))
    # ---- C: today's two rows, slimmer ----
    out.append(('c-one', 'C: one terminal',
                pane(bar(track(), GROW, FOLD), strip(ttabs(['Terminal'], 0), slim=True) + term(ONE), W, H)))
    out.append(('c-three', 'C: three terminals',
                pane(bar(track(), GROW, FOLD), strip(ttabs(TITLES, 1), slim=True) + term(SERVER_6), W, H)))
    out.append(('c-narrow', 'C: narrow (the tabs scroll sideways, as today)',
                pane(bar(track(), GROW, FOLD), strip(ttabs(TITLES, 1), slim=True) + term(NARROW_SERVER_6), NW, H)))
    # ---- The leftover: above (today) or below ----
    out.append(('left-top', 'The leftover height above the first line (today; 19 points here)',
                pane(bar(track(), GROW, PLUS, FOLD), term(local_prompt(), 19), 420, 136)))
    out.append(('left-bottom', 'The leftover height under the last line (proposed)',
                pane(bar(track(), GROW, PLUS, FOLD), term(local_prompt()), 420, 136)))
    # ---- The only terminal's shell has ended ----
    ended = ('<div class="ln"><b class="c">airway-dexamethasone</b></div><div class="ln"><b class="g">❯</b> exit</div>')
    out.append(('ended-keep', 'The only shell ended: its screen stays, with New Terminal',
                pane(bar(track(), GROW, PLUS, FOLD),
                     f'<div class="term" style="flex:none">{ended}</div>'
                     f'<div class="note">Shell exited (0)<span class="btn">New Terminal</span></div>', 420, 134)))
    out.append(('ended-fresh', 'The only shell ended: a new one starts at once',
                pane(bar(track(), GROW, PLUS, FOLD), term(local_prompt()), 420, 134)))
    return out


def write_drawings():
    figs = ''
    for fid, title, html in drawings():
        for theme in ('dark', 'light'):
            attr = ' data-gx-theme="light"' if theme == 'light' else ''
            figs += (f'<section class="one" id="{fid}-{theme}"{attr}><h3>{title} ({theme})</h3>'
                     f'<div class="stage"><div class="sh">{html}</div></div></section>\n')
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Terminal redesign: drawings</title>
<style>
  body {{ margin: 0; padding: 24px; background: #111; color: #ddd; font: 13px -apple-system, sans-serif; }}
  section.one {{ margin: 0 0 28px; }}
  section.one[data-gx-theme=light] .stage {{ background: #ECECEC; }}
  .stage {{ display: inline-block; padding: 16px; background: #141414; }}
  h3 {{ font-weight: 500; margin: 0 0 8px; }}
  body.single {{ padding: 0; background: transparent; }}
  body.single section.one {{ display: none; margin: 0; }}
  body.single section.one.shown {{ display: block; }}
  body.single h3 {{ display: none; }}
{CSS}
</style>
</head>
<body>
<svg width="0" height="0" style="position:absolute">{SYMS}</svg>
{figs}
<script>
  var id = location.hash.slice(1);
  var one = id && document.getElementById(id);
  if (one) {{
    document.body.classList.add('single');
    one.classList.add('shown');
    var r = one.querySelector('.stage').getBoundingClientRect();
    document.body.setAttribute('data-size', Math.ceil(r.width) + 'x' + Math.ceil(r.height));
  }}
</script>
</body>
</html>
'''
    out = os.path.join(HERE, 'drawings.html')
    open(out, 'w', encoding='utf-8').write(doc)
    print('wrote', out, len(doc))


def write_pngs(only=None):
    chrome = os.environ.get('CHROME')
    profiles = os.environ.get('PROFILES')
    if not chrome or not profiles:
        sys.exit('--png needs CHROME (a headless Chromium) and PROFILES (a folder for fresh profiles)')
    url = 'file://' + os.path.join(HERE, 'drawings.html')
    flags = ['--headless', '--disable-gpu', '--hide-scrollbars', '--use-mock-keychain', '--password-store=basic',
             '--allow-file-access-from-files']
    for fid, _, _ in drawings():
        if only and fid not in only:
            continue
        for theme in ('light', 'dark'):
            one = f'{fid}-{theme}'
            profile = os.path.join(profiles, one)
            os.makedirs(profile)
            dom = subprocess.run([chrome, *flags, f'--user-data-dir={profile}-size', '--window-size=1600,1000', '--virtual-time-budget=2000',
                                  '--dump-dom', f'{url}#{one}'], check=True, capture_output=True, text=True, timeout=120).stdout
            size = re.search(r'data-size="(\d+)x(\d+)"', dom)
            if not size:
                sys.exit(f'{one}: the drawing did not report its size')
            mw, mh = int(size.group(1)), int(size.group(2))
            out = os.path.join(HERE, f'{one}.png')
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=2', f'--window-size={mw},{mh}',
                            '--virtual-time-budget=2000', f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=120)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        write_pngs([a for a in sys.argv[1:] if not a.startswith('--')])
