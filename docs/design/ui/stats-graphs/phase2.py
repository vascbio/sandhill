"""Phase 2 of docs/design/stats-graphs-plan.md: the Guides on the engine, and two things varied, drawn before it is built (Q1139).

Writes, beside this file:

- phase2-drawings.html: the eight screens phase 2 changes, at their real size,
  dark by default and light under [data-gx-theme=light]; #<id>-light or
  #<id>-dark shows one alone;
- with --png, p2-<id>-light.png and p2-<id>-dark.png, made by the headless
  Chromium named in CHROME with a fresh profile folder under PROFILES (a mock
  keychain and the basic password store), as phase1.py makes its own.

Run it with a plain interpreter: /usr/bin/python3 -I phase2.py

It draws with phase1.py's, build.py's and the western-qpcr drawings' pieces.
Every study is made up, on human cells or people, and every number shown is
worked out here from it:

- the image Guide: LNCaP cells on coverslips given vehicle, R1881 or R1881 with
  enzalutamide, 4 coverslips a group, 6 fields each; Ki-67-positive cells and
  AR in the nucleus; one-way ANOVA on the coverslips, then Dunnett's (the exact
  p of build.py), then Holm's across every comparison of both measures;
- RT-qPCR: the approved fold-change drawing's samples (western-qpcr/build.py),
  now with Dunnett's exact p in place of its stand-in, and Holm's across the 6;
- two things varied: LNCaP and PC-3 cells (PC-3 has no androgen receptor)
  given the same three treatments in 3 experiments; viable cells after 5 days;
  two-way ANOVA with the experiment as a block on doublings, Dunnett's inside
  each cell line, Holm's across the two lines;
- the same people again: CRP in the blood of 6 people before knee surgery and
  on days 2 and 7, one value missing; a mixed model (each person's own level,
  fitted by REML as nlme fits it, its degrees of freedom nlme's), then each day
  with Before, Dunnett's for those correlations by a seeded draw of 400,000;
- repeats inside samples: an androgen-responsive luciferase, 3 wells in each of
  3 experiments; each experiment's wells averaged, then the blocked ANOVA.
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
fact, facts_col, explore, opt, pills = b.fact, b.facts_col, b.explore, b.opt, b.pills
frame, ytick, ylab, xlab, fig_frame = wq.frame, wq.ytick, wq.ylab, wq.xlab, wq.fig_frame
mean, sd = wq.mean, wq.sd
GROUPS, NPG = b.GROUPS, b.NPG


def fp(p):
    return b.fp(p)


def pword(p):
    return b.pword(p)


def holm(ps):
    order = sorted(range(len(ps)), key=lambda i: ps[i])
    out, running = [0.0] * len(ps), 0.0
    for rank, i in enumerate(order):
        running = max(running, min(1.0, (len(ps) - rank) * ps[i]))
        out[i] = running
    return out


def times(x):
    v = 2 ** x
    return f'{v:.2f}' if v < 1 else (f'{v:.1f}' if v < 10 else f'{v:.0f}')


def num(x, nd=1):
    return f'{x:.{nd}f}'.replace('-', '−')


def one_way(cols):
    """One-way ANOVA, then each column with the first (Dunnett's, equal groups)."""
    k, n = len(cols), len(cols[0])
    gm = mean([v for c in cols for v in c])
    sse = sum((v - mean(c)) ** 2 for c in cols for v in c)
    df = k * n - k
    mse = sse / df
    F = n * sum((mean(c) - gm) ** 2 for c in cols) / (k - 1) / mse
    se = math.sqrt(2 * mse / n)
    q = b.dunnett_q(k - 1, df)
    cmp_ = [(mean(c) - mean(cols[0]), mean(c) - mean(cols[0]) - q * se, mean(c) - mean(cols[0]) + q * se,
             b.dunnett_p((mean(c) - mean(cols[0])) / se, k - 1, df)) for c in cols[1:]]
    return {'F': F, 'pF': b.f_p(F, k - 1, df), 'df': df, 'k': k, 'cmp': cmp_, 'cols': cols}


def interval(v):
    """A group's mean and the half-width of its 95% interval."""
    return mean(v), wq.t_q(len(v) - 1) * sd(v) / math.sqrt(len(v))


def bracket(xa, xb, y, label, size=10):
    return (f'<path d="M{xa:.1f},{y + 5}V{y}H{xb:.1f}V{y + 5}" fill="none" stroke="#000" stroke-width=".8"/>'
            f'<text x="{(xa + xb) / 2:.1f}" y="{y - 3}" font-size="{size}" fill="#000" text-anchor="middle">{label}</text>')


def mean_bar(x, yy, v, half=13):
    m, h = interval(v)
    return (f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{yy(m - h):.1f}" y2="{yy(m + h):.1f}" stroke="#000" stroke-width="1"/>'
            f'<line x1="{x - half:.1f}" x2="{x + half:.1f}" y1="{yy(m):.1f}" y2="{yy(m):.1f}" stroke="#000" stroke-width="1.6"/>')


def log_ticks(x0, yy, lo, hi):
    out, k = [], math.ceil(lo)
    while k <= hi:
        out.append(ytick(x0, yy(k), f'{2 ** k:g}'))
        k += 1
    return ''.join(out)


def legend(x, y, names):
    out, at = [], x
    for g in names:
        out.append(f'<circle cx="{at + 4}" cy="{y - 4}" r="4" fill="{NPG[g]}" stroke="#000" stroke-width=".6"/>'
                   f'<text x="{at + 12}" y="{y}" font-size="10.5" fill="#000">{g}</text>')
        at += 20 + len(g) * 6.2
    return ''.join(out)


EXPLORE_THIS = ('<div class="xrow">{b}<span class="mu">{t}</span></div>')


def explore_this(text):
    return EXPLORE_THIS.format(b=btn('Explore This Table'), t=text)


# ================================================================ 1, 2. The image Guide's Compare groups, on the engine

I_PROJECT = 'LNCaP AR and Ki-67'
I_MEASURES = [('Ki-67-positive cells', '%', (16.0, 33.0, 19.0), 3.0, 6.5),
              ('AR in the nucleus', 'brightness', (420.0, 960.0, 510.0), 70.0, 140.0)]
I_SHORT = {'Ki-67-positive cells': 'Ki-67', 'AR in the nucleus': 'AR'}
I_NAMES = {g: [f'{s} {i}' for i in range(1, 5)] for g, s in zip(GROUPS, ['Veh', 'R1881', 'Enza'])}
FIELDS = 6


def make_images():
    r = random.Random(1139)
    out = {}
    for name, _, means, s_sd, f_sd in I_MEASURES:
        groups = []
        for g, m in zip(GROUPS, means):
            samples = []
            for _ in range(4):
                centre = m + r.gauss(0, s_sd)
                fields = [round(max(0.5, centre + r.gauss(0, f_sd)), 1) for _ in range(FIELDS)]
                samples.append(fields)
            groups.append(samples)
        out[name] = groups
    return out


IMG = make_images()
I_RES = {m: one_way([[mean(f) for f in samples] for samples in IMG[m]]) for m, *_ in I_MEASURES}
I_ACROSS = holm([c[3] for m, *_ in I_MEASURES for c in I_RES[m]['cmp']])


def superplot(m, w=418, h=314):
    """Each field a faint dot, each coverslip a large one; the mean and its 95% interval; a bracket for each comparison."""
    unit = dict((n, u) for n, u, *_ in I_MEASURES)[m]
    groups = IMG[m]
    allv = [v for s in groups for f in s for v in f]
    lo, hi = 0.0, max(allv) * 1.06
    x0, y0, x1, y1 = 64, 70, w - 14, h - 50

    def yy(v):
        return y1 - (v - lo) / (hi - lo) * (y1 - y0)
    out = [frame(x0, y0, x1, y1)]
    step = 10 if unit == '%' else 250
    t = 0.0
    while t <= hi:
        out.append(ytick(x0, yy(t), f'{t:g}'))
        t += step
    out.append(ylab(f'{m} ({unit})' if unit == '%' else f'{m} ({unit})', x0, y0, y1, 44))
    bw = (x1 - x0) / 3
    cx = [x0 + (i + .5) * bw for i in range(3)]
    r = random.Random(7)
    for i, g in enumerate(GROUPS):
        samples = groups[i]
        for s_ix, fields in enumerate(samples):
            sx = cx[i] + (s_ix - 1.5) * 9
            for v in fields:
                out.append(f'<circle cx="{sx + r.uniform(-3, 3):.1f}" cy="{yy(v):.1f}" r="1.8" fill="{NPG[g]}" fill-opacity=".35"/>')
        means = [mean(f) for f in samples]
        out.append(mean_bar(cx[i], yy, means, 22))
        for s_ix, v in enumerate(means):
            out.append(f'<circle cx="{cx[i] + (s_ix - 1.5) * 9:.1f}" cy="{yy(v):.1f}" r="4" fill="{NPG[g]}" stroke="#000" stroke-width=".7"/>')
        out.append(xlab(cx[i], y1, g, size=10.5))
    base = [n for n, *_ in I_MEASURES].index(m) * 2
    out.append(bracket(cx[0], cx[1], y0 - 14, pword(I_ACROSS[base])))
    out.append(bracket(cx[0], cx[2], y0 - 38, pword(I_ACROSS[base + 1])))
    out.append(f'<text x="{w / 2}" y="{h - 12}" font-size="9" fill="#000" text-anchor="middle">Faint: 6 fields of a coverslip. Large: 4 coverslips. '
               'Line: the mean. Bar: its 95% interval.</text>')
    return fig_frame(''.join(out), w, h)


I_RAIL = ['Your images', 'Channels', 'Your samples', 'Image quality', 'Find the cells', 'Check the cells', 'Positive cells', 'Positive areas',
          'Compare groups', 'Report']
I_SUMS = ['72 fields from 12 coverslips, a Zeiss LSM 980', 'DAPI, Ki-67 and AR', '3 groups, 4 coverslips each', 'No field set aside',
          '41,618 cells in 72 fields', '200 cells checked by eye', 'Ki-67 and AR thresholds set', 'Not used in this analysis', '2 measures, 3 groups',
          'figures, tables and methods']
I_HEAD = 'Immunofluorescence · human · 12 coverslips, 72 fields · on This Mac'


def image_rail(compare_state='onwarn'):
    states = ['ok', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok', '', compare_state, '']
    return [(st, f'{i + 1} {nm}', I_SUMS[i]) for i, (st, nm) in enumerate(zip(states, I_RAIL))]


def image_rows():
    rows = []
    k = 0
    for m, unit, *_ in I_MEASURES:
        for g, (d, a, c, p) in zip(GROUPS[1:], I_RES[m]['cmp']):
            u = ' points' if unit == '%' else ''
            rows.append((I_SHORT[m] if g == 'R1881' else '', f'{g} with Vehicle', f'{"+" if d >= 0 else "−"}{num(abs(d))}{u}',
                         f'{num(a)} to {num(c)}', fp(p), fp(I_ACROSS[k])))
            k += 1
    return table(['Measure', 'Comparison', 'Difference', '95% interval', 'p (Dunnett’s)', 'p, 2 measures (Holm’s)'], rows,
                 [70, None, 130, 130, 100, 150], 'tight', align=['', '', 'r', 'r', 'r', 'r'])


def image_sentence(m):
    unit = ' percentage points' if m.startswith('Ki-67') else ''
    (d1, a1, c1, _), (d2, a2, c2, _) = I_RES[m]['cmp']
    base = [n for n, *_ in I_MEASURES].index(m) * 2
    q1, q2 = I_ACROSS[base], I_ACROSS[base + 1]
    tail = ': by this test it cannot be told from Vehicle' if q2 >= .05 else ''
    where = f'{num(abs(d2))} {"above" if d2 >= 0 else "below"}'
    return (f'{m}: R1881 is {num(d1)}{unit} above Vehicle (95% interval {num(a1)} to {num(c1)}, {pword(q1)}); with enzalutamide added, '
            f'{where} ({num(a2)} to {num(c2)}, {pword(q2)}){tail}.')


def image_compare():
    """The image Guide's Compare groups after the run, on the engine: a bracket for each comparison, the project's colours, Options…, Explore This Table."""
    sents = ''.join(f'<span class="line1 sent">{image_sentence(m)}</span>' for m, *_ in I_MEASURES)
    main = ('<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">Each group with Vehicle, for each of the 2 measures. A coverslip’s 6 fields are pooled first, so a group of 4 coverslips '
            'is 4 values.</div>'
            + sents +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>For each measure, one-way ANOVA, then Dunnett’s test; Holm’s across the '
            f'measures</b>{btn("Change…")}</div>'
            f'<div class="grid" style="max-width:860px">{cell(superplot(I_MEASURES[0][0]), "Ki-67-positive cells by group", 418, btn("Options…"))}'
            f'{cell(superplot(I_MEASURES[1][0]), "AR in the nucleus by group", 418, btn("Options…"))}</div>'
            f'<div class="prose line1" style="margin-top:2px">Among the three groups: Ki-67 F(2, 9) = {I_RES["Ki-67-positive cells"]["F"]:.1f}, '
            f'{pword(I_RES["Ki-67-positive cells"]["pF"])}; AR F(2, 9) = {I_RES["AR in the nucleus"]["F"]:.1f}, {pword(I_RES["AR in the nucleus"]["pF"])}.</div>'
            + image_rows()
            + explore_this('Opens these 12 coverslips in Explore a Table, with the groups and the test filled in, to try another test or figure. This step’s '
                           'result stays as it is.')
            + '<div class="xrow"><span class="btn">Show in Finder</span><span class="mu">samples.csv, comparisons.csv, and each measure laid out for Prism.</span></div>')
    checks = (chk('ok', '4 coverslips in each group, each the pool of its 6 fields: the tests use 4 values a group, not 24 fields.')
              + chk('ok', '4 comparisons, 2 in each measure. Dunnett’s test keeps the chance of a false alarm at 5% inside a measure; Holm’s adjustment keeps it '
                    'at 5% across the 2 measures, as RT-qPCR and Explore a Table do.')
              + chk('ok', '4 values in a group are too few for a test of their shape to tell anything; the large dots show no coverslip far from the rest.')
              + chk('ok', 'Every coverslip has at least 2 fields and 100 cells.'))
    notes = wq.notes_col(0, checks, 'the faint dots inside each coverslip: fields of one coverslip agree more with each other than coverslips do, which is why '
                         'the test counts coverslips, not fields.')
    ft = foot('ok', '2 measures compared across 3 groups.', [btn('Change…'), btn('Continue', 'pri')])
    return wq.guide('p2-image-compare', I_PROJECT, I_HEAD, ['samples.csv', 'comparisons.csv'], image_rail('on'), main, notes, ft, h=wq.H + 130)


def dunn_smallest(n, k):
    """The smallest two-sided p Dunn's test can give one comparison of two groups of n (all ranks apart), N = n·k, then Holm's over k − 1."""
    N = n * k
    gap = (N - n + 1 + N) / 2 - (1 + n) / 2  # mean rank of the top n minus that of the bottom n
    z = gap / math.sqrt(N * (N + 1) / 12 * (2 / n))
    return min(1.0, (k - 1) * math.erfc(z / math.sqrt(2)))


def image_choose():
    """The image Guide's Change…, on the engine (Q1078): Every pair runs Tukey's, Kruskal–Wallis and Dunn's for three groups, the mixed model on nlme."""
    smallest = dunn_smallest(4, 3)
    main = ('<div class="gtitle">Compare groups: the test</div>'
            '<div class="prose line1">The same tests as Explore a Table and the RT-qPCR and Western blot Guides, picked from what your samples are. The other '
            'tests that fit are under it, each with when to use it.</div>'
            f'<div class="frow"><span class="lbl">Compare</span>{pills(["Each group with Vehicle", "Every pair", "Chosen pairs…"], 0)}</div>'
            f'<div class="frow"><span class="lbl">As</span>{pills(["Differences, as measured", "Ratios"], 0)}'
            '<span class="mu">Differences: “how much higher”. For shares of cells, as here.</span></div>'
            '<div class="sug" style="max-width:780px"><span class="h">One-way ANOVA, then Dunnett’s test<span class="tagg">Suggested</span></span>'
            '<ul><li>Three groups, so one test of all three first (ANOVA), not three t-tests.</li>'
            '<li>Your samples has no pairs or blocks: each coverslip is its own culture.</li>'
            '<li>Each group with Vehicle: Dunnett’s test, made for comparing with one control. Its p is worked out exactly: the same on every run.</li>'
            '<li>Each coverslip is the pool of its fields, so the test uses 4 values a group, not 24 fields.</li></ul></div>'
            '<div class="sub">Other tests that fit</div>'
            + opt(False, 'Welch’s ANOVA, then Dunnett’s T3', 'For groups that do not vary alike. It gives up a little when they do.')
            + opt(False, 'Kruskal–Wallis, then Dunn’s test with Holm’s',
                  f'Uses only the order of the coverslips. For values with a few far from the rest. It sees less: with 4 coverslips a group the smallest p it can '
                  f'give a comparison is {fp(smallest)}.')
            + opt(False, 'Every field, with the coverslip as a grouping (a mixed model)',
                  'Keeps every field and lets each coverslip have its own level. For coverslips with very different numbers of fields. Worked out with nlme.',
                  tag='<span class="tagg kit">Needs the Statistics kit</span>')
            + '<div class="sub">Tests that do not fit, and why</div>'
            + opt(False, 'Welch’s t-test, the paired t-test, Mann–Whitney', 'For two groups; this table has three.', off=True)
            + opt(False, 'Tukey’s test (Tukey–Kramer when the groups differ in size)', 'For every pair with every other; you asked for each group with Vehicle. '
                  'Pick Every pair above to use it.', off=True)
            + opt(False, 'ANOVA with a block, Friedman’s test', 'For coverslips matched by an experiment; Your samples names none.', off=True)
            + '<div class="sub">For images</div>'
            + '<div class="frow"><span class="lbl">Fields</span><span class="nf" style="width:44px">2</span><span class="mu">a coverslip needs at least; '
              'fewer gives a warning, never a silent drop</span></div>'
            + '<div class="frow"><span class="lbl">Cells</span><span class="nf" style="width:44px">100</span><span class="mu">a coverslip needs at least</span></div>'
            + f'<div class="frow"><span class="lbl">Measures</span>{pills(["Holm’s adjustment", "No adjustment"], 0)}<span class="mu">across the 2 measures</span></div>')
    notes = ('<div class="look"><b>How Sandhill chose</b><span>From Your samples and What we compare: how many groups (3), whether the coverslips are paired or '
             'in blocks (neither), which group the others are compared with (Vehicle), and whether differences or ratios are asked for.</span></div>'
             '<div class="look" style="margin-top:8px"><b>The Statistics kit</b><span>emmeans, multcomp, mvtnorm, survival and nlme, installed into this '
             'analysis’s R from R and Python. Only the mixed model needs it here; every other test is R’s own or Sandhill’s.</span>'
             '<span class="btn" style="margin-top:6px;align-self:flex-start">Get the Statistics Kit…</span></div>'
             '<div class="look" style="margin-top:8px"><b>What changed</b><span>Every pair now runs Tukey’s test, three groups or more can take a rank test, '
             'and each comparison gets its own bracket in the figure.</span></div>')
    ft = foot('ring', 'Nothing changes until you choose.', [btn('Cancel'), btn('Use This Test', 'pri')])
    return wq.guide('p2-image-choose', I_PROJECT, I_HEAD, ['samples.csv', 'comparisons.csv'], image_rail('on'), main, notes, ft, h=wq.H + 120)


# ================================================================ 3, 4. RT-qPCR on the engine, and Explore This Table

Q_TARGETS = ['KLK3', 'TMPRSS2', 'FKBP5']
Q_GROUPS = wq.GROUPS  # Vehicle, R1881, Enza


def qpcr():
    raw = wq.qpcr_results()
    res = {t: one_way([raw[t][0][g] for g in Q_GROUPS]) for t in Q_TARGETS}
    across = holm([c[3] for t in Q_TARGETS for c in res[t]['cmp']])
    return raw, res, across


Q_RAW, Q_RES, Q_ACROSS = qpcr()


def q_for_figures():
    """wq's figures take {target: (values, {group: (d, low, high, p)})}: the exact comparisons, the brackets marked with the p across the targets."""
    out, k = {}, 0
    for t in Q_TARGETS:
        comp = {}
        for g, (d, a, c, _) in zip(Q_GROUPS[1:], Q_RES[t]['cmp']):
            comp[g] = (d, a, c, Q_ACROSS[k])
            k += 1
        out[t] = (Q_RAW[t][0], comp)
    return out


def q_rows(names=('Target', 'Comparison', 'Doublings', 'Fold change', '95% interval', 'p (Dunnett’s)', 'p, 3 targets (Holm’s)'), with_doublings=True):
    rows, k = [], 0
    for t in Q_TARGETS:
        for g, (d, a, c, p) in zip(Q_GROUPS[1:], Q_RES[t]['cmp']):
            row = [f'<i>{t}</i>' if (with_doublings or g == 'R1881') else '', f'{g} against Vehicle' if with_doublings else f'{g} with Vehicle']
            if with_doublings:
                row.append(f'{d:+.2f}'.replace('-', '−'))
            row += [wq.ffold(2 ** d) if with_doublings else f'{wq.ffold(2 ** d)} times', f'{wq.ffold(2 ** a)} to {wq.ffold(2 ** c)}', fp(p), fp(Q_ACROSS[k])]
            rows.append(tuple(row))
            k += 1
    if with_doublings:
        return table(list(names), rows, [110, None, 80, 100, 130, 100, 150], 'tight', align=['', '', 'r', 'r', 'r', 'r', 'r'])
    return table(['Measure', 'Comparison', 'Ratio', '95% interval', 'p (Dunnett’s)', 'p, 3 measures (Holm’s)'], rows, [80, None, 90, 110, 100, 150], 'tight',
                 align=['', '', 'r', 'r', 'r', 'r'])


def q_sentence():
    (d, a, c, _), (d2, a2, c2, _) = Q_RES['KLK3']['cmp']
    return (f'<i>KLK3</i> is {wq.ffold(2 ** d)} times Vehicle with R1881 (95% interval {wq.ffold(2 ** a)} to {wq.ffold(2 ** c)}) and {wq.ffold(2 ** d2)} '
            f'times with enzalutamide added ({wq.ffold(2 ** a2)} to {wq.ffold(2 ** c2)}). <i>TMPRSS2</i> and <i>FKBP5</i> follow the same pattern.')


def qpcr_compare():
    """RT-qPCR's Compare groups on the engine: the same screen, Dunnett's exact, the engine's column names, and Explore This Table."""
    res = q_for_figures()
    main = ('<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">Each target against the reference genes in every sample, then each group against Vehicle. A sample’s 3 wells are averaged first, so a '
            'group of 3 samples is 3 values.</div>'
            f'<span class="line1">{q_sentence()}</span>'
            '<div class="frow"><span>Efficiency</span><span class="pills"><span class="pill on">100% for every target</span><span class="pill">From my standards</span>'
            '<span class="pill">Typed in</span></span><span class="mu">No dilution series was on these plates.</span></div>'
            f'<div class="grid" style="max-width:860px">{cell(wq.fig_fold(res), "Each target, by group", 418, btn("Options…"))}'
            f'{cell(wq.fig_forest(res), "Every fold change with its interval", 418, btn("Options…"))}</div>'
            + q_rows()
            + explore_this('Opens these 9 samples in Explore a Table, one column for each target, with the groups and the test filled in. This step’s result '
                           'stays as it is.'))
    checks = (chk('warn', 'Efficiency is taken as 100% for every target: each cycle doubles the DNA. If you measured your primers, say so above: a target at 90% would '
                  'change its fold changes.')
              + chk('ok', '3 samples in each group; the tests use 3 values a group, not 9 wells.')
              + chk('ok', 'The tests are on each sample’s relative expression in doublings (log2), where the spread is even. Fold changes and their intervals are worked out from them.')
              + chk('ok', '6 comparisons, 2 in each target. Dunnett’s test keeps the chance of a false alarm at 5% inside a target, its p the same on every run; '
                    'Holm’s adjustment keeps it at 5% across the 3 targets.')
              + chk('ok', '1 well left out (plate 1, B5). The reason is in the report.'))
    notes = wq.notes_col(1, checks, 'the dots before the p-value: three samples that agree are worth more than a small p. On this scale each step up is a doubling. '
                         'Vehicle’s own dots show how much samples differ before any treatment.')
    ft = foot('warn', '3 targets compared across 3 groups. 1 warning: the efficiency is assumed.', [btn('Change…'), btn('Continue', 'pri')])
    rows_ = wq.rail_rows(wq.Q_RAIL, wq.Q_LATER, ['ok', 'ok', 'ok', 'warn', 'ok', 'onwarn'],
                         ['3 plates, 198 wells, from a QuantStudio 5', '3 genes of interest, 3 reference genes', '3 groups, 3 samples each', '2 warnings, 1 well left out',
                          'GAPDH, HPRT1 and TBP, all steady', '3 targets, 3 groups'])
    return wq.guide('p2-qpcr-compare', wq.Q_PROJECT, wq.Q_FACTS, ['wells.tsv', 'samples.tsv', 'fold-changes.tsv'], rows_, main, notes, ft, h=wq.H + 40)


def explore_from_guide():
    """Explore This Table, opened: the Guide's samples as a table of several measures, read from the file it wrote, the design filled in from the Guide."""
    res = q_for_figures()
    sents = ''
    for t in Q_TARGETS:
        (d, a, c, _), (d2, a2, c2, _) = Q_RES[t]['cmp']
        k = Q_TARGETS.index(t) * 2
        sents += (f'<span class="line1 sent"><i>{t}</i>: R1881 is {wq.ffold(2 ** d)} times Vehicle ({wq.ffold(2 ** a)} to {wq.ffold(2 ** c)}, '
                  f'{pword(Q_ACROSS[k])}); Enza, {wq.ffold(2 ** d2)} times ({wq.ffold(2 ** a2)} to {wq.ffold(2 ** c2)}, {pword(Q_ACROSS[k + 1])}).</span>')
    main = ('<div class="band"><span class="bt"><b>From LNCaP R1881 qPCR · Compare groups</b><span class="mu">The Guide’s 9 samples, one column for each '
            'target, read from results/compare/relative-expression.tsv. What you change here stays here: the Guide’s own result is not touched.</span></span>'
            f'{btn("Open the Guide")}</div>'
            '<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">Each group with Vehicle, for each of the 3 measures. Compared as ratios: the same test, and the same numbers, as the Guide.</div>'
            + sents +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>For each measure, one-way ANOVA, then Dunnett’s test; Holm’s across the '
            f'measures</b>{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{cell(wq.fig_fold(res), "Relative expression by group", 418, btn("Options…"))}</div>'
            + q_rows(with_doublings=False))
    facts = (fact('Table', 'Measurements by group, a column for each measure', 'from the RT-qPCR Guide')
             + fact('Groups', 'Vehicle, R1881, Enza', 'from the RT-qPCR Guide: Your samples')
             + fact('Measures', '<i>KLK3</i>, <i>TMPRSS2</i>, <i>FKBP5</i>', 'from the RT-qPCR Guide: Targets')
             + fact('One row is', 'A separate sample each time', 'from the RT-qPCR Guide: no blocks')
             + fact('Compare with', 'Vehicle', 'from the RT-qPCR Guide')
             + fact('Values', 'Relative expression, fold of Vehicle', 'from the RT-qPCR Guide')
             + fact('Compare as', 'Ratios', 'from the RT-qPCR Guide'))
    checks = (chk('ok', 'Opened from the Guide with its design: the groups, what one row is, the control and ratios. Change any of them in What we know; the '
                  'Guide keeps its own.')
              + chk('ok', '3 measures, each compared on its own, the same way: as ratios, as separate samples.')
              + chk('ok', '6 comparisons, 2 in each measure. Dunnett’s inside a measure; Holm’s across the 3 measures, as the Guide adjusts across its targets.')
              + chk('ok', 'The colours are the Guide’s project’s: Vehicle, R1881 and Enza look the same here as in the Guide’s figures.'))
    notes = wq.notes_col(0, checks, 'Change…: a rank test, every pair, or another figure, without touching the Guide. Save Session… keeps this session inside the '
                         'Guide’s project folder, beside its results.')
    ft = foot('ok', '6 comparisons with Vehicle across 3 measures.', [btn('Change…'), btn('Script and Methods…')])
    tabs = [('skill', 'Guide', True, False), ('table', 'relative-expression', False, True)]
    return explore('p2-explore-from-guide', 'From LNCaP R1881 qPCR', 'Explore a Table · from LNCaP R1881 qPCR · 3 measures, 3 groups, 9 samples · on This Mac',
                   [], facts_col([('relative-expression', True)], facts), main, notes, ft, tabs, h=b.H + 60)


# ================================================================ 5, 6. Two things varied

LINES = ['LNCaP', 'PC-3']
TW_EXPS = ['Exp 1', 'Exp 2', 'Exp 3']
TW_BASE = {'LNCaP': (48.0, 112.0, 58.0), 'PC-3': (205.0, 198.0, 192.0)}  # viable cells after 5 days, thousands


def make_two_way():
    r = random.Random(20261209)
    data = {}  # (line, treatment index) -> [per experiment]
    days = [math.exp(r.gauss(0, .13)) for _ in TW_EXPS]
    for ln in LINES:
        for t, m in enumerate(TW_BASE[ln]):
            data[(ln, t)] = [round(m * days[e] * math.exp(r.gauss(0, .07)), 1) for e in range(len(TW_EXPS))]
    return data


TW = make_two_way()


def two_way():
    E, L, T = len(TW_EXPS), len(LINES), len(GROUPS)
    y = {(e, li, t): math.log2(TW[(ln, t)][e]) for e in range(E) for li, ln in enumerate(LINES) for t in range(T)}
    m = mean(list(y.values()))
    me = [mean([y[(e, li, t)] for li in range(L) for t in range(T)]) for e in range(E)]
    ml = [mean([y[(e, li, t)] for e in range(E) for t in range(T)]) for li in range(L)]
    mt = [mean([y[(e, li, t)] for e in range(E) for li in range(L)]) for t in range(T)]
    mc = {(li, t): mean([y[(e, li, t)] for e in range(E)]) for li in range(L) for t in range(T)}
    ss_e = L * T * sum((v - m) ** 2 for v in me)
    ss_l = E * T * sum((v - m) ** 2 for v in ml)
    ss_t = E * L * sum((v - m) ** 2 for v in mt)
    ss_c = E * sum((v - m) ** 2 for v in mc.values())
    ss_i = ss_c - ss_l - ss_t
    ss_tot = sum((v - m) ** 2 for v in y.values())
    ss_r = ss_tot - ss_e - ss_c
    df_r = (E - 1) * (L * T - 1)
    mse = ss_r / df_r
    anova = {}
    for name, ss, df in [('Interplay', ss_i, (L - 1) * (T - 1)), ('Treatment', ss_t, T - 1), ('Cell line', ss_l, L - 1), ('Experiment', ss_e, E - 1)]:
        F = ss / df / mse
        anova[name] = (F, df, b.f_p(F, df, df_r))
    se = math.sqrt(2 * mse / E)
    q = b.dunnett_q(T - 1, df_r)
    cmp_ = {}
    for li, ln in enumerate(LINES):
        cmp_[ln] = [(mc[(li, t)] - mc[(li, 0)], mc[(li, t)] - mc[(li, 0)] - q * se, mc[(li, t)] - mc[(li, 0)] + q * se,
                     b.dunnett_p((mc[(li, t)] - mc[(li, 0)]) / se, T - 1, df_r)) for t in range(1, T)]
    across = holm([c[3] for ln in LINES for c in cmp_[ln]])
    return {'anova': anova, 'df_r': df_r, 'cmp': cmp_, 'across': across, 'y': y}


TWR = two_way()


def tw_grid(sel=None):
    """Two things varied: a row for each cell line, a column for each treatment with its repeats side by side."""
    cw, nw = 56, 74
    cg = '<col style="width:30px">' + f'<col style="width:{nw}px">' + ''.join(f'<col style="width:{cw}px">' for _ in range(9)) + '<col style="width:44px">'
    top = ('<tr><th class="no"></th><th class="l"></th>'
           + ''.join(f'<th colspan="3" class="span"><i class="dot" style="background:{NPG[g]}"></i>{g}</th>' for g in GROUPS)
           + f'<th class="new">{ic("add", "s12")}</th></tr>')
    sub = ('<tr class="sub2"><th class="no"></th><th class="l">Cell line</th>'
           + ''.join(f'<th>{e}</th>' for _ in GROUPS for e in TW_EXPS) + '<th></th></tr>')
    body = ''
    for i, ln in enumerate(LINES):
        tds = f'<td class="no">{i + 1}</td><td class="rn">{ln}</td>'
        for t in range(3):
            for e in range(3):
                tds += f'<td{" class=sel" if sel == (i, t, e) else ""}>{num(TW[(ln, t)][e])}</td>'
        body += f'<tr>{tds}<td></td></tr>'
    body += '<tr><td class="no">3</td><td class="rn"></td>' + '<td></td>' * 10 + '</tr>'
    total = 30 + nw + 9 * cw + 44
    bar = (f'<div class="gridbar"><span class="nm">viable-cells</span><span class="mu">typed in Sandhill</span><span class="grow"></span>'
           f'{btn("Paste")}{btn("Import…")}</div>')
    return (f'<div class="gridbox" style="width:{total + 1}px">{bar}<table class="gr two" style="width:{total}px"><colgroup>{cg}</colgroup>'
            f'{top}{sub}{body}</table></div>')


TW_PROJECT = 'LNCaP and PC-3 growth'
TW_TABS = [('skill', 'Guide', True, False), ('table', 'viable-cells', False, True)]


def tw_facts(state):
    one = (fact('Each repeat is', 'One experiment, with every cell line and treatment', 'Guess', open_=True) if state == 'ask'
           else fact('Each repeat is', 'One experiment, with every cell line and treatment', 'you said'))
    return (fact('Table', 'Two things varied', 'you said')
            + fact('Rows', 'Cell line: LNCaP, PC-3', 'found in the table: the rows’ names')
            + fact('Columns', 'Treatment: Vehicle, R1881, R1881 + Enza', 'found in the table: the names over the columns')
            + one
            + fact('Compare with', 'Vehicle', 'found in the table: its name')
            + fact('Values', 'Viable cells after 5 days, thousands', 'you said')
            + fact('Compare as', 'Ratios', 'you said'))


def two_way_table():
    """Two things varied, typed: the layout, What we know, and the one question it always asks."""
    lays = ''.join(f'<div class="lay{" on" if on else ""}"><b>{t}</b><span>{d}</span></div>' for t, d, on in [
        ('Groups side by side', 'One column for each group, one row for each sample or experiment.', False),
        ('Two things varied', 'Rows are one thing (the cell line), columns the other (the treatment), with repeats side by side.', True),
        ('X and Y', 'Comes later.', False), ('Time to an event', 'Comes later.', False), ('Counts', 'Comes later.', False)])
    q = ('<div class="qbox" style="max-width:760px"><span class="h">What is each repeat?<span class="tagg">Guess</span></span>'
         + opt(False, 'A separate culture each time, nothing shared', 'The 18 values share nothing: each repeat is its own culture.')
         + opt(True, 'One experiment, with every cell line and treatment in it',
               'Exp 1 to Exp 3 say which: the test compares inside each of the 3 experiments (a block), so a good day and a bad day do not count as noise.')
         + opt(False, 'The same person or culture in every row of its column',
               'Each repeat follows one subject down the rows (Before, Day 2, Day 7…): compared inside each subject, a mixed model with the subject as a grouping.')
         + opt(False, 'Repeats of one culture', 'Wells of the same culture: averaged first, and one culture in each place cannot be tested.')
         + '<div class="brow"><span class="mu">Sandhill guesses the second because the repeats are named Exp 1 to Exp 3 under every treatment.</span>'
         + '<span class="grow"></span>' + btn('That Is Right', 'pri') + '</div></div>')
    main = ('<div class="gtitle">Your numbers</div>'
            f'<div class="lays">{lays}</div>'
            '<div class="prose line1">18 numbers: 2 cell lines in the rows, 3 treatments in the columns, each with 3 repeats side by side. Name the two things in '
            'What we know: they label the figure and the methods.</div>'
            + tw_grid() + q)
    checks = (chk('warn', 'What each repeat is decides the test, and only you know it. Answer it under the table.')
              + chk('ok', '18 numbers read, none missing.')
              + chk('ok', '2 cell lines × 3 treatments, 3 repeats in each: the test first asks whether the treatment works the same in both cell lines '
                    '(the interplay).')
              + chk('ok', 'Vehicle is taken as the treatment the others are compared with: it is named so.'))
    notes = wq.notes_col(1, checks, 'the two names. Sandhill reads the rows’ names as one thing varied (the cell line) and the names over the columns as the other '
                         '(the treatment). Either can be the one compared inside the other: Change… after the first result.')
    ft = foot('warn', 'Waiting for one answer: what each repeat is.', [btn('Compare Groups', 'off')])
    return explore('p2-two-way-table', TW_PROJECT, 'Explore a Table · two things varied · 2 cell lines, 3 treatments, 3 repeats · on This Mac', [],
                   facts_col([('viable-cells', True)], tw_facts('ask')), main, notes, ft, TW_TABS, h=b.H + 40)


def tw_figure(w=640, h=360):
    """Grouped dots: a cluster for each cell line, a colour for each treatment, each experiment's dots joined inside a cluster; doubling axis."""
    y = TWR['y']
    vals = list(y.values())
    lo, hi = math.floor(min(vals)) - .3, math.ceil(max(vals)) + .2
    x0, y0, x1, y1 = 62, 84, w - 14, h - 52

    def yy(v):
        return y1 - (v - lo) / (hi - lo) * (y1 - y0)
    out = [frame(x0, y0, x1, y1), log_ticks(x0, yy, lo, hi), ylab('Viable cells after 5 days (thousands)', x0, y0, y1, 42)]
    cw = (x1 - x0) / 2
    k = 0
    for li, ln in enumerate(LINES):
        xs = [x0 + li * cw + cw * (t + 1) / 4 for t in range(3)]
        for e in range(3):
            pts = ' '.join(f'{xs[t] + (e - 1) * 5:.1f},{yy(y[(e, li, t)]):.1f}' for t in range(3))
            out.append(f'<polyline points="{pts}" fill="none" stroke="#9a9a9a" stroke-width=".7"/>')
        for t, g in enumerate(GROUPS):
            vs = [y[(e, li, t)] for e in range(3)]
            out.append(mean_bar(xs[t], yy, vs, 11))
            for e, v in enumerate(vs):
                out.append(f'<circle cx="{xs[t] + (e - 1) * 5:.1f}" cy="{yy(v):.1f}" r="3.3" fill="{NPG[g]}" stroke="#000" stroke-width=".7"/>')
        out.append(f'<text x="{x0 + li * cw + cw / 2:.1f}" y="{y1 + 18}" font-size="12" fill="#000" text-anchor="middle">{ln}</text>')
        for j, (by, t) in enumerate([(y0 - 12, 1), (y0 - 34, 2)]):
            out.append(bracket(xs[0], xs[t], by, pword(TWR['across'][k + j])))
        k += 2
    out.append(legend(x0 + 4, 20, GROUPS))
    out.append(f'<text x="{w / 2}" y="{h - 12}" font-size="9" fill="#000" text-anchor="middle">Dots: 3 experiments, joined. Line: the mean on this scale. '
               'Bar: its 95% interval. p: Dunnett’s inside a cell line, then Holm’s.</text>')
    return fig_frame(''.join(out), w, h)


def two_way_results():
    """Two things varied, answered: the interplay first, then each treatment with Vehicle inside each cell line."""
    a = TWR['anova']
    df_r = TWR['df_r']
    (l1, l1a, l1c, _), (l2, l2a, l2c, _) = TWR['cmp']['LNCaP']
    (p1_, p1a, p1c, _), (p2_, p2a, p2c, _) = TWR['cmp']['PC-3']
    acr = TWR['across']
    sent = (f'<span class="line1 sent">The treatments work differently in the two cell lines (interplay F({a["Interplay"][1]}, {df_r}) = {a["Interplay"][0]:.1f}, '
            f'{pword(a["Interplay"][2])}). In LNCaP, R1881 gives {times(l1)} times Vehicle’s cells ({times(l1a)} to {times(l1c)}, {pword(acr[0])}); with '
            f'enzalutamide added, {times(l2)} times ({times(l2a)} to {times(l2c)}, {pword(acr[1])}). In PC-3 neither can be told from Vehicle '
            f'({times(p1_)} and {times(p2_)} times, {pword(acr[2])} and {pword(acr[3])}).</span>')
    arows = [(s, f'{a[s][0]:.1f}', f'{a[s][1]}, {df_r}', fp(a[s][2])) for s in ['Interplay', 'Treatment', 'Cell line', 'Experiment']]
    arows[0] = ('Interplay: the treatment’s effect depends on the cell line',) + arows[0][1:]
    arows[3] = ('Experiment (the block)',) + arows[3][1:]
    atab = table(['Two-way ANOVA', 'F', 'df', 'p'], arows, [None, 90, 90, 120], 'tight', align=['', 'r', 'r', 'r'])
    crows = []
    k = 0
    for ln in LINES:
        for g, (d, lo_, hi_, p) in zip(GROUPS[1:], TWR['cmp'][ln]):
            crows.append((ln if g == 'R1881' else '', f'{g} with Vehicle', f'{times(d)} times', f'{times(lo_)} to {times(hi_)}', fp(p), fp(acr[k])))
            k += 1
    ctab = table(['Cell line', 'Comparison', 'Ratio', '95% interval', 'p (Dunnett’s)', 'p, 2 cell lines (Holm’s)'], crows, [80, None, 90, 110, 100, 150],
                 'tight', align=['', '', 'r', 'r', 'r', 'r'])
    main = ('<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">Each treatment with Vehicle inside each cell line, inside each experiment. Compared as ratios.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>Two-way ANOVA with the experiment as a block, then Dunnett’s inside each '
            f'cell line; Holm’s across them</b>{btn("Change…")}</div>'
            f'<div class="cell" style="width:640px"><div class="widefig">{tw_figure()}</div>'
            f'<div class="cname"><span>Viable cells by cell line and treatment</span>{btn("Options…")}</div></div>'
            + atab + ctab)
    checks = (chk('ok', '3 experiments, each with every cell line and treatment: the test compares inside each experiment.')
              + chk('ok', 'The interplay first. It asks whether the treatment works the same in both cell lines; here it does not, so each cell line is compared '
                    'on its own. The treatment’s effect over both lines would mix a strong answer with none.')
              + chk('ok', '4 comparisons, 2 in each cell line. Dunnett’s test keeps the chance of a false alarm at 5% inside a cell line; Holm’s adjustment '
                    'keeps it at 5% across the 2.')
              + chk('ok', '3 values in each place are too few for a test of their shape to tell anything.')
              + chk('ok', 'No value left out.'))
    notes = wq.notes_col(0, checks, 'PC-3’s dots. PC-3 cells have no androgen receptor, so R1881 cannot act there: a flat PC-3 beside a rising LNCaP is the '
                         'interplay, and the reason the two lines are compared apart.')
    ft = foot('ok', '4 comparisons with Vehicle, 2 in each cell line.', [btn('Change…'), btn('Script and Methods…')])
    return explore('p2-two-way-results', TW_PROJECT, 'Explore a Table · two things varied · 2 cell lines, 3 treatments, 3 experiments · on This Mac', [],
                   facts_col([('viable-cells', True)], tw_facts('done')), main, notes, ft, TW_TABS, h=b.H + 60)


# ================================================================ 7. The same people again, one value missing: a mixed model

PEOPLE = [f'Person {i}' for i in range(1, 7)]
TIMES = ['Before', 'Day 2', 'Day 7']
MISSING = (3, 2)  # Person 4 on day 7


def make_crp():
    r = random.Random(77)
    rows = []
    for _ in PEOPLE:
        own = math.exp(r.gauss(0, .45))
        rows.append([round(v * own * math.exp(r.gauss(0, .22)), 1) for v in (2.0, 84.0, 12.0)])
    return rows


CRP = make_crp()


def mat_inv(A):
    n = len(A)
    M = [row[:] + [1.0 if i == j else 0.0 for j in range(n)] for i, row in enumerate(A)]
    for c in range(n):
        piv = max(range(c, n), key=lambda r: abs(M[r][c]))
        M[c], M[piv] = M[piv], M[c]
        d = M[c][c]
        M[c] = [v / d for v in M[c]]
        for r in range(n):
            if r != c:
                f = M[r][c]
                M[r] = [a - f * bb for a, bb in zip(M[r], M[c])]
    return [row[n:] for row in M]


def det(A):
    n = len(A)
    M = [row[:] for row in A]
    out = 1.0
    for c in range(n):
        piv = max(range(c, n), key=lambda r: abs(M[r][c]))
        if piv != c:
            M[c], M[piv] = M[piv], M[c]
            out = -out
        out *= M[c][c]
        for r in range(c + 1, n):
            f = M[r][c] / M[c][c]
            M[r] = [a - f * bb for a, bb in zip(M[r], M[c])]
    return out


def mixed():
    """value ~ time + (1 | person) on doublings, by REML (as nlme::lme), the person's level a random intercept."""
    obs = [(i, t, math.log2(CRP[i][t])) for i in range(len(PEOPLE)) for t in range(3) if (i, t) != MISSING]
    N, P = len(obs), 3
    X = [[1.0, 1.0 if t == 1 else 0.0, 1.0 if t == 2 else 0.0] for _, t, _ in obs]
    y = [v for *_, v in obs]
    groups = {}
    for k, (i, _, _) in enumerate(obs):
        groups.setdefault(i, []).append(k)

    def fit(theta):
        # V = I + θJ for each person; V⁻¹ = I − θ/(1 + nθ) J; |V| = Π(1 + nθ).
        XtVX = [[0.0] * P for _ in range(P)]
        XtVy = [0.0] * P
        logdet = 0.0
        for ks in groups.values():
            n = len(ks)
            c = theta / (1 + n * theta)
            logdet += math.log(1 + n * theta)
            sx = [sum(X[k][a] for k in ks) for a in range(P)]
            sy = sum(y[k] for k in ks)
            for a in range(P):
                XtVy[a] += sum(X[k][a] * y[k] for k in ks) - c * sx[a] * sy
                for bb in range(P):
                    XtVX[a][bb] += sum(X[k][a] * X[k][bb] for k in ks) - c * sx[a] * sx[bb]
        inv = mat_inv(XtVX)
        beta = [sum(inv[a][bb] * XtVy[bb] for bb in range(P)) for a in range(P)]
        rss = 0.0
        for ks in groups.values():
            n = len(ks)
            c = theta / (1 + n * theta)
            r = [y[k] - sum(X[k][a] * beta[a] for a in range(P)) for k in ks]
            rss += sum(v * v for v in r) - c * sum(r) ** 2
        s2 = rss / (N - P)
        ll = -.5 * ((N - P) * math.log(s2) + logdet + math.log(det(XtVX)))
        return ll, beta, s2, inv
    lo, hi = math.log(1e-4), math.log(1e3)
    for _ in range(200):  # golden-section search on log θ
        a = hi - (hi - lo) / 1.618033988749895
        c = lo + (hi - lo) / 1.618033988749895
        if fit(math.exp(a))[0] > fit(math.exp(c))[0]:
            hi = c
        else:
            lo = a
    theta = math.exp((lo + hi) / 2)
    _, beta, s2, inv = fit(theta)
    cov = [[s2 * inv[a][bb] for bb in range(P)] for a in range(P)]
    df = N - len(PEOPLE) - (P - 1)  # nlme's own: the level within people
    se = [math.sqrt(cov[1][1]), math.sqrt(cov[2][2])]
    rho = cov[1][2] / (se[0] * se[1])
    # The overall test of time (Wald F on 2 and df degrees of freedom).
    sub = [[cov[1][1], cov[1][2]], [cov[2][1], cov[2][2]]]
    si = mat_inv(sub)
    F = sum(beta[1 + a] * si[a][bb] * beta[1 + bb] for a in range(2) for bb in range(2)) / 2
    # Dunnett's for this correlation: the largest |t| of two correlated t's on df, by a seeded draw.
    r = random.Random(1139)
    draws = 400000
    m_abs = []
    for _ in range(draws):
        z1 = r.gauss(0, 1)
        z2 = rho * z1 + math.sqrt(1 - rho * rho) * r.gauss(0, 1)
        s = math.sqrt(sum(r.gauss(0, 1) ** 2 for _ in range(df)) / df)
        m_abs.append(max(abs(z1), abs(z2)) / s)
    m_abs.sort()
    q = m_abs[int(.95 * draws)]
    out = []
    for j in range(2):
        t = beta[1 + j] / se[j]
        k = len(m_abs) - __import__('bisect').bisect_left(m_abs, abs(t))
        p = max(k, 1) / draws
        out.append((beta[1 + j], beta[1 + j] - q * se[j], beta[1 + j] + q * se[j], p))
    return {'cmp': out, 'df': df, 'F': F, 'pF': b.f_p(F, 2, df), 'theta': theta, 'rho': rho, 'N': N}


MIX = mixed()


def crp_grid():
    widths = [70, 70, 70, 70]
    cg = '<col style="width:30px">' + ''.join(f'<col style="width:{c}px">' for c in widths) + '<col style="width:44px">'
    th = '<th class="no"></th><th class="l"></th>' + ''.join(f'<th><i class="dot" style="background:{c}"></i>{t}</th>'
                                                         for t, c in zip(TIMES, ['#E64B35', '#4DBBD5', '#00A087'])) + f'<th class="new">{ic("add", "s12")}</th>'
    body = ''
    for i, (pp, row) in enumerate(zip(PEOPLE, CRP)):
        tds = f'<td class="no">{i + 1}</td><td class="rn">{pp}</td>'
        for t, v in enumerate(row):
            tds += '<td class="gap"></td>' if (i, t) == MISSING else f'<td>{num(v)}</td>'
        body += f'<tr>{tds}<td></td></tr>'
    body += f'<tr><td class="no">7</td><td class="rn"></td>' + '<td></td>' * 4 + '</tr>'
    total = 30 + sum(widths) + 44
    bar = (f'<div class="gridbar"><span class="nm">crp</span><span class="mu">typed in Sandhill</span><span class="grow"></span>'
           f'{btn("Paste")}{btn("Import…")}</div>')
    return f'<div class="gridbox" style="width:{total + 1}px">{bar}<table class="gr" style="width:{total}px"><colgroup>{cg}</colgroup><tr>{th}</tr>{body}</table></div>'


def crp_figure(w=430, h=322):
    cols = {'#E64B35': 0, '#4DBBD5': 1, '#00A087': 2}
    colour = list(cols)
    vals = [math.log2(v) for row in CRP for v in row]
    lo, hi = math.floor(min(vals)) - .3, math.ceil(max(vals)) + .3
    x0, y0, x1, y1 = 60, 70, w - 14, h - 46

    def yy(v):
        return y1 - (v - lo) / (hi - lo) * (y1 - y0)
    out = [frame(x0, y0, x1, y1), log_ticks(x0, yy, lo, hi), ylab('CRP in the blood (mg/L)', x0, y0, y1, 40)]
    bw = (x1 - x0) / 3
    cx = [x0 + (i + .5) * bw for i in range(3)]
    for i, row in enumerate(CRP):
        pts = [(cx[t] + (i - 2.5) * 4, yy(math.log2(v))) for t, v in enumerate(row) if (i, t) != MISSING]
        out.append(f'<polyline points="{" ".join(f"{x:.1f},{y:.1f}" for x, y in pts)}" fill="none" stroke="#9a9a9a" stroke-width=".7"/>')
    for t in range(3):
        vs = [math.log2(CRP[i][t]) for i in range(len(PEOPLE)) if (i, t) != MISSING]
        out.append(mean_bar(cx[t], yy, vs, 18))
        for i in range(len(PEOPLE)):
            if (i, t) == MISSING:
                continue
            out.append(f'<circle cx="{cx[t] + (i - 2.5) * 4:.1f}" cy="{yy(math.log2(CRP[i][t])):.1f}" r="3.3" fill="{colour[t]}" stroke="#000" stroke-width=".7"/>')
        out.append(xlab(cx[t], y1, TIMES[t]))
    for j, (by, t) in enumerate([(y0 - 12, 1), (y0 - 34, 2)]):
        out.append(bracket(cx[0], cx[t], by, pword(MIX['cmp'][j][3])))
    out.append(f'<text x="{w / 2}" y="{h - 10}" font-size="9" fill="#000" text-anchor="middle">Dots: 6 people, joined (Person 4: none on day 7). '
               'Line: the mean. Bar: its 95% interval.</text>')
    return fig_frame(''.join(out), w, h)


def same_people():
    """The same people measured again, one value missing: the mixed model keeps every value (with the Statistics kit)."""
    (d1, a1, c1, p1_), (d2, a2, c2, p2_) = MIX['cmp']
    sent = (f'<span class="line1 sent">On day 2 CRP is {times(d1)} times its level before surgery (95% interval {times(a1)} to {times(c1)}, {pword(p1_)}); '
            f'on day 7, {times(d2)} times ({times(a2)} to {times(c2)}, {pword(p2_)}).</span>')
    rows = [(f'{TIMES[j + 1]} with Before', f'{times(d)} times', f'{times(lo_)} to {times(hi_)}', fp(p)) for j, (d, lo_, hi_, p) in enumerate(MIX['cmp'])]
    main = ('<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">Each day with Before, inside each person. One row is one person, so a day is up to 6 values.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>A mixed model with each person’s own level, then Dunnett’s test</b>'
            f'<span class="mu">as ratios</span>{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{cell(crp_figure(), "CRP by day", 430, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">{crp_grid()}</div></div>'
            f'<div class="prose" style="max-width:none">Among the three days: F(2, {MIX["df"]}) = {MIX["F"]:.1f}, {pword(MIX["pF"])}.</div>'
            + table(['Comparison', 'Ratio', '95% interval', 'p (Dunnett’s)'], rows, [None, 150, 150, 120], 'tight', align=['', 'r', 'r', 'r']))
    checks = (chk('ok', f'Person 4 has no value on day 7. The mixed model uses every value there is, so Person 4’s other two still count: {MIX["N"]} values '
                  'from 6 people.')
              + chk('ok', 'With every value there, the mixed model gives the same answer as the ANOVA with the person as a block.')
              + chk('ok', '2 comparisons, both with Before. Dunnett’s test keeps the chance of a false alarm at 5% across the two.')
              + chk('ok', 'Worked out with nlme 3.1-173, from the Statistics kit in this session’s R.'))
    notes = wq.notes_col(0, checks, 'the grey lines. Each joins one person: everyone rises on day 2 and falls by day 7. Person 4’s line stops at day 2, and still '
                         'counts.')
    facts = (fact('Table', 'Measurements by group', 'you said') + fact('Groups', 'Before, Day 2, Day 7', 'found in the table: the columns')
             + fact('One row is', 'One person, measured every time', 'you said') + fact('Compare with', 'Before', 'found in the table: the first column')
             + fact('Values', 'CRP in the blood, mg/L', 'you said') + fact('Compare as', 'Ratios', 'you said'))
    ft = foot('ok', '2 comparisons with Before. Person 4’s missing day 7 is said in the methods.', [btn('Change…'), btn('Script and Methods…')])
    return explore('p2-same-people', 'CRP after knee surgery', 'Explore a Table · measurements by group · 3 groups, 6 people · on This Mac', [],
                   facts_col([('crp', True)], facts), main, notes, ft, [('skill', 'Guide', True, False), ('table', 'crp', False, True)], h=b.H + 40)


# ================================================================ 8. Repeats inside samples: wells in each experiment

LUC_EXPS = ['Exp 1', 'Exp 2', 'Exp 3']
WELLS_PER = 3


def make_luc():
    r = random.Random(4242)
    wells = {}  # (experiment, group) -> [wells]
    for e in range(3):
        day = math.exp(r.gauss(0, .3))
        for g, m in zip(GROUPS, (8.0, 96.0, 21.0)):
            centre = m * day * math.exp(r.gauss(0, .12))
            wells[(e, g)] = [round(centre * math.exp(r.gauss(0, .1)), 1) for _ in range(WELLS_PER)]
    return wells


LUC = make_luc()
LUC_RES = b.blocked([[mean(LUC[(e, g)]) for g in GROUPS] for e in range(3)], math.log2)


def luc_grid():
    rows = []
    for e in range(3):
        for wi in range(WELLS_PER):
            rows.append([LUC_EXPS[e]] + [num(LUC[(e, g)][wi]) for g in GROUPS])
    return b.grid([(g, NPG[g]) for g in GROUPS], rows, [60, 84, 80, 116], 'luciferase')


def luc_figure(w=430, h=322):
    vals = [math.log2(v) for ws in LUC.values() for v in ws]
    lo, hi = math.floor(min(vals)) - .3, math.ceil(max(vals)) + .3
    x0, y0, x1, y1 = 60, 70, w - 14, h - 46

    def yy(v):
        return y1 - (v - lo) / (hi - lo) * (y1 - y0)
    out = [frame(x0, y0, x1, y1), log_ticks(x0, yy, lo, hi), ylab('Luciferase (thousand light units)', x0, y0, y1, 40)]
    bw = (x1 - x0) / 3
    cx = [x0 + (i + .5) * bw for i in range(3)]
    for e in range(3):
        pts = ' '.join(f'{cx[i] + (e - 1) * 9:.1f},{yy(math.log2(mean(LUC[(e, g)]))):.1f}' for i, g in enumerate(GROUPS))
        out.append(f'<polyline points="{pts}" fill="none" stroke="#9a9a9a" stroke-width=".7"/>')
    for i, g in enumerate(GROUPS):
        for e in range(3):
            for k, v in enumerate(LUC[(e, g)]):
                out.append(f'<circle cx="{cx[i] + (e - 1) * 9 + (k - 1) * 2.4:.1f}" cy="{yy(math.log2(v)):.1f}" r="1.9" fill="{NPG[g]}" fill-opacity=".38"/>')
        means = [math.log2(mean(LUC[(e, g)])) for e in range(3)]
        out.append(mean_bar(cx[i], yy, means, 20))
        for e, v in enumerate(means):
            out.append(f'<circle cx="{cx[i] + (e - 1) * 9:.1f}" cy="{yy(v):.1f}" r="4" fill="{NPG[g]}" stroke="#000" stroke-width=".7"/>')
        out.append(xlab(cx[i], y1, g, size=10.5))
    for j, (by, i) in enumerate([(y0 - 12, 1), (y0 - 34, 2)]):
        out.append(bracket(cx[0], cx[i], by, pword(LUC_RES['cmp'][j][3])))
    out.append(f'<text x="{w / 2}" y="{h - 10}" font-size="9" fill="#000" text-anchor="middle">Faint: 3 wells. Large: 3 experiments, joined. '
               'Line: the mean. Bar: its 95% interval.</text>')
    return fig_frame(''.join(out), w, h)


def repeats_inside():
    """Repeats inside samples: the rows' names repeat (3 wells of each experiment); the wells are averaged, then the experiments compared."""
    (d1, a1, c1, p1_), (d2, a2, c2, p2_) = LUC_RES['cmp']
    sent = (f'<span class="line1 sent">R1881 gives {times(d1)} times Vehicle’s light (95% interval {times(a1)} to {times(c1)}, {pword(p1_)}); with '
            f'enzalutamide added, {times(d2)} times ({times(a2)} to {times(c2)}, {pword(p2_)}).</span>')
    rows = [(f'{g} with Vehicle', f'{times(d)} times', f'{times(lo_)} to {times(hi_)}', fp(p)) for g, (d, lo_, hi_, p) in zip(GROUPS[1:], LUC_RES['cmp'])]
    main = ('<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">Each group with Vehicle, inside each experiment. An experiment’s 3 wells are averaged first, so a group is 3 values, '
            'not 9 wells.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>The wells averaged, then ANOVA with the experiment as a block, then '
            f'Dunnett’s test</b><span class="mu">as ratios</span>{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{cell(luc_figure(), "Luciferase by group", 430, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">{luc_grid()}</div></div>'
            f'<div class="prose" style="max-width:none">Among the three groups: F(2, {LUC_RES["df"]}) = {LUC_RES["F"]:.1f}, {pword(LUC_RES["pF"])}.</div>'
            + table(['Comparison', 'Ratio', '95% interval', 'p (Dunnett’s)'], rows, [None, 150, 150, 120], 'tight', align=['', 'r', 'r', 'r']))
    checks = (chk('ok', '27 wells from 3 experiments, 3 in each group of each: the wells are averaged first, so the test uses 3 values a group, not 9. '
                  'Wells show how steady the measuring is; experiments show whether the effect comes back.')
              + chk('ok', 'Each experiment has every group, so the groups are compared inside each experiment.')
              + chk('ok', '2 comparisons, both with Vehicle. Dunnett’s test keeps the chance of a false alarm at 5% across the two.'))
    notes = wq.notes_col(0, checks, 'the faint dots inside each experiment: wells agree with each other far more than experiments do. Change… offers every well, '
                         'with each experiment’s culture as a grouping inside its experiment (a mixed model): the same answer here, since every experiment has '
                         '3 wells in each group.')
    facts = (fact('Table', 'Measurements by group', 'you said') + fact('Groups', 'Vehicle, R1881, R1881 + Enza', 'found in the table: the columns')
             + fact('One row is', 'A well; the names say which experiment', 'you said') + fact('Compare with', 'Vehicle', 'found in the table: its name')
             + fact('Values', 'Luciferase, thousand light units', 'you said') + fact('Compare as', 'Ratios', 'you said'))
    ft = foot('ok', '2 comparisons with Vehicle, from 3 experiments of 3 wells.', [btn('Change…'), btn('Script and Methods…')])
    return explore('p2-repeats-inside', 'ARE luciferase', 'Explore a Table · measurements by group · 3 groups, 3 experiments of 3 wells · on This Mac', [],
                   facts_col([('luciferase', True)], facts), main, notes, ft, [('skill', 'Guide', True, False), ('table', 'luciferase', False, True)],
                   h=b.H + 60)


def repeats_question():
    """Your numbers, when the rows' names repeat: the one question gains a fourth answer."""
    q = ('<div class="qbox" style="max-width:720px"><span class="h">What is one row?<span class="tagg">Guess</span></span>'
         + opt(False, 'A separate sample each time', 'The 9 rows of a column share nothing: 27 samples.')
         + opt(False, 'One experiment, with every group in it', 'Each row was done on its own day: 9 experiments.')
         + opt(False, 'Repeats of one sample', 'Wells of one culture in each group: averaged first, and one culture a group cannot be tested.')
         + opt(True, 'A well of an experiment; the names say which',
               'Exp 1 to Exp 3, 3 wells each, every group in each: the wells are averaged, then the 3 experiments compared inside each.')
         + '<div class="brow"><span class="mu">Sandhill guesses the fourth because each name comes 3 times, and each experiment holds every group.</span>'
         + '<span class="grow"></span>' + btn('That Is Right', 'pri') + '</div></div>')
    main = ('<div class="gtitle">Your numbers</div>'
            '<div class="prose line1">27 numbers: 3 columns with a name over each, 9 rows whose names repeat: Exp 1, Exp 2 and Exp 3, 3 rows each.</div>'
            + luc_grid() + q)
    checks = (chk('warn', 'What one row is decides the test, and only you know it. Answer it under the table.')
              + chk('ok', '27 numbers read, none missing.')
              + chk('ok', 'Vehicle is taken as the group the others are compared with: it is named so.'))
    notes = wq.notes_col(1, checks, 'the rows’ names. Rows with the same name are taken as repeats of one experiment, wells or fields, and are averaged before '
                         'any test: the experiments are what the test counts.')
    facts = (fact('Table', 'Measurements by group', 'you said') + fact('Groups', 'Vehicle, R1881, R1881 + Enza', 'found in the table: the columns')
             + fact('One row is', 'A well; the names say which experiment', 'Guess', open_=True) + fact('Compare with', 'Vehicle', 'found in the table: its name')
             + fact('Values', 'Luciferase, thousand light units', 'you said'))
    ft = foot('warn', 'Waiting for one answer: what one row is.', [btn('Compare Groups', 'off')])
    return explore('p2-repeats-question', 'ARE luciferase', 'Explore a Table · measurements by group · 3 groups, 9 rows · on This Mac', [],
                   facts_col([('luciferase', True)], facts), main, notes, ft, [('skill', 'Guide', True, False), ('table', 'luciferase', False, True)],
                   h=b.H + 40)


# ================================================================ the page's drawings

def drawings():
    return [
        ('p2-image-compare', 'The image Guide’s Compare groups, on the engine', image_compare(),
         'The approved image Guide, after the run: the engine’s sentence and words, a bracket for each comparison (never the overall ANOVA), the project’s '
         'colours and Options… under each figure, Holm’s across every comparison of both measures, and Explore This Table beside the files.'),
        ('p2-image-choose', 'Its Change…, with Q1078’s four fixed', image_choose(),
         'Every pair now runs Tukey’s; three groups or more can take Kruskal–Wallis then Dunn’s; the mixed model is worked out with nlme from the Statistics '
         'kit, which says so until it is installed. The image-only settings stay under For images.'),
        ('p2-qpcr-compare', 'RT-qPCR’s Compare groups, on the engine', qpcr_compare(),
         'The approved screen: Dunnett’s p worked out exactly (the same on every run), the engine’s column names, and Explore This Table. Western blot’s '
         'Compare groups is the same code and changes the same way.'),
        ('p2-explore-from-guide', 'Explore This Table, opened', explore_from_guide(),
         'The Guide’s 9 samples as a table of several measures, read from the file the button wrote, with What we know filled in from the Guide and its '
         'colours. The same numbers as the Guide until something is changed here.'),
        ('p2-two-way-table', 'Two things varied: the table', two_way_table(),
         'The second layout, now offered: a row for each cell line, a column for each treatment with its repeats side by side. What we know names the two '
         'things; what each repeat is waits, as always.'),
        ('p2-two-way-results', 'Two things varied: the result', two_way_results(),
         'Two-way ANOVA with the interplay first, then each treatment with Vehicle inside each cell line (Dunnett’s), Holm’s across the cell lines; grouped '
         'dots with a bracket for each comparison.'),
        ('p2-same-people', 'The same people again, one value missing', same_people(),
         'A matched table with a gap. With the Statistics kit in R, a mixed model keeps every value (phase 1 had to leave Person 4 out); with every value '
         'there it gives the blocked ANOVA’s answer.'),
        ('p2-repeats-question', 'Repeats inside samples: the question', repeats_question(),
         'Rows whose names repeat (3 wells in each of 3 experiments): what one row is gains a fourth answer, a repeat inside an experiment, guessed from '
         'the names and waiting as always.'),
        ('p2-repeats-inside', 'Repeats inside samples: the result', repeats_inside(),
         'The wells are averaged, then the experiments compared inside each; the figure shows each well faint behind its experiment. Every well, with each '
         'experiment’s culture as a grouping inside its experiment (a mixed model), is behind Change….'),
    ]


CSS = p1.CSS + r'''
  .widefig { border: .5px solid var(--hair); border-radius: 12px; overflow: hidden; background: #fff; }
  .xrow { display: flex; align-items: center; gap: 8px; }
  .xrow .mu { color: var(--gmu); }
  .band { display: flex; align-items: center; gap: 12px; padding: 6px 8px; border-radius: 8px; background: var(--ink3); border: .5px solid var(--hair); }
  .band .bt { display: flex; flex-direction: column; flex: 1; min-width: 0; }
  .band b { font-weight: 600; }
  .tagg.kit { color: var(--warn); }
  table.gr.two tr:first-child th.span { text-align: center; border-bottom: 1px solid var(--line); }
  table.gr.two tr.sub2 th { background: var(--ink3); font-weight: 400; color: var(--gmu); text-align: right; border-top: 1px solid var(--line); }
  table.gr.two tr.sub2 th.l { text-align: left; color: var(--gmu); }
  .lay b { font-size: 12px; }
  .lay span { font-size: 11px; line-height: 14px; }
'''


def write_drawings():
    figs = ''.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in wq.SYMS.items())
    head = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Statistics and graphs, phase 2: the Guides, and two things varied</title>
<style>{CSS}
</style>
</head>
<body>
<!-- Phase 2's changed screens, for docs/design/stats-graphs-plan.md. Not a
     Live page. Each mockup at its real size, Interface size 14, Glass off:
     dark on .sh, light under [data-gx-theme=light]. #<id>-light or
     #<id>-dark shows one alone. Every study is made up, on human cells or
     people; phase2.py makes this file. -->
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
    out = os.path.join(HERE, 'phase2-drawings.html')
    open(out, 'w', encoding='utf-8').write(head)
    print('wrote', out, len(head))


def write_pngs(only=None):
    mine = os.path.join(HERE, 'phase2-drawings.html')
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
