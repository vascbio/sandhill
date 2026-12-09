"""The rest of phase 1 for docs/design/stats-graphs-plan.md: several measures in one table, drawn before it is built (Q1125).

Writes, beside this file:

- phase1b-drawings.html: the two screens several measures add (the table read
  in, and its result as panels), at their real size, dark by default and light
  under [data-gx-theme=light]; #<id>-light or #<id>-dark shows one alone;
- with --png, p1b-<id>-light.png and p1b-<id>-dark.png, made by the headless
  Chromium named in CHROME with a fresh profile folder under PROFILES (a mock
  keychain and the basic password store), as phase1.py makes its own.

Run it with a plain interpreter: /usr/bin/python3 -I phase1b.py

It draws with phase1.py's and build.py's pieces. The data is made up, on a
human cell line: IL-6, TNF and IL-1β in the medium of THP-1 cells (a human
monocyte line) given vehicle, LPS, or LPS with dexamethasone, in four
experiments. Every number shown is worked out from it: each measure as ratios
(doublings), the ANOVA with the experiment as a block, then Dunnett's (the
same exact p as build.py's), and Holm's across every comparison shown, as the
RT-qPCR Guide adjusts across its targets.
"""

import importlib.util
import math
import os
import random
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location('stats_phase1', os.path.join(HERE, 'phase1.py'))
p1 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(p1)
b, wq = p1.b, p1.wq
ic, btn, table, chk, foot, figure, cell = wq.ic, wq.btn, wq.table, wq.chk, wq.foot, wq.figure, wq.cell
fact, facts_col, explore, opt = b.fact, b.facts_col, b.explore, b.opt
frame, ytick, ylab, xlab, fig_frame = wq.frame, wq.ytick, wq.ylab, wq.xlab, wq.fig_frame
mean = wq.mean

GROUPS = ['Vehicle', 'LPS', 'LPS + Dex']
COLOURS = {'Vehicle': '#E64B35', 'LPS': '#4DBBD5', 'LPS + Dex': '#00A087'}
MEASURES = ['IL-6', 'TNF', 'IL-1β']
EXPS = ['Exp 1', 'Exp 2', 'Exp 3', 'Exp 4']
# pg/mL in the medium: LPS raises all three; dexamethasone brings IL-6
# down most, TNF less, IL-1β hardly.
BASE = {'IL-6': (24.0, 2600.0, 31.0), 'TNF': (18.0, 940.0, 300.0), 'IL-1β': (6.0, 170.0, 150.0)}


def make():
    r = random.Random(7)
    data = {}
    for m in MEASURES:
        rows = []
        for _ in EXPS:
            day = math.exp(r.gauss(0, .3))
            rows.append([round(v * day * math.exp(r.gauss(0, .42)), 1) for v in BASE[m]])
        data[m] = rows
    return data


DATA = make()
RES = {m: b.blocked(DATA[m], math.log2) for m in MEASURES}


def holm(ps):
    order = sorted(range(len(ps)), key=lambda i: ps[i])
    out, running = [0.0] * len(ps), 0.0
    for rank, i in enumerate(order):
        running = max(running, min(1.0, (len(ps) - rank) * ps[i]))
        out[i] = running
    return out


DUNNETT = [c[3] for m in MEASURES for c in RES[m]['cmp']]
ACROSS = holm(DUNNETT)


def fp(p):
    return b.fp(p)


def pword(p):
    return b.pword(p)


def times(x):
    return f'{2 ** x:.1f}' if 2 ** x < 10 else f'{2 ** x:.0f}'


# ---------------------------------------------------------------- the figure: a panel for each measure

PW, PH = 230, 330


def panel(m, ix, x_at):
    res = RES[m]
    cols = res['cols']
    lo = math.floor(min(v for c in cols for v in c)) - .5
    hi = math.ceil(max(v for c in cols for v in c)) + .5
    x0, x1, y0, y1 = x_at + 52, x_at + PW - 10, 74, PH - 46

    def yy(v):
        return y1 - (v - lo) / (hi - lo) * (y1 - y0)
    out = [frame(x0, y0, x1, y1)]
    step = 2 if hi - lo > 6 else 1
    k = math.ceil(lo)
    while k <= hi:
        out.append(ytick(x0, yy(k), f'{2 ** k:g}'))
        k += step
    out.append(f'<text x="{(x0 + x1) / 2:.1f}" y="{y0 - 52}" font-size="12" fill="#000" text-anchor="middle">{m}</text>')
    if ix == 0:
        out.append(ylab('In the medium (pg/mL)', x0, y0, y1, 40))
    bw = (x1 - x0) / 3
    cx = [x0 + (i + .5) * bw for i in range(3)]
    for e in range(len(EXPS)):
        pts = ' '.join(f'{cx[i] + (e - 1.5) * 5:.1f},{yy(cols[i][e]):.1f}' for i in range(3))
        out.append(f'<polyline points="{pts}" fill="none" stroke="#9a9a9a" stroke-width=".7"/>')
    q = wq.t_q(len(EXPS) - 1)
    for i, g in enumerate(GROUPS):
        mid, s = mean(cols[i]), wq.sd(cols[i])
        half = q * s / math.sqrt(len(EXPS))
        out.append(f'<line x1="{cx[i]:.1f}" x2="{cx[i]:.1f}" y1="{yy(mid - half):.1f}" y2="{yy(mid + half):.1f}" stroke="#000" stroke-width="1"/>')
        out.append(f'<line x1="{cx[i] - 13:.1f}" x2="{cx[i] + 13:.1f}" y1="{yy(mid):.1f}" y2="{yy(mid):.1f}" stroke="#000" stroke-width="1.6"/>')
        for e, v in enumerate(cols[i]):
            out.append(f'<circle cx="{cx[i] + (e - 1.5) * 5:.1f}" cy="{yy(v):.1f}" r="3.2" fill="{COLOURS[g]}" stroke="#000" stroke-width=".7"/>')
        out.append(xlab(cx[i], y1, g, size=10))
    # The brackets carry the p across the measures (Holm's), as the table's last column.
    base = MEASURES.index(m) * 2
    for j, (by, i) in enumerate([(y0 - 10, 1), (y0 - 30, 2)]):
        p = ACROSS[base + i - 1]
        out.append(f'<path d="M{cx[0]:.1f},{by + 5}V{by}H{cx[i]:.1f}V{by + 5}" fill="none" stroke="#000" stroke-width=".8"/>'
                   f'<text x="{(cx[0] + cx[i]) / 2:.1f}" y="{by - 3}" font-size="10" fill="#000" text-anchor="middle">{pword(p)}</text>')
    return ''.join(out)


def fig_panels():
    w = PW * 3
    inner = ''.join(panel(m, i, i * PW) for i, m in enumerate(MEASURES))
    inner += (f'<text x="{w / 2}" y="{PH - 10}" font-size="10" fill="#000" text-anchor="middle">Dots: 4 experiments, joined. Line: the mean on this scale. '
              'Bar: its 95% interval. p: Dunnett’s, then Holm’s across the 3 measures.</text>')
    return fig_frame(inner, w, PH)


# ---------------------------------------------------------------- the table read in

def read_grid(sel=None):
    widths = [100, 84, 78, 78, 78]
    cg = '<col style="width:30px">' + ''.join(f'<col style="width:{c}px">' for c in widths)
    th = ('<th class="no"></th><th class="l">Experiment</th><th class="l">Group</th>'
          + ''.join(f'<th>{m}</th>' for m in MEASURES))
    body = ''
    n = 0
    for e, exp in enumerate(EXPS):
        for g_ix, g in enumerate(GROUPS):
            n += 1
            tds = (f'<td class="no">{n}</td><td class="rn">{exp}</td>'
                   f'<td class="rn"><i class="dot" style="background:{COLOURS[g]}"></i>{g}</td>')
            for m in MEASURES:
                v = DATA[m][e][g_ix]
                tds += f'<td{" class=sel" if sel == (n - 1, m) else ""}>{v:,.1f}</td>'
            body += f'<tr>{tds}</tr>'
    total = 30 + sum(widths)
    bar = (f'<div class="gridbar"><span class="nm">cytokines</span><span class="mu">read from its file</span><span class="grow"></span>'
           f'{btn("Edit a Copy")}</div>')
    return f'<div class="gridbox" style="width:{total + 1}px">{bar}<table class="gr" style="width:{total}px"><colgroup>{cg}</colgroup><tr>{th}</tr>{body}</table></div>'


PROJECT = 'Cytokines'
TABS = [('skill', 'Guide', True, False), ('table', 'cytokines', False, True)]
HEAD = 'Explore a Table · measurements by group · 3 measures, 3 groups, 4 experiments · on This Mac'
FACTS = (fact('Table', 'Measurements by group, a column for each measure', 'found in the table')
         + fact('Groups', 'Vehicle, LPS, LPS + Dex', 'found in the table: the column Group')
         + fact('Measures', 'IL-6, TNF, IL-1β', 'found in the table: the columns of numbers')
         + fact('One row is', 'One sample; Experiment says which experiment', 'suggested')
         + fact('Compare with', 'Vehicle', 'found in the table: its name')
         + fact('Values', 'In the medium, pg/mL', 'you said'))


def measures_table():
    """A table with several measures, read from its file: a column naming the group, a column naming the experiment, a column for each measure."""
    main = ('<div class="gtitle">Your numbers</div>'
            '<div class="prose line1">36 numbers read from its file: 12 rows, each one sample, a column saying its group and one saying its experiment, '
            'and 3 columns of numbers, each a measure. The file stays where it is: Edit a Copy to change a number.</div>'
            + read_grid() +
            '<div class="qbox" style="max-width:720px"><span class="h">What is one row?<span class="tagg">Guess</span></span>'
            + opt(False, 'A separate sample each time, nothing shared', 'The column Experiment is left out: the 12 samples share nothing.')
            + opt(True, 'One sample of an experiment that has every group',
                  'The column Experiment says which: the test compares the groups inside each of the 4 experiments.')
            + '<div class="brow"><span class="mu">Sandhill guesses the second because the column is named Experiment and each holds every group once.</span>'
            + '<span class="grow"></span>' + btn('That Is Right', 'pri') + '</div></div>')
    notes = wq.notes_col(1,
                         chk('warn', 'What one row is decides the test, and only you know it. Answer it under the table.')
                         + chk('ok', '36 numbers read, none missing, none turned into a date or text.')
                         + chk('ok', '3 measures, each a column of its own: each is compared on its own, and its figure is a panel of one figure.')
                         + chk('ok', 'Every group has 4 values in each measure, one in each experiment.')
                         + chk('ok', 'Vehicle is taken as the group the others are compared with: it is named so. Change it in What we know.'),
                         'the columns Sandhill took for what. A column of numbers is a measure; one of words says the group; one named Experiment, '
                         'Donor or Mouse says which rows belong together.')
    ft = foot('warn', 'Waiting for one answer: what one row is.', [btn('Compare Groups', 'off')])
    return explore('p1b-measures-table', PROJECT, HEAD, [], facts_col([('cytokines', True)], FACTS), main, notes, ft, TABS)


def result_rows():
    rows = []
    i = 0
    for m in MEASURES:
        for g, (d, a, c, p) in zip(GROUPS[1:], RES[m]['cmp']):
            rows.append((m if g == 'LPS' else '', f'{g} with Vehicle', f'{times(d)} times', f'{times(a)} to {times(c)}', fp(p), fp(ACROSS[i])))
            i += 1
    return table(['Measure', 'Comparison', 'Ratio', '95% interval', 'p (Dunnett’s)', 'p, 3 measures (Holm’s)'], rows,
                 [70, None, 90, 110, 100, 150], 'tight', align=['', '', 'r', 'r', 'r', 'r'])


def sentence(m):
    (d1, a1, c1, _), (d2, a2, c2, _) = RES[m]['cmp']
    base = MEASURES.index(m) * 2
    p1_, p2_ = ACROSS[base], ACROSS[base + 1]
    tail = ': by this test it cannot be told from Vehicle' if p2_ >= .05 else ''
    return (f'{m}: LPS is {times(d1)} times Vehicle ({times(a1)} to {times(c1)}, {pword(p1_)}); with dexamethasone, {times(d2)} times '
            f'({times(a2)} to {times(c2)}, {pword(p2_)}){tail}.')


def measures_results():
    """The result: a panel for each measure, one comparisons table, each p also adjusted across the measures."""
    sents = ''.join(f'<span class="line1 sent">{sentence(m)}</span>' for m in MEASURES)
    main = ('<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">Each group with Vehicle, inside each experiment, for each of the 3 measures. Compared as ratios.</div>'
            + sents +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>For each measure, ANOVA with the experiment as a block, then Dunnett’s test; '
            f'Holm’s across the measures</b>{btn("Change…")}</div>'
            + f'<div class="cell" style="width:{PW * 3}px"><div class="widefig">{fig_panels()}</div>'
              f'<div class="cname"><span>Cytokines by group</span>{btn("Options…")}</div></div>'
            + f'<div class="prose line1" style="margin-top:6px">Among the three groups: IL-6 F(2, {RES["IL-6"]["df"]}) = {RES["IL-6"]["F"]:.1f}; '
            f'TNF F(2, {RES["TNF"]["df"]}) = {RES["TNF"]["F"]:.1f}; IL-1β F(2, {RES["IL-1β"]["df"]}) = {RES["IL-1β"]["F"]:.1f}.</div>'
            + result_rows())
    n_ns = sum(1 for p in ACROSS if p >= .05)
    notes = wq.notes_col(0,
                         chk('ok', '3 measures, each compared on its own, the same way: as ratios, inside each of the 4 experiments.')
                         + chk('ok', '6 comparisons, 2 in each measure. Dunnett’s test keeps the chance of a false alarm at 5% inside a measure; '
                               'Holm’s adjustment keeps it at 5% across the 3 measures, as the RT-qPCR Guide does across its targets. From 10 measures '
                               'it is Benjamini and Hochberg’s, which holds the share of false alarms instead.')
                         + chk('ok', '4 values in a group are too few for a test of their shape to tell anything; the dots show no value far from the rest.')
                         + chk('ok', 'No value left out.'),
                         f'each panel’s own axis: the measures differ a hundredfold, so each is drawn on its own scale. {n_ns} of the 6 comparisons '
                         'cannot be told from Vehicle once the 3 measures are counted.')
    ft = foot('ok', '6 comparisons with Vehicle across 3 measures.', [btn('Change…'), btn('Script and Methods…')])
    return explore('p1b-measures-results', PROJECT, HEAD, [], facts_col([('cytokines', True)], FACTS.replace('suggested', 'you said')),
                   main, notes, ft, TABS, h=b.H + 140)


def drawings():
    return [
        ('p1b-measures-table', 'Several measures in one table, read from its file', measures_table(),
         'Section 3’s three cytokines, each a column of its own: a column of words says the group, one named Experiment says which rows go together, '
         'and each column of numbers is a measure. What we know says so; what one row is waits, as always.'),
        ('p1b-measures-results', 'Their result: a panel for each measure', measures_results(),
         'Section 4’s panels of one figure, as RT-qPCR draws its targets; one comparisons table with a Measure column; each p also adjusted across '
         'the measures with Holm’s (Benjamini and Hochberg’s from ten measures).'),
    ]


CSS = p1.CSS + r'''
  .optbox { border: .5px solid var(--hair); border-radius: 12px; padding: 8px 10px; display: flex; flex-direction: column; gap: 6px; max-width: 820px; }
  .optbox .qh { display: flex; align-items: center; gap: 6px; }
  .optbox .qfoot { display: flex; align-items: center; gap: 8px; justify-content: space-between; }
  .widefig { border: .5px solid var(--hair); border-radius: 12px; overflow: hidden; background: #fff; }
  .widefig svg { display: block; width: 100%; height: auto; }
'''


def write_drawings():
    figs = ''.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in wq.SYMS.items())
    head = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Statistics and graphs, phase 1: several measures</title>
<style>{CSS}
</style>
</head>
<body>
<!-- Several measures in one table, for docs/design/stats-graphs-plan.md. Not
     a Live page. Each mockup at its real size, Interface size 14, Glass off:
     dark on .sh, light under [data-gx-theme=light]. #<id>-light or #<id>-dark
     shows one alone. The data is made up, on a human cell line; phase1b.py
     makes this file. -->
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
    out = os.path.join(HERE, 'phase1b-drawings.html')
    open(out, 'w', encoding='utf-8').write(head)
    print('wrote', out, len(head))


def write_pngs():
    # As phase1.py's writer, for this file's drawings.
    mine = os.path.join(HERE, 'phase1b-drawings.html')
    chrome = os.environ.get('CHROME')
    profiles = os.environ.get('PROFILES')
    if not chrome or not profiles:
        sys.exit('--png needs CHROME (a headless Chromium) and PROFILES (a folder for fresh profiles)')
    url = 'file://' + mine
    flags = ['--headless', '--disable-gpu', '--hide-scrollbars', '--use-mock-keychain', '--password-store=basic']
    for fid, _, _, _ in drawings():
        for theme in ('light', 'dark'):
            one = f'{fid}-{theme}'
            profile = os.path.join(profiles, one)
            os.makedirs(profile)
            dom = subprocess.run([chrome, *flags, f'--user-data-dir={profile}-size', '--window-size=1600,1300', '--virtual-time-budget=2000',
                                  '--dump-dom', f'{url}#{one}'], check=True, capture_output=True, text=True, timeout=90).stdout
            mw, mh = map(int, re.search(r'data-size="(\d+)x(\d+)"', dom).groups())
            out = os.path.join(HERE, f'{one}.png')
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.25', f'--window-size={mw},{mh}',
                            f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=90)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        write_pngs()
