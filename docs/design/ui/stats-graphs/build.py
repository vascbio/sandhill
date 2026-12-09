"""Drawings for docs/design/stats-graphs-plan.md (statistics and graphs for bench data).

Writes, beside this file:

- drawings.html: every mockup at its real size, dark by default, light under
  [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see one
  drawing alone (how the PNGs are made);
- with --png, <id>-light.png and <id>-dark.png for each drawing (one and a
  quarter pixels to the point), made by a headless Chromium named in the CHROME
  environment variable (started with a fresh profile folder under PROFILES, a
  mock keychain and the basic password store).

Run it from anywhere with a plain interpreter: /usr/bin/python3 -I build.py

The window, the Guide's step, its notes column, the buttons, tables and the
white figures are the ones docs/design/ui/western-qpcr/build.py draws
(app/src/look.rs at Interface size 14, Glass off, with the look changes of
2026-12-08); this file loads that one for them. Explore a Table's two columns
(the facts at 320 points on the rail's colour, What we know's rows) follow
app/src/quick/view/mod.rs and card.rs. What is new here and proposed: the
grid that can be typed into, the layouts a new table starts from, the box
that asks what one row is, the test's choices, and the graph's options.

Every word inside a mockup is one Sandhill would show. The data is made up,
on a human study: LNCaP cells (a human prostate cancer line) given Vehicle,
the androgen R1881, or R1881 with enzalutamide ("Enza"); PSA in the medium
by ELISA in five independent experiments, and viability over nine doses of
enzalutamide in three. Every number in the tables, the sentences and the
figures is worked out here from those made-up values, so they agree with
each other: the blocked ANOVA and its F, Dunnett's p-values and intervals
(by numerical integration, checked against the published table: 2.67 for two
comparisons and 8 degrees of freedom), and the four-number curve with its
intervals (least squares).
"""

import importlib.util
import math
import os
import random
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location('western_qpcr_build', os.path.join(HERE, '..', 'western-qpcr', 'build.py'))
wq = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(wq)

ic, btn, cbx, field, table, chk, foot, figure, cell, dot = wq.ic, wq.btn, wq.cbx, wq.field, wq.table, wq.chk, wq.foot, wq.figure, wq.cell, wq.dot
fig_frame, frame, ylab, ytick, xlab, fp, mean, sd = wq.fig_frame, wq.frame, wq.ylab, wq.ytick, wq.xlab, wq.fp, wq.mean, wq.sd
W, H = wq.W, wq.H

for n in ['edit.paste', 'data.import', 'more.vertical', 'doc.save', 'edit.undo']:
    wq.SYMS.setdefault(n, wq.system_icon(n))

CSS = wq.CSS + r'''
  /* ---- Explore a Table's Guide (app/src/quick/view/mod.rs): the facts at 320 points, then what is made ---- */
  .xfacts { width: 320px; flex: none; background: var(--chrome); border-right: 1px solid var(--gedge); padding: 8px 12px; display: flex; flex-direction: column;
    gap: 8px; overflow: hidden; }
  .xh { color: var(--gmu); font-weight: 600; padding-top: 8px; }
  .xacts { display: flex; flex-wrap: wrap; gap: 8px; }
  .fact { display: flex; align-items: center; gap: 4px; min-height: 27px; padding: 2px 4px; border-radius: 6px; }
  .fact.open { background: var(--ink6); }
  .fact .lb { width: 92px; flex: none; color: var(--gmu); }
  .fact .vl { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .fact .vl small { font-size: 11px; line-height: 14px; color: var(--mu); opacity: .8; }
  .fact .vl .need { color: var(--warn); }
  .fact > svg { color: var(--mu); }
  .facts2 { display: flex; flex-direction: column; gap: 2px; }
  .xpills { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; }

  /* ---- The grid that can be typed into (new) ---- */
  .gridbox { border: .5px solid var(--hair); border-radius: 6px; overflow: hidden; background: var(--mid); }
  .gridbar { height: 27px; display: flex; align-items: center; gap: 6px; padding: 0 4px 0 8px; border-bottom: 1px solid var(--line); background: var(--ink3); white-space: nowrap; }
  .gridbar .nm { font-weight: 600; }
  .gridbar .mu { color: var(--gmu); }
  table.gr { border-collapse: collapse; table-layout: fixed; font-size: 12px; font-variant-numeric: tabular-nums; }
  table.gr th, table.gr td { height: 23px; padding: 0 8px; border-right: 1px solid var(--line); border-top: 1px solid var(--line); white-space: nowrap; overflow: hidden;
    text-overflow: ellipsis; font-weight: 400; }
  table.gr tr:first-child th { border-top: 0; background: var(--ink6); font-weight: 600; text-align: right; }
  table.gr tr:first-child th.l { text-align: left; }
  table.gr th:last-child, table.gr td:last-child { border-right: 0; }
  table.gr td { text-align: right; }
  table.gr td.rn { text-align: left; color: var(--text); background: var(--ink3); }
  table.gr td.no, table.gr th.no { text-align: center; color: var(--mu); background: var(--ink3); padding: 0; }
  table.gr td.sel { box-shadow: inset 0 0 0 1.5px var(--acc); background: var(--tint); }
  table.gr td.new, table.gr th.new { color: var(--mu); }
  table.gr th .dot { width: 8px; height: 8px; border-radius: 50%; display: inline-block; margin-right: 6px; }
  table.gr td.out { color: var(--mu); text-decoration: line-through; }

  /* ---- A box that asks (as Your plates' Swap box), radios, the suggested test ---- */
  .qbox { border: .5px solid var(--hair); border-radius: 12px; padding: 8px; background: var(--chrome); display: flex; flex-direction: column; gap: 6px; }
  .qbox .h { font-weight: 600; display: flex; align-items: center; gap: 6px; }
  .opt { display: flex; align-items: flex-start; gap: 6px; padding: 4px; border-radius: 6px; }
  .opt.on { background: var(--ink6); }
  .opt .t { display: flex; flex-direction: column; min-width: 0; }
  .opt .t span { color: var(--gmu); }
  .opt.off { opacity: .5; }
  .rad { width: 14px; height: 14px; border-radius: 50%; border: 1px solid var(--ink40); flex: none; margin-top: 1px; display: inline-flex; align-items: center; justify-content: center; }
  .rad.on { border-color: var(--acc); }
  .rad.on::after { content: ''; width: 8px; height: 8px; border-radius: 50%; background: var(--acc); }
  .sug { border: 1px solid var(--acc); border-radius: 12px; padding: 8px; display: flex; flex-direction: column; gap: 4px; }
  .sug .h { font-weight: 600; font-size: 14px; line-height: 19px; display: flex; align-items: center; gap: 6px; }
  .sug ul, .why ul { margin: 0; padding-left: 16px; color: var(--gmu); }
  .lbl { width: 96px; flex: none; color: var(--gmu); }
  .sub { font-weight: 600; padding-top: 4px; }

  /* ---- The layouts a new table starts from ---- */
  .lays { display: flex; gap: 8px; }
  .lay { flex: 1 1 0; min-width: 0; border: .5px solid var(--hair); border-radius: 12px; padding: 8px; display: flex; flex-direction: column; gap: 4px; }
  .lay.on { border: 1px solid var(--acc); background: var(--ink3); }
  .lay b { white-space: nowrap; }
  .lay span { color: var(--gmu); }
  .lay svg { display: block; margin-bottom: 2px; }
  .lay svg .c { fill: none; stroke: var(--ink40); stroke-width: .6; }
  .lay svg .h { fill: var(--ink8); stroke: var(--ink40); stroke-width: .6; }
  .lay svg .a { fill: var(--acc16); stroke: var(--ink40); stroke-width: .6; }

  /* ---- A figure's options (figure-options, as built: the figure, then a 280-point column) ---- */
  .opanel { display: flex; gap: 16px; align-items: flex-start; }
  .opanel .pic { flex: none; width: 560px; }
  .ocol { width: 280px; flex: none; display: flex; flex-direction: column; gap: 4px; }
  .ocol2 { display: flex; gap: 24px; }
  .ocol .og { font-weight: 600; padding-top: 6px; }
  .ocol .og small { font-weight: 400; color: var(--gmu); font-size: 12px; margin-left: 6px; }
  .orow { display: flex; align-items: center; gap: 6px; min-height: 23px; }
  .orow .lb { width: 84px; flex: none; color: var(--gmu); }
  .sw { width: 14px; height: 14px; border-radius: 4px; display: inline-block; flex: none; box-shadow: inset 0 0 0 .5px rgba(0,0,0,.3); }
  .fr.tall { aspect-ratio: 4 / 3; }
  .sent { max-width: 760px; }

  /* ---- The same thing as a file of its own (choice B of where it lives) ---- */
  .dpage { flex: 1; min-height: 0; display: flex; flex-direction: column; font-size: 12px; line-height: 16px; }
  .readline { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; color: var(--gmu); }
'''

# ---------------------------------------------------------------- numbers


def f_p(f, d1, d2):
    """The upper tail of F."""
    return wq.betai(d2 / 2, d1 / 2, d2 / (d2 + d1 * f))


def Phi(x):
    return .5 * math.erfc(-x / math.sqrt(2))


def dunnett_p(t, k, df, nz=241, ns=241):
    """Two-sided Dunnett p for k comparisons with one control, equal group sizes (so each pair of comparisons has correlation 1/2):
    1 − E_s ∫ φ(z) [Φ(z + √2·t·s) − Φ(z − √2·t·s)]^k dz, s² a χ²(df)/df, by Simpson's rule."""
    t = abs(t)
    lg = math.log(2) + (df / 2) * math.log(df / 2) - math.lgamma(df / 2)
    smax = 1 + 8 / math.sqrt(df)
    tot = 0.0
    for i in range(1, ns):
        s = smax * i / (ns - 1)
        ws = (1 if i == ns - 1 else (4 if i % 2 else 2)) * smax / (ns - 1) / 3
        fs = math.exp(lg + (df - 1) * math.log(s) - df * s * s / 2)
        d = math.sqrt(2) * t * s
        inner = 0.0
        for j in range(nz):
            z = -8 + 16 * j / (nz - 1)
            wz = (1 if j in (0, nz - 1) else (4 if j % 2 else 2)) * 16 / (nz - 1) / 3
            inner += wz * math.exp(-z * z / 2) / math.sqrt(2 * math.pi) * (Phi(z + d) - Phi(z - d)) ** k
        tot += ws * fs * inner
    return max(0.0, 1 - tot)


def dunnett_q(k, df):
    lo, hi = 0.0, 30.0
    for _ in range(40):
        mid = (lo + hi) / 2
        if dunnett_p(mid, k, df, 121, 121) > .05:
            lo = mid
        else:
            hi = mid
    return (lo + hi) / 2


GROUPS = ['Vehicle', 'R1881', 'R1881 + Enza']
NPG = {'Vehicle': '#E64B35', 'R1881': '#4DBBD5', 'R1881 + Enza': '#00A087'}
EXPS = [f'Exp {i}' for i in range(1, 6)]


def make_psa():
    """PSA in the medium, ng/mL: five experiments, each with its own level (the day), every group in each."""
    r = random.Random(1)
    base = {'Vehicle': 3.1, 'R1881': 27.0, 'R1881 + Enza': 9.4}
    rows = []
    for _ in range(5):
        day = math.exp(r.gauss(0, .28))
        rows.append([round(base[g] * day * math.exp(r.gauss(0, .11)), 1) for g in GROUPS])
    return rows


PSA = make_psa()


def blocked(rows, f=lambda x: x):
    """ANOVA with the experiment as a block, then each group with the first (Dunnett's)."""
    b, k = len(rows), len(rows[0])
    y = [[f(v) for v in row] for row in rows]
    gm = mean([v for row in y for v in row])
    cm = [mean([row[j] for row in y]) for j in range(k)]
    rm = [mean(row) for row in y]
    sse = sum((y[i][j] - rm[i] - cm[j] + gm) ** 2 for i in range(b) for j in range(k))
    df = (b - 1) * (k - 1)
    mse = sse / df
    F = b * sum((c - gm) ** 2 for c in cm) / (k - 1) / mse
    se = math.sqrt(2 * mse / b)
    q = dunnett_q(k - 1, df)
    cmp_ = [(cm[j] - cm[0], cm[j] - cm[0] - q * se, cm[j] - cm[0] + q * se, dunnett_p((cm[j] - cm[0]) / se, k - 1, df)) for j in range(1, k)]
    return {'F': F, 'pF': f_p(F, k - 1, df), 'df': df, 'k': k, 'cmp': cmp_, 'cols': [[row[j] for row in y] for j in range(k)]}


RAW = blocked(PSA)
LOG = blocked(PSA, math.log2)


def f4(lx, p):
    bottom, top, lic, slope = p
    return bottom + (top - bottom) / (1 + 10 ** ((lx - lic) * slope))


def solve(A, b):
    n = len(b)
    M = [row[:] + [b[i]] for i, row in enumerate(A)]
    for c in range(n):
        piv = max(range(c, n), key=lambda r: abs(M[r][c]))
        M[c], M[piv] = M[piv], M[c]
        for r in range(n):
            if r != c:
                f = M[r][c] / M[c][c]
                M[r] = [a - f * bb for a, bb in zip(M[r], M[c])]
    return [M[i][n] / M[i][i] for i in range(n)]


def fit4(xs, ys):
    """Least squares for bottom, top, log10 IC50 and slope (Levenberg–Marquardt), with each one's standard error."""
    p = [min(ys), max(ys), 0.0, 1.0]

    def sse(p):
        return sum((y - f4(x, p)) ** 2 for x, y in zip(xs, ys))

    def jac(p):
        J = []
        for x in xs:
            row = []
            for k in range(4):
                h = 1e-6 * max(1, abs(p[k]))
                a, b = p[:], p[:]
                a[k] += h
                b[k] -= h
                row.append((f4(x, a) - f4(x, b)) / (2 * h))
            J.append(row)
        return J

    def jtj(J):
        return [[sum(J[i][a] * J[i][b] for i in range(len(xs))) for b in range(4)] for a in range(4)]
    cur, lam = sse(p), 1e-3
    for _ in range(300):
        J = jac(p)
        r = [y - f4(x, p) for x, y in zip(xs, ys)]
        N = jtj(J)
        g = [sum(J[i][a] * r[i] for i in range(len(xs))) for a in range(4)]
        A = [[N[a][b] + (lam * N[a][a] if a == b else 0) for b in range(4)] for a in range(4)]
        q = [pp + dd for pp, dd in zip(p, solve(A, g))]
        new = sse(q)
        if new < cur:
            done = cur - new < 1e-12
            p, cur, lam = q, new, lam / 3
            if done:
                break
        else:
            lam *= 5
    N = jtj(jac(p))
    df = len(xs) - 4
    se = [math.sqrt(cur / df * solve(N, [1.0 if i == a else 0.0 for i in range(4)])[a]) for a in range(4)]
    tot = sum((y - mean(ys)) ** 2 for y in ys)
    return p, se, df, 1 - cur / tot


CONC = [0.01, 0.03, 0.1, 0.3, 1, 3, 10, 30, 100]


def make_dose():
    r = random.Random(11)
    true = [24, 100, math.log10(2.1), 1.1]
    return [[round(f4(math.log10(c), true) + r.gauss(0, 4.0), 1) for _ in range(3)] for c in CONC]


DOSE = make_dose()
# One curve for each experiment, then the three put together: the unit is the experiment, so n is 3.
FITS = [fit4([math.log10(c) for c in CONC], [row[j] for row in DOSE])[0] for j in range(3)]
T2 = wq.t_q(2)


def across(k):
    """A fitted number across the three experiments: its mean and 95% interval."""
    v = [f[k] for f in FITS]
    half = T2 * sd(v) / math.sqrt(3)
    return mean(v), mean(v) - half, mean(v) + half


PAR = [across(k) for k in range(4)]  # bottom, top, log10 IC50, slope


def num(x, nd=1):
    return f'{x:.{nd}f}'.replace('-', '−')


def pword(p):
    return f'p {"= " + fp(p) if p >= .0001 else fp(p)}'


# ---------------------------------------------------------------- the figures (as R would draw them)

FW, FH = 480, 360


def fig_groups(scale='linear', bars=False, w=FW, h=FH, note=True, marks='p'):
    """PSA by group: every experiment a dot, joined across the groups; the mean a line, its 95% interval a bar; a bracket from Vehicle to each."""
    res = LOG if scale == 'log' else RAW
    cols = res['cols']
    x0, x1, y0, y1 = 70, w - 16, 62, h - (62 if note else 40)
    if scale == 'log':
        lo, hi = 1.0, 6.0
        ticks = [(k, f'{2 ** k:g}') for k in range(1, 7)]
    else:
        lo, hi = 0.0, 45.0
        ticks = [(k, f'{k:g}') for k in range(0, 46, 10)]

    def yy(v):
        return y1 - (v - lo) / (hi - lo) * (y1 - y0)
    out = [frame(x0, y0, x1, y1)] + [ytick(x0, yy(k), lab) for k, lab in ticks]
    out.append(ylab('PSA in the medium (ng/mL)', x0, y0, y1, 46))
    bw = (x1 - x0) / 3
    cx = [x0 + (i + .5) * bw for i in range(3)]
    q = wq.t_q(4)
    if not bars:
        for e in range(5):
            pts = ' '.join(f'{cx[i] + (e - 2) * 6:.1f},{yy(cols[i][e]):.1f}' for i in range(3))
            out.append(f'<polyline points="{pts}" fill="none" stroke="#9a9a9a" stroke-width=".7"/>')
    for i, g in enumerate(GROUPS):
        m, s = mean(cols[i]), sd(cols[i])
        half = q * s / math.sqrt(5)
        if bars:
            out.append(f'<rect x="{cx[i] - 26:.1f}" y="{yy(m):.1f}" width="52" height="{y1 - yy(m):.1f}" fill="{NPG[g]}" fill-opacity=".45" stroke="#000" stroke-width=".8"/>')
        out.append(f'<line x1="{cx[i]:.1f}" x2="{cx[i]:.1f}" y1="{yy(m - half):.1f}" y2="{yy(m + half):.1f}" stroke="#000" stroke-width="1"/>')
        out.append(f'<line x1="{cx[i] - 16:.1f}" x2="{cx[i] + 16:.1f}" y1="{yy(m):.1f}" y2="{yy(m):.1f}" stroke="#000" stroke-width="1.6"/>')
        for e, v in enumerate(cols[i]):
            out.append(f'<circle cx="{cx[i] + (e - 2) * 6:.1f}" cy="{yy(v):.1f}" r="3.6" fill="{NPG[g]}" stroke="#000" stroke-width=".7"/>')
        out.append(xlab(cx[i], y1, g))
    if marks != 'none':
        for j, (by, i) in enumerate([(y0 - 12, 1), (y0 - 34, 2)]):
            p = res['cmp'][i - 1][3]
            lab = pword(p) if marks == 'p' else ('ns' if p >= .05 else '*' if p >= .01 else '**' if p >= .001 else '***' if p >= .0001 else '****')
            out.append(f'<path d="M{cx[0]:.1f},{by + 5}V{by}H{cx[i]:.1f}V{by + 5}" fill="none" stroke="#000" stroke-width=".8"/>'
                       f'<text x="{(cx[0] + cx[i]) / 2:.1f}" y="{by - 3}" font-size="10.5" fill="#000" text-anchor="middle">{lab}</text>')
    if note:
        joined = '' if bars else ', joined'
        out.append(f'<text x="{(x0 + x1) / 2}" y="{h - 14}" font-size="10" fill="#000" text-anchor="middle">Dots: 5 experiments{joined}. Line: the mean'
                   f'{" on this scale" if scale == "log" else ""}. Bar: its 95% interval.</text>')
    return fig_frame(''.join(out), w, h)


def fig_dose(w=FW, h=FH):
    p = [m for m, _, _ in PAR]
    x0, x1, y0, y1 = 70, w - 20, 26, h - 70
    lo, hi = -2.3, 2.3

    def xx(lx):
        return x0 + (lx - lo) / (hi - lo) * (x1 - x0)

    def yy(v):
        return y1 - v / 120 * (y1 - y0)
    out = [frame(x0, y0, x1, y1)] + [ytick(x0, yy(k), f'{k}') for k in range(0, 121, 20)]
    out.append(ylab('Viability (% of vehicle)', x0, y0, y1, 44))
    for k in range(-2, 3):
        out.append(f'<line x1="{xx(k):.1f}" x2="{xx(k):.1f}" y1="{y1}" y2="{y1 + 4}" stroke="#000" stroke-width=".8"/>')
        out.append(xlab(xx(k), y1, f'{10 ** k:g}'))
    out.append(f'<text x="{(x0 + x1) / 2}" y="{y1 + 36}" font-size="12" fill="#000" text-anchor="middle">Enzalutamide (µM)</text>')
    ic50, mid = p[2], (p[0] + p[1]) / 2
    out.append(f'<path d="M{x0},{yy(mid):.1f}H{xx(ic50):.1f}V{y1}" fill="none" stroke="#888" stroke-width=".8" stroke-dasharray="4 3"/>')
    pts = ' '.join(f'{xx(lo + (hi - lo) * i / 120):.1f},{yy(f4(lo + (hi - lo) * i / 120, p)):.1f}' for i in range(121))
    out.append(f'<polyline points="{pts}" fill="none" stroke="#000" stroke-width="1.3"/>')
    for c, row in zip(CONC, DOSE):
        for j, v in enumerate(row):
            out.append(f'<circle cx="{xx(math.log10(c)) + (j - 1) * 4:.1f}" cy="{yy(v):.1f}" r="3.2" fill="#4DBBD5" stroke="#000" stroke-width=".7"/>')
    out.append(f'<text x="{xx(ic50) + 6:.1f}" y="{y1 - 8}" font-size="10.5" fill="#000">IC50 {10 ** ic50:.1f} µM</text>')
    out.append(f'<text x="{(x0 + x1) / 2}" y="{h - 12}" font-size="10" fill="#000" text-anchor="middle">Dots: 3 experiments at each dose. Line: the mean of their three curves.</text>')
    return fig_frame(''.join(out), w, h)


# ---------------------------------------------------------------- parts


def grid(head, rows, widths, name, sel=None, extra_col=True, extra_row=True, bar=True, row_head='', left_out=()):
    """The grid that can be typed into. head: [(text, colour or None)]; rows: [[row name, values…]]."""
    cg = '<col style="width:30px">' + ''.join(f'<col style="width:{c}px">' for c in widths) + ('<col style="width:44px">' if extra_col else '')
    th = '<th class="no"></th>' + f'<th class="l">{row_head}</th>'
    for t, col in head:
        th += '<th>' + (f'<i class="dot" style="background:{col}"></i>' if col else '') + f'{t}</th>'
    if extra_col:
        th += f'<th class="new">{ic("add", "s12")}</th>'
    body = ''
    for i, r in enumerate(rows):
        tds = f'<td class="no">{i + 1}</td><td class="rn">{r[0]}</td>'
        for j, v in enumerate(r[1:]):
            k = ' class="sel"' if sel == (i, j) else (' class="out"' if (i, j) in left_out else '')
            tds += f'<td{k}>{v}</td>'
        body += f'<tr>{tds}{"<td></td>" if extra_col else ""}</tr>'
    if extra_row:
        body += f'<tr><td class="no">{len(rows) + 1}</td><td class="rn"></td>' + '<td></td>' * (len(head) + (1 if extra_col else 0)) + '</tr>'
    total = 30 + sum(widths) + (44 if extra_col else 0)
    b = (f'<div class="gridbar"><span class="nm">{name}</span><span class="mu">typed in Sandhill</span><span class="grow"></span>'
         f'{btn("Paste")}{btn("Import…")}</div>') if bar else ''
    return f'<div class="gridbox" style="width:{total + 1}px">{b}<table class="gr" style="width:{total}px"><colgroup>{cg}</colgroup><tr>{th}</tr>{body}</table></div>'


def psa_grid(sel=None, name='psa-elisa', bar=True):
    return grid([(g, NPG[g]) for g in GROUPS], [[EXPS[i]] + [num(v) for v in row] for i, row in enumerate(PSA)], [64, 78, 78, 118], name, sel=sel, bar=bar)


def fact(label, value, frm, open_=False, need=False):
    v = f'<span class="need">Still needed</span>' if need else f'<span>{value}</span><small>{frm}</small>'
    return f'<div class="fact{" open" if open_ else ""}"><span class="lb">{label}</span><span class="vl">{v}</span>{ic("chevron.down" if open_ else "chevron.right", "s12")}</div>'


def facts_col(tables, facts, kept=False):
    acts = btn('New Table…') + btn('Add Table…') + (btn('Show in Finder') if kept else btn('Save Session…')) + btn('Export…')
    pills = ''.join(f'<span class="pill{" on" if on else ""}">{t}</span>' for t, on in tables)
    return (f'<div class="xacts">{acts}</div><div class="xh">Tables</div><div class="xpills">{pills}</div>'
            f'<div class="xh">What we know</div><div class="facts2">{facts}</div>')


def explore(wid, project, facts_line, chips, fcol, main, notes, ft, tabs, h=H):
    ch = ''.join(f'<span class="gchip">{ic("table", "s12 mu")}<span>{c}</span></span>' for c in chips)
    step = f'<div class="step"><div class="main">{main}</div><div class="notes">{notes}</div></div>' if notes is not None else main
    body = f'''<div class="guide">
  <div class="ghead"><span class="facts">{facts_line}</span><span class="grow"></span>{ch}</div>
  <div class="gbody"><div class="xfacts">{fcol}</div><div class="gmain"><div class="gscroll"><div class="gin">{step}</div></div>
    <div class="gfoot">{ft}</div></div></div>
  </div>'''
    return wq.window(wid, project, body, tabs, h)


TABS = [('skill', 'Guide', True, False), ('table', 'psa-elisa', False, True)]
PROJECT = 'PSA ELISA'
HEAD = 'Explore a Table · measurements by group · 3 groups, 5 experiments · on This Mac'

PSA_FACTS_DONE = (fact('Table', 'Measurements by group', 'you said') + fact('Groups', 'Vehicle, R1881, R1881 + Enza', 'found in the table: the columns')
                  + fact('One row is', 'One experiment, in every group', 'you said') + fact('Compare with', 'Vehicle', 'found in the table: the first column')
                  + fact('Values', 'PSA in the medium, ng/mL', 'you said'))


def pills(items, on):
    return '<span class="pills">' + ''.join(f'<span class="pill{" on" if i == on else ""}">{t}</span>' for i, t in enumerate(items)) + '</span>'


def opt(on, title, text, off=False, tag=''):
    return (f'<div class="opt{" on" if on else ""}{" off" if off else ""}"><i class="rad{" on" if on else ""}"></i><span class="t"><b>{title}{tag}</b>'
            f'<span>{text}</span></span></div>')


# ---------------------------------------------------------------- the drawings


def mini(kind):
    """A small picture of a layout: 6 columns by 5 rows of cells."""
    cw, chh, out = 17, 9, ''

    def c(col, row, cls='c', span=1):
        return f'<rect class="{cls}" x="{.5 + col * cw}" y="{.5 + row * chh}" width="{cw * span}" height="{chh}"/>'
    if kind == 'groups':
        for col in range(3):
            out += c(col, 0, 'h') + ''.join(c(col, r) for r in range(1, 5))
    elif kind == 'two':
        out += c(0, 0, 'h') + c(1, 0, 'h', 2) + c(3, 0, 'h', 2)
        for r in range(1, 4):
            out += c(0, r, 'h') + ''.join(c(col, r) for col in range(1, 5))
    elif kind == 'xy':
        out += c(0, 0, 'a') + c(1, 0, 'h', 3)
        for r in range(1, 5):
            out += c(0, r, 'a') + ''.join(c(col, r) for col in range(1, 4))
    elif kind == 'time':
        out += ''.join(c(col, 0, 'h') for col in range(3))
        for r in range(1, 5):
            out += c(0, r) + c(1, r, 'a') + c(2, r)
    else:
        out += c(0, 0, 'h') + c(1, 0, 'h') + c(2, 0, 'h')
        for r in range(1, 3):
            out += c(0, r, 'h') + c(1, r) + c(2, r)
    return f'<svg width="104" height="46" viewBox="0 0 104 46" aria-hidden="true">{out}</svg>'


def new_table():
    lays = [('groups', 'Groups side by side', 'One column for each group, one row for each sample or experiment. For a t-test or ANOVA.', True),
            ('two', 'Two things varied', 'Rows are one thing (the cell line), columns the other (the drug), with repeats side by side.', False),
            ('xy', 'X and Y', 'A dose, a time or another measure in the first column. For a curve, a line or a correlation.', False),
            ('time', 'Time to an event', 'One row for each person: the time, whether the event happened, and the group.', False),
            ('counts', 'Counts', 'How many fell in each box, such as responders and non-responders by treatment.', False)]
    cards = ''.join(f'<div class="lay{" on" if on else ""}">{mini(k)}<b>{t}</b><span>{d}</span></div>' for k, t, d, on in lays)
    g = grid([('Group 1', NPG['Vehicle']), ('Group 2', NPG['R1881']), ('Group 3', NPG['R1881 + Enza'])], [['', '', '', ''] for _ in range(5)], [64, 92, 92, 92],
             'Table 1', sel=(0, 0), extra_row=False)
    main = ('<div class="gtitle">New table</div>'
            '<div class="prose line1">Type your numbers, or paste them from Excel. Pick the layout nearest to yours; Sandhill reads the table, says what it '
            'takes each column for, and asks what it cannot know.</div>'
            f'<div class="lays" style="max-width:800px">{cards}</div>'
            f'<div class="brow" style="margin-top:6px"><b>Groups side by side</b><span class="mu">Name the groups in the top row. A row’s name (an experiment, a person) is optional.</span></div>'
            + g +
            '<div class="brow"><span class="mu">Or drop a file here: .xlsx, .xls, .csv, .tsv or .txt. The file stays where it is; Edit a Copy makes it yours to change.</span></div>')
    fcol = facts_col([('Table 1', True)], fact('Table', 'Measurements by group', 'you said') + fact('Groups', '', '', need=True) + fact('One row is', '', '', need=True)
                     + fact('Values', '', '', need=True))
    notes = ('<div class="look"><b>Which layout?</b><span>Ask what differs between your samples. One thing (the treatment): Groups side by side. Two things '
             '(the treatment and the cell line): Two things varied. A number that goes up step by step (a dose, hours): X and Y.</span></div>'
             '<div class="look" style="margin-top:8px"><b>What one row is matters most</b><span>A test counts separate samples: animals, people, or experiments '
             'done on different days. Three wells of one culture are one sample measured three times. Sandhill asks before it tests anything.</span></div>'
             '<div class="look" style="margin-top:8px"><b>Coming from a Guide</b><span>Compare groups in the RT-qPCR, Western blot and image Guides has Explore '
             'This Table: it opens here with its samples and groups already filled in.</span></div>')
    ft = foot('ring', 'Nothing to test yet: the table is empty.', [btn('Compare Groups', 'off')])
    return explore('new-table', 'Untitled', 'Explore a Table · a new table · on This Mac', [], fcol, main, notes, ft,
                   [('skill', 'Guide', True, False)])


def asked():
    q = ('<div class="qbox" style="max-width:640px"><span class="h">What is one row?<span class="tagg">Guess</span></span>'
         + opt(False, 'A separate sample each time', 'Row 1 of Vehicle has nothing to do with row 1 of R1881: different animals, people or cultures. 15 samples.')
         + opt(True, 'One experiment, with every group in it', 'Each row was done together on one day, or comes from one person. The test then compares the groups '
               'inside each row. 5 experiments.')
         + opt(False, 'Repeats of one sample', 'The rows are wells or fields of the same culture. They are averaged first and count as one value; more experiments '
               'are needed before any test.')
         + f'<div class="brow"><span class="mu">Sandhill guesses the second because the rows are named Exp 1 to Exp 5.</span><span class="grow"></span>{btn("That Is Right", "pri")}</div></div>')
    main = ('<div class="gtitle">Your numbers</div>'
            '<div class="prose line1">15 numbers pasted from Excel: 3 columns with a name over each, 5 rows with a name before each. Click a cell to change it; '
            'every change can be undone.</div>'
            + psa_grid(sel=(3, 1)) + q)
    fcol = facts_col([('psa-elisa', True)], fact('Table', 'Measurements by group', 'you said') + fact('Groups', 'Vehicle, R1881, R1881 + Enza', 'found in the table: the columns')
                     + fact('One row is', 'One experiment, in every group', 'suggested', open_=True) + fact('Compare with', 'Vehicle', 'found in the table: the first column')
                     + fact('Values', '', '', need=True))
    checks = (chk('warn', 'What one row is decides the test, and only you know it. Answer it under the table.')
              + chk('ok', '15 numbers read, none missing, none turned into a date or text.')
              + chk('ok', 'Every group has 5 values. With 2 in a group a test runs with a caution; with 1 it does not.')
              + chk('ok', 'Vehicle is taken as the group the others are compared with: it is the first column. Change it in What we know.'))
    notes = wq.notes_col(1, checks, 'the names over the columns and before the rows. Sandhill took the top row as group names and the first column as row names because '
                         'neither holds numbers.')
    ft = foot('warn', 'Waiting for one answer: what one row is.', [btn('Compare Groups', 'off')])
    return explore('table', PROJECT, 'Explore a Table · measurements by group · 3 groups, 5 rows · on This Mac', [], fcol, main, notes, ft, TABS)


def result_table(log):
    res = LOG if log else RAW
    rows = []
    for g, (d, a, b, p) in zip(GROUPS[1:], res['cmp']):
        if log:
            rows.append((f'{g} with Vehicle', f'{2 ** d:.1f} times', f'{2 ** a:.1f} to {2 ** b:.1f}', fp(p)))
        else:
            rows.append((f'{g} with Vehicle', f'+{d:.1f}', f'{num(a)} to {num(b)}', fp(p)))
    head = ['Comparison', 'Ratio' if log else 'Difference (ng/mL)', '95% interval', 'p (Dunnett’s)']
    return table(head, rows, [None, 150, 150, 120], 'tight', align=['', 'r', 'r', 'r'])


def anova_line(log):
    res = LOG if log else RAW
    return f'Among the three groups: F({res["k"] - 1}, {res["df"]}) = {res["F"]:.1f}, {pword(res["pF"])}.'


def results_main(width_fig=392):
    (d1, a1, b1, p1), (d2, a2, b2, p2) = RAW['cmp']
    sent = (f'<span class="line1 sent">R1881 is {d1:.1f} ng/mL above Vehicle (95% interval {a1:.1f} to {b1:.1f}, {pword(p1)}). With enzalutamide added it is {d2:.1f} above '
            f'({num(a2)} to {b2:.1f}, {pword(p2)}): by this test it cannot be told from Vehicle.</span>')
    return ('<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">Each group with Vehicle, inside each experiment. One row is one experiment, so a group is 5 values.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>ANOVA with the experiment as a block, then Dunnett’s test</b>'
            f'<span class="mu">on the values as measured</span>{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{cell(fig_groups("linear"), "PSA by group", width_fig, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">{psa_grid()}</div></div>'
            f'<div class="prose" style="max-width:none">{anova_line(False)}</div>'
            + result_table(False))


def results_notes():
    s = [sd(c) for c in RAW['cols']]
    ls = [sd(c) for c in LOG['cols']]
    checks = (f'<div class="ck"><span class="warn">{ic("warning", "s12")}</span><span>The groups do not vary alike: R1881’s values spread {s[1] / s[0]:.0f} times wider than '
              f'Vehicle’s (SD {s[1]:.1f} against {s[0]:.1f} ng/mL), and this test assumes one spread for all. Values that differ by multiplying do this. As ratios the '
              f'three spreads are alike ({ls[0]:.2f}, {ls[1]:.2f} and {ls[2]:.2f} doublings).<br><span class="btn" style="margin-top:4px">Compare Ratios</span></span></div>'
              + chk('ok', '5 experiments, every group in each: the test compares the groups inside each experiment, so a high day and a low day do not count as noise.')
              + chk('ok', '2 comparisons, both with Vehicle. Dunnett’s test keeps the chance of any false alarm at 5% across the two.')
              + chk('ok', '5 values in a group are too few for a test of their shape to tell anything; the dots show no value far from the rest.')
              + chk('ok', 'No value left out.'))
    return wq.notes_col(1, checks, 'the grey lines. Each joins one experiment: R1881 + Enza is above Vehicle in all five, yet p is 0.08. When every experiment agrees and '
                        'the test does not, look at the warning above.')


def results():
    ft = foot('warn', '2 comparisons with Vehicle. 1 warning: the groups do not vary alike.', [btn('Change…'), btn('Script and Methods…')])
    return explore('results', PROJECT, HEAD, [], facts_col([('psa-elisa', True)], PSA_FACTS_DONE), results_main(), results_notes(), ft, TABS)


def choose():
    main = ('<div class="gtitle">Compare groups: the test</div>'
            '<div class="prose line1">Sandhill picks the test from what the table is. Change an answer and the suggestion follows; the other tests that fit are '
            'under it, each with when to use it.</div>'
            f'<div class="frow"><span class="lbl">Compare</span>{pills(["Each group with Vehicle", "Every pair", "Chosen pairs…"], 0)}</div>'
            f'<div class="frow"><span class="lbl">As</span>{pills(["Differences, as measured", "Ratios"], 1)}'
            '<span class="mu">Ratios: “how many times higher”. For amounts, concentrations and intensities.</span></div>'
            '<div class="sug" style="max-width:760px"><span class="h">ANOVA with the experiment as a block, then Dunnett’s test<span class="tagg">Suggested</span></span>'
            '<ul><li>Three groups, so one test of all three first (ANOVA), not three t-tests.</li>'
            '<li>One row is one experiment, so each group is compared inside its experiment (the block).</li>'
            '<li>Each group with Vehicle: Dunnett’s test, made for comparing with one control.</li>'
            '<li>As ratios: the values are compared as doublings (log2), and the answer is said as “times Vehicle”.</li></ul></div>'
            '<div class="sub">Other tests that fit this table</div>'
            + opt(False, 'Friedman’s test, then each group with Vehicle by ranks',
                  'Uses only the order of the values inside each experiment. For values with a few far from the rest. It sees less: with 5 experiments, two groups '
                  'compared by ranks alone can never reach p below 0.06.')
            + opt(False, 'One-way ANOVA, then Dunnett’s test, without the experiments',
                  'Treats the 15 values as 15 separate samples. A high day and a low day then count as noise, and real differences are harder to see.')
            + opt(False, 'Every value with the experiment as a grouping (a mixed model)',
                  'For when an experiment lacks a group. With every group in every experiment it gives the same answer as the suggested test.')
            + '<div class="sub">Tests that do not fit, and why</div>'
            + opt(False, 'Welch’s t-test, the paired t-test, Mann–Whitney', 'For two groups; this table has three.', off=True)
            + opt(False, 'Tukey’s test', 'For every pair with every other; you asked for each group with Vehicle. Pick Every pair above to use it.', off=True))
    notes = ('<div class="look"><b>How Sandhill chose</b><span>From four facts in What we know: how many groups (3), what one row is (one experiment), which group the '
             'others are compared with (Vehicle), and whether differences or ratios are asked for.</span></div>'
             '<div class="look" style="margin-top:8px"><b>Not from a normality test</b><span>With 5 values in a group, a test of “is this bell-shaped” almost never says '
             'no, whatever the truth. Sandhill shows the dots, compares the spreads, and says what it sees in plain words.</span></div>'
             '<div class="look" style="margin-top:8px"><b>The words</b><span>ANOVA: one test of whether any group differs. Block: something that makes values go up '
             'and down together, such as the day. p: how often a difference this large would turn up if the treatments did nothing.</span></div>')
    ft = foot('ring', 'Nothing changes until you choose.', [btn('Cancel'), btn('Use This Test', 'pri')])
    return explore('choose', PROJECT, HEAD, [], facts_col([('psa-elisa', True)], PSA_FACTS_DONE), main, notes, ft, TABS)


def swatch(c):
    return f'<i class="sw" style="background:{c}"></i>'


def graph_options():
    (d1, a1, b1, p1), (d2, a2, b2, p2) = LOG['cmp']
    left = ('<div class="ocol">'
            '<div class="og">Colours<small>For every figure in this project</small></div>'
            f'<div class="orow">{field("Sandhill’s", dd=True, style="width:150px")}</div>'
            f'<div class="orow">{swatch(NPG["Vehicle"])}<span>Vehicle</span>{swatch(NPG["R1881"])}<span>R1881</span>{swatch(NPG["R1881 + Enza"])}<span>R1881 + Enza</span></div>'
            '<div class="og">Kind</div>'
            f'<div class="orow">{pills(["Dots", "Bars", "Box", "Violin"], 0)}</div>'
            f'<div class="orow">{cbx(True)}<span>Join each experiment’s dots</span></div>'
            f'<div class="orow"><span class="lb">Dot size</span>{field("Medium", dd=True, style="width:96px")}</div>'
            '<div class="og">Middle and spread</div>'
            f'<div class="orow"><span class="lb">Line at</span>{field("The mean", dd=True, style="width:150px")}</div>'
            f'<div class="orow"><span class="lb">Bar shows</span>{field("95% interval of the mean", dd=True, style="width:176px")}</div>'
            '<div class="og">Marks over the groups</div>'
            f'<div class="orow">{pills(["p-values", "Stars", "None"], 0)}</div>'
            f'<div class="orow">{cbx(False)}<span>Leave out those above 0.05</span></div>'
            '</div>')
    right = ('<div class="ocol">'
             '<div class="og">Axis</div>'
             f'<div class="orow"><span class="lb">Scale</span>{pills(["Doubling", "Tenfold", "Even"], 0)}</div>'
             f'<div class="orow"><span class="lb">Name</span>{field("PSA in the medium (ng/mL)", style="width:176px")}</div>'
             f'<div class="orow"><span class="lb">From, to</span>{field("Automatic", style="width:84px")}{field("Automatic", style="width:84px")}</div>'
             '<div class="og">Groups</div>'
             f'<div class="orow"><span class="lb">Order</span>{field("As in the table", dd=True, style="width:150px")}</div>'
             + ''.join(f'<div class="orow"><span class="lb">{"Names" if i == 0 else ""}</span>{swatch(NPG[g])}{field(g, style="width:150px")}</div>' for i, g in enumerate(GROUPS)) +
             '<div class="og">Text</div>'
             f'<div class="orow"><span class="lb">Size</span>{field("13", style="width:44px")}<span class="mu">points</span></div>'
             f'<div class="orow"><span class="lb">Title</span>{field("", style="width:176px")}</div>'
             f'<div class="orow"><span class="lb">Caption</span>{cbx(True)}<span>What the dots, line and bar are</span></div>'
             '</div>')
    sent = (f'R1881 is {2 ** d1:.1f} times Vehicle (95% interval {2 ** a1:.1f} to {2 ** b1:.1f}); with enzalutamide added, {2 ** d2:.1f} times '
            f'({2 ** a2:.1f} to {2 ** b2:.1f}). Both {pword(max(p1, p2))}.')
    main = ('<div style="display:flex;align-items:center;gap:8px"><div class="gtitle">Graph options · PSA by group</div><span class="grow"></span></div>'
            f'<div class="opanel"><div class="pic"><div class="fr tall">{fig_groups("log")}</div>'
            f'<div class="prose" style="max-width:none;margin-top:6px">{sent} For a paper, Save… in the plot window draws this figure again at the size, resolution and '
            'format you pick: PDF, SVG, PNG or TIFF.</div></div>'
            f'<div class="ocol2">{left}{right}</div></div>')
    ft = foot('ok', 'Drawn again as you change an option. The table and the test are not touched.', [btn('Reset to Sandhill’s'), btn('Cancel'), btn('Keep', 'pri')])
    fcol = facts_col([('psa-elisa', True)], PSA_FACTS_DONE + fact('Compare as', 'Ratios', 'you said'))
    return explore('graph-options', PROJECT, HEAD, [], fcol, main, None, ft, TABS)


def dose_response():
    (bo, bo0, bo1), (to, to0, to1), (li, li0, li1), (sl, sl0, sl1) = PAR
    p = [bo, to, li, sl]
    ic50 = (10 ** li, 10 ** li0, 10 ** li1)
    each = ', '.join(f'{10 ** f[2]:.1f}' for f in FITS)
    g = grid([('Exp 1', None), ('Exp 2', None), ('Exp 3', None)], [[f'{c:g}'] + [num(v) for v in row] for c, row in zip(CONC, DOSE)], [86, 64, 64, 64],
             'enza-dose', extra_col=False, extra_row=False, row_head='Enza (µM)')
    rows = [('Top', f'{to:.1f}', f'{to0:.1f} to {to1:.1f}', 'viability with no drug, %'),
            ('Bottom', f'{bo:.1f}', f'{bo0:.1f} to {bo1:.1f}', 'viability at the highest doses, %'),
            ('IC50', f'{ic50[0]:.1f} µM', f'{ic50[1]:.1f} to {ic50[2]:.1f}', f'the dose halfway between top and bottom; {each} µM in the three'),
            ('Slope', f'{sl:.2f}', f'{sl0:.2f} to {sl1:.2f}', 'how steeply it falls; 1 is the usual')]
    tb = table(['', 'Value', '95% interval', 'What it is'], rows, [80, 90, 130, None], 'tight', align=['', 'r', 'r', ''])
    main = ('<div class="gtitle">Fit a curve</div>'
            '<div class="prose line1">A curve for each experiment (flat at the top, falling, flat at the bottom), then the three put together. One column is one experiment, so n is 3.</div>'
            f'<span class="line1 sent">Half of enzalutamide’s effect is reached at {ic50[0]:.1f} µM (95% interval {ic50[1]:.1f} to {ic50[2]:.1f}, 3 experiments): the IC50. Viability falls '
            f'from {p[1]:.0f}% to {p[0]:.0f}%.</span>'
            f'<div class="frow"><span class="lbl" style="width:auto">Curve</span><b>Dose and response, four numbers</b><span class="mu">top, bottom, IC50, slope</span>{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{cell(fig_dose(), "Viability by dose", 392, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">{g}</div></div>'
            + tb)
    fcol = facts_col([('enza-dose', True)], fact('Table', 'X and Y', 'you said') + fact('X', 'Enzalutamide, µM: a dose', 'found in the table: the first column')
                     + fact('Y', 'Viability, % of vehicle', 'you said') + fact('One column is', 'One experiment', 'you said') + fact('Curve', 'Dose and response', 'suggested'))
    checks = (chk('ok', 'Both ends are flat inside your doses (the three lowest and the two highest), so top and bottom are measured, not guessed.')
              + chk('ok', '3 experiments, each fitted on its own. The IC50 and its interval come from the three, so the 27 values count as 3, not 27.')
              + chk('ok', 'Each curve follows its dots, and no dose sits on one side of its curve in all three experiments.')
              + chk('ok', f'The IC50 here is where viability is halfway between top and bottom ({(p[0] + p[1]) / 2:.0f}%), not where it is 50%. The report says which.'))
    notes = wq.notes_col(0, checks, 'whether the dots flatten at both ends. A curve that is still falling at the highest dose has no measured bottom, and its IC50 is '
                         'then a guess with a wide interval.')
    ft = foot('ok', '3 curves, one for each experiment, and their IC50 together.', [btn('Change…'), btn('Script and Methods…')])
    return explore('dose-response', 'Enza dose', 'Explore a Table · X and Y · 9 doses, 3 experiments · on This Mac', [], fcol, main, notes, ft,
                   [('skill', 'Guide', True, False), ('table', 'enza-dose', False, True)])


def as_document():
    """Choice B of where it lives: a file of its own, open as a tab in any project."""
    read = ('<div class="readline"><span>Each column is a group.</span><span>Each row is</span>' + field('one experiment, in every group', dd=True)
            + '<span>Compare with</span>' + field('Vehicle', dd=True) + '<span>as</span>' + field('differences', dd=True) + '</div>')
    (d1, a1, b1, p1), (d2, a2, b2, p2) = RAW['cmp']
    main = (f'<div class="split" style="gap:12px"><div style="display:flex;flex-direction:column;gap:6px">{psa_grid(bar=False)}{read}</div>'
            f'{cell(fig_groups("linear"), "PSA by group", 392, btn("Options…"))}</div>'
            '<div class="gtitle" style="font-size:14px;line-height:19px">Compare groups</div>'
            f'<span class="line1 sent">R1881 is {d1:.1f} ng/mL above Vehicle (95% interval {a1:.1f} to {b1:.1f}, {pword(p1)}). With enzalutamide added it is {d2:.1f} above '
            f'({num(a2)} to {b2:.1f}, {pword(p2)}).</span>'
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>ANOVA with the experiment as a block, then Dunnett’s test</b>{btn("Change…")}</div>'
            + result_table(False))
    body = f'''<div class="dpage">
  <div class="ghead"><span class="facts">Statistics · 3 groups, 5 experiments · PSA in the medium, ng/mL</span><span class="grow"></span>{btn("Paste")}{btn("Import…")}</div>
  <div class="gbody"><div class="gmain"><div class="gscroll"><div class="gin"><div class="step"><div class="main">{main}</div><div class="notes">{results_notes()}</div></div></div></div>
    <div class="gfoot">{foot('warn', 'Saved. 1 warning: the groups do not vary alike.', [btn('Add an Analysis…'), btn('Script and Methods…')])}</div></div></div>
  </div>'''
    return wq.window('as-document', 'LNCaP R1881', body, [('notes', 'analysis.qmd', False, True), ('table', 'psa-elisa.stats', True, True)])


def as_guide():
    """Choice C of where it lives: a Guide in Start an Analysis, with steps."""
    rows = [('ok', '1 Your numbers', '3 groups, 15 values, typed in Sandhill'), ('ok', '2 Your samples', 'one row is one experiment; Vehicle is the control'),
            ('onwarn', '3 Compare groups', '2 comparisons, 1 warning'), ('', '4 Report', 'figures, tables and methods')]
    ft = foot('warn', '2 comparisons with Vehicle. 1 warning: the groups do not vary alike.', [btn('Change…'), btn('Continue', 'pri')])
    return wq.guide('as-guide', PROJECT, 'Measurements · 3 groups, 5 experiments · on This Mac', ['psa-elisa.tsv'], rows, results_main(), results_notes(), ft)


def drawings():
    return [
        ('new-table', 'A new table: the layouts it can start from', new_table(),
         'New Table… in Explore a Table. Five layouts, each with a small picture and one line on when it fits; the grid under them is typed into or pasted into. '
         'A dropped file works as it does today. What we know says what is still needed.'),
        ('table', 'The table after pasting, and the one question Sandhill always asks', asked(),
         'Fifteen numbers pasted from Excel. Sandhill read the names and the groups, and asks what one row is before any test: separate samples, one experiment with '
         'every group in it, or repeats of one sample. Its guess is marked and waits for the answer.'),
        ('results', 'The result: the sentence, the figure, the table, and what the checks found', results(),
         'The test Sandhill picked ran at once. The sentence says the answer in plain words, the figure shows every value, and the notes column leads with a '
         'warning: the groups do not vary alike, which is why a difference seen in all five experiments gives p = 0.08. One button compares ratios instead.'),
        ('choose', 'Change…: which test, why, and what else fits', choose(),
         'Two answers at the top, the suggested test with its reasons, the other tests that fit with when to use each, and the tests that do not fit with why. '
         'Here Ratios has been picked.'),
        ('graph-options', 'The graph and its options', graph_options(),
         'Options… under a figure, in the step’s place as in the Guides: the kind of graph, what the line and bar are, the marks over the groups, the axis, the '
         'groups and the text. Colours are the project’s. This is the figure after Ratios was picked.'),
        ('dose-response', 'An X and Y table: a dose-response curve with its IC50', dose_response(),
         'A later phase. Nine doses of enzalutamide in three experiments; one curve through all the values, the IC50 with its interval, and the checks a '
         'beginner would miss: are both ends flat, and which IC50 is meant.'),
        ('as-document', 'Where it lives, choice B: a file of its own in any project', as_document(),
         'The same table as a new kind of file, open as a tab beside a notebook. How the table is read is one line under the grid. Costs: a new file format and '
         'a new kind of tab; nothing of Explore a Table’s card, export or Recent is used.'),
        ('as-guide', 'Where it lives, choice C: a Guide with steps', as_guide(),
         'The same table as a Guide made by Start an Analysis: Your numbers, Your samples, Compare groups, Report. Costs: a project folder with a name and a '
         'place before the first number is typed, and one table to an analysis.'),
    ]


def write_drawings():
    figs = ''.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in wq.SYMS.items())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Statistics and graphs for bench data: drawings</title>
<style>{CSS}
  .btn.off {{ opacity: .45; }}
</style>
</head>
<body>
<!-- Drawings for docs/design/stats-graphs-plan.md. Not a Live page. Each mockup
     is at its real size, Interface size 14, Glass off: dark on .sh, light
     under [data-gx-theme=light]. Open with #<id>-light or #<id>-dark to see
     one drawing alone (how the PNGs beside it are made). The data is made
     up, on a human study; build.py makes this file. -->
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
    out = os.path.join(HERE, 'drawings.html')
    open(out, 'w', encoding='utf-8').write(doc)
    print('wrote', out, len(doc))


def write_pngs(only=None):
    chrome = os.environ.get('CHROME')
    profiles = os.environ.get('PROFILES')
    if not chrome or not profiles:
        sys.exit('--png needs CHROME (a headless Chromium) and PROFILES (a folder for fresh profiles)')
    url = 'file://' + os.path.join(HERE, 'drawings.html')
    flags = ['--headless', '--disable-gpu', '--hide-scrollbars', '--use-mock-keychain', '--password-store=basic']
    for fid, _, _, _ in drawings():
        if only and fid not in only:
            continue
        for theme in ('light', 'dark'):
            one = f'{fid}-{theme}'
            profile = os.path.join(profiles, one)
            os.makedirs(profile)
            dom = subprocess.run([chrome, *flags, f'--user-data-dir={profile}-size', '--window-size=1600,1200', '--virtual-time-budget=2000',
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
        write_pngs(only)
