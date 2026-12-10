"""Phase 5 of docs/design/stats-graphs-plan.md: panels, and what was left, drawn before it is built (Q1204).

Writes, beside this file:

- phase5-drawings.html: the screens phase 5 adds or changes, at their real
  size, dark by default and light under [data-gx-theme=light]; #<id>-light or
  #<id>-dark shows one alone;
- with --png, p5-<id>-light.png and p5-<id>-dark.png, made by the headless
  Chromium named in CHROME with a fresh profile folder under PROFILES (a mock
  keychain and the basic password store), as phase4.py makes its own.

Run it with a plain interpreter: /usr/bin/python3 -I phase5.py

It draws with phase4.py's, phase3.py's, build.py's and the western-qpcr
drawings' pieces. Every number shown is worked out here:

- The figure page: four panels on a page 183 mm wide (Nature's two columns,
  [J9]), each drawn at its own size in millimetres with every word at 7 pt
  and the letters at 8 pt; the script checks that no other size is used.
  Its tables are made up, on human patient-derived organoids (each line from
  one patient): viability over nine doses of cetuximab for a KRAS wild-type
  and a KRAS mutant line (curves fitted to each experiment and put together,
  as phase 3); phase 4's responses by KRAS; Ki67-positive cells in six
  wild-type lines, untreated and treated (a paired t-test); and the
  progression-free months of the 30 patients the lines came from, by KRAS
  (Kaplan-Meier, the log-rank test, Cox's hazard ratio).
- A table that could be counts or measurements: made-up colonies counted
  after KRAS was knocked down in three human colorectal cancer lines.
- A table read as X and Y, turned back into groups: made-up viability of one
  organoid line at four doses.
- Freireich's 6-MP trial again (the plan's known answer [K8]), now with its
  pairs: the stratified log-rank test and Cox's model stratified by pair,
  checked against the fixture tests/fixtures/stats-phase4-answers.json
  (stratified chi-square 10.7, p = 0.001) and R's survival (hazard ratio 6.0,
  1.767 to 20.37).
"""

import importlib.util
import json
import math
import os
import random
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location('stats_phase4', os.path.join(HERE, 'phase4.py'))
p4 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(p4)
p3, p2, b, wq = p4.p3, p4.p2, p4.b, p4.wq
ic, btn, table, chk, foot, figure = wq.ic, wq.btn, wq.table, wq.chk, wq.foot, wq.figure
fact, facts_col, explore, opt, pills = b.fact, b.facts_col, b.explore, b.opt, b.pills
sig, fp, pword, NPG, f4 = p3.sig, p2.fp, p2.pword, p3.NPG, p3.f4
mean, sd = wq.mean, wq.sd
Z = p4.Z
FIXTURE = os.path.join(HERE, '..', '..', '..', '..', 'tests', 'fixtures', 'stats-phase4-answers.json')

# ================================================================ 1. The figure page: four panels at 183 mm, every word one size

PT = 25.4 / 72          # a point in millimetres
TXT = round(7 * PT, 3)  # every word on the page: 7 pt (Nature: 5 to 7 pt)
LET = round(8 * PT, 3)  # the letters: 8 pt (Nature's size; plain, as Juanjose's rule, until Q1210)
LW = 0.25               # lines, in mm (0.7 pt)
PAGE_W = 183.0          # Nature's two columns
GAP = 5.0               # between the two columns: 89 + 5 + 89 = 183
CELL_W = (PAGE_W - GAP) / 2
ROW_H = [62.0, 74.0]
ROW_GAP = 4.0
PAGE_H = sum(ROW_H) + ROW_GAP
SHOW = 700              # the page's width on screen, in points: shown to fit the column


def tx(x, y, s, anchor='start', col='#000', rot=0):
    tr = f' transform="rotate({rot} {x:.2f} {y:.2f})"' if rot else ''
    return f'<text x="{x:.2f}" y="{y:.2f}" font-size="{TXT}" fill="{col}" text-anchor="{anchor}"{tr}>{s}</text>'


def letter(x, y, s):
    return f'<text class="let" x="{x:.2f}" y="{y + LET * 0.78:.2f}" font-size="{LET}" fill="#000">{s}</text>'


def ln(x1, y1, x2, y2, col='#000', w=LW):
    return f'<line x1="{x1:.2f}" y1="{y1:.2f}" x2="{x2:.2f}" y2="{y2:.2f}" stroke="{col}" stroke-width="{w}"/>'


def box(x0, y0, x1, y1):
    return f'<rect x="{x0:.2f}" y="{y0:.2f}" width="{x1 - x0:.2f}" height="{y1 - y0:.2f}" fill="none" stroke="#000" stroke-width="{LW}"/>'


def yaxis(x0, y0, y1, ticks, yy, title, dx=9.6):
    out = [ln(x0 - 1, yy(v), x0, yy(v)) + tx(x0 - 1.6, yy(v) + TXT * 0.35, lab, 'end') for v, lab in ticks]
    out.append(tx(x0 - dx, (y0 + y1) / 2, title, 'middle', rot=-90))
    return ''.join(out)


def xaxis(y1, ticks, xx, title=None, x_mid=None):
    out = [ln(xx(v), y1, xx(v), y1 + 1) + tx(xx(v), y1 + 1.4 + TXT * 0.8, lab, 'middle') for v, lab in ticks]
    if title:
        out.append(tx(x_mid, y1 + 2.6 + TXT * 1.8, title, 'middle'))
    return ''.join(out)


def key(x, y, items, shape='dot'):
    """A legend on one line: a mark and a name for each, at the page's one size."""
    out, at = [], x
    for name, col in items:
        if shape == 'dot':
            out.append(f'<circle cx="{at + 0.8:.2f}" cy="{y - TXT * 0.33:.2f}" r="0.75" fill="{col}" stroke="#000" stroke-width="0.12"/>')
        elif shape == 'line':
            out.append(ln(at, y - TXT * 0.33, at + 3, y - TXT * 0.33, col, 0.45))
        else:
            out.append(f'<rect x="{at:.2f}" y="{y - TXT * 0.75:.2f}" width="1.8" height="1.8" fill="{col}" stroke="#000" stroke-width="0.12"/>')
        out.append(tx(at + (4 if shape == 'line' else 2.6), y, name))
        at += (4 if shape == 'line' else 2.6) + len(name) * TXT * 0.52 + 3
    return ''.join(out)


def bracket(xa, xb, y, text):
    return (f'<path d="M{xa:.2f},{y + 1.2:.2f}V{y:.2f}H{xb:.2f}V{y + 1.2:.2f}" fill="none" stroke="#000" stroke-width="{LW}"/>'
            + tx((xa + xb) / 2, y - 0.8, text, 'middle'))


# ---- a. Viability over cetuximab's doses, a KRAS wild-type line and a KRAS mutant line (X and Y, as phase 3)

DOSES = [0.01, 0.03, 0.1, 0.3, 1, 3, 10, 30, 100]
LX = [math.log10(d) for d in DOSES]
SERIES = ['KRAS wild-type', 'KRAS mutant']
SCOL = {'KRAS wild-type': NPG[0], 'KRAS mutant': NPG[1]}
TRUE = {'KRAS wild-type': (22, 100, math.log10(0.35), 1.1), 'KRAS mutant': (58, 100, math.log10(9.0), 0.9)}
SHIFT = [-0.1, 0.06, 0.04]


def make_viability():
    r = random.Random(5)
    return {(s, e): [round(f4(lx, (bo, to, lic + SHIFT[e], sl)) + r.gauss(0, 3.0), 1) for lx in LX]
            for s, (bo, to, lic, sl) in TRUE.items() for e in range(3)}


VIA = make_viability()
VFIT = {k: p3.fit(f4, LX, ys, [min(ys), max(ys), 0.0, 1.0])[0] for k, ys in VIA.items()}
VPAR = {s: [mean([VFIT[(s, e)][k] for e in range(3)]) for k in range(4)] for s in SERIES}
VIC50 = {s: 10 ** VPAR[s][2] for s in SERIES}


def panel_viability(x, y, w, h):
    x0, x1, y0, y1 = x + 13, x + w - 1.5, y + 8, y + h - 10.5

    def xx(lx):
        return x0 + (lx + 2.3) / 4.6 * (x1 - x0)

    def yy(v):
        return y1 - v / 120 * (y1 - y0)
    out = [box(x0, y0, x1, y1), yaxis(x0, y0, y1, [(v, str(v)) for v in (0, 25, 50, 75, 100)], yy, 'Viability (% of untreated)'),
           xaxis(y1, [(k, f'{10 ** k:g}') for k in range(-2, 3)], xx, 'Cetuximab (µg/mL)', (x0 + x1) / 2)]
    for s in SERIES:
        pts = ' '.join(f'{xx(-2.2 + i * 4.4 / 80):.2f},{yy(f4(-2.2 + i * 4.4 / 80, VPAR[s])):.2f}' for i in range(81))
        out.append(f'<polyline points="{pts}" fill="none" stroke="{SCOL[s]}" stroke-width="0.45"/>')
        for e in range(3):
            for lx, v in zip(LX, VIA[(s, e)]):
                out.append(f'<circle cx="{xx(lx):.2f}" cy="{yy(v):.2f}" r="0.6" fill="{SCOL[s]}" stroke="#000" stroke-width="0.1"/>')
    out.append(key(x0, y + 4.6, [(s, SCOL[s]) for s in SERIES]))
    return ''.join(out)


# ---- b. Response by KRAS: phase 4's counts, stacked shares

def panel_response(x, y, w, h):
    rows = [('Wild-type', p4.A, p4.B), ('Mutant', p4.C, p4.D)]
    x0, x1, y0, y1 = x + 13, x + w - 22, y + 13, y + h - 10.5

    def cx(i):
        return x0 + (i + 0.5) * (x1 - x0) / 2

    def yy(v):
        return y1 - v * (y1 - y0)
    out = [box(x0, y0, x1, y1), yaxis(x0, y0, y1, [(v / 100, str(v)) for v in (0, 25, 50, 75, 100)], yy, 'Organoid lines (%)'),
           xaxis(y1, [(i, nm) for i, (nm, _, _) in enumerate(rows)], cx, 'KRAS', (x0 + x1) / 2)]
    bw = 12
    for i, (_, r, n) in enumerate(rows):
        top = yy(r / (r + n))
        out.append(f'<rect x="{cx(i) - bw / 2:.2f}" y="{yy(1):.2f}" width="{bw}" height="{top - yy(1):.2f}" fill="#d9d9d9" stroke="#000" stroke-width="0.15"/>')
        out.append(f'<rect x="{cx(i) - bw / 2:.2f}" y="{top:.2f}" width="{bw}" height="{y1 - top:.2f}" fill="{NPG[1]}" stroke="#000" stroke-width="0.15"/>')
        out.append(tx(cx(i), (top + y1) / 2 + TXT * 0.35, str(r), 'middle'))
        out.append(tx(cx(i), (top + yy(1)) / 2 + TXT * 0.35, str(n), 'middle'))
    out.append(bracket(cx(0), cx(1), y0 - 2.4, pword(p4.F_P)))
    out.append(key(x1 + 2.5, y0 + 3, [('Responded', NPG[1])], 'box'))
    out.append(key(x1 + 2.5, y0 + 7.2, [('Did not', '#d9d9d9')], 'box'))
    return ''.join(out)


# ---- c. Ki67-positive cells in six KRAS wild-type lines, untreated and with cetuximab (groups side by side, matched)

KI_U = [24.0, 18.0, 21.0, 27.5, 19.5, 23.0]
KI_C = [8.0, 11.0, 9.6, 12.5, 7.0, 10.5]
_kd = [u - c for u, c in zip(KI_U, KI_C)]
KI_T = mean(_kd) / (sd(_kd) / math.sqrt(len(_kd)))
KI_P = b.f_p(KI_T ** 2, 1, len(_kd) - 1)
KI_CI = {g: (mean(v), wq.t_q(len(v) - 1) * sd(v) / math.sqrt(len(v))) for g, v in (('Untreated', KI_U), ('Cetuximab', KI_C))}


def panel_ki67(x, y, w, h):
    x0, x1, y0, y1 = x + 13, x + w - 10, y + 12, y + h - 10.5
    groups = [('Untreated', KI_U, NPG[0]), ('Cetuximab', KI_C, NPG[1])]

    def cx(i):
        return x0 + (i + 0.5) * (x1 - x0) / 2

    def yy(v):
        return y1 - v / 32 * (y1 - y0)
    out = [box(x0, y0, x1, y1), yaxis(x0, y0, y1, [(v, str(v)) for v in (0, 10, 20, 30)], yy, 'Ki67-positive cells (%)'),
           xaxis(y1, [(i, g) for i, (g, _, _) in enumerate(groups)], cx)]
    for u, c in zip(KI_U, KI_C):
        out.append(ln(cx(0), yy(u), cx(1), yy(c), '#9a9a9a', 0.18))
    for i, (g, v, col) in enumerate(groups):
        m, hci = KI_CI[g]
        out.append(ln(cx(i) + 3.2, yy(m - hci), cx(i) + 3.2, yy(m + hci), '#000', 0.3))
        out.append(ln(cx(i) + 1.6, yy(m), cx(i) + 4.8, yy(m), '#000', 0.45))
        for val in v:
            out.append(f'<circle cx="{cx(i):.2f}" cy="{yy(val):.2f}" r="0.75" fill="{col}" stroke="#000" stroke-width="0.12"/>')
    out.append(bracket(cx(0), cx(1), y0 - 2.4, pword(KI_P)))
    return ''.join(out)


# ---- d. Progression-free months of the 30 patients the lines came from, by KRAS (time to an event, as phase 4)

PFS = {'Wild-type': [(3.1, 1), (4.5, 1), (5.2, 1), (6.0, 1), (7.4, 1), (8.1, 1), (9.0, 1), (9.8, 1), (11.2, 1), (12.5, 0), (13.0, 1), (14.6, 0),
                     (16.2, 1), (18.0, 0), (20.5, 0), (22.0, 0)],
       'Mutant': [(1.2, 1), (1.5, 1), (1.8, 1), (2.0, 1), (2.3, 1), (2.7, 1), (3.0, 1), (3.4, 1), (3.9, 1), (4.4, 1), (5.1, 1), (6.3, 1), (8.0, 0),
                  (9.5, 1)]}
PCOL = {'Wild-type': NPG[0], 'Mutant': NPG[1]}
PKM = {g: p4.km(d) for g, d in PFS.items()}
P_CHI, P_P = p4.logrank(PFS['Wild-type'], PFS['Mutant'])
P_HR = p4.cox(PFS['Wild-type'], PFS['Mutant'])


def panel_pfs(x, y, w, h):
    x0, x1, y0, y1 = x + 17, x + w - 1.5, y + 8, y + h - 21
    tmax = 24

    def xx(t):
        return x0 + t / tmax * (x1 - x0)

    def yy(s):
        return y1 - s * (y1 - y0)
    out = [box(x0, y0, x1, y1), yaxis(x0, y0, y1, [(v / 100, str(v)) for v in (0, 25, 50, 75, 100)], yy, 'Progression-free (%)'),
           xaxis(y1, [(t, str(t)) for t in range(0, 25, 6)], xx, 'Months', (x0 + x1) / 2)]
    for g, d in PFS.items():
        pts, prev = [], 1.0
        for t, s, _ in PKM[g]:
            pts += [f'{xx(t):.2f},{yy(prev):.2f}', f'{xx(t):.2f},{yy(s):.2f}']
            prev = s
        pts.append(f'{xx(max(t for t, _ in d)):.2f},{yy(prev):.2f}')
        out.append(f'<polyline points="{" ".join(pts)}" fill="none" stroke="{PCOL[g]}" stroke-width="0.45"/>')
        for t in sorted(t for t, e in d if not e):
            s = min([1.0] + [s for tt, s, _ in PKM[g] if tt <= t])
            out.append(ln(xx(t), yy(s) - 0.9, xx(t), yy(s) + 0.9, PCOL[g], 0.3))
    out.append(key(x0, y + 4.6, [(f'KRAS {g.lower()}', PCOL[g]) for g in PFS], 'line'))
    out.append(tx(x1 - 1.2, y0 + 3.4, f'Log-rank {pword(P_P)}', 'end'))
    ry = y1 + 2.6 + TXT * 1.8 + 4.4
    out.append(tx(x + 1, ry, 'Number at risk'))
    for i, (g, d) in enumerate(PFS.items()):
        yr = ry + 3.4 * (i + 1)
        out.append(tx(x0 - 3.2, yr, g, 'end', PCOL[g]))
        for t in range(0, 25, 6):
            out.append(tx(xx(t), yr, str(sum(1 for tt, _ in d if tt >= t)), 'middle'))
    return ''.join(out)


PANELS = [('a', 'Viability by cetuximab dose', 'viability', panel_viability),
          ('b', 'Response by KRAS', 'cetuximab', panel_response),
          ('c', 'Ki67-positive cells by treatment', 'ki67', panel_ki67),
          ('d', 'Progression-free by KRAS', 'pfs', panel_pfs)]


def page_svg():
    """The page, in millimetres: each panel drawn at its own cell's size, every word at 7 pt, each letter at 8 pt."""
    out = [f'<rect width="{PAGE_W}" height="{PAGE_H}" fill="#fff"/>']
    for i, (let, _, _, draw) in enumerate(PANELS):
        col, row = i % 2, i // 2
        x, y = col * (CELL_W + GAP), sum(ROW_H[:row]) + ROW_GAP * row
        out.append(letter(x, y, let) + draw(x, y, CELL_W, ROW_H[row]))
    svg = ''.join(out)
    sizes = re.findall(r'<text( class="let")?[^>]*font-size="([\d.]+)"', svg)
    assert sizes and all(float(s) == (LET if c else TXT) for c, s in sizes), 'a word on the page is not 7 pt'
    assert sum(1 for c, _ in sizes if c) == len(PANELS)
    return (f'<svg class="pagefig" viewBox="0 0 {PAGE_W} {PAGE_H}" width="{SHOW}" height="{SHOW * PAGE_H / PAGE_W:.0f}" '
            f'font-family="Helvetica, Arial, sans-serif" role="img">{svg}</svg>')


PROJECT = 'Organoids and cetuximab'
TABLES = ['viability', 'cetuximab', 'ki67', 'pfs', 'stages']


def page_col(on_table=None, on_page=True, facts=''):
    """The session's column: its tables and, new, its figure pages; What we know for an open table."""
    acts = btn('New Table…') + btn('Add Table…') + btn('Save Session…') + btn('Export…')
    tabs = ''.join(f'<span class="pill{" on" if t == on_table else ""}">{t}</span>' for t in TABLES)
    pages = f'<span class="pill{" on" if on_page else ""}">Figure 2</span>'
    out = (f'<div class="xacts">{acts}</div><div class="xh">Tables</div><div class="xpills">{tabs}</div>'
           f'<div class="xh">Figure pages</div><div class="xpills">{pages}</div><div>{btn("New Figure Page")}</div>')
    if facts:
        out += f'<div class="xh">What we know</div><div class="facts2">{facts}</div>'
    return out


def figure_page():
    """A figure page: the session's figures, each drawn again at its size on a page at a journal's width, lettered, every word one size."""
    rows = [(f'<span class="grip">{ic("menu", "s12 mu")}</span>{let}', name, tname, ('Two columns' if False else '<span class="mu">One column</span>'),
             f'<span class="mu">{ic("close", "s12")}</span>') for let, name, tname, _ in PANELS]
    ptab = table(['', 'Panel', 'From the table', 'Width', ''], rows, [44, 260, 130, 140, 30], 'tight', align=['', '', '', '', 'r'])
    main = ('<div class="gtitle">Figure 2</div>'
            '<div class="prose line1">The session’s figures on one page, lettered, at a journal’s width. Each is drawn again at its place’s size, '
            'so every word on the page is one size; a changed table draws its panel again.</div>'
            f'<div class="frow"><span class="lbl">Width</span>{pills(["89 mm", "120 mm", "183 mm", "Other…"], 2)}'
            '<span class="mu">One, one and a half or two of Nature’s columns, or a size you type.</span></div>'
            f'<div class="frow"><span class="lbl">Columns</span>{pills(["1", "2", "3"], 1)}'
            '<span class="mu">The panels in order, left to right; a panel can take the whole width.</span></div>'
            f'<div class="frow"><span class="lbl">Text</span>{pills(["5 pt", "6 pt", "7 pt"], 2)}'
            '<span class="mu">Every word on the page; the letters are 8 pt. Nature asks 5 to 7 pt.</span></div>'
            f'<div class="frow"><span class="lbl">Letters</span>{pills(["a, b, c", "A, B, C"], 0)}'
            '<span class="mu">Plain, as every word in Sandhill’s figures.</span></div>'
            f'<div class="pagebed"><div class="pagesheet">{page_svg()}</div>'
            f'<span class="mu">{PAGE_W:.0f} by {PAGE_H:.0f} mm, shown to fit. Saved, it is that size, and its text 7 pt.</span></div>'
            '<div class="sub">Panels</div>' + ptab
            + f'<div class="frow">{btn("Add a Figure…")}<span class="mu">Not on the page: Response by stage, from the table stages. A figure '
              'with several measures is one panel.</span></div>')
    checks = (chk('ok', f'Every word is 7 pt and each letter 8 pt, in all four panels: Nature asks 5 to 7 pt, its letters 8 pt.')
              + chk('ok', f'{PAGE_W:.0f} by {PAGE_H:.0f} mm: two of Nature’s columns, inside a page’s 247 mm.')
              + chk('ok', 'Each panel is drawn again from its table’s latest result at its place’s size; nothing is shrunk or stretched.')
              + chk('ok', 'The lines under the figures are left off the page: Script and Methods… writes them as the figure’s legend.'))
    notes = wq.notes_col(0, checks, 'panel d’s numbers at risk. They are at 7 pt too, so its place is taller; the row takes the height of its '
                         'tallest panel, and a’s and b’s axes keep their own ends.')
    ft = foot('ok', f'4 panels, {PAGE_W:.0f} by {PAGE_H:.0f} mm, text 7 pt.', [btn('Script and Methods…'), btn('Save…')])
    return explore('p5-figure-page', PROJECT, 'Explore a Table · figure page · 4 panels, 183 mm · on This Mac', [], page_col(), main, notes, ft,
                   [('skill', 'Guide', True, False), ('viewer', 'Figure 2', False, True)], h=b.H + 330)


# ================================================================ 2. Whole numbers, rows named in words: measurements or counts? It asks.

COLONIES = [('HCT116', 182, 64, 71), ('SW480', 143, 58, 49), ('LoVo', 126, 52, 60)]
CO_GROUPS = ['siCtrl', 'siKRAS 1', 'siKRAS 2']


def lay_cards(lines, on):
    """The layout cards, each saying what it would make of this table; one that cannot, with why."""
    items = [('Groups side by side', 'One column for each group, one row for each sample or experiment.'),
             ('Two things varied', 'Rows are one thing, columns the other, with repeats side by side.'),
             ('X and Y', 'A dose, a time or another measure in the first column, then each series with its repeats side by side.'),
             ('Time to an event', 'One row for each person: the time, whether the event happened, and the group.'),
             ('Counts', 'How many fell in each box, such as responders and non-responders by treatment.')]
    out = ''
    for t, d in items:
        here, can, tag = lines[t]
        mark = f'<span class="tagg">{tag}</span> ' if tag else ''
        out += (f'<div class="lay{" on" if t == on else ""}{"" if can else " cant"}"><b>{t}</b><span>{d}</span>'
                f'<span class="here">{mark}{here}</span></div>')
    return f'<div class="lays">{out}</div>'


def colonies_facts():
    return (fact('Table', 'Measurements by group', 'suggested: whole numbers, so they could be counts', open_=True)
            + fact('Groups', 'siCtrl, siKRAS 1, siKRAS 2', 'found in the table: the names over the columns')
            + fact('One row is', '', '', need=True)
            + fact('Compare with', 'siCtrl', 'found in the table: the first column, named like a control')
            + fact('Values', 'Colonies in a well', 'found in the table: the name over the rows'))


def counts_or_groups():
    """A table of whole numbers with rows named in words: it could be measurements by group or counts, so the layout waits, as one row does."""
    lines = {'Groups side by side': ('This table: each cell line measured in each group.', True, 'Guess'),
             'Two things varied': ('Needs repeats side by side under each column.', False, ''),
             'X and Y': ('Needs numbers down the first column.', False, ''),
             'Time to an event': ('Needs a time and a column of 1 and 0.', False, ''),
             'Counts': (f'This table: how many fell in each box, {sum(sum(r[1:]) for r in COLONIES):,} in all.', True, '')}
    q = ('<div class="qbox" style="max-width:780px"><span class="h">What are these numbers?<span class="tagg">Guess</span></span>'
         + opt(True, 'A measurement of each sample: colonies in a well',
               'Each row is a cell line, measured in every group: the groups are compared as measurements (Groups side by side), each cell line with '
               'itself.')
         + opt(False, 'How many people or samples fell in each box',
               'Each number counts separate things sorted by row and column, as responders by treatment: tested as Counts.')
         + '<div class="brow"><span class="mu">Sandhill guesses the first because the columns are named like groups, with a control (siCtrl), not '
           'like outcomes (responded, did not). Only you know what the numbers are.</span><span class="grow"></span>' + btn('That Is Right', 'pri')
         + '</div></div>')
    grid = b.grid([(g, None) for g in CO_GROUPS], [[r[0]] + [str(v) for v in r[1:]] for r in COLONIES], [150, 96, 96, 96], 'colonies', sel=(0, 0),
                  row_head='Colonies in a well')
    main = ('<div class="gtitle">Your numbers</div>' + lay_cards(lines, 'Groups side by side')
            + '<div class="prose line1">9 whole numbers in 3 rows and 3 columns, the rows named in words: pasted. Whole numbers with rows named in words '
              'can be measurements or counts, so Sandhill asks before it picks.</div>'
            + grid + q)
    checks = (chk('warn', 'Whether these are measurements or counts decides the test, and only you know it. Answer it under the table.')
              + chk('ok', '9 whole numbers, none missing.')
              + chk('ok', 'siCtrl is named like a control: the other columns would be compared with it.'))
    notes = wq.notes_col(1, checks, 'the rows’ names. Named Exp 1 or Donor 1, the rows are samples and nothing is asked; named in words, as cell lines '
                         'are here, they could also be a counts table’s rows.')
    ft = foot('warn', 'Waiting for one answer: what the numbers are.', [btn('Compare Groups', 'off')])
    return explore('p5-counts-or-groups', 'Colonies after KRAS knock-down', 'Explore a Table · measurements by group · 3 groups, 3 cell lines · on This Mac',
                   [], facts_col([('colonies', True)], colonies_facts()), main, notes, ft,
                   [('skill', 'Guide', True, False), ('table', 'colonies', False, True)], h=b.H + 40)


# ================================================================ 3. A table read as X and Y, turned back into groups

VDOSE = ['0', '0.1', '1', '10']
VREP = [[98.4, 102.1, 99.5], [91.2, 95.4, 88.7], [62.5, 70.1, 58.9], [31.8, 40.2, 35.5]]


def table_kind_fact():
    body = ''.join(opt(on, t, d, off=off) for t, d, on, off in [
        ('X and Y', 'Found in the table: the first column only goes up. A curve through the doses.', True, False),
        ('Groups side by side', 'Each dose a group, its 3 repeats the samples, each dose compared with 0.', False, False),
        ('Two things varied', 'Needs two series, or repeats under each of two things.', False, True),
        ('Time to an event', 'Needs a time and a column of 1 and 0.', False, True),
        ('Counts', 'Needs whole numbers.', False, True)])
    return (fact('Table', 'X and Y', 'found in the table: the first column only goes up', open_=True)
            + f'<div class="factbody">{body}</div>'
            + fact('X', 'Cetuximab, µg/mL: a dose', 'found in the table: the first column')
            + fact('Y', 'Viability, % of untreated', 'you said')
            + fact('Each repeat is', 'One experiment', 'you said'))


def table_kind():
    """Every layout can be picked from the Table fact and the cards, the one read from the table marked so; Groups side by side always."""
    lines = {'Groups side by side': ('This table: each dose a group, compared with 0.', True, ''),
             'Two things varied': ('Needs two series, or repeats under each of two things.', False, ''),
             'X and Y': ('This table: a curve through 4 doses.', True, 'Found'),
             'Time to an event': ('Needs a time and a column of 1 and 0.', False, ''),
             'Counts': ('Needs whole numbers.', False, '')}
    series = [('Line CRC-07', None, ['Exp 1', 'Exp 2', 'Exp 3'], [[p2.num(v) for v in r] for r in VREP])]
    grid = p3.xy_grid('Cetuximab (µg/mL)', VDOSE, series, 'viability-4', colw=70, xw=150)
    main = ('<div class="gtitle">Your numbers</div>' + lay_cards(lines, 'X and Y')
            + '<div class="prose line1">12 numbers: 4 doses in the first column, then 3 repeats side by side. Read as X and Y because the first column '
              'only goes up. To compare each dose with 0 instead, pick Groups side by side: each row becomes a group.</div>'
            + grid
            + '<div class="look" style="max-width:780px"><b>Picked by hand</b><span>A layout picked here stays picked, and Sandhill says “you said” '
              'beside it. Picking X and Y again goes back to the curve.</span></div>')
    checks = (chk('ok', '12 numbers read, none missing.')
              + chk('ok', 'X goes up from 0 to 10 µg/mL in tenfold steps after 0: a dose.')
              + chk('ok', 'Groups side by side and X and Y both fit; the other three need what this table does not have, and say what.'))
    notes = wq.notes_col(0, checks, 'the number of doses. Four doses give a curve little to bend between; to ask which doses differ from untreated, '
                         'Groups side by side compares each with 0 (Dunnett’s).')
    ft = foot('ok', '4 doses, 3 experiments.', [btn('Fit a Curve', 'pri')])
    return explore('p5-table-kind', PROJECT, 'Explore a Table · X and Y · 4 doses, 3 repeats · on This Mac', [],
                   page_col('viability-4', False, table_kind_fact()).replace('<span class="pill">viability</span>',
                                                                             '<span class="pill">viability</span><span class="pill on">viability-4</span>'),
                   main, notes, ft, [('skill', 'Guide', True, False), ('table', 'viability-4', False, True)], h=b.H + 60)


# ================================================================ 4, 5. Freireich's trial in its pairs: the stratified log-rank test

FX = json.load(open(FIXTURE, encoding='utf-8'))['freireich']
PEOPLE = list(zip(FX['pair'], FX['time'], FX['event'], FX['group']))


def strat_logrank(people):
    """The log-rank sums inside each pair, added up (survdiff with strata(pair)): Placebo's observed and expected."""
    o = e = v = 0.0
    for pr in sorted({p for p, *_ in people}):
        inside = [(t, ev, g) for p, t, ev, g in people if p == pr]
        for t in sorted({t for t, ev, _ in inside if ev}):
            n1 = sum(1 for tt, _, g in inside if tt >= t and g == '6-MP')
            n2 = sum(1 for tt, _, g in inside if tt >= t and g == 'Placebo')
            d2 = sum(1 for tt, ev, g in inside if tt == t and ev and g == 'Placebo')
            dd = sum(1 for tt, ev, _ in inside if tt == t and ev)
            n = n1 + n2
            o += d2
            e += dd * n2 / n
            if n > 1:
                v += dd * (n1 / n) * (n2 / n) * (n - dd) / (n - 1)
    return (o - e) ** 2 / v, math.erfc(math.sqrt((o - e) ** 2 / v / 2))


def strat_cox(people):
    """Cox's model for Placebo against 6-MP, stratified by pair, Efron's ties: the hazard ratio and its 95% interval."""
    strata = {}
    for p, t, ev, g in people:
        strata.setdefault(p, []).append((t, ev, 1 if g == 'Placebo' else 0))

    def ll(beta):
        s = 0.0
        for d in strata.values():
            for t in sorted({x for x, e, _ in d if e}):
                rr = [z for x, _, z in d if x >= t]
                dd = [z for x, e, z in d if x == t and e]
                k, sr, sdd = len(dd), sum(math.exp(beta * z) for z in rr), sum(math.exp(beta * z) for z in dd)
                s += sum(beta * z for z in dd) - sum(math.log(sr - j / k * sdd) for j in range(k))
        return s
    beta = 0.0
    for _ in range(60):
        h = 1e-5
        g = (ll(beta + h) - ll(beta - h)) / (2 * h)
        hh = (ll(beta + h) - 2 * ll(beta) + ll(beta - h)) / h ** 2
        beta -= g / hh
    se = math.sqrt(-1 / ((ll(beta + 1e-4) - 2 * ll(beta) + ll(beta - 1e-4)) / 1e-8))
    return math.exp(beta), math.exp(beta - Z * se), math.exp(beta + Z * se)


S_CHI, S_P = strat_logrank(PEOPLE)
S_HR = strat_cox(PEOPLE)
assert abs(S_CHI - FX['stratified']['chisq']) < 0.05 and abs(S_P - FX['stratified']['p']) < 0.0005, (S_CHI, S_P)
assert abs(S_HR[0] - 6.0) < 1e-3 and abs(S_HR[1] - 1.767396) < 1e-3 and abs(S_HR[2] - 20.36895) < 0.01, S_HR  # R's coxph(... + strata(pair))


def first_in_pair():
    """In how many pairs each treatment's person relapsed first (the other still followed then)."""
    pl = mp = 0
    for pr in sorted({p for p, *_ in PEOPLE}):
        a = {g: (t, ev) for p, t, ev, g in PEOPLE if p == pr}
        (tp, ep), (tm, em) = a['Placebo'], a['6-MP']
        if ep and (tp < tm or (tp == tm and not em)):
            pl += 1
        elif em and (tm < tp or (tm == tp and not ep)):
            mp += 1
    return pl, mp


PL_FIRST, MP_FIRST = first_in_pair()
assert abs(PL_FIRST / MP_FIRST - S_HR[0]) < 1e-3, (PL_FIRST, MP_FIRST)
REMISSION = 'Remission after leukaemia'
RTABS = [('skill', 'Guide', True, False), ('table', 'remission', False, True)]


def pairs_grid(rows=12, narrow=False):
    """The table as typed: the pair first (each number twice, one person on each treatment), then the weeks, the event and the treatment."""
    data = [[str(p), str(t), str(e), g] for p, t, e, g in PEOPLE[:rows]]
    widths = [48, 62, 76, 84] if narrow else [56, 70, 76, 92]
    return b.grid([('Weeks', None), ('Relapsed', None), ('Treatment', None)], data, widths, 'remission', extra_row=False, extra_col=not narrow,
                  row_head='Pair')


def pairs_facts():
    return (fact('Table', 'Time to an event', 'found in the table: a time, a column of 1 and 0, and a column of words')
            + fact('Time', 'Weeks in remission', 'found in the table: the column named Weeks')
            + fact('Event', 'Relapsed: 1 = relapsed, 0 = still in remission when last seen', 'you said')
            + fact('Groups', 'Treatment: 6-MP, Placebo', 'found in the table: the column of words')
            + fact('Matched by', 'Pair: 21 pairs, one person on each treatment', 'found in the table: the column named Pair, each number twice, once in each group')
            + fact('One row is', 'One person', 'found in the table: one time and one treatment a row'))


def survival_pairs():
    """Freireich's trial as it was run, in matched pairs: the log-rank test and Cox's model inside each pair."""
    hr, h0, h1 = S_HR
    sent = (f'<span class="line1 sent">Inside each pair, the person on placebo relapsed {sig(hr)} times as fast as the one on 6-MP (hazard ratio '
            f'{sig(hr)}, 95% interval {sig(h0)} to {sig(h1)}; log-rank stratified by pair, {pword(S_P)}): in {PL_FIRST} of the 21 pairs the person on '
            f'placebo relapsed first, in {MP_FIRST} the one on 6-MP.</span>')
    mtab = table(['', 'People', 'Relapsed', 'Still in remission', 'Median weeks', '95% interval'],
                 [(g, '21', str(p4.EVENTS[g]), str(21 - p4.EVENTS[g]), str(p4.MED[g][0]), f'{p4.weeks(p4.MED[g][1])} to {p4.weeks(p4.MED[g][2])}')
                  for g in p4.ARMS], [90, 70, 80, 130, 110, 130], 'tight', align=['', 'r', 'r', 'r', 'r', 'r'])
    ctab = table(['Compared, inside each pair', 'Placebo against 6-MP', '95% interval', 'p (log-rank, by pair)'],
                 [('Hazard ratio', sig(hr, 3), f'{sig(h0, 3)} to {sig(h1, 3)}', fp(S_P))], [190, 170, 130, 160], 'tight', align=['', 'r', 'r', 'r'])
    main = ('<div class="gtitle">Compare survival</div>'
            '<div class="prose line1">42 people in 21 pairs, one row each: how long each stayed in remission, by treatment. Each pair had one person on '
            'each treatment, so the two are compared inside each pair: the log-rank test stratified by pair, and Cox’s model by pair.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>Log-rank, stratified by pair</b><span class="mu">the hazard ratio '
            f'from Cox’s model by pair</span>{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{p4.wide(p4.survival_figure(), "Still in remission by treatment", 470, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">{pairs_grid(rows=9, narrow=True)}'
            '<span class="mu">Rows 10 to 42 below.</span></div></div>'
            + mtab + ctab)
    checks = (chk('ok', '21 pairs, each with one person on each treatment: the people are compared inside their pair.')
              + chk('ok', f'Not counting the pairs, the log-rank test gives {sig(p4.LR_CHI, 3)} ({pword(p4.LR_P)}) and the hazard ratio {sig(p4.HR[0])} '
                    f'({sig(p4.HR[1])} to {sig(p4.HR[2])}). The trial matched its people in pairs, so the answer by pair is the one to report.')
              + chk('ok', f'Every pair says which relapsed first: in each, one relapsed while the other was still followed '
                    f'({PL_FIRST} the one on placebo, {MP_FIRST} the one on 6-MP).' if PL_FIRST + MP_FIRST == 21 else
                    f'{21 - PL_FIRST - MP_FIRST} pairs say nothing about which relapsed first.')
              + chk('ok', 'The curves part early and do not cross, so one hazard ratio describes them.'))
    notes = wq.notes_col(0, checks, f'the hazard ratio’s interval ({sig(h0)} to {sig(h1)}). Inside a pair only the order counts, which '
                         f'relapsed first ({PL_FIRST} pairs one way, {MP_FIRST} the other), not by how many weeks; so it is wider than the '
                         f'{sig(p4.HR[1])} to {sig(p4.HR[2])} from all 42 people’s weeks.')
    ft = foot('ok', '2 groups, 21 pairs, 30 relapses.', [btn('Change…'), btn('Script and Methods…')])
    return explore('p5-survival-pairs', REMISSION, 'Explore a Table · time to an event · 42 people in 21 pairs, 30 relapses · on This Mac', [],
                   facts_col([('remission', True)], pairs_facts()), main, notes, ft, RTABS, h=b.H + 40)


def pairs_choose():
    """Change… with the pairs found: the stratified log-rank test suggested, the plain one beside it."""
    main = ('<div class="gtitle">Compare survival: the test</div>'
            '<div class="prose line1">Sandhill picks the test from the groups, the event and how the people were matched. The others that fit are under '
            'it, each with when to use it.</div>'
            f'<div class="frow"><span class="lbl">Hazard ratio</span>{pills(["From Cox’s model", "Mantel–Haenszel"], 0)}'
            '<span class="mu">Both inside each pair, as the test.</span></div>'
            f'<div class="frow"><span class="lbl">Three or more</span>{pills(["All at once, then each pair (Holm’s)", "All at once only"], 0)}'
            '<span class="mu">Two groups here: one test.</span></div>'
            '<div class="sug" style="max-width:780px"><span class="h">Log-rank, stratified by pair<span class="tagg">Suggested</span></span>'
            '<ul><li>Each pair has one person on each treatment: the test compares them inside each pair, as the trial was designed.</li>'
            '<li>The curves do not cross, which is what the log-rank test and one hazard ratio assume.</li>'
            '<li>12 people still in remission when last seen count until then; nobody is dropped.</li></ul></div>'
            '<div class="sub">Other tests that fit</div>'
            + opt(False, 'Log-rank, not by pair', 'Treats the 42 people as unmatched. For a table whose Pair column only numbers the rows, not a '
                  'matching made before treatment.')
            + opt(False, 'Gehan–Breslow–Wilcoxon, by pair', 'Weighs the early weeks more, when more people are still followed; inside each pair.')
            + '<div class="sub">Tests that do not fit, and why</div>'
            + opt(False, 'Log-rank for trend', 'For three groups or more in an order (doses, stages); here two treatments.', off=True)
            + opt(False, 'A paired t-test or Wilcoxon on the weeks', 'It drops or miscounts the 12 people still in remission when last seen.', off=True))
    notes = ('<div class="look"><b>How Sandhill chose</b><span>From What we know: the time, the event and what it says, two groups, and Matched by: '
             'Pair, one person on each treatment.</span></div>'
             '<div class="look" style="margin-top:8px"><b>Matched by</b><span>A column named Pair, Block, Hospital or Centre, or one you pick, '
             'whose every value holds people of more than one group. Without it, the stratified test stays greyed, as today.</span></div>'
             '<div class="look" style="margin-top:8px"><b>The words</b><span>Stratified: worked out inside each pair, then added up, so a pair that '
             'started sicker is compared only with itself.</span></div>')
    ft = foot('ring', 'Nothing changes until you choose.', [btn('Cancel'), btn('Use This Test', 'pri')])
    return explore('p5-pairs-choose', REMISSION, 'Explore a Table · time to an event · 42 people in 21 pairs, 30 relapses · on This Mac', [],
                   facts_col([('remission', True)], pairs_facts()), main, notes, ft, RTABS, h=b.H + 40)


def drawings():
    return [
        ('p5-figure-page', 'A figure page: four panels at 183 mm', figure_page(),
         'The session’s figures on a page at a journal’s width, lettered a to d, each drawn again at its place’s size so every word is 7 pt and each '
         'letter 8 pt (the plan’s check). The lines under the figures move to the legend. Save… and Script and Methods… as for any figure.'),
        ('p5-counts-or-groups', 'Measurements or counts? Asked, not taken', counts_or_groups(),
         'Whole numbers with rows named in words were read as counts without a word (phase 4). Now the layout waits as one row does, with a guess; '
         'every layout card says what it would make of this table.'),
        ('p5-table-kind', 'A table read as X and Y, turned into groups', table_kind(),
         'Every layout can be picked from the Table fact and the cards, the one read from the table marked Found; Groups side by side always. '
         'Here each dose would become a group, compared with 0.'),
        ('p5-survival-pairs', 'Survival in matched pairs', survival_pairs(),
         'Freireich’s trial as it was run, in 21 pairs: a column named Pair is found as Matched by, and the log-rank test and Cox’s model work inside '
         'each pair (10.7, p = 0.001; hazard ratio 6.0, as R’s survival).'),
        ('p5-pairs-choose', 'Change… with the pairs found', pairs_choose(),
         'The stratified log-rank test, greyed in phase 4 for want of a pair column, is now suggested when one is found; the plain test is beside it.'),
    ]


CSS = p4.CSS + r'''
  .pagebed { background: var(--chrome); border: .5px solid var(--hair); border-radius: 12px; padding: 16px; display: flex; flex-direction: column;
    align-items: flex-start; gap: 8px; max-width: 760px; }
  .pagesheet { background: #fff; box-shadow: 0 1px 4px rgba(0,0,0,.25); line-height: 0; }
  .pagefig { display: block; }
  .grip { display: inline-flex; vertical-align: middle; margin-right: 6px; }
  .lay .here { color: var(--text); }
  .lay.cant { opacity: .5; }
  .lay .tagg { margin-left: 6px; }
  .factbody { display: flex; flex-direction: column; gap: 2px; padding: 2px 0 6px 12px; }
  .factbody .opt b { font-weight: 400; }
  .factbody .opt .t span { font-size: 11px; line-height: 14px; }
'''


def write_drawings():
    figs = ''.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in wq.SYMS.items())
    head = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Statistics and graphs, phase 5: panels, and what was left</title>
<style>{CSS}
</style>
</head>
<body>
<!-- Phase 5's changed screens, for docs/design/stats-graphs-plan.md. Not a
     Live page. Each mockup at its real size, Interface size 14, Glass off:
     dark on .sh, light under [data-gx-theme=light]. #<id>-light or
     #<id>-dark shows one alone. Freireich's trial is real and public; the
     organoids, colonies and patients are made up, from human patients and
     cell lines; phase5.py makes this file. -->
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
    out = os.path.join(HERE, 'phase5-drawings.html')
    open(out, 'w', encoding='utf-8').write(head)
    print('wrote', out, len(head))


def write_pngs(only=None):
    mine = os.path.join(HERE, 'phase5-drawings.html')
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
    print('pairs: stratified log-rank', round(S_CHI, 2), 'p', round(S_P, 5), 'HR', [round(v, 4) for v in S_HR], 'first', PL_FIRST, MP_FIRST)
    print('pfs: log-rank', round(P_CHI, 2), 'p', P_P, 'HR', [round(v, 3) for v in P_HR])
    print('ki67: t', round(KI_T, 3), 'p', KI_P, 'IC50s', {s: round(v, 3) for s, v in VIC50.items()})
    write_drawings()
    if '--png' in sys.argv:
        only = [a for a in sys.argv[1:] if not a.startswith('--')]
        write_pngs(only or None)
