"""An Explore session as one file to send (Q1217), drawn before it is built.

Juanjose answered Q1217 "保持文件夹，加单文件打包": an Explore session stays
a folder as it is, and gains Save as One File…, the folder packed into a
single file that Sandhill opens again by a double-click or a drop, with the
same plain files inside.

Writes, beside this file:

- one-file-drawings.html: the changed screens at their real size, dark by
  default and light under [data-gx-theme=light]; #<id>-light or #<id>-dark
  shows one alone;
- with --png, of-<id>-light.png and of-<id>-dark.png, made by the headless
  Chromium named in CHROME with a fresh profile folder under PROFILES (a mock
  keychain and the basic password store), as phase5.py makes its own.

Run it with a plain interpreter: /usr/bin/python3 -I one_file.py

It draws with phase5.py's, build.py's and the western-qpcr drawings' pieces.
The session drawn is phase 1's made-up PSA ELISA (LNCaP cells, a human
prostate cancer line), its result as phase 1 drew it.
"""

import importlib.util
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location('stats_phase5', os.path.join(HERE, 'phase5.py'))
p5 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(p5)
b, wq = p5.b, p5.wq
ic, btn, chk, foot, figure = wq.ic, wq.btn, wq.chk, wq.foot, wq.figure
fact, explore = b.fact, b.explore

PROJECT = 'PSA ELISA'
FILE = 'PSA ELISA.sandhill-session'


def session_col(actions_extra='', note=''):
    """The session's column: its actions (Save as One File… beside Save Session… and Export…), its table, What we know."""
    acts = btn('New Table…') + btn('Add Table…') + btn('Save Session…') + btn('Export…') + actions_extra
    return (f'<div class="xacts">{acts}</div>{note}<div class="xh">Tables</div><div class="xpills"><span class="pill on">psa-elisa</span></div>'
            f'<div class="xh">What we know</div><div class="facts2">{b.PSA_FACTS_DONE}</div>')


def file_icon(name, size=64):
    """The file's icon as Finder would show it: a page with the crane's colours and the word Session."""
    return (f'<span class="ficon" style="width:{size}px;height:{size * 1.22:.0f}px"><span class="fold"></span>'
            f'<span class="crane">{ic("table", "s16")}</span><span class="fword">SESSION</span></span>'
            f'<span class="fname">{name}</span>')


def overlay(window, card):
    """A card over the window, which dims what is behind it a little (as the Keep card does)."""
    i = window.rindex('</div>')
    return window[:i] + f'<div class="ovl"><div class="ocard">{card}</div></div>' + window[i:]


def save_card():
    rows = ''.join(f'<div class="inrow"><span class="ok">{ic("step.done", "s12")}</span><span><b>{t}</b><span class="mu">{d}</span></span></div>'
                   for t, d in [
                       ('The table', 'tables/psa-elisa.tsv, as typed'),
                       ('What we know', 'each answer, each test’s and each figure’s settings, the figure pages'),
                       ('The results', 'the comparisons and the figures, so they show without R'),
                       ('The steps and scripts', 'steps.R and scripts/, to run again in R')])
    return ('<div class="ohead">Save as One File</div>'
            '<div class="prose">The session packed into one file to send: Sandhill opens it again with a double-click. The session’s folder stays as it is.</div>'
            f'<div class="frow"><span class="lbl">Name</span>{wq.field("PSA ELISA", style="width:260px")}<span class="mu">.sandhill-session</span></div>'
            f'<div class="frow"><span class="lbl">Where</span>{wq.field("Desktop", dd=True, style="width:260px")}{btn("Choose…")}</div>'
            '<div class="sub">What goes in</div>' + rows +
            '<div class="frow" style="margin-top:4px"><span class="lbl"></span><span class="mu">1.8 MB. The same plain files as the folder (TSV, JSON, R, PDF and PNG), '
            'in a zip under its own name.</span></div>'
            f'<div class="fsee">{file_icon(FILE)}</div>'
            f'<div class="obtns"><span class="grow"></span>{btn("Cancel")}{btn("Save", "pri")}</div>')


def save():
    """Save as One File…: the card over the session, beside Save Session… and Export…."""
    ft = foot('warn', '2 comparisons with Vehicle. 1 warning: the groups do not vary alike.', [btn('Change…'), btn('Script and Methods…')])
    w = explore('of-save', PROJECT, b.HEAD, [], session_col(btn('Save as One File…', 'on')), b.results_main(), b.results_notes(), ft, b.TABS)
    return overlay(w, save_card())


def opened():
    """The file opened by a double-click: a copy unpacked into Sandhill's own storage and opened as a session, saying where it came from."""
    note = (f'<div class="came"><span class="mu">{ic("folder", "s12")}</span><span>Opened from <b>{FILE}</b>, made on 10 December 2026 with Sandhill '
            '0.1.0. This is a copy in Sandhill’s own storage: Save Session… keeps it where you choose. The file is left as it is.</span></div>')
    ft = foot('warn', '2 comparisons with Vehicle. 1 warning: the groups do not vary alike.', [btn('Change…'), btn('Script and Methods…')])
    return explore('of-opened', PROJECT, 'Explore a Table · measurements by group · 3 groups, 5 experiments · opened from a file · on This Mac', [],
                   session_col(note=note), b.results_main(), b.results_notes(), ft, b.TABS)


def again():
    """The same file opened again: the copy opened before, unless it changed since, when both are offered."""
    card = ('<div class="ohead">PSA ELISA is open already</div>'
            f'<div class="fsee">{file_icon(FILE, 48)}</div>'
            '<div class="prose">You opened this file on 10 December, and its copy has changed since: a table was retyped and compared again.</div>'
            + b.opt(True, 'Go to the Copy', 'Your copy, with its changes. The file is not read again.')
            + b.opt(False, 'Open the File Again', 'A fresh copy of the file as it was sent, beside the one you changed; it is named PSA ELISA 2.')
            + f'<div class="obtns"><span class="grow"></span>{btn("Cancel")}{btn("Go to the Copy", "pri")}</div>')
    ft = foot('warn', '2 comparisons with Vehicle. 1 warning: the groups do not vary alike.', [btn('Change…'), btn('Script and Methods…')])
    w = explore('of-again', PROJECT, 'Explore a Table · measurements by group · 3 groups, 5 experiments · opened from a file · on This Mac', [],
                session_col(), b.results_main(), b.results_notes(), ft, b.TABS)
    return overlay(w, card)


def newer():
    """A file from a newer Sandhill: what this one reads opens, a line says what was left out."""
    note = ('<div class="came warnline"><span class="warn">' + ic('warning', 's12') + '</span><span>Opened from <b>PSA ELISA.sandhill-session</b>, made with '
            'Sandhill 0.3.0, newer than this one (0.1.0). The tables, the answers and the results opened; one setting of Figure 1 this Sandhill does not '
            'know was left out, so the page is drawn without it. A newer Sandhill opens it all.</span></div>')
    ft = foot('warn', '2 comparisons with Vehicle. 1 warning: the groups do not vary alike.', [btn('Change…'), btn('Script and Methods…')])
    return explore('of-newer', PROJECT, 'Explore a Table · measurements by group · 3 groups, 5 experiments · opened from a file · on This Mac', [],
                   session_col(note=note), b.results_main(), b.results_notes(), ft, b.TABS)


def drawings():
    return [
        ('of-save', 'Save as One File…', save(),
         'Beside Save Session… and Export… in the session’s actions: the file’s name and place, what goes in, its size, and its icon in Finder.'),
        ('of-opened', 'Opening such a file', opened(),
         'A double-click in Finder (or a drop on Sandhill, or Choose a File…): a copy unpacked into Sandhill’s own storage and opened as the session it '
         'was, its results showing without R; a line says where it came from.'),
        ('of-again', 'The same file opened again', again(),
         'Back to the copy opened before; when that copy changed since, Sandhill asks: the changed copy, or the file afresh beside it.'),
        ('of-newer', 'A file from a newer Sandhill', newer(),
         'What this Sandhill reads opens; a line says what was left out and that a newer Sandhill reads it all.'),
    ]


CSS = p5.CSS + r'''
  .ovl { position: absolute; inset: 39px 0 0 0; background: rgba(0,0,0,.18); display: flex; align-items: center; justify-content: center; z-index: 4; }
  .ocard { width: 560px; background: var(--float); border-radius: 12px; padding: 16px; display: flex; flex-direction: column; gap: 8px;
    box-shadow: 0 0 0 .5px rgba(0,0,0,.35), 0 12px 40px rgba(0,0,0,.3); }
  .ohead { font-weight: 600; font-size: 15px; }
  .obtns { display: flex; gap: 8px; margin-top: 6px; }
  .inrow { display: flex; gap: 6px; align-items: flex-start; }
  .inrow > span:last-child { display: flex; flex-direction: column; }
  .inrow .mu { color: var(--gmu); }
  .fsee { display: flex; align-items: center; gap: 10px; padding: 6px 0; }
  .ficon { position: relative; display: inline-flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; background: #fff;
    border-radius: 4px; box-shadow: 0 0 0 .5px rgba(0,0,0,.35), 0 2px 4px rgba(0,0,0,.2); color: #2f6f8f; flex: none; }
  .ficon .fold { position: absolute; top: 0; right: 0; width: 14px; height: 14px; background: linear-gradient(225deg, var(--float) 50%, #dfe6ea 50%); }
  .ficon .fword { font-size: 8px; letter-spacing: .08em; color: #2f6f8f; }
  .fname { color: var(--text); }
  .came { display: flex; gap: 6px; align-items: flex-start; padding: 6px 8px; border-radius: 8px; background: var(--ink6); }
  .came .mu, .came .warn { flex: none; padding-top: 2px; }
  .warnline { border: .5px solid var(--warn); }
  .xacts .btn.on { box-shadow: inset 0 0 0 1.5px var(--acc); }
'''


def write_drawings():
    figs = ''.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in wq.SYMS.items())
    head = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Explore a Table: a session as one file to send</title>
<style>{CSS}
</style>
</head>
<body>
<!-- An Explore session saved as one file (Q1217), for
     docs/design/stats-graphs-plan.md. Not a Live page. Each mockup at its
     real size, Interface size 14, Glass off: dark on .sh, light under
     [data-gx-theme=light]. #<id>-light or #<id>-dark shows one alone. The
     session is phase 1's made-up PSA ELISA; one_file.py makes this file. -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true">
{syms}
</svg>
{figs}
<script>
(function () {{
  var m = /^#(.+)-(light|dark)$/.exec(location.hash);
  var theme = m ? m[2] : (/light/.test(location.hash) ? 'light' : 'dark');
  if (theme === 'light') document.documentElement.setAttribute('data-gx-theme', 'light');
  if (m) {{
    document.body.classList.add('solo');
    document.querySelectorAll('figure.drawing').forEach(function (f) {{ if (f.id !== m[1]) f.remove(); }});
    var f = document.querySelector('figure.drawing');
    if (f) {{
      f.style.width = 'max-content';
      document.body.setAttribute('data-size', Math.ceil(f.getBoundingClientRect().width) + 'x' + Math.ceil(f.getBoundingClientRect().height));
    }}
  }}
}})();
</script>
</body>
</html>
'''
    out = os.path.join(HERE, 'one-file-drawings.html')
    open(out, 'w', encoding='utf-8').write(head)
    print('wrote', out, len(head))


def write_pngs(only=None):
    mine = os.path.join(HERE, 'one-file-drawings.html')
    chrome = os.environ.get('CHROME')
    profiles = os.environ.get('PROFILES')
    if not chrome or not profiles:
        sys.exit('--png needs CHROME (a headless Chromium) and PROFILES (a folder for fresh profiles)')
    url = 'file://' + mine
    flags = ['--headless', '--disable-gpu', '--hide-scrollbars', '--use-mock-keychain', '--password-store=basic']
    for fid, _, _, _ in drawings():
        if only and fid not in only:
            continue
        for theme in ('light', 'dark'):
            one = f'{fid}-{theme}'
            profile = os.path.join(profiles, one)
            os.makedirs(profile)
            dom = subprocess.run([chrome, *flags, f'--user-data-dir={profile}-size', '--window-size=1600,1500', '--virtual-time-budget=2000',
                                  '--dump-dom', f'{url}#{one}'], check=True, capture_output=True, text=True, timeout=90).stdout
            mw, mh = map(int, re.search(r'data-size="(\d+)x(\d+)"', dom).groups())
            out = os.path.join(HERE, f'{one}.png')
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.25', f'--window-size={mw},{mh}',
                            f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=90)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        only = [a for a in sys.argv[1:] if not a.startswith('--')]
        write_pngs(only or None)
