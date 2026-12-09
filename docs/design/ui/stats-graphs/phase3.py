"""Phase 3 of docs/design/stats-graphs-plan.md: X and Y, drawn before it is built (Q1173).

Writes, beside this file:

- phase3-drawings.html: the screens phase 3 adds, at their real size, dark by
  default and light under [data-gx-theme=light]; #<id>-light or #<id>-dark
  shows one alone;
- with --png, p3-<id>-light.png and p3-<id>-dark.png, made by the headless
  Chromium named in CHROME with a fresh profile folder under PROFILES (a mock
  keychain and the basic password store), as phase2.py makes its own.

Run it with a plain interpreter: /usr/bin/python3 -I phase3.py

It draws with phase2.py's, phase1.py's, build.py's and the western-qpcr
drawings' pieces. The first round's `dose-response` drawing (one curve, three
experiments) stays as it is; these are what it did not show. Every study is
made up, on human cells or people, and every number shown is worked out here
from it:

- docetaxel on PC-3 and DU145 prostate cancer cells, 8 doses, 3 experiments
  with both cell lines in each; a four-number curve for each cell line in each
  experiment (least squares), each cell line's IC50 put together on the log
  scale, the two compared inside each experiment (a paired t-test on the log
  IC50s); DU145 is still falling at the highest dose, so its bottom is a guess;
- HbA1c against mean glucose in 24 people: a straight line by least squares
  with its 95% band, Pearson's r with Fisher's interval, and the slope with
  each person left out in turn;
- an IL-6 ELISA: 8 standards (400 to 3.1 pg/mL, halving) and a blank in
  duplicate wells, a four-number curve through the standards, each standard
  read back, and 8 patients' sera (diluted 2 times) read off the curve;
- MYC mRNA after actinomycin D in HeLa cells, 3 experiments: a decay to a
  plateau for each, the half-life put together on the log scale.
"""

import importlib.util
import math
import os
import random
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location('stats_phase2', os.path.join(HERE, 'phase2.py'))
p2 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(p2)
p1, b, wq = p2.p1, p2.b, p2.wq
ic, btn, table, chk, foot, figure, cell = wq.ic, wq.btn, wq.table, wq.chk, wq.foot, wq.figure, wq.cell
fact, facts_col, explore, opt, pills = b.fact, b.facts_col, b.explore, b.opt, b.pills
frame, ytick, ylab, xlab, fig_frame = wq.frame, wq.ytick, wq.ylab, wq.xlab, wq.fig_frame
mean, sd, f4 = wq.mean, wq.sd, b.f4
fp, pword, num = p2.fp, p2.pword, p2.num
NPG = ['#E64B35', '#4DBBD5', '#00A087', '#3C5488']
T2 = wq.t_q(2)


def sig(x, d=2):
    """A number to d significant digits, as the Guides write it."""
    if x == 0:
        return '0'
    mag = math.floor(math.log10(abs(x)))
    dec = max(0, d - 1 - mag)
    return f'{round(x, dec):.{dec}f}'.replace('-', '−')


def fit(model, xs, ys, p0, iters=400):
    """Least squares (Levenberg–Marquardt) for any model, with each number's standard error."""
    p, n = list(p0), len(p0)

    def sse(p):
        return sum((y - model(x, p)) ** 2 for x, y in zip(xs, ys))

    def jac(p):
        J = []
        for x in xs:
            row = []
            for k in range(n):
                h = 1e-6 * max(1, abs(p[k]))
                a, c = p[:], p[:]
                a[k] += h
                c[k] -= h
                row.append((model(x, a) - model(x, c)) / (2 * h))
            J.append(row)
        return J

    def jtj(J):
        return [[sum(J[i][a] * J[i][c] for i in range(len(xs))) for c in range(n)] for a in range(n)]
    cur, lam = sse(p), 1e-3
    for _ in range(iters):
        J = jac(p)
        r = [y - model(x, p) for x, y in zip(xs, ys)]
        N = jtj(J)
        g = [sum(J[i][a] * r[i] for i in range(len(xs))) for a in range(n)]
        A = [[N[a][c] + (lam * N[a][a] if a == c else 0) for c in range(n)] for a in range(n)]
        q = [pp + dd for pp, dd in zip(p, b.solve(A, g))]
        new = sse(q)
        if new < cur:
            done = cur - new < 1e-12
            p, cur, lam = q, new, lam / 3
            if done:
                break
        else:
            lam *= 5
    N = jtj(jac(p))
    df = len(xs) - n
    se = [math.sqrt(max(0.0, cur / df * b.solve(N, [1.0 if i == a else 0.0 for i in range(n)])[a])) for a in range(n)]
    return p, se, df


def together(v, log=False):
    """Experiments' values put together: the mean and its 95% interval (on the log scale when asked)."""
    m, h = mean(v), wq.t_q(len(v) - 1) * sd(v) / math.sqrt(len(v))
    return (10 ** m, 10 ** (m - h), 10 ** (m + h)) if log else (m, m - h, m + h)


def legend(x, y, names):
    out, at = [], x
    for g in names:
        out.append(f'<circle cx="{at + 4}" cy="{y - 4}" r="4" fill="{COL[g]}" stroke="#000" stroke-width=".6"/>'
                   f'<text x="{at + 12}" y="{y}" font-size="10.5" fill="#000">{g}</text>')
        at += 22 + len(g) * 6.2
    return ''.join(out)


def xticks_log(xx, y1, lo, hi):
    out = []
    for k in range(math.ceil(lo), math.floor(hi) + 1):
        out.append(f'<line x1="{xx(k):.1f}" x2="{xx(k):.1f}" y1="{y1}" y2="{y1 + 4}" stroke="#000" stroke-width=".8"/>')
        out.append(xlab(xx(k), y1, f'{10 ** k:g}'))
    return ''.join(out)


def xy_grid(xhead, xs, series, name, rows=None, sel=None, colw=56, xw=86, rnw=0, blank_from=None, note='typed in Sandhill', extra=True):
    """The X and Y grid: X in the first column, then each series' repeats side by side under its name (one series: its columns alone)."""
    reps = [c for _, _, cols, _ in series for c in cols]
    two = len(series) > 1
    cg = '<col style="width:30px">' + (f'<col style="width:{rnw}px">' if rnw else '') + f'<col style="width:{xw}px">' + \
        ''.join(f'<col style="width:{colw}px">' for _ in reps) + ('<col style="width:44px">' if extra else '')
    rn = '<th class="l"></th>' if rnw else ''
    if two:
        top = ('<tr><th class="no"></th>' + rn + '<th class="l"></th>'
               + ''.join(f'<th colspan="{len(cols)}" class="span"><i class="dot" style="background:{col}"></i>{nm}</th>' for nm, col, cols, _ in series)
               + (f'<th class="new">{ic("add", "s12")}</th>' if extra else '') + '</tr>')
        sub = ('<tr class="sub2"><th class="no"></th>' + ('<th class="l"></th>' if rnw else '') + f'<th class="l">{xhead}</th>'
               + ''.join(f'<th>{c}</th>' for c in reps) + ('<th></th>' if extra else '') + '</tr>')
    else:
        cols = series[0][2]
        top = ('<tr><th class="no"></th>' + ('<th class="l">Sample</th>' if rnw else '') + f'<th class="l">{xhead}</th>'
               + ''.join(f'<th>{c}</th>' for c in cols) + (f'<th class="new">{ic("add", "s12")}</th>' if extra else '') + '</tr>')
        sub = ''
    body = ''
    for i, x in enumerate(xs):
        cls = ' style="border-top:1px solid var(--line)"' if blank_from is not None and i == blank_from else ''
        tds = f'<td class="no">{i + 1}</td>' + (f'<td class="rn">{rows[i]}</td>' if rnw else '') + f'<td class="xv">{x}</td>'
        j = 0
        for _, _, cols, vals in series:
            for c in range(len(cols)):
                v = vals[i][c]
                tds += f'<td{" class=sel" if sel == (i, j) else ""}>{v}</td>'
                j += 1
        body += f'<tr{cls}>{tds}{"<td></td>" if extra else ""}</tr>'
    total = 30 + rnw + xw + len(reps) * colw + (44 if extra else 0)
    bar = (f'<div class="gridbar"><span class="nm">{name}</span><span class="mu">{note}</span><span class="grow"></span>'
           f'{btn("Paste")}{btn("Import…")}</div>')
    return (f'<div class="gridbox" style="width:{total + 1}px">{bar}<table class="gr{" two" if two else ""}" style="width:{total}px">'
            f'<colgroup>{cg}</colgroup>{top}{sub}{body}</table></div>')


# ================================================================ 1, 2, 3. Docetaxel on PC-3 and DU145: the table, two curves, Change…

DOSES = [0.1, 0.3, 1, 3, 10, 30, 100, 300]
LINES = ['PC-3', 'DU145']
EXPS = ['Exp 1', 'Exp 2', 'Exp 3']
COL = {'PC-3': NPG[0], 'DU145': NPG[1]}
TRUE = {'PC-3': (18, 100, math.log10(3.0), 1.2), 'DU145': (10, 100, math.log10(40), 0.9)}
SHIFT = [-0.08, 0.06, 0.02]  # each experiment's own level of sensitivity, shared by both cell lines


def make_doc():
    r = random.Random(7)
    out = {}
    for ln, (bo, to, lic, sl) in TRUE.items():
        for e in range(3):
            out[(ln, e)] = [round(f4(math.log10(d), (bo, to, lic + SHIFT[e], sl)) + r.gauss(0, 3.0), 1) for d in DOSES]
    return out


DOC = make_doc()
LX = [math.log10(d) for d in DOSES]
DFIT = {k: fit(f4, LX, ys, [min(ys), max(ys), 0.5, 1.0]) for k, ys in DOC.items()}
DPAR = {ln: [together([DFIT[(ln, e)][0][k] for e in range(3)]) for k in range(4)] for ln in LINES}  # bottom, top, log IC50, slope
DIC = {ln: together([DFIT[(ln, e)][0][2] for e in range(3)], log=True) for ln in LINES}
_d = [DFIT[('DU145', e)][0][2] - DFIT[('PC-3', e)][0][2] for e in range(3)]
_m, _s = mean(_d), sd(_d)
RATIO = (10 ** _m, 10 ** (_m - T2 * _s / math.sqrt(3)), 10 ** (_m + T2 * _s / math.sqrt(3)))
RATIO_P = b.f_p((_m / (_s / math.sqrt(3))) ** 2, 1, 2)
DOC_PROJECT = 'Docetaxel on PC-3 and DU145'
DOC_TABS = [('skill', 'Guide', True, False), ('table', 'docetaxel', False, True)]


def doc_grid(sel=None):
    series = [(ln, COL[ln], EXPS, [[num(DOC[(ln, e)][i]) for e in range(3)] for i in range(len(DOSES))]) for ln in LINES]
    return xy_grid('Docetaxel (nM)', [f'{d:g}' for d in DOSES], series, 'docetaxel', sel=sel, colw=54, xw=104)


def doc_facts(state):
    rep = fact('Each repeat is', 'One experiment, with both cell lines in it', 'Guess' if state == 'ask' else 'you said', open_=state == 'ask')
    curve = fact('Curve', 'Dose and response', 'suggested: X is a dose in tenfold steps')
    return (fact('Table', 'X and Y', 'you said')
            + fact('X', 'Docetaxel, nM: a dose', 'found in the table: the first column')
            + fact('Y', 'Viability, % of untreated', 'you said')
            + fact('Series', 'Cell line: PC-3, DU145', 'found in the table: the names over the columns')
            + rep + curve)


def xy_table():
    """X and Y, typed: the layout now offered, What we know for X and Y, and what each repeat is, asked as always."""
    lays = ''.join(f'<div class="lay{" on" if on else ""}"><b>{t}</b><span>{d}</span></div>' for t, d, on in [
        ('Groups side by side', 'One column for each group, one row for each sample or experiment.', False),
        ('Two things varied', 'Rows are one thing, columns the other, with repeats side by side.', False),
        ('X and Y', 'A dose, a time or another measure in the first column, then each series with its repeats side by side.', True),
        ('Time to an event', 'Comes later.', False), ('Counts', 'Comes later.', False)])
    q = ('<div class="qbox" style="max-width:780px"><span class="h">What is each repeat?<span class="tagg">Guess</span></span>'
         + opt(True, 'One experiment, with both cell lines in it',
               'Exp 1 to Exp 3 say which: a curve is fitted to each cell line in each experiment, then each cell line’s three put together, so n is 3. '
               'The two cell lines are compared inside each experiment.')
         + opt(False, 'A separate experiment each time, nothing shared',
               'Each column its own experiment: curves fitted and put together the same way, the cell lines compared as separate experiments.')
         + opt(False, 'Wells of one experiment',
               'Averaged at each dose: one curve for each cell line, from one experiment. Its interval then says how well the curve fits, not whether '
               'the IC50 comes back.')
         + '<div class="brow"><span class="mu">Sandhill guesses the first because the repeats are named Exp 1 to Exp 3 under both cell lines.</span>'
         + '<span class="grow"></span>' + btn('That Is Right', 'pri') + '</div></div>')
    main = ('<div class="gtitle">Your numbers</div>'
            f'<div class="lays">{lays}</div>'
            '<div class="prose line1">48 numbers: 8 doses in the first column, then 2 cell lines, each with 3 repeats side by side. A column of Y alone, '
            'with no repeats, is one series.</div>'
            + doc_grid(sel=(7, 3)) + q)
    checks = (chk('warn', 'What each repeat is decides what n is and how the cell lines are compared, and only you know it. Answer it under the table.')
              + chk('ok', '48 numbers read, none missing.')
              + chk('ok', 'X goes up in tenfold steps (0.1 to 300 nM): a dose, drawn on a tenfold axis. Dose and response is the curve suggested; '
                    'Change… has the others.')
              + chk('ok', 'Y is a per cent of untreated cells: the curve’s top is near 100, and is fitted, not fixed.'))
    notes = wq.notes_col(1, checks, 'the first column. Sandhill takes it as X because it has no series over it and its numbers only go up. A time '
                         'in the first column (0, 15, 30 minutes) suggests a rise or decay instead.')
    ft = foot('warn', 'Waiting for one answer: what each repeat is.', [btn('Fit a Curve', 'off')])
    return explore('p3-xy-table', DOC_PROJECT, 'Explore a Table · X and Y · 8 doses, 2 cell lines, 3 repeats · on This Mac', [],
                   facts_col([('docetaxel', True)], doc_facts('ask')), main, notes, ft, DOC_TABS, h=b.H + 60)


def doc_figure(w=560, h=380):
    x0, x1, y0, y1 = 70, w - 18, 46, h - 66
    lo, hi = -1.3, 2.7

    def xx(lx):
        return x0 + (lx - lo) / (hi - lo) * (x1 - x0)

    def yy(v):
        return y1 - v / 120 * (y1 - y0)
    out = [frame(x0, y0, x1, y1)] + [ytick(x0, yy(k), f'{k}') for k in range(0, 121, 20)]
    out.append(ylab('Viability (% of untreated)', x0, y0, y1, 44))
    out.append(xticks_log(xx, y1, lo, hi))
    out.append(f'<text x="{(x0 + x1) / 2}" y="{y1 + 36}" font-size="12" fill="#000" text-anchor="middle">Docetaxel (nM)</text>')
    for li, ln in enumerate(LINES):
        p = [DPAR[ln][k][0] for k in range(4)]
        mid = (p[0] + p[1]) / 2
        out.append(f'<path d="M{xx(p[2]):.1f},{yy(mid):.1f}V{y1}" fill="none" stroke="{COL[ln]}" stroke-width=".9" stroke-dasharray="4 3"/>')
        pts = ' '.join(f'{xx(lo + (hi - lo) * i / 120):.1f},{yy(f4(lo + (hi - lo) * i / 120, p)):.1f}' for i in range(121))
        out.append(f'<polyline points="{pts}" fill="none" stroke="{COL[ln]}" stroke-width="1.4"/>')
        for i, d in enumerate(DOSES):
            for e in range(3):
                out.append(f'<circle cx="{xx(math.log10(d)) + (e - 1) * 3.5 + (li - .5) * 2:.1f}" cy="{yy(DOC[(ln, e)][i]):.1f}" r="3" fill="{COL[ln]}" '
                           'stroke="#000" stroke-width=".6"/>')
        out.append(f'<text x="{xx(p[2]) + 5:.1f}" y="{y1 - 10 - li * 14}" font-size="10" fill="#000">IC50 {sig(10 ** p[2])} nM</text>')
    out.append(legend(x0 + 4, 24, LINES))
    out.append(f'<text x="{w / 2}" y="{h - 12}" font-size="9.5" fill="#000" text-anchor="middle">Dots: 3 experiments at each dose. Lines: each cell line’s '
               'curve from its three. Dashed: its IC50.</text>')
    return fig_frame(''.join(out), w, h)


def two_curves():
    """Two cell lines, three experiments: a curve for each in each, put together, the IC50s compared inside each experiment; one bottom not reached."""
    ipc, idu = DIC['PC-3'], DIC['DU145']
    r, r0, r1 = RATIO
    sent = (f'<span class="line1 sent">DU145 needs {sig(r)} times PC-3’s docetaxel for half its effect (95% interval {sig(r0)} to {sig(r1)}, '
            f'3 experiments, {pword(RATIO_P)}): IC50 {sig(idu[0])} nM against {sig(ipc[0])} nM. DU145 is still falling at 300 nM, so its bottom and '
            f'its IC50 are a guess: see the warning.</span>')
    rows = []
    for name, k, unit in [('Top', 1, '%'), ('Bottom', 0, '%'), ('IC50', 2, ' nM'), ('Slope', 3, '')]:
        cells = []
        for ln in LINES:
            m, lo_, hi_ = DPAR[ln][k] if k != 2 else DIC[ln]
            cells += [f'{sig(m, 3) if k != 2 else sig(m)}{unit}', f'{sig(lo_, 3) if k != 2 else sig(lo_)} to {sig(hi_, 3) if k != 2 else sig(hi_)}']
        rows.append((name,) + tuple(cells))
    rows[1] = (rows[1][0], rows[1][1], rows[1][2], rows[1][3] + ' (a guess)', rows[1][4])
    ptab = table(['', 'PC-3', '95% interval', 'DU145', '95% interval'], rows, [80, 90, 130, 130, 130], 'tight', align=['', 'r', 'r', 'r', 'r'])
    ctab = table(['Compared', 'DU145 against PC-3', '95% interval', 'p (paired, 3 experiments)'],
                 [('IC50', f'{sig(r)} times', f'{sig(r0)} to {sig(r1)}', fp(RATIO_P))], [90, 150, 130, 170], 'tight', align=['', 'r', 'r', 'r'])
    main = ('<div class="gtitle">Fit a curve</div>'
            '<div class="prose line1">A curve for each cell line in each experiment, then each cell line’s three put together; the two cell lines compared '
            'inside each experiment. One column is one experiment, so n is 3.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Curve</span><b>Dose and response, four numbers</b><span class="mu">top, bottom, IC50, '
            f'slope</span>{btn("Change…")}</div>'
            f'<div class="cell" style="width:560px"><div class="widefig">{doc_figure()}</div>'
            f'<div class="cname"><span>Viability by dose</span>{btn("Options…")}</div></div>'
            + ptab + ctab)
    bo = DPAR['DU145'][0]
    checks = (chk('warn', f'DU145 is still falling at 300 nM, your highest dose: its bottom is a guess ({sig(bo[1], 2)} to {sig(bo[2], 2)}%), and so is its '
                  'IC50. Fix its bottom at 0 in Change… if every cell dies at enough drug, or add higher doses.')
              + chk('ok', 'PC-3’s curve is flat at both ends inside your doses, so its top and bottom are measured, not guessed.')
              + chk('ok', '3 experiments, each with both cell lines: each IC50 comes from its 3 curves (on the log scale), and the two are compared inside '
                    'each experiment, so a more sensitive day counts once.')
              + chk('ok', 'Each curve follows its dots: no dose sits on one side of its curve in all three experiments.')
              + chk('ok', 'Each IC50 is where that cell line is halfway between its own top and bottom, not where viability is 50%.'))
    notes = wq.notes_col(1, checks, 'the right end of DU145’s curve. With its bottom unmeasured, one more dose at 1,000 nM could move its IC50 a lot; '
                         'PC-3’s is held at both ends.')
    ft = foot('warn', '2 cell lines, 3 curves each. 1 warning: DU145’s bottom is not reached.', [btn('Change…'), btn('Script and Methods…')])
    return explore('p3-two-curves', DOC_PROJECT, 'Explore a Table · X and Y · 8 doses, 2 cell lines, 3 experiments · on This Mac', [],
                   facts_col([('docetaxel', True)], doc_facts('done')), main, notes, ft, DOC_TABS, h=b.H + 140)


def curve_choose():
    """Change… for an X and Y table: the curve, how experiments are put together, ends fixed or fitted, what is compared."""
    main = ('<div class="gtitle">Fit a curve: the curve</div>'
            '<div class="prose line1">Sandhill picks the curve from what X and Y are. The other curves that fit are under it, each with when to use it.</div>'
            f'<div class="frow"><span class="lbl">Fit</span>{pills(["Each experiment, then put together", "One curve through every value"], 0)}</div>'
            f'<div class="frow"><span class="lbl">Bottom</span>{pills(["Fitted", "Fixed at 0", "Fixed at…"], 0)}'
            '<span class="mu">DU145 does not reach its bottom: fixing it at 0 says every cell dies at enough drug.</span></div>'
            f'<div class="frow"><span class="lbl">Top</span>{pills(["Fitted", "Fixed at 100"], 0)}</div>'
            f'<div class="frow"><span class="lbl">Compare</span>{pills(["The IC50s", "Every number", "Nothing"], 0)}</div>'
            '<div class="sug" style="max-width:780px"><span class="h">Dose and response, four numbers<span class="tagg">Suggested</span></span>'
            '<ul><li>X is a dose in tenfold steps (0.1 to 300 nM), and Y falls from near 100 towards a floor: a top, a bottom, the IC50 between them '
            'and how steeply it falls.</li>'
            '<li>Each repeat is one experiment, so a curve is fitted to each and the IC50s are put together on the log scale: n is 3, not 24.</li>'
            '<li>Two cell lines in every experiment, so their IC50s are compared inside each experiment.</li>'
            '<li>8 doses: enough for four numbers. With fewer than 6, the three-number curve is suggested instead.</li></ul></div>'
            '<div class="sub">Other curves that fit</div>'
            + opt(False, 'Dose and response, three numbers (slope fixed at 1)', 'For few doses, or a slope the data cannot pin down. It assumes the usual steepness.')
            + opt(False, 'Dose and response, five numbers (one side steeper than the other)',
                  'For curves that are not the same shape above and below the IC50. It needs many doses near both ends.')
            + opt(False, 'A straight line on the log of the dose', 'For the steep middle part only, when the ends are not measured. It gives no IC50.')
            + '<div class="sub">Curves that do not fit, and why</div>'
            + opt(False, 'Rises to a plateau (Michaelis–Menten, binding)', 'For a response that starts at 0 and rises; here it falls.', off=True)
            + opt(False, 'Decay or rise to a plateau over time', 'For a time in X (0, 15, 30 minutes); here X is a dose.', off=True)
            + opt(False, 'A straight line, and a correlation', 'For two measures that go together; these values follow an S, not a line.', off=True)
            + opt(False, 'A standard curve, with unknowns read off', 'For rows of standards and rows with no X to read off; every row here has a dose.',
                  off=True))
    notes = ('<div class="look"><b>How Sandhill chose</b><span>From What we know: what X is (a dose, in tenfold steps), what Y does (it falls to a floor), '
             'what each repeat is (one experiment, with both cell lines), and how many doses there are (8).</span></div>'
             '<div class="look" style="margin-top:8px"><b>Nothing to install</b><span>Every curve here is fitted by R’s own nls, from starting values '
             'Sandhill works out from the table, so a fit does not fail for want of a guess.</span></div>'
             '<div class="look" style="margin-top:8px"><b>The words</b><span>IC50: the dose halfway between top and bottom. Slope: how steeply it falls; '
             '1 is the usual. Fixed: a number you give, not fitted.</span></div>')
    ft = foot('ring', 'Nothing changes until you choose.', [btn('Cancel'), btn('Use This Curve', 'pri')])
    return explore('p3-curve-choose', DOC_PROJECT, 'Explore a Table · X and Y · 8 doses, 2 cell lines, 3 experiments · on This Mac', [],
                   facts_col([('docetaxel', True)], doc_facts('done')), main, notes, ft, DOC_TABS, h=b.H + 120)


# ================================================================ 4. A line and a correlation: HbA1c and glucose in 24 people

def make_hba1c():
    r = random.Random(23)
    out = []
    for i in range(24):
        g = round(r.uniform(5.0, 15.0), 1)  # mean glucose, mmol/L
        a = round((g + 2.59) / 1.59 + r.gauss(0, 0.45), 1)  # HbA1c, %; the ADAG line with spread
        out.append((g, a))
    return sorted(out)


HB = make_hba1c()


def line_fit(pts):
    n = len(pts)
    mx, my = mean([x for x, _ in pts]), mean([y for _, y in pts])
    sxx = sum((x - mx) ** 2 for x, _ in pts)
    sxy = sum((x - mx) * (y - my) for x, y in pts)
    syy = sum((y - my) ** 2 for _, y in pts)
    slope = sxy / sxx
    icpt = my - slope * mx
    res = syy - slope * sxy
    s = math.sqrt(res / (n - 2))
    return {'n': n, 'mx': mx, 'sxx': sxx, 'slope': slope, 'icpt': icpt, 's': s, 'r': sxy / math.sqrt(sxx * syy), 'r2': 1 - res / syy,
            'se_slope': s / math.sqrt(sxx), 'se_icpt': s * math.sqrt(1 / n + mx ** 2 / sxx)}


HL = line_fit(HB)
_t = wq.t_q(HL['n'] - 2)
_z, _zs = math.atanh(HL['r']), 1 / math.sqrt(HL['n'] - 3)
R_CI = (math.tanh(_z - 1.959964 * _zs), math.tanh(_z + 1.959964 * _zs))
R_P = b.f_p(HL['r'] ** 2 * (HL['n'] - 2) / (1 - HL['r'] ** 2), 1, HL['n'] - 2)
LEFT = [line_fit(HB[:i] + HB[i + 1:])['slope'] for i in range(len(HB))]


def rank(v):
    order = sorted(range(len(v)), key=lambda i: v[i])
    out = [0.0] * len(v)
    i = 0
    while i < len(v):
        j = i
        while j + 1 < len(v) and v[order[j + 1]] == v[order[i]]:
            j += 1
        for k in range(i, j + 1):
            out[order[k]] = (i + j) / 2 + 1
        i = j + 1
    return out


RHO = line_fit(list(zip(rank([x for x, _ in HB]), rank([y for _, y in HB]))))['r']


def hb_figure(w=430, h=360):
    x0, x1, y0, y1 = 62, w - 16, 20, h - 64
    xlo, xhi, ylo, yhi = 4, 16, 4, 12

    def xx(v):
        return x0 + (v - xlo) / (xhi - xlo) * (x1 - x0)

    def yy(v):
        return y1 - (v - ylo) / (yhi - ylo) * (y1 - y0)
    out = [frame(x0, y0, x1, y1)] + [ytick(x0, yy(k), f'{k}') for k in range(4, 13, 2)]
    out.append(ylab('HbA1c (%)', x0, y0, y1, 38))
    for k in range(4, 17, 2):
        out.append(f'<line x1="{xx(k):.1f}" x2="{xx(k):.1f}" y1="{y1}" y2="{y1 + 4}" stroke="#000" stroke-width=".8"/>' + xlab(xx(k), y1, f'{k}'))
    out.append(f'<text x="{(x0 + x1) / 2}" y="{y1 + 36}" font-size="12" fill="#000" text-anchor="middle">Mean glucose (mmol/L)</text>')
    up, dn = [], []
    for i in range(61):
        x = xlo + .5 + (xhi - xlo - 1) * i / 60
        fx = HL['icpt'] + HL['slope'] * x
        half = _t * HL['s'] * math.sqrt(1 / HL['n'] + (x - HL['mx']) ** 2 / HL['sxx'])
        up.append(f'{xx(x):.1f},{yy(fx + half):.1f}')
        dn.append(f'{xx(x):.1f},{yy(fx - half):.1f}')
    out.append(f'<polygon points="{" ".join(up + dn[::-1])}" fill="#4DBBD5" fill-opacity=".22" stroke="none"/>')
    xa, xb = xlo + .5, xhi - .5
    out.append(f'<line x1="{xx(xa):.1f}" y1="{yy(HL["icpt"] + HL["slope"] * xa):.1f}" x2="{xx(xb):.1f}" y2="{yy(HL["icpt"] + HL["slope"] * xb):.1f}" '
               'stroke="#000" stroke-width="1.4"/>')
    for x, y in HB:
        out.append(f'<circle cx="{xx(x):.1f}" cy="{yy(y):.1f}" r="3.3" fill="#4DBBD5" stroke="#000" stroke-width=".7"/>')
    out.append(f'<text x="{w / 2}" y="{h - 12}" font-size="9.5" fill="#000" text-anchor="middle">Dots: 24 people. Line: least squares. Band: the line’s '
               '95% interval.</text>')
    return fig_frame(''.join(out), w, h)


def line_corr():
    """Two measures of the same people: a straight line with its band, and the correlation, said together."""
    t = _t
    s0, s1 = HL['slope'] - t * HL['se_slope'], HL['slope'] + t * HL['se_slope']
    i0, i1 = HL['icpt'] - t * HL['se_icpt'], HL['icpt'] + t * HL['se_icpt']
    sent = (f'<span class="line1 sent">HbA1c rises {sig(HL["slope"])} percentage points (95% interval {sig(s0)} to {sig(s1)}) with each 1 mmol/L of mean glucose, and the two '
            f'go together closely: Pearson’s r = {HL["r"]:.2f} ({R_CI[0]:.2f} to {R_CI[1]:.2f}, {pword(R_P)}), 24 people.</span>')
    rows = [('Slope', f'{sig(HL["slope"])} points per mmol/L', f'{sig(s0)} to {sig(s1)}', 'how much HbA1c changes for each 1 mmol/L'),
            ('Intercept', f'{sig(HL["icpt"])} %', f'{sig(i0)} to {sig(i1)}', 'the line at 0 mmol/L, outside your values'),
            ('R²', f'{HL["r2"]:.2f}', '', 'the share of HbA1c’s spread the line accounts for'),
            ('Pearson’s r', f'{HL["r"]:.2f}', f'{R_CI[0]:.2f} to {R_CI[1]:.2f}', f'how close the dots lie to a line; {fp(R_P)}')]
    tb = table(['', 'Value', '95% interval', 'What it is'], rows, [90, 140, 120, None], 'tight', align=['', 'r', 'r', ''])
    g = xy_grid('Glucose (mmol/L)', [num(x) for x, _ in HB[:9]], [('HbA1c', None, ['HbA1c (%)'], [[num(y)] for _, y in HB[:9]])], 'hba1c',
                rows=[f'Person {i + 1}' for i in range(9)], rnw=74, xw=132, colw=84, extra=False)
    main = ('<div class="gtitle">Fit a line</div>'
            '<div class="prose line1">24 people, one row each: how HbA1c goes with mean glucose. A straight line says how much one changes with the other; '
            'the correlation says how closely they go together.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Line</span><b>A straight line, and Pearson’s correlation</b>{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{cell(hb_figure(), "HbA1c by mean glucose", 430, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">{g}<span class="mu">Rows 10 to 24 below.</span></div></div>'
            + tb)
    checks = (chk('ok', '24 people, one row each: each counts once.')
              + chk('ok', 'The dots follow the line: what is left over shows no bend, and spreads alike along it.')
              + chk('ok', f'No one person moves the line: left out in turn, the slope stays between {sig(min(LEFT), 3)} and {sig(max(LEFT), 3)}.')
              + chk('ok', f'Spearman’s ρ, from the ranks alone, agrees ({RHO:.2f}): it is in Change… for values with a few far from the rest.'))
    notes = wq.notes_col(0, checks, 'the slope, not only r. r says how close the dots lie to a line, not how much HbA1c changes; and one far point can make '
                         'a strong r out of a cloud (Anscombe’s fourth set), which is why each person is left out in turn.')
    ft = foot('ok', 'A line and a correlation, 24 people.', [btn('Change…'), btn('Script and Methods…')])
    fcol = facts_col([('hba1c', True)], fact('Table', 'X and Y', 'you said') + fact('X', 'Mean glucose, mmol/L: a measure', 'found in the table: the first column')
                     + fact('Y', 'HbA1c, %', 'you said') + fact('One row is', 'A person', 'you said')
                     + fact('Curve', 'A straight line', 'suggested: X is a measure, not a dose or a time'))
    return explore('p3-line', 'HbA1c and glucose', 'Explore a Table · X and Y · 24 people · on This Mac', [], fcol, main, notes, ft,
                   [('skill', 'Guide', True, False), ('table', 'hba1c', False, True)], h=b.H + 80)


# ================================================================ 5. A standard curve, with unknowns read off: an IL-6 ELISA

STD = [400, 200, 100, 50, 25, 12.5, 6.25, 3.125]
ELISA_TRUE = (0.048, 3.2, math.log10(210), -1.05)  # bottom, top, log10 EC50, slope (rising: negative in f4)
PATIENTS = [18, 42, 4.0, 130, 9, 260, 1200, 66]  # IL-6 in the serum, pg/mL; diluted 2 times on the plate
DIL = 2


def make_elisa():
    r = random.Random(31)

    def wells(c):
        a = f4(math.log10(c), ELISA_TRUE) if c > 0 else ELISA_TRUE[0]
        return [round(a * (1 + r.gauss(0, .03)), 3) for _ in range(2)]
    return [wells(c) for c in STD], wells(0), [wells(c / DIL) for c in PATIENTS]


SW, BLANK, PW = make_elisa()
EFIT = fit(f4, [math.log10(c) for c in STD for _ in range(2)], [a for w in SW for a in w], [0.05, 3.0, 2.3, -1.0])[0]


def read_off(a):
    bo, to, lic, sl = EFIT
    if not bo < a < to:
        return None
    return 10 ** (lic + math.log10((to - bo) / (a - bo) - 1) / sl)


def cv(w):
    return sd(w) / mean(w) * 100


BACK = [read_off(mean(w)) / c * 100 for w, c in zip(SW, STD)]
LOW_A, HIGH_A = f4(math.log10(STD[-1]), EFIT), f4(math.log10(STD[0]), EFIT)


def elisa_rows():
    rows = []
    for i, (w, c) in enumerate(zip(PW, PATIENTS)):
        a = mean(w)
        v = read_off(a)
        if a < LOW_A or v is None or v < STD[-1]:
            plate, serum = f'below {STD[-1]:g}', f'under {STD[-1] * DIL:g}'
        elif a > HIGH_A or v > STD[0]:
            plate, serum = f'above {STD[0]:g}', f'over {STD[0] * DIL:g}: dilute more'
        else:
            plate, serum = sig(v, 3), sig(v * DIL, 3)
        rows.append((f'Patient {i + 1}', f'{a:.3f}', f'{cv(w):.0f}%', plate, serum))
    return rows


def elisa_figure(w=440, h=360):
    x0, x1, y0, y1 = 62, w - 16, 20, h - 64
    lo, hi = 0.2, 2.9

    def xx(lx):
        return x0 + (lx - lo) / (hi - lo) * (x1 - x0)

    def yy(v):
        return y1 - v / 3.5 * (y1 - y0)
    out = [frame(x0, y0, x1, y1)] + [ytick(x0, yy(k), f'{k:g}') for k in [0, .5, 1, 1.5, 2, 2.5, 3, 3.5]]
    out.append(ylab('Absorbance at 450 nm', x0, y0, y1, 40))
    out.append(xticks_log(xx, y1, lo, hi))
    out.append(f'<text x="{(x0 + x1) / 2}" y="{y1 + 36}" font-size="12" fill="#000" text-anchor="middle">IL-6 (pg/mL)</text>')
    for a in (LOW_A, HIGH_A):
        out.append(f'<line x1="{x0}" x2="{x1}" y1="{yy(a):.1f}" y2="{yy(a):.1f}" stroke="#888" stroke-width=".7" stroke-dasharray="3 3"/>')
    pts = ' '.join(f'{xx(lo + (hi - lo) * i / 120):.1f},{yy(f4(lo + (hi - lo) * i / 120, EFIT)):.1f}' for i in range(121))
    out.append(f'<polyline points="{pts}" fill="none" stroke="#000" stroke-width="1.3"/>')
    for c, wl in zip(STD, SW):
        for j, a in enumerate(wl):
            out.append(f'<circle cx="{xx(math.log10(c)) + (j - .5) * 4:.1f}" cy="{yy(a):.1f}" r="3.1" fill="#3C5488" stroke="#000" stroke-width=".6"/>')
    for wl in PW:
        a = mean(wl)
        v = read_off(a)
        if v is None or not STD[-1] <= v <= STD[0]:
            continue
        x, y = xx(math.log10(v)), yy(a)
        out.append(f'<path d="M{x:.1f},{y - 5:.1f}L{x + 5:.1f},{y + 4:.1f}H{x - 5:.1f}Z" fill="#00A087" stroke="#000" stroke-width=".6"/>')
    out.append(f'<text x="{w / 2}" y="{h - 12}" font-size="9.5" fill="#000" text-anchor="middle">Circles: standards, 2 wells each. Triangles: samples read '
               'off. Dashed: the lowest and highest standard.</text>')
    return fig_frame(''.join(out), w, h)


def standard_curve():
    """Standards with an X, unknowns without one: a four-number curve through the standards, each unknown read off it and multiplied by its dilution."""
    rows = elisa_rows()
    inside = sum(1 for r in rows if r[3][0].isdigit())
    tb = table(['Sample', 'Absorbance, mean of 2', 'Wells differ', 'On the plate (pg/mL)', f'In the serum (× {DIL})'], rows, [100, 150, 100, 150, None],
               'tight', align=['', 'r', 'r', 'r', 'r'])
    xs = [f'{c:g}' for c in STD] + ['0'] + [''] * len(PATIENTS)
    vals = [[f'{a:.3f}' for a in w] for w in SW] + [[f'{a:.3f}' for a in BLANK]] + [[f'{a:.3f}' for a in w] for w in PW]
    names = [f'Standard {i + 1}' for i in range(len(STD))] + ['Blank'] + [f'Patient {i + 1}' for i in range(len(PATIENTS))]
    g = xy_grid('IL-6 (pg/mL)', xs, [('A450', None, ['Well 1', 'Well 2'], vals)], 'il6-elisa', rows=names, rnw=86, xw=96, colw=66, extra=False,
                blank_from=len(STD) + 1)
    hi_p = [i + 1 for i, r in enumerate(rows) if r[3].startswith('above')]
    lo_p = [i + 1 for i, r in enumerate(rows) if r[3].startswith('below')]
    sent = (f'<span class="line1 sent">{inside} of the {len(PATIENTS)} samples are inside the standards and read off the curve. Patient {lo_p[0]} is below the '
            f'lowest standard (under {STD[-1] * DIL:g} pg/mL in the serum); Patient {hi_p[0]} is above the highest: dilute it more and run it again.</span>')
    main = ('<div class="gtitle">Read off a standard curve</div>'
            '<div class="prose line1">A four-number curve through the 8 standards, then each sample’s absorbance read off it and multiplied by its '
            'dilution. Rows with no IL-6 are the samples; each sample’s two wells are averaged first.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Curve</span><b>Standard curve, four numbers</b><span class="mu">the ELISA kit’s own '
            f'shape</span>{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{cell(elisa_figure(), "Standard curve", 440, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">{g}</div></div>'
            + tb)
    checks = (chk('warn', f'Patient {hi_p[0]} is above the highest standard ({mean(PW[hi_p[0] - 1]):.3f} against {HIGH_A:.3f} at {STD[0]:g} pg/mL): its '
                  'value is not read off. Dilute it 10 times and run it again.')
              + chk('warn', f'Patient {lo_p[0]} is below the lowest standard: under {STD[-1]:g} pg/mL on the plate, {STD[-1] * DIL:g} in the serum. It is '
                    'said as that, never as 0.')
              + chk('ok', f'Each standard read back from the curve is {min(BACK):.0f} to {max(BACK):.0f}% of what it is: inside 80 to 120% '
                    '(75 to 125% at the lowest), as assays are usually held to.')
              + chk('ok', f'Each sample’s two wells agree: they differ by at most {max(cv(w) for w in PW):.0f}% (a warning from 15%).')
              + chk('ok', f'The blank ({mean(BLANK):.3f}) is below every standard, so the plate’s background is low; it is not drawn on the '
                    'tenfold axis, which has no 0.'))
    notes = wq.notes_col(2, checks, 'the samples near the dashed lines. Near the ends the curve flattens, so a small change in absorbance is a large change '
                         'in IL-6: values there are the least sure.')
    ft = foot('warn', f'{len(PATIENTS)} samples, {inside} read off. 2 warnings: samples outside the standards.', [btn('Change…'), btn('Script and Methods…')])
    fcol = facts_col([('il6-elisa', True)], fact('Table', 'X and Y', 'you said') + fact('X', 'IL-6, pg/mL: standards', 'found in the table: halving steps')
                     + fact('Y', 'Absorbance at 450 nm', 'you said') + fact('Each repeat is', 'A well of one plate', 'you said')
                     + fact('Unknowns', f'{len(PATIENTS)} rows with no IL-6: read off', 'found in the table: no X')
                     + fact('Diluted', f'{DIL} times', 'you said') + fact('Curve', 'Standard curve, four numbers', 'suggested'))
    return explore('p3-standard-curve', 'IL-6 ELISA', f'Explore a Table · X and Y · 8 standards, {len(PATIENTS)} samples · on This Mac', [], fcol, main,
                   notes, ft, [('skill', 'Guide', True, False), ('table', 'il6-elisa', False, True)], h=b.H + 200)


# ================================================================ 6. The other curves: MYC mRNA after actinomycin D, a decay to a plateau

TIMES = [0, 15, 30, 45, 60, 90, 120]


def decay(t, p):
    plateau, k = p
    return plateau + (100.0 - plateau) * math.exp(-k * t)


def make_myc():
    r = random.Random(41)
    out = []
    for hl in (21.0, 24.5, 22.5):
        p = (6.0, math.log(2) / hl)
        out.append([100.0] + [round(decay(t, p) * (1 + r.gauss(0, .05)), 1) for t in TIMES[1:]])
    return out


MYC = make_myc()
MFIT = [fit(decay, TIMES, ys, [5, .03])[0] for ys in MYC]
HALF = together([math.log10(math.log(2) / p[1]) for p in MFIT], log=True)
FLOOR = together([p[0] for p in MFIT])
LEFT_AT_END = 2 ** (-TIMES[-1] / HALF[0])


def myc_figure(w=440, h=350):
    x0, x1, y0, y1 = 62, w - 16, 20, h - 64

    def xx(t):
        return x0 + t / 125 * (x1 - x0)

    def yy(v):
        return y1 - v / 120 * (y1 - y0)
    out = [frame(x0, y0, x1, y1)] + [ytick(x0, yy(k), f'{k}') for k in range(0, 121, 20)]
    out.append(ylab('MYC mRNA (% of time 0)', x0, y0, y1, 40))
    for t in range(0, 121, 30):
        out.append(f'<line x1="{xx(t):.1f}" x2="{xx(t):.1f}" y1="{y1}" y2="{y1 + 4}" stroke="#000" stroke-width=".8"/>' + xlab(xx(t), y1, f'{t}'))
    out.append(f'<text x="{(x0 + x1) / 2}" y="{y1 + 36}" font-size="12" fill="#000" text-anchor="middle">Minutes after actinomycin D</text>')
    p = [FLOOR[0], math.log(2) / HALF[0]]
    pts = ' '.join(f'{xx(125 * i / 120):.1f},{yy(decay(125 * i / 120, p)):.1f}' for i in range(121))
    out.append(f'<polyline points="{pts}" fill="none" stroke="#000" stroke-width="1.3"/>')
    mid = (100 + p[0]) / 2
    out.append(f'<path d="M{x0},{yy(mid):.1f}H{xx(HALF[0]):.1f}V{y1}" fill="none" stroke="#888" stroke-width=".8" stroke-dasharray="4 3"/>')
    out.append(f'<text x="{xx(HALF[0]) + 5:.1f}" y="{y1 - 8}" font-size="10" fill="#000">half-life {sig(HALF[0])} min</text>')
    for e, ys in enumerate(MYC):
        for t, v in zip(TIMES, ys):
            out.append(f'<circle cx="{xx(t) + (e - 1) * 3.5:.1f}" cy="{yy(v):.1f}" r="3.1" fill="#00A087" stroke="#000" stroke-width=".6"/>')
    out.append(f'<text x="{w / 2}" y="{h - 12}" font-size="9.5" fill="#000" text-anchor="middle">Dots: 3 experiments at each time. Line: the curve from '
               'their three. Dashed: the half-life.</text>')
    return fig_frame(''.join(out), w, h)


def decay_curve():
    """Another curve: X is a time, so Sandhill suggests a decay to a plateau, and says the half-life."""
    h, h0, h1 = HALF
    pl, pl0, pl1 = FLOOR
    sent = (f'<span class="line1 sent">MYC mRNA halves every {sig(h)} minutes (95% interval {sig(h0)} to {sig(h1)}, 3 experiments) once actinomycin D stops '
            f'new transcription, falling to a floor of {sig(pl)}%.</span>')
    each = ', '.join(sig(math.log(2) / p[1], 3) for p in MFIT)
    rows = [('Half-life', f'{sig(h)} min', f'{sig(h0)} to {sig(h1)}', f'the time to fall halfway to the floor; {each} min in the three'),
            ('Floor', f'{sig(pl)}%', f'{sig(pl0)} to {sig(pl1)}', 'what is left once the fall is over'),
            ('Start', '100%', '', 'time 0, each experiment’s own 100')]
    tb = table(['', 'Value', '95% interval', 'What it is'], rows, [90, 100, 120, None], 'tight', align=['', 'r', 'r', ''])
    g = xy_grid('Minutes', [f'{t}' for t in TIMES], [('MYC', None, EXPS, [[num(MYC[e][i]) for e in range(3)] for i in range(len(TIMES))])], 'myc-actd',
                xw=90, colw=68, extra=False)
    main = ('<div class="gtitle">Fit a curve</div>'
            '<div class="prose line1">A decay to a plateau for each experiment, then the three put together. One column is one experiment, so n is 3.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Curve</span><b>Decay to a plateau</b><span class="mu">start, floor, half-life</span>'
            f'{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{cell(myc_figure(), "MYC mRNA by time", 440, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">{g}</div></div>'
            + tb)
    checks = (chk('ok', 'X is a time in minutes, so the curve suggested is a decay, not dose and response.')
              + chk('ok', f'The fall nears its floor inside your times: by {TIMES[-1]} minutes under {math.ceil(LEFT_AT_END * 100)}% of it is left, so '
                    'the floor is measured, not guessed.')
              + chk('ok', '3 experiments, each fitted on its own: the half-life comes from the three (on the log scale), so n is 3.')
              + chk('ok', 'Each value is a per cent of its own time 0, so the start is 100 in every experiment and is not fitted.'))
    notes = wq.notes_col(0, checks, 'the first 15 minutes. Actinomycin D takes a few minutes to stop transcription, so an early point above the curve is '
                         'expected; a later one is not.')
    ft = foot('ok', '3 curves, one for each experiment, and their half-life together.', [btn('Change…'), btn('Script and Methods…')])
    fcol = facts_col([('myc-actd', True)], fact('Table', 'X and Y', 'you said') + fact('X', 'Minutes after actinomycin D: a time', 'found in the table: the first column')
                     + fact('Y', 'MYC mRNA, % of time 0', 'you said') + fact('Each repeat is', 'One experiment', 'you said')
                     + fact('Curve', 'Decay to a plateau', 'suggested: X is a time'))
    return explore('p3-decay', 'MYC mRNA half-life', 'Explore a Table · X and Y · 7 times, 3 experiments · on This Mac', [], fcol, main, notes, ft,
                   [('skill', 'Guide', True, False), ('table', 'myc-actd', False, True)], h=b.H + 40)


# ================================================================ the page

def drawings():
    return [
        ('p3-xy-table', 'X and Y: the table', xy_table(),
         'The third layout, now offered: X in the first column, then each series (here a cell line) with its repeats side by side. What we know names X, Y '
         'and the series; what each repeat is waits, as always.'),
        ('p3-two-curves', 'Two curves compared, one bottom not reached', two_curves(),
         'A curve for each cell line in each experiment, each IC50 put together on the log scale, the two compared inside each experiment. DU145 is still '
         'falling at the highest dose: its bottom and IC50 are a guess, and the warning says what to do.'),
        ('p3-curve-choose', 'Fit a curve’s Change…', curve_choose(),
         'The suggested curve with why, the other curves that fit and those that do not, how experiments are put together, ends fixed or fitted, and what '
         'is compared. Nothing changes until Use This Curve.'),
        ('p3-line', 'A line and a correlation', line_corr(),
         'Two measures of the same 24 people: the line’s slope with its interval and band, and Pearson’s r with its, said together; each person left out '
         'in turn shows no one moves the line.'),
        ('p3-standard-curve', 'A standard curve, with unknowns read off', standard_curve(),
         'An ELISA: standards with an X, samples without one. A four-number curve through the standards, each standard read back, each sample read off and '
         'multiplied by its dilution; samples outside the standards are said, not guessed.'),
        ('p3-decay', 'Another curve: a decay to a plateau', decay_curve(),
         'X is a time, so Sandhill suggests a decay to a plateau and says the half-life, fitted to each experiment and put together.'),
    ]


CSS = p2.CSS + r'''
  .gridbox table.gr td.xv { text-align: left; }
'''


def write_drawings():
    figs = ''.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in wq.SYMS.items())
    head = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Statistics and graphs, phase 3: X and Y</title>
<style>{CSS}
</style>
</head>
<body>
<!-- Phase 3's changed screens, for docs/design/stats-graphs-plan.md. Not a
     Live page. Each mockup at its real size, Interface size 14, Glass off:
     dark on .sh, light under [data-gx-theme=light]. #<id>-light or
     #<id>-dark shows one alone. Every study is made up, on human cells or
     people; phase3.py makes this file. -->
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
    out = os.path.join(HERE, 'phase3-drawings.html')
    open(out, 'w', encoding='utf-8').write(head)
    print('wrote', out, len(head))


def write_pngs(only=None):
    mine = os.path.join(HERE, 'phase3-drawings.html')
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
