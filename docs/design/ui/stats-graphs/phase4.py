"""Phase 4 of docs/design/stats-graphs-plan.md: Time to an event, and Counts, drawn before it is built (Q1191).

Writes, beside this file:

- phase4-drawings.html: the screens phase 4 adds, at their real size, dark by
  default and light under [data-gx-theme=light]; #<id>-light or #<id>-dark
  shows one alone;
- with --png, p4-<id>-light.png and p4-<id>-dark.png, made by the headless
  Chromium named in CHROME with a fresh profile folder under PROFILES (a mock
  keychain and the basic password store), as phase3.py makes its own.

Run it with a plain interpreter: /usr/bin/python3 -I phase4.py

It draws with phase3.py's, phase2.py's, build.py's and the western-qpcr
drawings' pieces. Every number shown is worked out here:

- Freireich's 6-MP trial (Freireich et al. 1963; the plan's known answer
  [K8]): 42 people with acute leukaemia in remission, 21 given
  6-mercaptopurine and 21 a placebo, the weeks each stayed in remission and
  whether they relapsed. Kaplan-Meier curves with Greenwood's variance, the
  log-rank test, the hazard ratio from Cox's model (Efron's ties), and each
  median with its interval (log scale, as R's survfit). The published
  answers are met: log-rank 16.8, p = 4e-05; hazard ratio 4.817 (2.147 to
  10.81). The patients' numbers are the rows' order here, not the trial's.
- Made-up counts on human patient-derived organoids (each line from one
  patient): responses to cetuximab by KRAS (a two-by-two table: Fisher's
  exact test, its conditional odds ratio and exact interval, the risk ratio,
  the two shares with Wilson's intervals and their difference with
  Newcombe's); and responses by tumour stage (three rows: chi-square, then
  Fisher's exact test because one box expects fewer than 5, then each pair
  with Holm's).
"""

import importlib.util
import itertools
import math
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location('stats_phase3', os.path.join(HERE, 'phase3.py'))
p3 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(p3)
p2, b, wq = p3.p2, p3.b, p3.wq
ic, btn, table, chk, foot, figure, cell = wq.ic, wq.btn, wq.table, wq.chk, wq.foot, wq.figure, wq.cell
fact, facts_col, explore, opt, pills = b.fact, b.facts_col, b.explore, b.opt, b.pills
frame, ytick, ylab, xlab, fig_frame = wq.frame, wq.ytick, wq.ylab, wq.xlab, wq.fig_frame
sig, fp, pword, NPG = p3.sig, p2.fp, p2.pword, p3.NPG
Z = 1.959964


def wide(svg, name, width, extra=''):
    """A figure cell holding a figure of its own shape, as phase 3's curves."""
    return f'<div class="cell" style="width:{width}px"><div class="widefig">{svg}</div><div class="cname"><span>{name}</span>{extra}</div></div>'


def lays(on):
    """The layout cards, the one in use picked."""
    items = [
        ('Groups side by side', 'One column for each group, one row for each sample or experiment.'),
        ('Two things varied', 'Rows are one thing, columns the other, with repeats side by side.'),
        ('X and Y', 'A dose, a time or another measure in the first column, then each series with its repeats side by side.'),
        ('Time to an event', 'One row for each person: the time, whether the event happened, and the group.'),
        ('Counts', 'How many fell in each box, such as responders and non-responders by treatment.')]
    return '<div class="lays">' + ''.join(f'<div class="lay{" on" if t == on else ""}"><b>{t}</b><span>{d}</span></div>' for t, d in items) + '</div>'


# ================================================================ 1, 2, 3. Freireich's 6-MP trial: the table, the curves, Change…

MP = [(6, 1), (6, 1), (6, 1), (6, 0), (7, 1), (9, 0), (10, 1), (10, 0), (11, 0), (13, 1), (16, 1), (17, 0), (19, 0), (20, 0), (22, 1),
      (23, 1), (25, 0), (32, 0), (32, 0), (34, 0), (35, 0)]
PL = [(t, 1) for t in [1, 1, 2, 2, 3, 4, 4, 5, 5, 8, 8, 8, 8, 11, 11, 12, 12, 15, 17, 22, 23]]
ARMS = {'6-MP': MP, 'Placebo': PL}
COL = {'6-MP': NPG[0], 'Placebo': NPG[1]}


def km(d):
    """Kaplan–Meier: (time, survival, Greenwood's sum) at each event time."""
    s, gw, out = 1.0, 0.0, [(0, 1.0, 0.0)]
    for t in sorted({x for x, e in d if e}):
        n = sum(1 for x, _ in d if x >= t)
        k = sum(1 for x, e in d if x == t and e)
        s *= 1 - k / n
        if n > k:
            gw += k / (n * (n - k))
        out.append((t, s, gw))
    return out


def median(c):
    """The median, and its 95% interval from the log-scale limits (None: not reached)."""
    m = next((t for t, s, _ in c if s <= 0.5 + 1e-12), None)
    lo = hi = None
    for t, s, g in c:
        up = s * math.exp(Z * math.sqrt(g)) if s > 0 else 0
        dn = s * math.exp(-Z * math.sqrt(g)) if s > 0 else 0
        if hi is None and up <= 0.5:
            hi = t
        if lo is None and dn <= 0.5:
            lo = t
    return m, lo, hi


def logrank(a, b_):
    o = e = v = 0
    for t in sorted({x for x, ev in a + b_ if ev}):
        n1, n2 = sum(1 for x, _ in a if x >= t), sum(1 for x, _ in b_ if x >= t)
        d1, d2 = sum(1 for x, ev in a if x == t and ev), sum(1 for x, ev in b_ if x == t and ev)
        n, dd = n1 + n2, d1 + d2
        o += d2
        e += dd * n2 / n
        if n > 1:
            v += dd * (n1 / n) * (n2 / n) * (n - dd) / (n - 1)
    chi = (o - e) ** 2 / v
    return chi, math.erfc(math.sqrt(chi / 2))


def cox(a, b_):
    """Cox's model for one group against the other, Efron's ties: the hazard ratio with its 95% interval."""
    data = [(t, e, 0) for t, e in a] + [(t, e, 1) for t, e in b_]

    def ll(beta):
        s = 0
        for t in sorted({x for x, e, _ in data if e}):
            rr = [z for x, _, z in data if x >= t]
            dd = [z for x, e, z in data if x == t and e]
            k, sr, sd_ = len(dd), sum(math.exp(beta * z) for z in rr), sum(math.exp(beta * z) for z in dd)
            s += sum(beta * z for z in dd) - sum(math.log(sr - j / k * sd_) for j in range(k))
        return s
    beta = 0.0
    for _ in range(60):
        h = 1e-5
        g = (ll(beta + h) - ll(beta - h)) / (2 * h)
        hh = (ll(beta + h) - 2 * ll(beta) + ll(beta - h)) / h ** 2
        beta -= g / hh
    se = math.sqrt(-1 / ((ll(beta + 1e-4) - 2 * ll(beta) + ll(beta - 1e-4)) / 1e-8))
    return math.exp(beta), math.exp(beta - Z * se), math.exp(beta + Z * se)


KM = {g: km(d) for g, d in ARMS.items()}
MED = {g: median(KM[g]) for g in ARMS}
LR_CHI, LR_P = logrank(MP, PL)
HR = cox(MP, PL)
assert abs(LR_CHI - 16.79) < 0.01 and abs(HR[0] - 4.817) < 0.001 and abs(HR[1] - 2.147) < 0.001 and abs(HR[2] - 10.81) < 0.01, (LR_CHI, HR)
EVENTS = {g: sum(e for _, e in d) for g, d in ARMS.items()}
ROWS = [p for pair in zip(MP, PL) for p in pair]  # one person each, the two arms in turn
ARM_OF = [g for _ in MP for g in ARMS]
PROJECT = 'Remission after leukaemia'
TABS = [('skill', 'Guide', True, False), ('table', 'remission', False, True)]


def remission_grid(rows=12, sel=None, narrow=False):
    data = [[f'Patient {i + 1}', str(t), str(e), ARM_OF[i]] for i, (t, e) in enumerate(ROWS[:rows])]
    widths = [76, 58, 70, 84] if narrow else [86, 70, 76, 92]
    return b.grid([('Weeks', None), ('Relapsed', None), ('Treatment', None)], data, widths, 'remission', sel=sel, extra_row=False,
                  extra_col=not narrow)


def remission_facts(state):
    ev = fact('Event', 'Relapsed: 1 = relapsed, 0 = still in remission when last seen', 'Guess' if state == 'ask' else 'you said', open_=state == 'ask')
    return (fact('Table', 'Time to an event', 'found in the table: a time, a column of 1 and 0, and a column of words')
            + fact('Time', 'Weeks in remission', 'found in the table: the first column of numbers')
            + ev
            + fact('Groups', 'Treatment: 6-MP, Placebo', 'found in the table: the column of words')
            + fact('One row is', 'One person', 'found in the table: each patient once'))


def survival_table():
    """Time to an event, pasted: one row a person, the time, the event and the group; what the event column says waits."""
    q = ('<div class="qbox" style="max-width:780px"><span class="h">What does Relapsed say?<span class="tagg">Guess</span></span>'
         + opt(True, '1: relapsed. 0: still in remission when last seen',
               'A 0 is a person followed for that many weeks without relapsing: they count until then, then drop out of the curve (a tick on it).')
         + opt(False, '1: still in remission when last seen. 0: relapsed',
               'The other way round, as some trials write it.')
         + '<div class="brow"><span class="mu">Sandhill guesses the first because the column is named for the event and holds only 1 and 0. Only you know '
           'which way your table writes it, and the other way round turns the answer over.</span>'
         + '<span class="grow"></span>' + btn('That Is Right', 'pri') + '</div></div>')
    main = ('<div class="gtitle">Your numbers</div>' + lays('Time to an event')
            + '<div class="prose line1">42 rows, one person each: how many weeks they stayed in remission, whether they relapsed, and which treatment '
              'they had.</div>'
            + '<div style="display:flex;flex-direction:column;gap:6px">' + remission_grid(sel=(3, 1))
            + '<span class="mu">Rows 13 to 42 below.</span></div>' + q)
    checks = (chk('warn', 'Which value of Relapsed means it happened decides the whole answer, and only you know it. Answer it under the table.')
              + chk('ok', '42 people, none missing a time or a group.')
              + chk('ok', 'Weeks is the time: every value is a whole number of weeks, 1 to 35.')
              + chk('ok', 'Treatment has two groups, 21 people each.'))
    notes = wq.notes_col(1, checks, 'the people with a 0. They were still in remission when last seen, not cured: the curve counts them until then, '
                         'which a test of the weeks alone cannot do.')
    ft = foot('warn', 'Waiting for one answer: what Relapsed says.', [btn('Compare Survival', 'off')])
    return explore('p4-survival-table', PROJECT, 'Explore a Table · time to an event · 42 people, 2 groups · on This Mac', [],
                   facts_col([('remission', True)], remission_facts('ask')), main, notes, ft, TABS, h=b.H + 60)


def survival_figure(w=470, h=400):
    x0, x1, y0, y1 = 70, w - 20, 44, h - 140
    tmax = 36

    def xx(t):
        return x0 + t / tmax * (x1 - x0)

    def yy(s):
        return y1 - s * (y1 - y0)
    out = [frame(x0, y0, x1, y1)] + [ytick(x0, yy(k / 100), f'{k}') for k in range(0, 101, 25)]
    out.append(ylab('Still in remission (%)', x0, y0, y1, 44))
    for t in range(0, 36, 5):
        out.append(f'<line x1="{xx(t):.1f}" x2="{xx(t):.1f}" y1="{y1}" y2="{y1 + 4}" stroke="#000" stroke-width=".8"/>')
        out.append(xlab(xx(t), y1, str(t)))
    out.append(f'<text x="{(x0 + x1) / 2}" y="{y1 + 34}" font-size="12" fill="#000" text-anchor="middle">Weeks</text>')
    for g, d in ARMS.items():
        c, col = KM[g], COL[g]
        pts, prev = [], 1.0
        for t, s, _ in c:
            pts.append(f'{xx(t):.1f},{yy(prev):.1f}')
            pts.append(f'{xx(t):.1f},{yy(s):.1f}')
            prev = s
        last = max(x for x, _ in d)
        pts.append(f'{xx(last):.1f},{yy(prev):.1f}')
        out.append(f'<polyline points="{" ".join(pts)}" fill="none" stroke="{col}" stroke-width="1.6"/>')
        for t in sorted({x for x, e in d if not e}):
            s = min([1.0] + [s for tt, s, _ in c if tt <= t])
            out.append(f'<line x1="{xx(t):.1f}" x2="{xx(t):.1f}" y1="{yy(s) - 4:.1f}" y2="{yy(s) + 4:.1f}" stroke="{col}" stroke-width="1.2"/>')
    out.append(legend(x1 - 160, 30, list(ARMS)))
    # The numbers still followed, under the axis.
    ty = y1 + 58
    out.append(f'<text x="{x0 - 60}" y="{ty}" font-size="10.5" fill="#000">Number at risk</text>')
    for i, (g, d) in enumerate(ARMS.items()):
        yy_ = ty + 16 + i * 15
        out.append(f'<text x="{x0 - 60}" y="{yy_}" font-size="10.5" fill="{COL[g]}">{g}</text>')
        for t in range(0, 36, 10):
            out.append(f'<text x="{xx(t):.1f}" y="{yy_}" font-size="10.5" fill="#000" text-anchor="middle">{sum(1 for x, _ in d if x >= t)}</text>')
    out.append(f'<text x="{w / 2}" y="{h - 12}" font-size="9.5" fill="#000" text-anchor="middle">Steps: Kaplan–Meier. Ticks: still in remission when '
               'last seen. Under the axis: the people still followed.</text>')
    return fig_frame(''.join(out), w, h)


def legend(x, y, names):
    out, at = [], x
    for g in names:
        out.append(f'<line x1="{at}" x2="{at + 14}" y1="{y - 4}" y2="{y - 4}" stroke="{COL[g]}" stroke-width="1.8"/>'
                   f'<text x="{at + 18}" y="{y}" font-size="10.5" fill="#000">{g}</text>')
        at += 30 + len(g) * 6.2
    return ''.join(out)


def weeks(v):
    return 'not reached' if v is None else f'{v}'


def survival_curves():
    """Two groups' curves, the log-rank test, the medians and the hazard ratio, as the Guides say them."""
    hr, h0, h1 = HR
    mp, pl = MED['6-MP'], MED['Placebo']
    sent = (f'<span class="line1 sent">People on placebo relapsed {sig(hr)} times as fast as those on 6-MP (hazard ratio {sig(hr)}, 95% interval '
            f'{sig(h0)} to {sig(h1)}; log-rank {pword(LR_P)}): half had relapsed by {pl[0]} weeks on placebo, by {mp[0]} weeks on 6-MP.</span>')
    mtab = table(['', 'People', 'Relapsed', 'Still in remission', 'Median weeks', '95% interval'],
                 [(g, '21', str(EVENTS[g]), str(21 - EVENTS[g]), str(MED[g][0]), f'{weeks(MED[g][1])} to {weeks(MED[g][2])}') for g in ARMS],
                 [90, 70, 80, 130, 110, 130], 'tight', align=['', 'r', 'r', 'r', 'r', 'r'])
    ctab = table(['Compared', 'Placebo against 6-MP', '95% interval', 'p (log-rank)'],
                 [('Hazard ratio', f'{sig(hr, 3)}', f'{sig(h0, 3)} to {sig(h1, 3)}', fp(LR_P))], [110, 170, 130, 150], 'tight', align=['', 'r', 'r', 'r'])
    main = ('<div class="gtitle">Compare survival</div>'
            '<div class="prose line1">42 people, one row each: how long each stayed in remission, by treatment. A Kaplan–Meier curve for each treatment, '
            'the two compared by the log-rank test.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>Log-rank</b><span class="mu">the hazard ratio from Cox’s model</span>'
            f'{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{wide(survival_figure(), "Remission by treatment", 470, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">{remission_grid(rows=9, narrow=True)}'
            '<span class="mu">Rows 10 to 42 below.</span></div></div>'
            + mtab + ctab)
    checks = (chk('ok', f'{EVENTS["6-MP"] + EVENTS["Placebo"]} relapses, {EVENTS["6-MP"]} and {EVENTS["Placebo"]}: enough for the test and the hazard '
                  'ratio (a warning under 10 in a group).')
              + chk('ok', f'{21 - EVENTS["6-MP"]} people on 6-MP were still in remission when last seen (the ticks): each counts until then.')
              + chk('ok', 'The curves part early and do not cross, so one hazard ratio describes them.')
              + chk('ok', f'6-MP’s median has no upper limit: its curve never falls below half inside the {max(x for x, _ in MP)} weeks followed.')
              + chk('ok', 'Each person is one row and one treatment: the groups share no one.'))
    notes = wq.notes_col(0, checks, 'the tail of 6-MP’s curve. Few people are still followed there (4 at 30 weeks), so each step is large and the '
                         'curve’s end is the least sure part.')
    ft = foot('ok', '2 groups, 42 people, 30 relapses.', [btn('Change…'), btn('Script and Methods…')])
    return explore('p4-survival-curves', PROJECT, 'Explore a Table · time to an event · 42 people, 2 groups, 30 relapses · on This Mac', [],
                   facts_col([('remission', True)], remission_facts('done')), main, notes, ft, TABS, h=b.H + 40)


def survival_choose():
    """Change… for survival: the test, the hazard ratio, and with three groups or more how they are compared."""
    main = ('<div class="gtitle">Compare survival: the test</div>'
            '<div class="prose line1">Sandhill picks the test from the groups and the event. The others that fit are under it, each with when to use '
            'it.</div>'
            f'<div class="frow"><span class="lbl">Hazard ratio</span>{pills(["From Cox’s model", "Mantel–Haenszel"], 0)}'
            '<span class="mu">Cox’s is R’s survival package’s; Mantel–Haenszel’s is what Prism shows first. They differ a little.</span></div>'
            f'<div class="frow"><span class="lbl">Three or more</span>{pills(["All at once, then each pair (Holm’s)", "All at once only"], 0)}'
            '<span class="mu">Two groups here: one test.</span></div>'
            '<div class="sug" style="max-width:780px"><span class="h">Log-rank<span class="tagg">Suggested</span></span>'
            '<ul><li>Two groups, each person in one: the log-rank test compares the whole curves, weighing every week alike.</li>'
            '<li>The curves do not cross, which is what the log-rank test and one hazard ratio assume.</li>'
            '<li>12 people still in remission when last seen count until then; nobody is dropped.</li></ul></div>'
            '<div class="sub">Other tests that fit</div>'
            + opt(False, 'Gehan–Breslow–Wilcoxon', 'Weighs the early weeks more, when more people are still followed. For curves that part early and come '
                  'together later.')
            + opt(False, 'Log-rank, stratified', 'For people matched in pairs or blocks (by hospital, by risk), compared inside each; needs a column '
                  'that says the pair.')
            + '<div class="sub">Tests that do not fit, and why</div>'
            + opt(False, 'Log-rank for trend', 'For three groups or more in an order (doses, stages); here two treatments.', off=True)
            + opt(False, 'A t-test or Mann–Whitney on the weeks', 'It drops or miscounts the 12 people still in remission when last seen.', off=True)
            + opt(False, 'Fisher’s exact test on who relapsed', 'It ignores when: relapsing at week 1 and at week 30 count the same.', off=True))
    notes = ('<div class="look"><b>How Sandhill chose</b><span>From What we know: the time, the event and what it says, two groups, and one row a '
             'person.</span></div>'
             '<div class="look" style="margin-top:8px"><b>Nothing to install</b><span>The survival package comes in the Statistics kit (Q1084).</span></div>'
             '<div class="look" style="margin-top:8px"><b>The words</b><span>Hazard ratio: how many times as fast the event happens in one group as in the '
             'other, at any week. Median: the week by which half have had the event. A tick: someone still without it when last seen.</span></div>')
    ft = foot('ring', 'Nothing changes until you choose.', [btn('Cancel'), btn('Use This Test', 'pri')])
    return explore('p4-survival-choose', PROJECT, 'Explore a Table · time to an event · 42 people, 2 groups, 30 relapses · on This Mac', [],
                   facts_col([('remission', True)], remission_facts('done')), main, notes, ft, TABS, h=b.H + 60)


# ================================================================ 4, 5. Counts: organoids' response to cetuximab by KRAS

def fisher2(a, b_, c, d):
    """Fisher's exact test on a two-by-two table: two-sided p, the conditional odds ratio and its exact 95% interval (as R's fisher.test)."""
    m, n, k = a + b_, c + d, a + c
    lo, hi = max(0, k - n), min(k, m)
    pr = {x: math.comb(m, x) * math.comb(n, k - x) / math.comb(m + n, k) for x in range(lo, hi + 1)}
    p = sum(v for v in pr.values() if v <= pr[a] * (1 + 1e-7))

    def nc(psi):
        w = {x: math.comb(m, x) * math.comb(n, k - x) * psi ** x for x in range(lo, hi + 1)}
        s = sum(w.values())
        return {x: v / s for x, v in w.items()}

    def solve(f, target):
        l_, h_ = -20.0, 20.0
        for _ in range(200):
            mid = (l_ + h_) / 2
            if f(math.exp(mid)) < target:
                l_ = mid
            else:
                h_ = mid
        return math.exp((l_ + h_) / 2)
    mle = solve(lambda psi: sum(x * v for x, v in nc(psi).items()), a)
    upper = solve(lambda psi: -sum(v for x, v in nc(psi).items() if x <= a), -0.025)
    lower = solve(lambda psi: sum(v for x, v in nc(psi).items() if x >= a), 0.025)
    return p, mle, lower, upper


def wilson(x, n):
    p = x / n
    den = 1 + Z * Z / n
    c = (p + Z * Z / (2 * n)) / den
    h = Z * math.sqrt(p * (1 - p) / n + Z * Z / (4 * n * n)) / den
    return c - h, c + h


assert abs(fisher2(3, 1, 1, 3)[1] - 6.40832) < 1e-4  # the lady tasting tea (the plan's known answer [K2])
KRAS = [('KRAS wild-type', 11, 5), ('KRAS mutant', 2, 12)]
(_, A, B), (_, C, D) = KRAS
F_P, OR, OR0, OR1 = fisher2(A, B, C, D)
P1, P2 = A / (A + B), C / (C + D)
W1, W2 = wilson(A, A + B), wilson(C, C + D)
DIFF = (P1 - P2, P1 - P2 - math.sqrt((P1 - W1[0]) ** 2 + (W2[1] - P2) ** 2), P1 - P2 + math.sqrt((W1[1] - P1) ** 2 + (P2 - W2[0]) ** 2))
_se = math.sqrt(1 / A - 1 / (A + B) + 1 / C - 1 / (C + D))
RR = (P1 / P2, P1 / P2 * math.exp(-Z * _se), P1 / P2 * math.exp(Z * _se))
CPROJECT = 'Organoids and cetuximab'
CTABS = [('skill', 'Guide', True, False), ('table', 'cetuximab', False, True)]


def pct(v):
    return f'{round(v * 100)}%'


def counts_grid(rows, name, head, sel=None, narrow=False):
    return b.grid([(h, None) for h in head], [[r[0]] + [str(v) for v in r[1:]] for r in rows], [114, 90, 118] if narrow else [118] + [124] * len(head), name, sel=sel,
                  extra_row=False, extra_col=not narrow)


def kras_facts(state):
    each = fact('Each count is', 'One person’s organoid line', 'Guess' if state == 'ask' else 'you said', open_=state == 'ask')
    return (fact('Table', 'Counts', 'found in the table: whole numbers, a word over each column')
            + fact('Rows', 'KRAS: wild-type, mutant', 'found in the table: the rows’ names')
            + fact('Columns', 'Cetuximab: responded, did not respond', 'found in the table: the names over the columns')
            + each
            + fact('Compare with', 'KRAS wild-type', 'found in the table: the first row, named wild-type'))


def counts_table():
    """Counts, typed: a two-by-two table; what each count is waits, as what one row is does for groups."""
    q = ('<div class="qbox" style="max-width:780px"><span class="h">What is each count?<span class="tagg">Guess</span></span>'
         + opt(True, 'A separate person or sample, each counted once',
               '30 organoid lines, each from its own patient: the counts are 30 people, and Fisher’s exact test compares them as they are.')
         + opt(False, 'Cells, fields or wells from a few samples',
               'Then the counts are not separate: 400 cells from two cultures are two cultures, not 400. Sandhill makes a table of each sample’s share for '
               'Groups side by side instead, and tests the samples.')
         + '<div class="brow"><span class="mu">Sandhill guesses the first because the numbers are small and the rows are named for patients’ tumours. '
           'Only you know what was counted.</span><span class="grow"></span>' + btn('That Is Right', 'pri') + '</div></div>')
    main = ('<div class="gtitle">Your numbers</div>' + lays('Counts')
            + '<div class="prose line1">4 counts in 2 rows and 2 columns: how many organoid lines responded to cetuximab, by KRAS. A table of one row a '
              'person, with a word in each column, is counted for you.</div>'
            + counts_grid(KRAS, 'cetuximab', ['Responded', 'Did not respond'], sel=(1, 0)) + q)
    checks = (chk('warn', 'What each count is decides whether the counts can be tested as they are, and only you know it. Answer it under the table.')
              + chk('ok', '4 whole numbers, 30 in all.')
              + chk('ok', 'Two rows and two columns: Fisher’s exact test, which needs no large counts.'))
    notes = wq.notes_col(1, checks, 'the totals of each row (16 and 14). Shares from a handful of people move a lot: 2 of 14 is 14%, and one more '
                         'response would make it 21%.')
    ft = foot('warn', 'Waiting for one answer: what each count is.', [btn('Test the Counts', 'off')])
    return explore('p4-counts-table', CPROJECT, 'Explore a Table · counts · 2 by 2, 30 organoid lines · on This Mac', [],
                   facts_col([('cetuximab', True)], kras_facts('ask')), main, notes, ft, CTABS, h=b.H + 20)


def share_figure(rows, w=380, h=360, marks=(), caption=''):
    """Bars of shares, stacked: the responded part coloured, the counts written in; a bracket with p over each compared pair."""
    x0, x1, y0, y1 = 64, w - 18, 60 + 18 * max(0, len(marks) - 1), h - 70
    k = len(rows)
    bw = min(70, (x1 - x0) / k * 0.55)

    def cx(i):
        return x0 + (i + 0.5) * (x1 - x0) / k

    def yy(v):
        return y1 - v * (y1 - y0)
    out = [frame(x0, y0, x1, y1)] + [ytick(x0, yy(v / 100), f'{v}') for v in range(0, 101, 25)]
    out.append(ylab('Organoid lines (%)', x0, y0, y1, 42))
    for i, (nm, r, n) in enumerate(rows):
        t = r + n
        top = yy(r / t)
        out.append(f'<rect x="{cx(i) - bw / 2:.1f}" y="{yy(1):.1f}" width="{bw:.1f}" height="{top - yy(1):.1f}" fill="#d9d9d9" stroke="#000" stroke-width=".6"/>')
        out.append(f'<rect x="{cx(i) - bw / 2:.1f}" y="{top:.1f}" width="{bw:.1f}" height="{y1 - top:.1f}" fill="{NPG[1]}" stroke="#000" stroke-width=".6"/>')
        if r:
            out.append(f'<text x="{cx(i):.1f}" y="{(top + y1) / 2 + 4:.1f}" font-size="11" fill="#000" text-anchor="middle">{r}</text>')
        if n:
            out.append(f'<text x="{cx(i):.1f}" y="{(top + yy(1)) / 2 + 4:.1f}" font-size="11" fill="#000" text-anchor="middle">{n}</text>')
        out.append(xlab(cx(i), y1, nm.replace('KRAS ', ''), size=11))
    for j, (i1, i2, text) in enumerate(marks):
        by = y0 - 10 - 18 * j
        out.append(f'<path d="M{cx(i1):.1f},{by + 5}V{by}H{cx(i2):.1f}V{by + 5}" fill="none" stroke="#000" stroke-width=".8"/>'
                   f'<text x="{(cx(i1) + cx(i2)) / 2:.1f}" y="{by - 3}" font-size="10" fill="#000" text-anchor="middle">{text}</text>')
    lx = x0 + 6
    out.append(f'<rect x="{lx}" y="16" width="10" height="10" fill="{NPG[1]}" stroke="#000" stroke-width=".6"/>'
               f'<text x="{lx + 14}" y="25" font-size="10.5" fill="#000">Responded</text>'
               f'<rect x="{lx + 90}" y="16" width="10" height="10" fill="#d9d9d9" stroke="#000" stroke-width=".6"/>'
               f'<text x="{lx + 104}" y="25" font-size="10.5" fill="#000">Did not respond</text>')
    out.append(f'<text x="{w / 2}" y="{h - 14}" font-size="9.5" fill="#000" text-anchor="middle">{caption}</text>')
    return fig_frame(''.join(out), w, h)


def counts_result():
    """Fisher's exact test on a two-by-two table: the two shares, their difference, the risk ratio and the odds ratio, the mutant lines against
    the wild-type ones (the first row, and a name like WT, are what the others are compared with, as for groups)."""
    d, d0, d1 = P2 - P1, -DIFF[2], -DIFF[1]
    rr, rr0, rr1 = 1 / RR[0], 1 / RR[2], 1 / RR[1]
    o, o0, o1 = 1 / OR, 1 / OR1, 1 / OR0
    sent = (f'<span class="line1 sent">{C} of {C + D} KRAS mutant organoid lines responded to cetuximab ({pct(P2)}) against {A} of {A + B} '
            f'wild-type ({pct(P1)}): {round(-d * 100)} percentage points fewer (95% interval {round(-d1 * 100)} to {round(-d0 * 100)}; Fisher’s exact '
            f'test, {pword(F_P)}).</span>')
    stab = table(['', 'Responded', 'Did not', 'Share responded', '95% interval'],
                 [(nm, str(r), str(n), pct(r / (r + n)), f'{pct(wilson(r, r + n)[0])} to {pct(wilson(r, r + n)[1])}') for nm, r, n in KRAS],
                 [130, 90, 80, 130, 130], 'tight', align=['', 'r', 'r', 'r', 'r'])
    ctab = table(['Mutant against wild-type', 'Value', '95% interval', '', 'What it is'],
                 [('Difference in shares', f'{round(d * 100)} points'.replace('-', '−'), f'{round(d0 * 100)} to {round(d1 * 100)}'.replace('-', '−'), '',
                   'how many more (here fewer) out of every 100 responded'),
                  ('Risk ratio', f'{sig(rr)} times', f'{sig(rr0)} to {sig(rr1)}', '', 'how many times as likely to respond'),
                  ('Odds ratio', f'{sig(o)}', f'{sig(o0)} to {sig(o1)}', '', f'the odds of responding, times; Fisher’s {fp(F_P)}')],
                 [190, 110, 120, 18, None], 'tight', align=['', 'r', 'r', '', ''])
    fig = share_figure(KRAS, marks=[(0, 1, pword(F_P))], caption='Bars: the share of each row’s lines. Written in: the counts.')
    main = ('<div class="gtitle">Test the counts</div>'
            '<div class="prose line1">30 organoid lines, each from its own patient, counted by KRAS and by whether they responded. The two shares are '
            'compared by Fisher’s exact test.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>Fisher’s exact test</b><span class="mu">two-sided</span>{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{wide(fig, "Response by KRAS", 380, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">'
            f'{counts_grid(KRAS, "cetuximab", ["Responded", "Did not respond"], narrow=True)}</div></div>'
            + stab + ctab)
    checks = (chk('ok', '30 organoid lines, each counted once (you said).')
              + chk('ok', 'Two rows and two columns: Fisher’s exact test needs no large counts, so the small ones here are fine.')
              + chk('ok', 'The shares are said with Wilson’s intervals, which stay between 0 and 100% for small counts.')
              + chk('ok', f'The odds ratio’s interval is wide ({sig(1 / OR1)} to {sig(1 / OR0)}) because only {C} mutant lines responded: the '
                    'difference in shares says the same more plainly.'))
    notes = wq.notes_col(0, checks, 'the difference in shares and its interval, before the odds ratio. With 2 responses in one row, the odds ratio is '
                         'small and unsure; the shares are what a reader can picture.')
    ft = foot('ok', '2 by 2, 30 organoid lines: Fisher’s exact test.', [btn('Change…'), btn('Script and Methods…')])
    return explore('p4-counts-result', CPROJECT, 'Explore a Table · counts · 2 by 2, 30 organoid lines · on This Mac', [],
                   facts_col([('cetuximab', True)], kras_facts('done')), main, notes, ft, CTABS, h=b.H + 10)


# ================================================================ 6. A larger table: response by tumour stage

STAGES = [('Stage II', 7, 2), ('Stage III', 5, 6), ('Stage IV', 1, 9)]
_N = sum(r + n for _, r, n in STAGES)
_R = sum(r for _, r, _ in STAGES)
EXPECTED = [((r + n) * _R / _N, (r + n) * (_N - _R) / _N) for _, r, n in STAGES]
CHI = sum((r - er) ** 2 / er + (n - en) ** 2 / en for (_, r, n), (er, en) in zip(STAGES, EXPECTED))
CHI_P = math.exp(-CHI / 2)  # 2 degrees of freedom
_tots = [r + n for _, r, n in STAGES]


def _prob(xs):
    return math.prod(math.comb(t, x) for t, x in zip(_tots, xs)) / math.comb(_N, _R)


_obs = _prob([r for _, r, _ in STAGES])
RXC_P = sum(_prob([x1, x2, _R - x1 - x2]) for x1 in range(_tots[0] + 1) for x2 in range(_tots[1] + 1)
            if 0 <= _R - x1 - x2 <= _tots[2] and _prob([x1, x2, _R - x1 - x2]) <= _obs * (1 + 1e-7))
PAIRS = [(i, j, fisher2(STAGES[i][1], STAGES[i][2], STAGES[j][1], STAGES[j][2])[0]) for i, j in itertools.combinations(range(3), 2)]
_order = sorted(range(3), key=lambda k: PAIRS[k][2])
HOLM, _run = [0.0] * 3, 0.0
for _rank, _k in enumerate(_order):
    _run = max(_run, min(1.0, (3 - _rank) * PAIRS[_k][2]))
    HOLM[_k] = _run


def counts_larger():
    """Three rows: chi-square, Fisher's exact test when a box expects fewer than 5, then each pair with Holm's."""
    low = min((e, STAGES[i][0]) for i, (e, _) in enumerate(EXPECTED))
    ii, iv = STAGES[0], STAGES[2]
    sent = (f'<span class="line1 sent">The share that responded falls with the stage, from {pct(ii[1] / (ii[1] + ii[2]))} at stage II to '
            f'{pct(iv[1] / (iv[1] + iv[2]))} at stage IV (Fisher’s exact test across the three, {pword(RXC_P)}). Of the pairs, only stage II against '
            f'stage IV differs ({fp(HOLM[1])} after Holm’s).</span>')
    stab = table(['', 'Responded', 'Did not', 'Share responded', '95% interval'],
                 [(nm, str(r), str(n), pct(r / (r + n)), f'{pct(wilson(r, r + n)[0])} to {pct(wilson(r, r + n)[1])}') for nm, r, n in STAGES],
                 [110, 90, 80, 130, 130], 'tight', align=['', 'r', 'r', 'r', 'r'])
    ptab = table(['Compared', 'Shares', 'p (Fisher’s)', 'p, 3 pairs (Holm’s)'],
                 [(f'{STAGES[j][0]} against {STAGES[i][0]}', f'{pct(STAGES[j][1] / sum(STAGES[j][1:]))} against {pct(STAGES[i][1] / sum(STAGES[i][1:]))}',
                   fp(p), fp(HOLM[k])) for k, (i, j, p) in enumerate(PAIRS)],
                 [210, 170, 120, 150], 'tight', align=['', 'r', 'r', 'r'])
    fig = share_figure(STAGES, w=420, marks=[(0, 2, pword(HOLM[1]))], caption='Bars: the share of each stage’s lines. Bracket: the pair that differs.')
    main = ('<div class="gtitle">Test the counts</div>'
            '<div class="prose line1">30 organoid lines, each from its own patient, counted by tumour stage and by whether they responded. Three rows: one '
            'test across them, then each pair.</div>'
            + sent +
            f'<div class="frow"><span class="lbl" style="width:auto">Test</span><b>Fisher’s exact test</b><span class="mu">in place of chi-square: a box '
            f'expects fewer than 5</span>{btn("Change…")}</div>'
            f'<div class="split" style="gap:12px">{wide(fig, "Response by stage", 420, btn("Options…"))}'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">'
            f'{counts_grid(STAGES, "stages", ["Responded", "Did not respond"], narrow=True)}</div></div>'
            + stab + ptab)
    checks = (chk('warn', f'{low[1]}’s responders: {sig(low[0])} expected if stage made no difference, under 5. Chi-square is then too rough, so '
                  f'Fisher’s exact test is used across the table ({fp(RXC_P)}; chi-square would give {sig(CHI, 3)}, 2 df, {fp(CHI_P)}).')
              + chk('ok', '30 organoid lines, each counted once (you said).')
              + chk('ok', 'Each pair of stages compared by Fisher’s exact test, the 3 p-values adjusted with Holm’s.')
              + chk('ok', 'The stages are in an order: a test for a trend is in Change….'))
    notes = wq.notes_col(1, checks, 'stage III. It sits between the other two and differs from neither: with 9 to 11 lines a stage, only the largest '
                         'gap shows.')
    ft = foot('warn', '3 by 2, 30 organoid lines. 1 warning: a box expects fewer than 5.', [btn('Change…'), btn('Script and Methods…')])
    fcol = facts_col([('stages', True)], fact('Table', 'Counts', 'found in the table: whole numbers, a word over each column')
                     + fact('Rows', 'Stage: II, III, IV', 'found in the table: the rows’ names, in an order')
                     + fact('Columns', 'Cetuximab: responded, did not respond', 'found in the table: the names over the columns')
                     + fact('Each count is', 'One person’s organoid line', 'you said'))
    return explore('p4-counts-larger', CPROJECT, 'Explore a Table · counts · 3 by 2, 30 organoid lines · on This Mac', [], fcol, main, notes, ft,
                   [('skill', 'Guide', True, False), ('table', 'stages', False, True)], h=b.H + 60)


def drawings():
    return [
        ('p4-survival-table', 'Time to an event: the table', survival_table(),
         'The fourth layout, now offered: one row a person, the time, whether the event happened, and the group. What we know names each column; what the '
         'event column says waits, as what one row is does.'),
        ('p4-survival-curves', 'Two groups’ curves compared', survival_curves(),
         'Freireich’s 6-MP trial (42 people with leukaemia, the plan’s known answer): a Kaplan–Meier curve for each treatment with a tick for each person '
         'still in remission when last seen and the numbers followed under the axis; the medians, the log-rank test and the hazard ratio.'),
        ('p4-survival-choose', 'Compare survival’s Change…', survival_choose(),
         'The suggested test with why, the other tests that fit and those that do not, the hazard ratio’s method, and how three groups or more are '
         'compared. Nothing changes until Use This Test.'),
        ('p4-counts-table', 'Counts: the table', counts_table(),
         'The fifth layout, now offered: how many fell in each box. What each count is waits: 400 cells from two cultures are not 400 samples.'),
        ('p4-counts-result', 'A two-by-two table tested', counts_result(),
         'Fisher’s exact test; the two shares with their intervals and their difference first, then the risk ratio and the odds ratio; bars of shares '
         'with the counts written in.'),
        ('p4-counts-larger', 'A larger table, one box small', counts_larger(),
         'Three stages: chi-square would be too rough with a box expecting fewer than 5, so Fisher’s exact test is used across the table; then each pair '
         'with Holm’s.'),
    ]


CSS = p3.CSS


def write_drawings():
    figs = ''.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in wq.SYMS.items())
    head = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Statistics and graphs, phase 4: Time to an event, and Counts</title>
<style>{CSS}
</style>
</head>
<body>
<!-- Phase 4's changed screens, for docs/design/stats-graphs-plan.md. Not a
     Live page. Each mockup at its real size, Interface size 14, Glass off:
     dark on .sh, light under [data-gx-theme=light]. #<id>-light or
     #<id>-dark shows one alone. Freireich's trial is real and public; the
     organoids are made up, from human patients; phase4.py makes this file. -->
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
    out = os.path.join(HERE, 'phase4-drawings.html')
    open(out, 'w', encoding='utf-8').write(head)
    print('wrote', out, len(head))


def write_pngs(only=None):
    mine = os.path.join(HERE, 'phase4-drawings.html')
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
