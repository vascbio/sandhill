"""Drawings for docs/design/western-qpcr-plan.md (Western blot and RT-qPCR).

Writes, beside this file:

- drawings.html: every mockup at its real size, dark by default, light under
  [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see one
  drawing alone (how the PNGs are made);
- with --png, <id>-light.png and <id>-dark.png for each drawing (one and a
  quarter pixels to the point, so the page for Juanjose stays under Ghostex's
  size limit), made by a headless Chromium named in the CHROME environment
  variable (started with a fresh profile folder under PROFILES, a mock
  keychain and the basic password store).

Run it from anywhere with a plain interpreter: /usr/bin/python3 -I build.py

The window and the Guide are drawn as the built ones are in
docs/design/ui/guide-side-columns/drawings.html and
docs/design/ui/chip-cut/build.py (app/src/look.rs at Interface size 14, Glass
off, with the look changes of 2026-12-08: half-point see-through lines, the
filled plain button, Dark's raised button fill); Welcome as in
docs/design/ui/chip-cut/build.py. Every word inside a mockup is one Sandhill
would show. The data is made up, on a human study: LNCaP cells given Vehicle,
R1881 (an androgen) or R1881 with enzalutamide ("Enza"), three independent
experiments. The numbers in the tables, the sentences and the figures are
worked out here from the made-up wells and bands, so they agree with each
other; the blots are drawn, not photographed.

RT-qPCR phase 1's screens (2026-12-08), drawn after Juanjose's answers to
phase 0, follow the approved ones: plates-swap, plates-another,
table-targets, table-replicates and replicates-far, on a copy of the same
made-up wells. Make only their pictures with
  /usr/bin/python3 -I build.py --png plates-swap plates-another table-targets table-replicates replicates-far

Q1141's "whole band" choice in Bands (2026-12-09) is drawn on the same blot,
with AR shown as a doublet: bands-whole-menu and bands-whole.

Phase 5's changed screens (2026-12-09, Q1157) are the PHASE5 list: make only
their pictures with
  /usr/bin/python3 -I build.py --png plan-start design-western design-western-sheet design-qpcr design-qpcr-sheet lanes-from-plan plates-from-plan plates-calibrate normalise-linear report-rdes
"""

import math
import os
import random
import re
import subprocess
import sys
from decimal import ROUND_HALF_UP, Decimal

HERE = os.path.dirname(os.path.abspath(__file__))
UI = os.path.join(HERE, '..')

src = open(os.path.join(UI, 'guide-side-columns', 'drawings.html'), encoding='utf-8').read()
BASE_CSS = src[src.find('<style>') + 7: src.find('</style>')]
BASE_CSS = BASE_CSS[:BASE_CSS.find('/* Option 1')]
SYMS = dict(re.findall(r'<symbol id="i-([^"]+)"(.*?</symbol>)', src, flags=re.S))


def system_icon(name):
    s = open(os.path.join(UI, 'icons', 'system', name + '.svg'), encoding='utf-8').read()
    inner = s[s.find('>') + 1: s.rfind('</svg>')]
    return ' viewBox="0 0 16 16">' + inner + '</symbol>'


for n in ['close', 'more', 'check', 'device.linux', 'settings', 'agent', 'cpu', 'lock', 'refresh', 'zoom', 'fit']:
    SYMS.setdefault(n, system_icon(n))


def ic(name, cls=''):
    return f'<svg class="ic {cls}" aria-hidden="true"><use href="#i-{name}"/></svg>'


CSS = BASE_CSS + r'''
  /* ---- The look changes of 2026-12-08 (look.rs: LINE_A, HAIRLINE, PLAIN_FILL, float) ---- */
  .sh { --hair: rgba(84,84,84,.6); --btn: #3A3A3A; --float: #2C2C2C; --ink3: rgba(250,250,250,.03); --ink40: rgba(250,250,250,.4);
    --tint: rgba(141,172,213,.20); --wellline: rgba(250,250,250,.16); }
  [data-gx-theme=light] .sh { --hair: rgba(60,60,60,.29); --btn: #F5F5F5; --float: #FFFFFF; --ink3: rgba(10,10,10,.03); --ink40: rgba(10,10,10,.4);
    --tint: rgba(20,40,68,.10); --wellline: rgba(10,10,10,.14); }
  .btn { border: .5px solid var(--hair); }
  .btn.pri { border-color: var(--acc); }
  .ttab .x { color: var(--mu); margin-left: 2px; }
  .ring.faint { opacity: .5; }

  /* ---- The Guide's step with its 30% notes column (guide-side-columns, as built) ---- */
  .step { display: flex; gap: 16px; align-items: flex-start; }
  .step > .main { flex: 1 1 0; min-width: 0; display: flex; flex-direction: column; gap: 6px; }
  .step > .notes { flex: none; width: 30%; padding-top: 2px; }
  .line1 { max-width: 760px; }
  .frow { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .pills { display: inline-flex; gap: 2px; flex-wrap: wrap; }
  .pill { height: 19px; padding: 0 8px; border-radius: 99px; display: inline-flex; align-items: center; color: var(--mu); font-size: 13px; white-space: nowrap; }
  .pill.on { background: var(--capon); color: var(--text); box-shadow: var(--raise-sh); }
  .tagg { font-size: 10px; font-weight: 600; padding: 0 4px; border-radius: 4px; background: var(--ink8); color: var(--mu); margin-left: 4px; }
  .cbx { width: 14px; height: 14px; border-radius: 4px; border: 1px solid var(--ink40); display: inline-flex; align-items: center; justify-content: center; flex: none; vertical-align: middle; }
  .cbx.on { background: var(--acc); border-color: var(--acc); color: var(--onacc); }
  .cbx svg.ic { width: 10px; height: 10px; }
  .stt { display: inline-flex; align-items: center; gap: 4px; }
  .nf { display: inline-block; vertical-align: middle; height: 19px; line-height: 18px; padding: 0 6px; border: .5px solid var(--hair); border-radius: 6px; background: var(--mid);
    font-variant-numeric: tabular-nums; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .nf.dd { padding-right: 4px; display: inline-flex; align-items: center; gap: 4px; }
  .nf.dd svg { color: var(--mu); }
  .tbl { border: .5px solid var(--hair); border-radius: 6px; overflow: hidden; font-size: 12px; }
  .tbl table { border-collapse: collapse; width: 100%; table-layout: fixed; }
  .tbl th, .tbl td { padding: 0 8px; height: 27px; text-align: left; white-space: nowrap; border-top: 1px solid var(--line); font-size: 12px; font-weight: 400;
    vertical-align: middle; overflow: hidden; text-overflow: ellipsis; }
  .tbl thead th { border-top: 0; background: var(--ink6); font-weight: 600; }
  .tbl tbody tr:nth-child(even) td { background: var(--ink3); }
  .tbl td.r, .tbl th.r { text-align: right; font-variant-numeric: tabular-nums; }
  .tbl td.c, .tbl th.c { text-align: center; font-variant-numeric: tabular-nums; }
  .tbl tr.subh td { background: var(--ink6) !important; font-weight: 600; }
  .tbl tr.subh td span { font-weight: 400; color: var(--mu); margin-left: 8px; }
  .tbl td.mu, .tbl td .mu { color: var(--mu); }
  .tbl td.w { color: var(--warn); }
  .tbl td.b { font-weight: 600; }
  .tbl td .dot, .lg .dot { width: 8px; height: 8px; border-radius: 50%; display: inline-block; margin-right: 6px; }
  .tbl.tight th, .tbl.tight td { padding: 0 4px; height: 23px; }
  .scards { display: flex; flex-direction: column; gap: 6px; }
  .scard { display: flex; flex-direction: column; align-items: flex-start; gap: 4px; padding: 8px; border: .5px solid var(--hair); border-radius: 12px; }
  .scard .h { font-weight: 600; }
  .scard span.mu { color: var(--gmu); }
  .brow { display: flex; gap: 8px; align-items: center; }
  .brow > span.mu { color: var(--gmu); }
  .lg { display: flex; gap: 14px; align-items: center; flex-wrap: wrap; color: var(--gmu); }
  .lg i.sq { width: 10px; height: 10px; border-radius: 3px; display: inline-block; margin-right: 5px; vertical-align: -1px; }

  /* ---- An open popup (Q1141's menu): the floating surface, a hairline edge, 12 corners ---- */
  .wpop { position: absolute; z-index: 3; width: 318px; padding: 6px; display: flex; flex-direction: column; gap: 2px;
    background: var(--float); border: .5px solid var(--hair); border-radius: 12px;
    box-shadow: 0 10px 28px rgba(0,0,0,.22), 0 1px 3px rgba(0,0,0,.14); font-size: 13px; line-height: 17px; }
  .wpop .mrow { display: flex; align-items: flex-start; gap: 6px; padding: 5px 6px; border-radius: 6px; }
  .wpop .mrow.tint { background: var(--tint); }
  .wpop .lead { width: 14px; flex: none; padding-top: 1px; }
  .wpop small { display: block; color: var(--mu); font-size: 12px; line-height: 16px; white-space: normal; }

  /* ---- The blot view: the picture, its lanes and bands (new; in the image view's place) ---- */
  .bv { border: .5px solid var(--hair); border-radius: 6px; background: var(--panel); overflow: hidden; }
  .bvbar { height: 30px; display: flex; align-items: center; gap: 8px; padding: 0 6px 0 8px; border-bottom: 1px solid var(--line); white-space: nowrap; }
  .bvbar .seg { display: inline-flex; height: 23px; padding: 2px; border-radius: 12px; background: var(--cap); flex: none; }
  .bvbar .seg span { height: 19px; padding: 0 9px; border-radius: 10px; font-size: 13px; display: inline-flex; align-items: center; color: var(--mu); }
  .bvbar .seg span.on { background: var(--capon); color: var(--text); box-shadow: var(--raise-sh); }
  .bvbar .mu { color: var(--mu); }
  .bvimg { display: block; }
  .bvimg text { font: 11px -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; font-variant-numeric: tabular-nums; }
  .bvimg text.t { fill: var(--text); } .bvimg text.m { fill: var(--mu); }
  .lgrid { display: grid; font-size: 12px; border-top: 1px solid var(--line); }
  .lgrid > span { height: 23px; display: flex; align-items: center; justify-content: center; white-space: nowrap; overflow: hidden; border-top: 1px solid var(--line);
    font-variant-numeric: tabular-nums; }
  .lgrid > span.h { justify-content: flex-start; padding-left: 8px; color: var(--mu); }
  .lgrid > span.first { border-top: 0; }
  .lgrid > span.sel { background: var(--tint); }
  .lgrid > span.w { color: var(--warn); }
  .lgrid > span.mu { color: var(--mu); }
  .lgrid .nf { height: 17px; line-height: 16px; padding: 0 3px; border-radius: 4px; }
  .prof text { font: 11px -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; fill: var(--mu); font-variant-numeric: tabular-nums; }
  .prof text.t { fill: var(--text); }

  /* ---- The plate (new) ---- */
  .plate { display: grid; gap: 3px; font-size: 11px; line-height: 13px; font-variant-numeric: tabular-nums; }
  .plate .hd { color: var(--mu); display: flex; align-items: center; justify-content: center; }
  .well { height: 34px; border-radius: 6px; border: .5px solid var(--wellline); display: flex; flex-direction: column; align-items: center; justify-content: center; overflow: hidden; white-space: nowrap; }
  .well .s { color: var(--gmu); font-size: 10.5px; }
  .well b { font-weight: 600; font-size: 12px; }
  .well.empty { border-style: dashed; opacity: .55; }
  .well.blank { border-style: dashed; border-color: var(--ink40); }
  .well.sel { box-shadow: 0 0 0 2px var(--acc); }
  .well.t0 { background: rgba(60,84,136,.22); } .well.t1 { background: rgba(243,155,127,.26); }
  [data-gx-theme=light] .well.t0 { background: rgba(60,84,136,.14); } [data-gx-theme=light] .well.t1 { background: rgba(243,155,127,.24); }

  /* ---- Welcome (welcome/mod.rs): 1036 wide, as in docs/design/ui/chip-cut ---- */
  .wel { --wbg: #0c0c0c; --wside: #121212; --wall: #171717; --wmu: rgba(250,250,250,.85); --wraised: rgba(250,250,250,.12);
    width: 1036px; border-radius: 12px; background: var(--wall); display: flex; overflow: hidden; position: relative;
    box-shadow: 0 0 0 .5px rgba(0,0,0,.9), 0 24px 60px rgba(0,0,0,.42); font-size: 14px; line-height: 1.35; }
  [data-gx-theme=light] .wel { --wbg: #ffffff; --wside: #f7f7f7; --wall: #f0f0f0; --wmu: #737373; --wraised: #ffffff;
    box-shadow: 0 0 0 .5px rgba(0,0,0,.28), 0 24px 60px rgba(0,0,0,.16); }
  body.solo .wel { box-shadow: none; }
  .wel .lights2 { position: absolute; left: 12px; top: 12px; display: flex; gap: 8px; z-index: 2; }
  .wel .lights2 i { width: 12px; height: 12px; border-radius: 50%; background: #ff5f57; box-shadow: inset 0 0 0 .5px rgba(0,0,0,.18); display: block; }
  .wel .lights2 i:nth-child(2) { background: #febc2e; } .wel .lights2 i:nth-child(3) { background: #28c840; }
  .wside3 { width: 260px; flex: none; background: var(--wside); border-right: 1px solid var(--line); padding: 43px 12px 0; display: flex; flex-direction: column; gap: 2px; }
  .wside3 .it { display: flex; align-items: center; gap: 6px; min-height: 27px; padding: 0 8px; border-radius: 6px; color: var(--wmu); white-space: nowrap; }
  .wside3 .it.dev { color: var(--text); }
  .wside3 .it.on { background: var(--wraised); box-shadow: var(--raise-sh); color: var(--text); }
  .wside3 .hd { padding: 6px 8px; font-size: 12px; font-weight: 600; color: var(--wmu); }
  .wside3 .hd.gap { margin-top: 12px; }
  .wside3 .brand { margin-top: auto; display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 20px; }
  .wside3 .brand .sm { font-size: 12px; color: var(--wmu); }
  .dot2 { width: 7px; height: 7px; border-radius: 50%; display: inline-block; flex: none; background: var(--ok); }
  .wmain3 { flex: 1; min-width: 0; background: var(--wbg); padding: 59px 28px 28px; display: flex; justify-content: center; overflow: hidden; }
  .wcol { width: 100%; max-width: 720px; display: flex; flex-direction: column; gap: 10px; }
  .wtitle { font-size: 26px; line-height: 32px; font-weight: 700; }
  .wln { font-size: 13px; color: var(--wmu); margin-top: 6px; }
  .choice { display: flex; align-items: center; gap: 12px; padding: 8px 12px; border: .5px solid var(--hair); border-radius: 12px; }
  .choice.hov { background: var(--ink6); }
  .choice .t { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .choice .t .d { font-size: 12px; line-height: 16px; color: var(--wmu); }
  .choice > svg { color: var(--wmu); }
  .h2b { font-weight: 600; }
  .wel .btn { height: 25px; padding: 0 12px; }
  .wel .pill { height: 23px; padding: 0 10px; }
  .wel .pillrow { display: inline-flex; gap: 2px; padding: 2px; border-radius: 99px; background: var(--cap); align-self: flex-start; }
'''

# ---------------------------------------------------------------- numbers


def betacf(a, b, x):
    c, d = 1.0, 1.0 - (a + b) * x / (a + 1)
    d = 1 / (d if abs(d) > 1e-30 else 1e-30)
    h = d
    for m in range(1, 200):
        m2 = 2 * m
        aa = m * (b - m) * x / ((a + m2 - 1) * (a + m2))
        d = 1 + aa * d
        d = 1 / (d if abs(d) > 1e-30 else 1e-30)
        c = 1 + aa / c
        c = c if abs(c) > 1e-30 else 1e-30
        h *= d * c
        aa = -(a + m) * (a + b + m) * x / ((a + m2) * (a + m2 + 1))
        d = 1 + aa * d
        d = 1 / (d if abs(d) > 1e-30 else 1e-30)
        c = 1 + aa / c
        c = c if abs(c) > 1e-30 else 1e-30
        de = d * c
        h *= de
        if abs(de - 1) < 1e-12:
            break
    return h


def betai(a, b, x):
    if x <= 0:
        return 0.0
    if x >= 1:
        return 1.0
    bt = math.exp(math.lgamma(a + b) - math.lgamma(a) - math.lgamma(b) + a * math.log(x) + b * math.log(1 - x))
    if x < (a + 1) / (a + b + 2):
        return bt * betacf(a, b, x) / a
    return 1 - bt * betacf(b, a, 1 - x) / b


def t_p(t, df):
    """Two-sided p of Student's t."""
    return betai(df / 2, .5, df / (df + t * t))


def t_q(df):
    """The 97.5% point of Student's t, by bisection."""
    lo, hi = 0.0, 50.0
    for _ in range(80):
        mid = (lo + hi) / 2
        if t_p(mid, df) > .05:
            lo = mid
        else:
            hi = mid
    return (lo + hi) / 2


def hu(x, nd=2):
    """x shown with nd decimals, rounded half up as papers print them (phase 0's change 4): 30.485 is 30.49."""
    return str(Decimal(repr(float(x))).quantize(Decimal(1).scaleb(-nd), rounding=ROUND_HALF_UP))


def mean(v):
    return sum(v) / len(v)


def sd(v):
    m = mean(v)
    return math.sqrt(sum((x - m) ** 2 for x in v) / (len(v) - 1))


def holm(ps):
    order = sorted(range(len(ps)), key=lambda i: ps[i])
    out = [0.0] * len(ps)
    run = 0.0
    for rank, i in enumerate(order):
        run = max(run, min(1.0, ps[i] * (len(ps) - rank)))
        out[i] = run
    return out


def fp(p):
    if p < .0001:
        return '&lt; 0.0001'
    if p < .001:
        return f'{p:.4f}'
    if p < .01:
        return f'{p:.3f}'
    return f'{p:.2f}'


def ffold(x):
    return f'{x:.1f}' if x < 10 else f'{x:.0f}'


def compare(values, groups, ref):
    """values: {group: [log2 value per sample]}. Each group against ref: the
    difference of means, its 95% interval and p, on the pooled spread of all
    groups (an ANOVA's), as a made-up stand-in for Dunnett's test."""
    n = sum(len(values[g]) for g in groups)
    df = n - len(groups)
    s2 = sum(sum((x - mean(values[g])) ** 2 for x in values[g]) for g in groups) / df
    out = {}
    for g in groups:
        if g == ref:
            continue
        d = mean(values[g]) - mean(values[ref])
        se = math.sqrt(s2 * (1 / len(values[g]) + 1 / len(values[ref])))
        q = t_q(df)
        out[g] = (d, d - q * se, d + q * se, t_p(abs(d) / se, df))
    return out


GROUPS = ['Vehicle', 'R1881', 'Enza']
NPG = {'Vehicle': '#E64B35', 'R1881': '#4DBBD5', 'Enza': '#00A087'}
SAMPLES = [(f'{g if g != "Vehicle" else "Veh"}_{r}', g, r) for g in GROUPS for r in (1, 2, 3)]  # Veh_1 … Enza_3

# ---- RT-qPCR: three plates, two targets each, 9 samples in 3 wells; blanks in rows G and H
TARGETS = ['KLK3', 'TMPRSS2', 'FKBP5', 'GAPDH', 'HPRT1', 'TBP']
REFS = ['GAPDH', 'HPRT1', 'TBP']
PLATES = [('plate1_KLK3_TMPRSS2.xlsx', ['KLK3', 'TMPRSS2']), ('plate2_FKBP5_GAPDH.xlsx', ['FKBP5', 'GAPDH']),
          ('plate3_HPRT1_TBP.xlsx', ['HPRT1', 'TBP'])]
BASE_CQ = {'KLK3': 27.9, 'TMPRSS2': 25.3, 'FKBP5': 26.4, 'GAPDH': 18.4, 'HPRT1': 24.9, 'TBP': 26.1}
SHIFT = {'KLK3': {'R1881': -4.95, 'Enza': -2.35}, 'TMPRSS2': {'R1881': -2.9, 'Enza': -1.05}, 'FKBP5': {'R1881': -3.6, 'Enza': -1.5}}


def make_wells():
    rnd = random.Random(20261208)
    wells = {}  # (target, sample) -> [cq, cq, cq]
    for name, g, r in SAMPLES:
        load = rnd.gauss(0, .13)  # how much RNA this sample gave: moves every target alike
        for t in TARGETS:
            bio = rnd.gauss(0, .16 if t in REFS else .24)
            m = BASE_CQ[t] + load + bio + SHIFT.get(t, {}).get(g, 0.0)
            wells[(t, name)] = [round(m + rnd.gauss(0, .07), 2) for _ in range(3)]
    wells[('KLK3', 'R1881_2')][1] = round(wells[('KLK3', 'R1881_2')][0] + 1.24, 2)  # the well that disagrees: plate 1, B5
    return wells


WELLS = make_wells()
OUT = ('KLK3', 'R1881_2', 1)


def sample_cq(t, s, leave_out=True):
    v = list(WELLS[(t, s)])
    if leave_out and (t, s) == OUT[:2]:
        v.pop(OUT[2])
    return mean(v)


def qpcr_results():
    """ΔCq = Cq(target) − the mean Cq of the reference genes; log2 expression = −ΔCq."""
    res = {}
    for t in ['KLK3', 'TMPRSS2', 'FKBP5']:
        vals = {g: [] for g in GROUPS}
        for s, g, _ in SAMPLES:
            ref = mean([sample_cq(r, s) for r in REFS])
            vals[g].append(-(sample_cq(t, s) - ref))
        base = mean(vals['Vehicle'])
        vals = {g: [x - base for x in v] for g, v in vals.items()}
        res[t] = (vals, compare(vals, GROUPS, 'Vehicle'))
    return res


def genorm_m():
    m = {}
    for a in REFS:
        sds = []
        for b in REFS:
            if a != b:
                sds.append(sd([sample_cq(a, s) - sample_cq(b, s) for s, _, _ in SAMPLES]))
        m[a] = mean(sds)
    return m


# ---- Western blot: one membrane, 12 lanes: the marker, 9 samples by experiment, 2 empty
LANES = ['Marker'] + [f'{"Veh" if g == "Vehicle" else g}_{r}' for r in (1, 2, 3) for g in GROUPS] + ['', '']
LANE_GROUP = [None] + [g for r in (1, 2, 3) for g in GROUPS] + [None, None]
MARKER_KDA = [250, 150, 100, 75, 50, 37, 25, 20, 15]


def make_bands():
    rnd = random.Random(1881)
    level = {'PSA': {'Vehicle': 200, 'R1881': 1480, 'Enza': 520}, 'AR': {'Vehicle': 610, 'R1881': 980, 'Enza': 700},
             'GAPDH': {'Vehicle': 3900, 'R1881': 3950, 'Enza': 3920}}
    sat = [4, 5, 6]  # lanes 5 to 7: experiment 2's lysates were the most concentrated
    load, bands = [], {k: [] for k in ['PSA', 'AR', 'GAPDH', 'Total']}
    for i, g in enumerate(LANE_GROUP):
        if g is None:
            load.append(None)
            for k in bands:
                bands[k].append(None)
            continue
        ld = 1.10 + rnd.uniform(0, .05) if i in sat else 1 + rnd.uniform(-.12, .0)
        load.append(ld)
        bands['Total'].append(round(41500 * ld * (1 + rnd.gauss(0, .012))))
        for k in ['PSA', 'AR', 'GAPDH']:
            v = level[k][g] * ld * math.exp(rnd.gauss(0, .11 if k != 'GAPDH' else .025))
            if k == 'GAPDH' and i in sat:
                v *= .93  # the camera's top value flattens the band
            bands[k].append(round(v))
    return load, bands, sat


LOAD, BANDS, SATURATED = make_bands()


def western_results(protein):
    vals = {g: [] for g in GROUPS}
    for i, g in enumerate(LANE_GROUP):
        if g:
            vals[g].append(math.log2(BANDS[protein][i] / BANDS['Total'][i]))
    base = mean(vals['Vehicle'])
    vals = {g: [x - base for x in v] for g, v in vals.items()}
    return vals, compare(vals, GROUPS, 'Vehicle')


# ---------------------------------------------------------------- the window


def titlebar(width, project, tabs):
    t = ''.join(f'<span class="ttab{" on" if on else ""}">{ic(icon)}<span>{name}</span>{ic("close", "s12 x") if x else ""}</span>'
                for (icon, name, on, x) in tabs)
    return f'''<div class="tb">
  <div class="tbbg"><i class="md" style="width:{width}px"></i></div>
  <div class="lights"><i></i><i></i><i></i></div>
  <span class="tbtn" style="left:78px">{ic('layout.left', 'l16')}</span>
  <div class="tbrow" style="left:112px"><span class="cap proj">{ic('folder')}<b>{project}</b></span>{t}<span class="tplus">{ic('add', 'l12')}</span></div>
  <div class="tbright"><span class="tbtn2">{ic('layout.bottom', 'l16')}</span><span class="tbtn2">{ic('layout.right', 'l16')}</span><span class="tgap"></span><span class="tbtn2">{ic('search', 'l16')}</span><span class="tbtn2">{ic('menu', 'l16')}</span></div>
</div><div class="tbline"></div>'''


CONSOLE = f'''<div class="con"><div class="chead"><span class="ctrk"><span class="on">Console</span><span>Terminal</span><span>Jobs</span></span><span class="grow"></span><span class="kp"><span class="rdot"></span>R 4.6</span><span class="ib">{ic('pane.fold')}</span></div>
  <div class="cin"><span class="pr">&gt;</span><span class="caret"></span></div></div>'''

W, H = 1512, 945
TABS_GUIDE = [('skill', 'Guide', True, False)]


def window(wid, project, body, tabs, h=H):
    return (f'<div class="sh win" id="{wid}-win" style="width:{W}px;height:{h}px">{titlebar(W, project, tabs)}'
            f'<div class="cols" style="height:{h - 39}px"><div class="mid" style="width:{W}px">{body}{CONSOLE}</div></div></div>')


def rail(rows):
    out = ''
    for st, nm, su in rows:
        if st in ('ok', 'on'):
            mk = f'<span class="mk ok">{ic("step.done")}</span>'
        elif st in ('warn', 'onwarn'):
            mk = f'<span class="mk warn">{ic("warning")}</span>'
        elif st == 'now':
            mk = '<span class="mk"><i class="ring on"></i></span>'
        else:
            mk = '<span class="mk"><i class="ring"></i></span>'
        cls = ' on' if st in ('on', 'onwarn', 'now') else ''
        out += f'<div class="srow{cls}">{mk}<span class="tx"><span class="nm">{nm}</span><span class="su">{su}</span></span></div>'
    return out


def guide(wid, project, facts, chips, rail_rows_, main, notes, ft, h=H):
    ch = ''.join(f'<span class="gchip">{ic("table", "s12 mu")}<span>{c}</span></span>' for c in chips)
    body = f'''<div class="guide">
  <div class="ghead"><span class="facts">{facts}</span><span class="grow"></span>{ch}</div>
  <div class="gbody"><div class="rail" style="width:232px">{rail(rail_rows_)}</div><div class="gmain"><div class="gscroll"><div class="gin">
    <div class="step"><div class="main">{main}</div><div class="notes">{notes}</div></div></div></div>
    <div class="gfoot">{ft}</div></div></div>
  </div>'''
    return window(wid, project, body, TABS_GUIDE, h)


def chk(kind, text):
    mark = f'<span class="ok">{ic("step.done", "s12")}</span>' if kind == 'ok' else f'<span class="warn">{ic("warning", "s12")}</span>'
    return f'<div class="ck">{mark}<span>{text}</span></div>'


def foot(kind, msg, buttons):
    mark = {'ok': f'<span class="ok">{ic("step.done")}</span>', 'warn': f'<span class="warn">{ic("warning")}</span>',
            'ring': '<i class="ring"></i>'}[kind]
    return f'<span class="msg">{mark}<span>{msg}</span></span>' + ''.join(buttons)


def btn(label, cls=''):
    return f'<span class="btn {cls}">{label}</span>'


def cbx(on=True):
    return f'<span class="cbx{" on" if on else ""}">{ic("check") if on else ""}</span>'


def field(v, cls='', dd=False, style=''):
    st = f' style="{style}"' if style else ''
    return f'<span class="nf {cls}{" dd" if dd else ""}"{st}>{v}{ic("chevron.down", "s12") if dd else ""}</span>'


def scard(h, body):
    return f'<div class="scard"><span class="h">{h}</span>{body}</div>'


def figure(fid, title, inner, caption):
    return f'<figure class="drawing" id="{fid}"><h2>{title}</h2>{inner}<figcaption>{caption}</figcaption></figure>'


def notes_col(count, checks, look, cards=''):
    head = 'No warnings' if count == 0 else f'{count} warning{"s" if count > 1 else ""}'
    out = f'<div class="checks"><b>{head}</b>{checks}</div>'
    if cards:
        out += f'<div class="scards" style="margin-top:8px">{cards}</div>'
    out += f'<div class="look" style="margin-top:8px"><b>What to look at</b><span>{look}</span></div>'
    return out


def tiles(items):
    return '<div class="tiles">' + ''.join('<div class="tile"><b' + (' class="warn"' if w else '') + f'>{v}</b><span>{lab}</span></div>' for v, lab, w in items) + '</div>'


def cell(svg, name, width, extra=''):
    return f'<div class="cell" style="width:{width}px"><div class="fr">{svg}</div><div class="cname"><span>{name}</span>{extra}</div></div>'


def table(head, rows, widths, cls='', align=None):
    cg = ''.join(f'<col style="width:{c}px">' if c else '<col>' for c in widths)
    align = align or ['' if i == 0 else 'r' for i in range(len(head))]
    th = ''.join(f'<th class="{align[i]}">{h}</th>' for i, h in enumerate(head))
    body = ''
    for r in rows:
        if isinstance(r, str):
            body += r
            continue
        tds = ''
        for i, c in enumerate(r):
            k = align[i]
            if isinstance(c, tuple):
                c, extra = c
                k += ' ' + extra
            tds += f'<td class="{k}">{c}</td>'
        body += f'<tr>{tds}</tr>'
    return f'<div class="tbl {cls}"><table><colgroup>{cg}</colgroup><thead><tr>{th}</tr></thead><tbody>{body}</tbody></table></div>'


def dot(col):
    return f'<i class="dot" style="background:{col}"></i>'


# ---------------------------------------------------------------- figures (as R would draw them: white, black axes)

FW, FH = 480, 360


def fig_frame(inner, w=FW, h=FH):
    return f'<svg class="fig" viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid meet" role="img"><rect width="{w}" height="{h}" fill="#fff"/>{inner}</svg>'


def frame(x0, y0, x1, y1):
    return f'<rect x="{x0}" y="{y0}" width="{x1 - x0}" height="{y1 - y0}" fill="none" stroke="#000" stroke-width=".8"/>'


def ylab(text, x0, y0, y1, dx=44):
    return f'<text font-size="12" fill="#000" text-anchor="middle" transform="translate({x0 - dx},{(y0 + y1) / 2}) rotate(-90)">{text}</text>'


def ytick(x0, y, lab):
    return (f'<line x1="{x0 - 4}" x2="{x0}" y1="{y:.1f}" y2="{y:.1f}" stroke="#000" stroke-width=".8"/>'
            f'<text x="{x0 - 7}" y="{y + 4:.1f}" font-size="11" fill="#000" text-anchor="end">{lab}</text>')


def xlab(x, y1, lab, size=11, rot=0):
    if rot:
        return f'<text font-size="{size}" fill="#000" text-anchor="end" transform="translate({x:.1f},{y1 + 12}) rotate(-{rot})">{lab}</text>'
    return f'<text x="{x:.1f}" y="{y1 + 16}" font-size="{size}" fill="#000" text-anchor="middle">{lab}</text>'


def pstars(p):
    return f'p {"= " + fp(p) if p >= .0001 else fp(p)}'


def dots_panel(vals, comp, x0, y0, x1, y1, lo, hi, title=None, show_y=True, ticks=None):
    """One panel: groups on x, log2 fold of Vehicle on y; every sample a dot, the mean a line, its 95% interval a bar."""
    out = [frame(x0, y0, x1, y1)]

    def yy(v):
        return y1 - (v - lo) / (hi - lo) * (y1 - y0)
    for k in (ticks or range(int(lo), int(hi) + 1)):
        if lo <= k <= hi:
            lab = f'{2 ** k:g}'
            out.append(ytick(x0, yy(k), lab) if show_y else f'<line x1="{x0 - 4}" x2="{x0}" y1="{yy(k):.1f}" y2="{yy(k):.1f}" stroke="#000" stroke-width=".8"/>')
    out.append(f'<line x1="{x0}" x2="{x1}" y1="{yy(0):.1f}" y2="{yy(0):.1f}" stroke="#888" stroke-width=".8" stroke-dasharray="4 3"/>')
    if title:
        out.append(f'<text x="{(x0 + x1) / 2}" y="{y0 - 6}" font-size="12" font-style="italic" fill="#000" text-anchor="middle">{title}</text>')
    bw = (x1 - x0) / len(GROUPS)
    q = t_q(6)
    top = y0 + 30
    for i, g in enumerate(GROUPS):
        cx = x0 + (i + .5) * bw
        v = vals[g]
        m, s = mean(v), sd(v)
        half = q * s / math.sqrt(len(v))
        out.append(f'<line x1="{cx:.1f}" x2="{cx:.1f}" y1="{yy(m - half):.1f}" y2="{yy(m + half):.1f}" stroke="#000" stroke-width="1"/>')
        out.append(f'<line x1="{cx - 13:.1f}" x2="{cx + 13:.1f}" y1="{yy(m):.1f}" y2="{yy(m):.1f}" stroke="#000" stroke-width="1.6"/>')
        for j, x in enumerate(v):
            out.append(f'<circle cx="{cx + (j - 1) * 7:.1f}" cy="{yy(x):.1f}" r="3.6" fill="{NPG[g]}" stroke="#000" stroke-width=".7"/>')
        out.append(xlab(cx, y1, g))
        if g in comp:
            bx0, bx1 = x0 + .5 * bw, cx
            by = top - (14 if g == 'Enza' else 0) + (0 if g == 'Enza' else 14)
            out.append(f'<path d="M{bx0:.1f},{by + 4}V{by}H{bx1:.1f}V{by + 4}" fill="none" stroke="#000" stroke-width=".8"/>'
                       f'<text x="{(bx0 + bx1) / 2:.1f}" y="{by - 3}" font-size="10.5" fill="#000" text-anchor="middle">{pstars(comp[g][3])}</text>')
    return ''.join(out)


# ---------------------------------------------------------------- the blot, drawn

BLOT_BG = '#EDEDEA'


def kda_y(kda, top, bottom):
    a, b = math.log10(250), math.log10(15)
    return top + (a - math.log10(kda)) / (a - b) * (bottom - top)


def lane_geom(w, pad_l=82, pad_r=10):
    pitch = (w - pad_l - pad_r) / 12
    return pad_l, pitch


def blot_defs(uid):
    return (f'<defs><filter id="b{uid}" x="-20%" y="-200%" width="140%" height="500%"><feGaussianBlur stdDeviation="2.6 1.5"/></filter>'
            f'<filter id="s{uid}" x="-20%" y="-50%" width="140%" height="200%"><feGaussianBlur stdDeviation="1.6 2.2"/></filter>'
            f'<linearGradient id="g{uid}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#F1F1EE"/><stop offset="1" stop-color="#E4E4E0"/></linearGradient></defs>')


TOTAL_PATTERN = None


def total_pattern():
    global TOTAL_PATTERN
    if TOTAL_PATTERN is None:
        rnd = random.Random(7)
        TOTAL_PATTERN = sorted((10 ** rnd.uniform(math.log10(16), math.log10(235)), rnd.uniform(.05, .42) ** 1.15 * 1.5, rnd.uniform(1.2, 3.6)) for _ in range(58))
    return TOTAL_PATTERN


def blot(kind, w, h, uid, top=24, bottom=None, lanes=True, boxes=False, numbers=None, sel=None, kda=True, pad_l=82):
    """One picture of the membrane, dark bands on a light ground. kind: Total, PSA, AR, GAPDH."""
    bottom = bottom if bottom is not None else h - 12
    pad_l, pitch = lane_geom(w, pad_l)
    out = [f'<svg class="bvimg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{blot_defs(uid)}',
           f'<rect width="{w}" height="{h}" fill="var(--panel)"/>',
           f'<rect x="{pad_l - 4 if kda else 0}" y="0" width="{w - pad_l + 4 if kda else w}" height="{h}" fill="url(#g{uid})"/>']
    bands_y = {'PSA': 33, 'AR': 110, 'GAPDH': 37}
    if sel is not None:
        out.append(f'<rect x="{pad_l + sel * pitch:.1f}" y="0" width="{pitch:.1f}" height="{h}" fill="#2F5FA8" fill-opacity=".10"/>')
    g = [f'<g filter="url(#{"s" if kind == "Total" else "b"}{uid})">']
    for i in range(12):
        cx = pad_l + (i + .5) * pitch
        bw = pitch * .70
        if i == 0:
            if kind == 'Total':
                for k in MARKER_KDA:
                    y = kda_y(k, top, bottom)
                    g.append(f'<rect x="{cx - bw / 2 + 3:.1f}" y="{y - 1.6:.1f}" width="{bw - 6:.1f}" height="3.2" rx="1" fill="#000" fill-opacity="{.62 if k in (75, 25) else .4}"/>')
            continue
        if LANE_GROUP[i] is None:
            continue
        if kind == 'Total':
            for (pk, op, th) in total_pattern():
                y = kda_y(pk, top, bottom)
                g.append(f'<rect x="{cx - bw / 2:.1f}" y="{y - th / 2:.1f}" width="{bw:.1f}" height="{th:.1f}" rx="1" fill="#000" fill-opacity="{min(.75, op * LOAD[i] * 1.05):.2f}"/>')
            g.append(f'<rect x="{cx - bw / 2:.1f}" y="{top}" width="{bw:.1f}" height="{bottom - top}" fill="#000" fill-opacity="{.07 * LOAD[i]:.3f}"/>')
        else:
            y = kda_y(bands_y[kind], top, bottom)
            scale = {'PSA': 1700, 'AR': 1500, 'GAPDH': 4300}[kind]
            v = BANDS[kind][i] / scale
            th = 5.5 + 5 * min(1, v)
            g.append(f'<rect x="{cx - bw / 2:.1f}" y="{y - th / 2:.1f}" width="{bw:.1f}" height="{th:.1f}" rx="2" fill="#000" fill-opacity="{min(.96, .10 + .9 * v):.2f}"/>')
            if kind == 'PSA':  # a faint band the antibody also sees, higher up, in every lane
                y2 = kda_y(58, top, bottom)
                g.append(f'<rect x="{cx - bw / 2:.1f}" y="{y2 - 2:.1f}" width="{bw:.1f}" height="4" rx="2" fill="#000" fill-opacity="{.10 * LOAD[i]:.2f}"/>')
            if kind == 'AR':
                y2 = kda_y(45, top, bottom)
                g.append(f'<rect x="{cx - bw / 2:.1f}" y="{y2 - 2:.1f}" width="{bw:.1f}" height="4" rx="2" fill="#000" fill-opacity="{.07 * LOAD[i]:.2f}"/>')
    g.append('</g>')
    out.append(''.join(g))
    if kda:
        for k in MARKER_KDA:
            y = kda_y(k, top, bottom)
            out.append(f'<text class="m" x="{pad_l - 10}" y="{y + 4:.1f}" text-anchor="end">{k}</text>'
                       f'<line x1="{pad_l - 7}" x2="{pad_l - 4}" y1="{y:.1f}" y2="{y:.1f}" stroke="var(--mu)" stroke-width="1"/>')
        out.append(f'<text class="m" x="{pad_l - 10}" y="11" text-anchor="end">kDa</text>')
    if lanes:
        for i in range(13):
            x = pad_l + i * pitch
            out.append(f'<line x1="{x:.1f}" x2="{x + (bottom - top) * .0:.1f}" y1="0" y2="{h}" stroke="#2F5FA8" stroke-opacity=".45" stroke-width="1"/>')
    if boxes and kind != 'Total':
        y = kda_y(bands_y[kind], top, bottom)
        for i in range(1, 10):
            x = pad_l + i * pitch + pitch * .09
            sat = kind == 'GAPDH' and i in SATURATED
            out.append(f'<rect x="{x:.1f}" y="{y - 9:.1f}" width="{pitch * .82:.1f}" height="18" rx="2" fill="none" stroke="{"#C98A00" if sat else "#2F5FA8"}" stroke-width="{1.6 if i == sel else 1}"/>')
            if numbers:
                out.append(f'<text x="{x + pitch * .41:.1f}" y="{y + 22:.1f}" text-anchor="middle" fill="#1b1b1b" font-weight="{600 if i == sel else 400}">{numbers[i]:,}</text>')
    out.append('</svg>')
    return ''.join(out)


def lane_header(w, sel=None):
    pad_l, pitch = lane_geom(w)
    bold = ' font-weight="600"'
    cells = ''.join(f'<text class="{"t" if i == sel else "m"}" x="{pad_l + (i + .5) * pitch:.1f}" y="14" text-anchor="middle"'
                    f'{bold if i == sel else ""}>{i + 1}</text>' for i in range(12))
    return f'<svg class="bvimg" width="{w}" height="20"><rect width="{w}" height="20" fill="var(--panel)"/><text class="m" x="{pad_l - 10}" y="14" text-anchor="end">Lane</text>{cells}</svg>'


def lane_grid(w, rows, sel=None):
    """Rows under the picture, a column for each lane: rows = [(label, [12 cells])]."""
    pad_l, pitch = lane_geom(w)
    cols = f'{pad_l - 4}px ' + ' '.join(f'{pitch:.2f}px' for _ in range(12)) + ' 1fr'
    out = [f'<div class="lgrid" style="grid-template-columns:{cols}">']
    for ri, (label, cells) in enumerate(rows):
        first = ' first' if ri == 0 else ''
        out.append(f'<span class="h{first}">{label}</span>')
        for i, c in enumerate(cells):
            cls = ''
            if isinstance(c, tuple):
                c, cls = c
            out.append(f'<span class="{cls}{first}{" sel" if i == sel else ""}">{c}</span>')
        out.append(f'<span class="{first.strip()}"></span>')
    out.append('</div>')
    return ''.join(out)


def profile(w, h, lane, kind='PSA'):
    """The lane's brightness from the top of the picture to the bottom, the background under it and the band's area."""
    x0, x1, y0, y1 = 82, w - 22, 10, h - 24
    n = 260
    peaks = [(58, .10 * LOAD[lane], 3.0), (33, BANDS[kind][lane] / 1700, 3.4), (22, .03, 4)]
    pos = [kda_y(k, 0, 1) for k, _, _ in peaks]
    ys, base = [], []
    rnd = random.Random(lane)
    for i in range(n):
        u = i / (n - 1)
        b = .10 + .05 * math.sin(u * 2.4) + .03 * u
        v = b
        for (k, a, wd), p in zip(peaks, pos):
            v += a * math.exp(-.5 * ((u - p) / (wd / 190)) ** 2)
        ys.append(v + rnd.uniform(-.006, .006))
        base.append(b - .008)
    top = max(ys) * 1.12

    def px(i):
        return x0 + i / (n - 1) * (x1 - x0)

    def py(v):
        return y1 - v / top * (y1 - y0)
    p = pos[1]
    a, b = int((p - .042) * (n - 1)), int((p + .042) * (n - 1))
    areapts = ' '.join(f'{px(i):.1f},{py(ys[i]):.1f}' for i in range(a, b + 1)) + ' ' + ' '.join(f'{px(i):.1f},{py(base[i]):.1f}' for i in range(b, a - 1, -1))
    out = [f'<svg class="prof" width="{w}" height="{h}" viewBox="0 0 {w} {h}">',
           f'<line x1="{x0}" x2="{x1}" y1="{y1}" y2="{y1}" stroke="var(--fa)"/><line x1="{x0}" x2="{x0}" y1="{y0}" y2="{y1}" stroke="var(--fa)"/>',
           f'<polygon points="{areapts}" fill="#2F5FA8" fill-opacity=".30"/>',
           '<polyline points="' + ' '.join(f'{px(i):.1f},{py(base[i]):.1f}' for i in range(n)) + '" fill="none" stroke="var(--mu)" stroke-width="1" stroke-dasharray="4 3"/>',
           '<polyline points="' + ' '.join(f'{px(i):.1f},{py(ys[i]):.1f}' for i in range(n)) + '" fill="none" stroke="var(--text)" stroke-width="1.3" stroke-linejoin="round"/>',
           f'<line x1="{px(a):.1f}" x2="{px(a):.1f}" y1="{y0 + 6}" y2="{y1}" stroke="#2F5FA8" stroke-width="1"/><line x1="{px(b):.1f}" x2="{px(b):.1f}" y1="{y0 + 6}" y2="{y1}" stroke="#2F5FA8" stroke-width="1"/>']
    for k in [250, 150, 100, 75, 50, 37, 25, 20, 15]:
        x = x0 + kda_y(k, 0, 1) * (x1 - x0)
        out.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{y1}" y2="{y1 + 4}" stroke="var(--fa)"/><text x="{x:.1f}" y="{y1 + 16}" text-anchor="middle">{k}</text>')
    out.append(f'<text x="{x0 - 22}" y="{y1 + 16}" text-anchor="end">kDa</text>')
    out.append(f'<text transform="translate(58,{(y0 + y1) / 2}) rotate(-90)" text-anchor="middle">Brightness</text>')
    out.append(f'<text class="t" x="{px((a + b) // 2):.1f}" y="{y0 + 2}" text-anchor="middle" font-weight="600">PSA</text>')
    out.append(f'<text x="{x0 + kda_y(58, 0, 1) * (x1 - x0):.1f}" y="{py(ys[int(pos[0] * (n - 1))]) - 6:.1f}" text-anchor="middle">not measured</text>')
    out.append(f'<text x="{x1 - 4}" y="{py(base[n - 30]) - 5:.1f}" text-anchor="end">background</text>')
    out.append('</svg>')
    return ''.join(out)


# ---------------------------------------------------------------- Western blot: the rail

W_RAIL = ['Your blots', 'Lanes', 'Your samples', 'Bands', 'Normalise', 'Compare groups', 'Report']
W_LATER = ['', 'which lane holds which sample', 'the groups and anything else that differs', 'each band’s number, after its background',
           'even out the loading', 'one value per sample, tests and figures', 'figures, tables, methods and the uncropped blots']
W_FACTS = 'Western blot · human · 1 membrane, 4 pictures · on This Mac'
W_PROJECT = 'LNCaP R1881 blots'


def rail_rows(names, later, states, sums):
    rows = []
    for i, nm in enumerate(names):
        st = states[i] if i < len(states) else ''
        su = sums[i] if i < len(sums) and sums[i] else later[i]
        rows.append((st, f'{i + 1} {nm}', su))
    return rows


LINKED = 'Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.'
VIEW_W = 836


def thumb(kind, uid):
    return blot(kind, 400, 300, uid, top=30, bottom=280, lanes=False, kda=False, pad_l=10).replace('class="bvimg" width="400" height="300"', 'class="fig"')


def blots():
    rows = [
        ('blot1_PSA.tif', 'PSA<span class="tagg">Guess</span>', field('Protein of interest', dd=True), '1', '1,440 × 1,080', '16-bit', '41,260'),
        ('blot1_AR.tif', 'AR<span class="tagg">Guess</span>', field('Protein of interest', dd=True), '1', '1,440 × 1,080', '16-bit', '52,804'),
        ('blot1_GAPDH.tif', 'GAPDH<span class="tagg">Guess</span>', field('Loading control, one protein', dd=True), '1', '1,440 × 1,080', '16-bit',
         ('65,535 · 212 pixels', 'w')),
        ('blot1_StainFree.tif', 'Total protein<span class="tagg">Guess</span>', field('Loading control, total protein', dd=True), '1', '1,440 × 1,080', '16-bit', '38,112'),
        '<tr class="subh"><td colspan="7">Set aside<span>Saved for a figure: the brightness was changed when it was saved, so it can’t be measured.</span></td></tr>',
        (('Fig2_PSA_final.jpg', 'mu'), ('–', 'mu'), ('8-bit JPEG, in colour', 'mu'), ('–', 'mu'), ('1,200 × 420', 'mu'), ('8-bit', 'mu'), ('–', 'mu')),
    ]
    tb = table(['Picture', 'Shows', 'It is', 'Membrane', 'Pixels', 'Depth', 'Brightest pixel'], rows, [None, 132, 208, 86, 104, 58, 138],
               align=['', '', '', 'c', 'r', 'r', 'r'])
    pics = ''.join(cell(thumb(k, f't{i}'), nm, 205) for i, (k, nm) in enumerate([('PSA', 'PSA'), ('AR', 'AR'), ('GAPDH', 'GAPDH'), ('Total', 'Total protein')]))
    main = ('<div class="gtitle">Your blots</div>'
            '<div class="prose line1">Check that Sandhill read each picture as the imager saved it, and say what each one shows. The numbers come from the imager’s own 16-bit '
            'pictures, never from a picture saved for a figure.</div>'
            f'<span class="mu line1">{LINKED}</span>'
            '<div style="font-weight:600">4 pictures of 1 membrane, 16-bit, 12.4 MB, in /Volumes/Lab/Blots/2026-11-20 LNCaP R1881</div>'
            '<div class="frow"><span>Show the bands</span><span class="pills"><span class="pill on">Dark on light</span><span class="pill">As the imager saved them</span></span>'
            '<span class="mu">For looking only: it never changes the numbers.</span></div>'
            + tb + f'<div class="grid" style="max-width:860px">{pics}</div>')
    checks = (chk('warn', 'GAPDH: 212 pixels sit on the top value (65,535), in lanes 5 to 7. Those bands were brighter than the camera could record, so their numbers '
                  'come out too low. A shorter exposure of the same blot would fix it.')
              + chk('ok', 'All 4 pictures are the imager’s own: 16-bit, one colour, not compressed.')
              + chk('ok', 'The 4 pictures are the same size and were taken without moving the membrane, so they share their lanes.')
              + chk('ok', '1 picture set aside: saved for a figure.'))
    cards = (scard('Loading control', '<span class="mu">Total protein and GAPDH are both here. Normalise will suggest total protein: it uses the whole lane, '
                   'and one protein can change with the treatment or run out of range.</span>')
             + scard('Antibodies', '<span class="mu">Optional. The maker, catalogue number and dilution of each antibody go into the methods, as journals ask.</span>'
                     + btn('Add the Antibodies…')))
    notes = notes_col(1, checks, 'each picture’s brightest pixel. At 65,535 the camera ran out of room; under about 2,000 the bands are close to the noise. '
                      'The pictures below should be the blots you remember, the right way up.', cards)
    ft = foot('warn', '1 warning: look at it, then continue.', [btn('Add Pictures…'), btn('Continue', 'pri')])
    rows_ = rail_rows(W_RAIL, W_LATER, ['now'], ['4 pictures of 1 membrane, 16-bit'])
    return guide('blots', W_PROJECT, W_FACTS, [], rows_, main, notes, ft)


def view(bar, body):
    return f'<div class="bv" style="width:{VIEW_W}px"><div class="bvbar">{bar}</div>{body}</div>'


def seg(items, on):
    return '<span class="seg">' + ''.join(f'<span class="{"on" if i == on else ""}">{t}</span>' for i, t in enumerate(items)) + '</span>'


def lanes():
    holds = ['Marker'] + ['Sample'] * 9 + [('Empty', 'mu')] * 2
    names = [('–', 'mu')] + [field(n) for n in LANES[1:10]] + [('–', 'mu')] * 2
    groups = [('–', 'mu')] + [g for g in LANE_GROUP[1:10]] + [('–', 'mu')] * 2
    exps = [('–', 'mu')] + [str(r) for r in (1, 2, 3) for _ in GROUPS] + [('–', 'mu')] * 2
    bar = (seg(['Total protein', 'PSA', 'AR', 'GAPDH'], 0) + '<span class="mu">12 lanes, found on Total protein</span><span class="grow"></span>'
           + btn('Add a Lane') + btn('Find the Lanes Again') + f'<span class="ib">{ic("fit")}</span>')
    body = (lane_header(VIEW_W) + blot('Total', VIEW_W, 286, 'ln')
            + lane_grid(VIEW_W, [('Holds', holds), ('Sample', names), ('Group', groups), ('Experiment', exps)]))
    main = ('<div class="gtitle">Lanes</div>'
            '<div class="prose line1">Sandhill found the lanes on the total-protein picture. Drag an edge to move it, and say what each lane holds. '
            'The same lanes are used on every picture of this membrane.</div>'
            + view(bar, body)
            + f'<div class="brow">{btn("Paste the Loading Order…")}<span class="mu">One name for each lane, from a spreadsheet or your notebook: Sandhill fills in the row.</span></div>'
            + f'<div class="brow">{btn("Straighten…")}<span class="mu">Turns the picture when the gel ran at a slant, before the lanes are found.</span></div>')
    checks = (chk('warn', 'The groups and experiments are guesses from the sample names. Check them, then Confirm.')
              + chk('ok', '12 lanes found; their edges are used on all 4 pictures.')
              + chk('ok', 'Lane 1 looks like a size marker: sharp, evenly spread bands and no smear.')
              + chk('ok', 'Lanes 11 and 12 hold nothing and aren’t measured.'))
    cards = (scard('Marker sizes', '<span class="mu">Lane 1, from the top: 250, 150, 100, 75, 50, 37, 25, 20 and 15 kDa. They give every band its size, '
                   'here and on the figure.</span>' + btn('Change the Sizes…'))
             + scard('Samples', '<span class="mu">Vehicle, R1881 and Enza: 3 lanes each, one from each of 3 experiments.</span>'
                     '<span class="mu">An experiment is cells grown and treated on another day. It is what counts as one replicate.</span>'
                     + btn('Confirm the Lanes and Samples', 'pri')))
    notes = notes_col(1, checks, 'every blue line should run between two lanes, not through one. A lane that bends or runs into its neighbour gives its '
                      'neighbour some of its signal.', cards)
    ft = foot('warn', 'Confirm the lanes and samples to continue.', [btn('Continue', 'pri')])
    rows_ = rail_rows(W_RAIL, W_LATER, ['warn', 'now'], ['4 pictures of 1 membrane, 16-bit, 1 warning', '12 lanes: a marker, 9 samples, 2 empty'])
    return guide('lanes', W_PROJECT, W_FACTS, ['lanes.tsv'], rows_, main, notes, ft)


def bands():
    sel = 5
    num = lambda k: [('–', 'mu')] + [(f'{BANDS[k][i]:,}', 'w' if (k == 'GAPDH' and i in SATURATED) else '') for i in range(1, 10)] + [('–', 'mu')] * 2
    names = [('M', 'mu')] + LANES[1:10] + [('–', 'mu')] * 2
    bar = (seg(['PSA', 'AR', 'GAPDH', 'Total protein'], 0) + '<span class="mu">Background</span>' + field('Under the lane’s profile', dd=True)
           + '<span class="grow"></span>' + btn('Add a Band') + btn('Find the Bands Again') + f'<span class="ib">{ic("fit")}</span>')
    body = (lane_header(VIEW_W, sel) + blot('PSA', VIEW_W, 228, 'bd', boxes=True, numbers=BANDS['PSA'], sel=sel)
            + lane_grid(VIEW_W, [('Sample', names), ('PSA', num('PSA')), ('AR', num('AR')), ('GAPDH', num('GAPDH')), ('Total', num('Total'))], sel))
    prof = (f'<div class="bv" style="width:{VIEW_W}px"><div class="bvbar"><b>Lane 6 · R1881_2</b><span class="mu">from the top of the picture to the bottom</span>'
            f'<span class="grow"></span><span class="mu">PSA {BANDS["PSA"][sel]:,} · background 7% of the band · no pixel at the top value</span></div>{profile(VIEW_W, 150, sel)}</div>')
    main = ('<div class="gtitle">Bands</div>'
            '<div class="prose line1">Click the band to measure in one lane; Sandhill finds it in the others. A band’s number is its light added up, after taking away the '
            'background under it. The numbers under the picture are in thousands.</div>'
            + view(bar, body) + prof)
    checks = (chk('warn', 'GAPDH: the bands in lanes 5 to 7 hold pixels at the top value. Their numbers are too low, so Normalise will suggest total protein.')
              + chk('ok', 'PSA: one band in each of the 9 sample lanes, at 33 kDa by the marker.')
              + chk('ok', 'AR at 110 kDa and GAPDH at 37 kDa: one band in each sample lane.')
              + chk('ok', 'Every band stands at least 3 times above its background.')
              + chk('ok', 'Total protein is each whole lane, from 250 to 15 kDa.'))
    cards = (scard('How a band is measured', '<span class="mu">Its box runs from the dip above the band to the dip below it on the lane’s profile. The background is the '
                   'line a ball would roll along under the profile; the band is what stands above that line.</span>')
             + scard('Fixed by hand', '<span class="mu">Nothing yet. Drag a box or its edges on the profile; every fix is kept and listed in the report.</span>'))
    notes = notes_col(1, checks, 'each box should hold the whole band and nothing else. A band wider than its lane, or one with a flat top on the profile, was too '
                      'strong for the camera or the gel.', cards)
    ft = foot('warn', '1 warning: look at it, then continue.', [btn('Continue', 'pri')])
    rows_ = rail_rows(W_RAIL, W_LATER, ['warn', 'ok', 'ok', 'onwarn'],
                      ['4 pictures of 1 membrane, 16-bit, 1 warning', '12 lanes: a marker, 9 samples, 2 empty', '3 groups, 3 experiments', '3 proteins and total protein, 1 warning'])
    return guide('bands', W_PROJECT, W_FACTS, ['lanes.tsv', 'bands.tsv'], rows_, main, notes, ft)


def fig_loading():
    x0, y0, x1, y1 = 58, 16, 466, 268
    out = [frame(x0, y0, x1, y1), ylab('Total protein, share of the average lane', x0, y0, y1)]
    tot = [BANDS['Total'][i] for i in range(1, 10)]
    m = mean(tot)
    lo, hi = 0, 1.4

    def yy(v):
        return y1 - (v - lo) / (hi - lo) * (y1 - y0)
    for k in [0, .25, .5, .75, 1, 1.25]:
        out.append(ytick(x0, yy(k), f'{k:g}'))
    out.append(f'<line x1="{x0}" x2="{x1}" y1="{yy(1):.1f}" y2="{yy(1):.1f}" stroke="#888" stroke-width=".8" stroke-dasharray="4 3"/>')
    bw = (x1 - x0 - 10) / 9
    for j, i in enumerate(range(1, 10)):
        x = x0 + 5 + j * bw
        v = tot[j] / m
        out.append(f'<rect x="{x + 3:.1f}" y="{yy(v):.1f}" width="{bw - 6:.1f}" height="{y1 - yy(v):.1f}" fill="{NPG[LANE_GROUP[i]]}" fill-opacity=".9" stroke="#000" stroke-width=".6"/>')
        out.append(xlab(x + bw / 2 + 6, y1, LANES[i], 10.5, 38))
    x = 150
    for g in GROUPS:
        out.append(f'<circle cx="{x}" cy="346" r="4" fill="{NPG[g]}" stroke="#000" stroke-width=".6"/><text x="{x + 8}" y="350" font-size="11" fill="#000">{g}</text>')
        x += 30 + 6.4 * len(g)
    return fig_frame(''.join(out))


def fig_gapdh():
    x0, y0, x1, y1 = 58, 16, 466, 296
    out = [frame(x0, y0, x1, y1), ylab('GAPDH band', x0, y0, y1),
           f'<text x="{(x0 + x1) / 2}" y="{y1 + 34}" font-size="12" fill="#000" text-anchor="middle">Total protein in the lane</text>']
    xs = [BANDS['Total'][i] / 1000 for i in range(1, 10)]
    ys = [BANDS['GAPDH'][i] / 1000 for i in range(1, 10)]
    xl, xh, yl, yh = 35, 50, 3.0, 5.0

    def xx(v):
        return x0 + (v - xl) / (xh - xl) * (x1 - x0)

    def yy(v):
        return y1 - (v - yl) / (yh - yl) * (y1 - y0)
    for k in [36, 40, 44, 48]:  # thousands
        out.append(f'<line x1="{xx(k):.1f}" x2="{xx(k):.1f}" y1="{y1}" y2="{y1 + 4}" stroke="#000" stroke-width=".8"/>' + xlab(xx(k), y1, f'{k}'))
    for k in [3.0, 3.5, 4.0, 4.5, 5.0]:
        out.append(ytick(x0, yy(k), f'{k:.1f}'))
    ok = [(x, y) for j, (x, y) in enumerate(zip(xs, ys)) if (j + 1) not in SATURATED]
    slope = mean([y / x for x, y in ok])
    out.append(f'<line x1="{xx(xl):.1f}" y1="{yy(slope * xl):.1f}" x2="{xx(xh):.1f}" y2="{yy(slope * xh):.1f}" stroke="#888" stroke-width=".9" stroke-dasharray="4 3"/>')
    for j, (x, y) in enumerate(zip(xs, ys)):
        i = j + 1
        sat = i in SATURATED
        out.append(f'<circle cx="{xx(x):.1f}" cy="{yy(y):.1f}" r="4.2" fill="{"#fff" if sat else NPG[LANE_GROUP[i]]}" stroke="{NPG[LANE_GROUP[i]] if sat else "#000"}" stroke-width="{1.8 if sat else .7}"/>')
    sx = mean([xs[i - 1] for i in SATURATED])
    sy = min(ys[i - 1] for i in SATURATED)
    out.append(f'<text x="{xx(sx):.1f}" y="{yy(sy) + 20:.1f}" font-size="10.5" fill="#000" text-anchor="middle">lanes 5 to 7</text>')
    out.append(f'<line x1="{x0 + 10}" x2="{x0 + 34}" y1="{y0 + 14}" y2="{y0 + 14}" stroke="#888" stroke-width=".9" stroke-dasharray="4 3"/>'
               f'<text x="{x0 + 40}" y="{y0 + 18}" font-size="10.5" fill="#555">in step with total protein</text>')
    return fig_frame(''.join(out))


def normalise():
    vals, comp = western_results('PSA')
    tot = [BANDS['Total'][i] for i in range(1, 10)]
    spread = (max(tot) - min(tot)) / mean(tot)
    rows = []
    base = mean([BANDS['PSA'][i] / BANDS['Total'][i] for i in range(1, 10) if LANE_GROUP[i] == 'Vehicle'])
    gm = 2 ** mean([math.log2(BANDS['PSA'][i] / BANDS['Total'][i]) for i in range(1, 10) if LANE_GROUP[i] == 'Vehicle'])
    for i in range(1, 10):
        ratio = BANDS['PSA'][i] / BANDS['Total'][i]
        rows.append((f'{i + 1}', LANES[i], dot(NPG[LANE_GROUP[i]]) + LANE_GROUP[i], f'{BANDS["PSA"][i]:,}', f'{BANDS["Total"][i]:,}', f'{ratio * 1000:.1f}', f'{ratio / gm:.2f}'))
    tb = table(['Lane', 'Sample', 'Group', 'PSA', 'Total protein', 'PSA ÷ total protein × 1,000', 'Fold of Vehicle'], rows, [52, 110, 120, 90, 110, None, 120],
               'tight', align=['c', '', '', 'r', 'r', 'r', 'r'])
    main = ('<div class="gtitle">Normalise</div>'
            '<div class="prose line1">No two lanes hold exactly the same amount of protein. Each band is divided by its own lane’s loading control, so that what is left is '
            'the protein and not the loading.</div>'
            '<div class="frow"><span>Divide each band by its lane’s</span><span class="pills"><span class="pill on">Total protein</span><span class="pill">GAPDH</span>'
            '<span class="pill">Nothing</span></span><span class="mu">Suggested: GAPDH ran out of range in 3 lanes.</span></div>'
            '<div class="frow"><span>Show each protein as</span><span class="pills"><span class="pill on">Fold of Vehicle</span><span class="pill">As measured</span></span>'
            '<span class="mu">Vehicle’s samples average 1; each keeps its own value.</span></div>'
            f'<div class="grid" style="max-width:860px">{cell(fig_loading(), "Total protein in each lane", 380)}{cell(fig_gapdh(), "GAPDH against total protein", 380)}</div>'
            + tb)
    checks = (chk('warn', 'GAPDH holds pixels at the camera’s top value in lanes 5 to 7 (open circles): it stops rising where total protein still does, so dividing by it '
                  'would make those lanes look higher than they are.')
              + chk('ok', f'Total protein differs by {spread * 100:.0f}% at most between lanes: that is the unevenness dividing by it takes out.')
              + chk('ok', 'Total protein doesn’t follow the groups: the three groups’ lanes average within 4% of each other.'))
    cards = scard('Why total protein', '<span class="mu">It adds up everything in the lane, so one protein changing with the treatment can’t tilt it, and it stays in range '
                  'where a strong housekeeping band runs out. Several journals now prefer it. GAPDH stays a choice.</span>')
    notes = notes_col(1, checks, 'the left figure should be flat, and no group should sit above the others. In the right figure the dots should follow the dashed line: '
                      'dots that flatten out are bands the camera or the antibody couldn’t follow.', cards)
    ft = foot('warn', 'Normalised to total protein. 1 warning says why not GAPDH.', [btn('Change…'), btn('Continue', 'pri')])
    rows_ = rail_rows(W_RAIL, W_LATER, ['warn', 'ok', 'ok', 'warn', 'onwarn'],
                      ['4 pictures of 1 membrane, 16-bit, 1 warning', '12 lanes: a marker, 9 samples, 2 empty', '3 groups, 3 experiments',
                       '3 proteins and total protein, 1 warning', 'Divided by total protein'])
    return guide('normalise', W_PROJECT, W_FACTS, ['lanes.tsv', 'bands.tsv', 'normalised.tsv'], rows_, main, notes, ft)


def fig_panel():
    """The blot as a paper shows it: strips cut from the pictures, the lanes labelled, sizes at the right."""
    w, h = FW, FH
    lx, rx = 96, 420
    pitch = (rx - lx) / 9
    out = [blot_defs('fp')]
    # the treatments over the lanes
    for r, (lab, marks) in enumerate([('R1881', '−++' * 3), ('Enzalutamide', '−−+' * 3)]):
        y = 44 + r * 16
        out.append(f'<text x="{lx - 8}" y="{y}" font-size="11" fill="#000" text-anchor="end">{lab}</text>')
        for i, mk in enumerate(marks):
            out.append(f'<text x="{lx + (i + .5) * pitch:.1f}" y="{y}" font-size="12" fill="#000" text-anchor="middle">{mk}</text>')
    for e in range(3):
        xa, xb = lx + e * 3 * pitch + 3, lx + (e + 1) * 3 * pitch - 3
        out.append(f'<line x1="{xa:.1f}" x2="{xb:.1f}" y1="22" y2="22" stroke="#000" stroke-width=".8"/>'
                   f'<text x="{(xa + xb) / 2:.1f}" y="17" font-size="11" fill="#000" text-anchor="middle">Experiment {e + 1}</text>')
    strips = [('AR', 110, 46, 1500), ('PSA', 33, 46, 1700), ('GAPDH', 37, 40, 4300), ('Total', None, 72, None)]
    y = 72
    for name, kda, sh, scale in strips:
        out.append(f'<rect x="{lx}" y="{y}" width="{rx - lx}" height="{sh}" fill="url(#gfp)" stroke="#000" stroke-width=".8"/>')
        g = [f'<g filter="url(#{"s" if name == "Total" else "b"}fp)" clip-path="inset(0)">']
        for j in range(9):
            i = j + 1
            cx = lx + (j + .5) * pitch
            bw = pitch * .72
            if name == 'Total':
                for (pk, op, th) in total_pattern():
                    if 30 <= pk <= 110:
                        yy = y + 6 + (math.log10(110) - math.log10(pk)) / (math.log10(110) - math.log10(30)) * (sh - 12)
                        g.append(f'<rect x="{cx - bw / 2:.1f}" y="{yy - 1.5:.1f}" width="{bw:.1f}" height="3" rx="1" fill="#000" fill-opacity="{min(.75, op * LOAD[i]):.2f}"/>')
            else:
                v = BANDS[name][i] / scale
                th = 6 + 5 * min(1, v)
                g.append(f'<rect x="{cx - bw / 2:.1f}" y="{y + sh / 2 - th / 2:.1f}" width="{bw:.1f}" height="{th:.1f}" rx="2" fill="#000" fill-opacity="{min(.96, .10 + .9 * v):.2f}"/>')
        g.append('</g>')
        out.append(''.join(g))
        out.append(f'<text x="{lx - 8}" y="{y + sh / 2 + 4}" font-size="12" fill="#000" text-anchor="end">{"Total protein" if name == "Total" else name}</text>')
        if kda:
            out.append(f'<line x1="{rx}" x2="{rx + 5}" y1="{y + sh / 2}" y2="{y + sh / 2}" stroke="#000" stroke-width=".8"/>'
                       f'<text x="{rx + 8}" y="{y + sh / 2 + 4}" font-size="11" fill="#000">{kda}</text>')
        else:
            for k, f in [(100, .08), (50, .62), (37, .86)]:
                out.append(f'<line x1="{rx}" x2="{rx + 5}" y1="{y + sh * f:.1f}" y2="{y + sh * f:.1f}" stroke="#000" stroke-width=".8"/>'
                           f'<text x="{rx + 8}" y="{y + sh * f + 4:.1f}" font-size="11" fill="#000">{k}</text>')
        y += sh + 8
    out.append(f'<text x="{rx + 8}" y="64" font-size="11" fill="#000">kDa</text>')
    return fig_frame(''.join(out), w, h)


def fig_western_dots():
    out = []
    xs = [(66, 250), (296, 466)]
    for (x0, x1), prot, show in zip(xs, ['PSA', 'AR'], [True, True]):
        vals, comp = western_results(prot)
        hi = 4 if prot == 'PSA' else 2
        out.append(dots_panel(vals, comp, x0, 58, x1, 300, -1, hi, title=None, show_y=True))
        out.append(f'<text x="{(x0 + x1) / 2}" y="22" font-size="12" fill="#000" text-anchor="middle">{prot}</text>')
    out.append(ylab('Band ÷ total protein, fold of Vehicle', 66, 58, 300, 46))
    out.append('<text x="240" y="346" font-size="10.5" fill="#444" text-anchor="middle">Dots: 3 experiments. Line: their mean on this scale. Bar: its 95% interval.</text>')
    return fig_frame(''.join(out))


def western_figure():
    rows = []
    sentence = []
    for prot in ['PSA', 'AR']:
        vals, comp = western_results(prot)
        for g in ['R1881', 'Enza']:
            d, lo, hi, p = comp[g]
            rows.append((prot, f'{g} against Vehicle', ffold(2 ** d), f'{ffold(2 ** lo)} to {ffold(2 ** hi)}', fp(p)))
        d, lo, hi, p = comp['R1881']
        sentence.append(f'{prot} is {ffold(2 ** d)} times Vehicle with R1881 (95% interval {ffold(2 ** lo)} to {ffold(2 ** hi)}, p {"= " if p >= .0001 else ""}{fp(p)})')
    tb = table(['Protein', 'Comparison', 'Fold', '95% interval', 'p'], rows, [120, None, 100, 150, 110], 'tight', align=['', '', 'r', 'r', 'r'])
    main = ('<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">One value for each sample, compared between the groups. A sample is one experiment, not one lane: lanes of the same sample would be '
            'averaged first.</div>'
            f'<span class="line1">{sentence[0]}; {sentence[1]}. 3 experiments in each group; each group against Vehicle, on log2 values.</span>'
            f'<div class="grid" style="max-width:860px">{cell(fig_panel(), "The blot for a figure", 418, btn("Options…"))}'
            f'{cell(fig_western_dots(), "Each protein, by group", 418, btn("Options…"))}</div>'
            + tb
            + f'<div class="brow">{btn("Save the Blot Figure…")}<span class="mu">TIFF, PNG or PDF at the pictures’ own resolution, with the labels and sizes.</span></div>'
            + f'<div class="brow">{btn("Show the Uncropped Blots")}<span class="mu">Each whole picture with its lanes, sizes and the cuts marked: what journals ask for beside a figure.</span></div>')
    checks = (chk('ok', 'Each group has 3 experiments; the tests use 3 values a group, not 9 lanes.')
              + chk('ok', 'Each strip of the figure is one cut from one picture, with one brightness setting for the whole strip.')
              + chk('ok', 'The lanes sit in the figure as they sat on the gel: none was moved or left out, so no dividing line is needed.')
              + chk('ok', 'The uncropped blots are saved in results/figures/uncropped/ and go into the report.'))
    cards = scard('What the figure never does', '<span class="mu">Brighten one lane alone, hide a band, or join lanes from different gels without a line between them. '
                  'A changed brightness is the same for the whole strip and is written in the methods.</span>')
    notes = notes_col(0, checks, 'the dots before the p-value: three experiments that agree are worth more than a small p. On this scale each step up is a doubling, '
                      'so a band twice as strong and one half as strong sit as far from 1.', cards)
    ft = foot('ok', '2 proteins compared across 3 groups.', [btn('Change…'), btn('Continue', 'pri')])
    rows_ = rail_rows(W_RAIL, W_LATER, ['warn', 'ok', 'ok', 'warn', 'warn', 'on'],
                      ['4 pictures of 1 membrane, 16-bit, 1 warning', '12 lanes: a marker, 9 samples, 2 empty', '3 groups, 3 experiments',
                       '3 proteins and total protein, 1 warning', 'Divided by total protein', '2 proteins, 3 groups'])
    return guide('western-figure', W_PROJECT, W_FACTS, ['lanes.tsv', 'bands.tsv', 'normalised.tsv', 'compare.tsv'], rows_, main, notes, ft)


# ---------------------------------------------------------------- RT-qPCR

Q_RAIL = ['Your plates', 'Targets', 'Your samples', 'Replicates and blanks', 'Reference genes', 'Compare groups', 'Report']
Q_LATER = ['', 'genes of interest and reference genes', 'the groups and anything else that differs', 'wells that disagree, and the blanks',
           'are they steady across the groups', 'fold changes, tests and figures', 'figures, tables, methods and the MIQE list']
Q_FACTS = 'RT-qPCR · human · 3 plates, 9 samples, 6 targets · on This Mac'
Q_PROJECT = 'LNCaP R1881 qPCR'
SNAMES = [s for s, _, _ in SAMPLES]


def plate_grid(pi, sel=None):
    t0, t1 = PLATES[pi][1]
    out = ['<div class="plate" style="grid-template-columns:22px repeat(12, 1fr)"><span></span>'
           + ''.join(f'<span class="hd">{c}</span>' for c in range(1, 13))]
    for r, row in enumerate('ABCDEFGH'):
        out.append(f'<span class="hd">{row}</span>')
        for c in range(12):
            cls, top, val = 'empty', '', ''
            if r < 6 and c < 9:
                t = t0 if r < 3 else t1
                cls = 't0' if r < 3 else 't1'
                top, val = SNAMES[c], f'{WELLS[(t, SNAMES[c])][r % 3]:.2f}'
            elif r >= 6 and c < 6:
                cls = ('t0' if c < 3 else 't1') + ' blank'
                top = 'NTC' if r == 6 else 'No-RT'
                val = '37.92' if (pi == 0 and r == 6 and c == 4) else '–'
            if (r, c) == sel:
                cls += ' sel'
            inner = f'<span class="s">{top}</span><b>{val}</b>' if top else ''
            out.append(f'<span class="well {cls}">{inner}</span>')
    out.append('</div>')
    return ''.join(out)


def plates():
    rows = [(f, 'QuantStudio, Results sheet', '66 of 96', ', '.join(ts), '9, and 2 kinds of blank', 'Amplification and melt') for f, ts in PLATES]
    tb = table(['File', 'Read as', 'Wells in use', 'Targets', 'Samples', 'Curves in the file'], rows, [None, 172, 90, 112, 150, 146], align=['', '', 'r', '', '', ''])
    t0, t1 = PLATES[0][1]
    legend = (f'<div class="lg"><span><i class="sq" style="background:rgba(60,84,136,.55)"></i>{t0}</span><span><i class="sq" style="background:rgba(243,155,127,.8)"></i>{t1}</span>'
              '<span>Dashed: a blank. NTC has water in place of the sample; No-RT is RNA that was never copied into DNA.</span><span>–: no Cq</span></div>')
    well = WELLS[('KLK3', 'R1881_2')][1]
    pick = (f'<div class="frow"><b>B5</b><span class="mu">Sample</span>{field("R1881_2")}<span class="mu">Target</span>{field("KLK3", dd=True)}<span class="mu">Holds</span>'
            f'{field("Sample", dd=True)}<span class="mu">Cq</span><span>{well:.2f}</span><span class="mu">from the file; never changed here</span></div>')
    main = ('<div class="gtitle">Your plates</div>'
            '<div class="prose line1">Check that Sandhill read each plate as the machine exported it: which well holds which sample and which target. Select wells to change '
            'them. Nothing is worked out until the plates are right.</div>'
            f'<span class="mu line1">{LINKED}</span>'
            '<div style="font-weight:600">3 plates, 198 wells in use, from a QuantStudio 5, in /Volumes/Lab/qPCR/2026-11-18 LNCaP R1881</div>'
            + tb
            + '<div class="frow"><span class="pills"><span class="pill on">Plate 1</span><span class="pill">Plate 2</span><span class="pill">Plate 3</span></span>'
              '<span class="mu">Colour by</span><span class="pills"><span class="pill on">Target</span><span class="pill">Sample</span><span class="pill">Group</span></span>'
              f'<span class="grow"></span>{btn("Paste a Layout…")}</div>'
            + plate_grid(0, (1, 4)) + legend + pick)
    checks = (chk('warn', 'Plate 2 names a sample “R1881-2”; plates 1 and 3 say “R1881_2”. Sandhill reads them as one sample. Say so if they aren’t.')
              + chk('ok', 'All 3 files are QuantStudio exports. The Cq, the sample and the target of each well were read from the Results sheet.')
              + chk('ok', 'Every sample has 3 wells of each target; each target’s 9 samples are all on one plate.')
              + chk('ok', 'Each target has 3 NTC and 3 No-RT wells.')
              + chk('ok', 'The amplification and melt curves are in the files; the later steps check them.'))
    cards = (scard('The machine’s own numbers', '<span class="mu">Sandhill uses the Cq the machine worked out, with the threshold it used (0.2 on all 3 plates), and '
                   'says so in the methods. It doesn’t fit the curves again.</span>')
             + scard('No names in the file?', '<span class="mu">Select wells and type, or paste the layout from a spreadsheet: 8 rows of 12.</span>'))
    notes = notes_col(1, checks, 'the plate should look the way you pipetted it: each target in the rows you remember, the blanks where you put them, and no well '
                      'that should be empty holding a number.', cards)
    ft = foot('warn', '1 name to check, then continue.', [btn('Add Plates…'), btn('Continue', 'pri')])
    rows_ = rail_rows(Q_RAIL, Q_LATER, ['now'], ['3 plates, 198 wells, from a QuantStudio 5'])
    return guide('plates', Q_PROJECT, Q_FACTS, [], rows_, main, notes, ft)


def fig_spread(wells=WELLS):
    """wells: (target, sample) -> Cq of its wells. A spread above the axis sits on its top, marked with a triangle and its value."""
    x0, y0, x1, y1 = 58, 16, 466, 296
    out = [frame(x0, y0, x1, y1), ylab('Spread of a sample’s 3 wells (SD, cycles)', x0, y0, y1)]
    lo, hi = 0, .8

    def yy(v):
        return y1 - (v - lo) / (hi - lo) * (y1 - y0)
    for k in [0, .2, .4, .6, .8]:
        out.append(ytick(x0, yy(k), f'{k:.1f}'))
    out.append(f'<line x1="{x0}" x2="{x1}" y1="{yy(.3):.1f}" y2="{yy(.3):.1f}" stroke="#888" stroke-width=".8" stroke-dasharray="4 3"/>'
               f'<text x="{x1 - 6}" y="{yy(.3) - 5:.1f}" font-size="10.5" fill="#555" text-anchor="end">0.3: look at the wells above this line</text>')
    bw = (x1 - x0) / 6
    rnd = random.Random(3)
    allsd = []
    for i, t in enumerate(TARGETS):
        cx = x0 + (i + .5) * bw
        for s, g, _ in SAMPLES:
            v = sd(wells[(t, s)])
            allsd.append(v)
            x = cx + rnd.uniform(-.28, .28) * bw
            big = v > .3
            if v > hi:
                out.append(f'<path d="M{x:.1f},{y0 + 2} l5,9 h-10 z" fill="{NPG[g]}" stroke="#000" stroke-width="1"/>'
                           f'<text x="{x + 9:.1f}" y="{y0 + 11}" font-size="10.5" fill="#000">{s}: {hu(v, 1)}</text>')
                continue
            out.append(f'<circle cx="{x:.1f}" cy="{yy(v):.1f}" r="{4.2 if big else 3.2}" fill="{NPG[g]}" stroke="#000" stroke-width="{1 if big else .6}"/>')
            if big:
                out.append(f'<text x="{x + 8:.1f}" y="{yy(v) + 4:.1f}" font-size="10.5" fill="#000">{s}</text>')
        out.append(f'<text x="{cx:.1f}" y="{y1 + 16}" font-size="11" font-style="italic" fill="#000" text-anchor="middle">{t}</text>')
    x = 150
    for g in GROUPS:
        out.append(f'<circle cx="{x}" cy="346" r="4" fill="{NPG[g]}" stroke="#000" stroke-width=".6"/><text x="{x + 8}" y="350" font-size="11" fill="#000">{g}</text>')
        x += 30 + 6.4 * len(g)
    return fig_frame(''.join(out)), sorted(allsd)[len(allsd) // 2]


def fig_melt(blank='G5'):
    x0, y0, x1, y1 = 58, 16, 466, 296
    out = [frame(x0, y0, x1, y1), ylab('Change in fluorescence (−dF/dT)', x0, y0, y1, 36),
           f'<text x="{(x0 + x1) / 2}" y="{y1 + 34}" font-size="12" fill="#000" text-anchor="middle">Temperature (°C)</text>']
    tl, th = 65, 95

    def xx(v):
        return x0 + (v - tl) / (th - tl) * (x1 - x0)

    def yy(v):
        return y1 - 8 - v * (y1 - y0 - 24)
    for k in [65, 70, 75, 80, 85, 90, 95]:
        out.append(f'<line x1="{xx(k):.1f}" x2="{xx(k):.1f}" y1="{y1}" y2="{y1 + 4}" stroke="#000" stroke-width=".8"/>' + xlab(xx(k), y1, f'{k}'))
    rnd = random.Random(11)
    for s, g, _ in SAMPLES:
        for _ in range(3):
            tm, hgt = 81.9 + rnd.gauss(0, .12), .82 + rnd.uniform(-.12, .12)
            pts = ' '.join(f'{xx(tl + i * .25):.1f},{yy(hgt * math.exp(-.5 * ((tl + i * .25 - tm) / 1.15) ** 2) + .02 + .01 * math.sin(i / 9)):.1f}' for i in range(121))
            out.append(f'<polyline points="{pts}" fill="none" stroke="{NPG[g]}" stroke-width="1" stroke-opacity=".8"/>')
    pts = ' '.join(f'{xx(tl + i * .25):.1f},{yy(.16 * math.exp(-.5 * ((tl + i * .25 - 74.5) / 1.5) ** 2) + .02):.1f}' for i in range(121))
    out.append(f'<polyline points="{pts}" fill="none" stroke="#000" stroke-width="1.4" stroke-dasharray="5 3"/>')
    out.append(f'<text x="{xx(74.5):.1f}" y="{yy(.16) - 8:.1f}" font-size="10.5" fill="#000" text-anchor="middle">blank {blank}: 74.5 °C</text>')
    out.append(f'<text x="{xx(81.9) + 30:.1f}" y="{yy(.9):.1f}" font-size="10.5" fill="#000">27 sample wells: 81.9 °C</text>')
    return fig_frame(''.join(out))


def replicates():
    fig, med = fig_spread()
    w = WELLS[('KLK3', 'R1881_2')]
    gap = w[1] - mean([w[0], w[2]])
    last = max(max(WELLS[('TMPRSS2', s)]) for s in SNAMES)
    rows = [('Plate 1', 'B5', 'R1881_2', 'KLK3', f'{w[1]:.2f}', f'its partners: {w[0]:.2f} and {w[2]:.2f}', f'{gap:.1f} cycles after its two partners',
             f'{cbx(False)} <span>Leave out</span><span class="tagg">Suggested</span>'),
            ('Plate 1', 'G5', 'NTC', 'TMPRSS2', '37.92', f'the latest sample: {last:.2f}', f'{37.92 - last:.1f} cycles after the samples', ('Not a sample', 'mu'))]
    tb = table(['Plate', 'Well', 'Holds', 'Target', 'Cq', 'Beside it', 'Why it is listed', 'In the results'], rows, [58, 42, 72, 80, 50, 196, None, 156],
               align=['', '', '', '', 'r', '', '', ''])
    main = ('<div class="gtitle">Replicates and blanks</div>'
            '<div class="prose line1">Before anything is worked out: do each sample’s 3 wells agree, are the blanks empty, and does each target give one product?</div>'
            f'<span class="line1">198 wells. 1 well disagrees with its two partners; 17 of 18 blanks have no Cq, and the one that has comes up {37.92 - last:.1f} cycles after the '
            'samples; each target melts at one temperature.</span>'
            + tiles([(f'{med:.2f}', 'Median spread of 3 wells', False), ('1', 'Well that disagrees', True), ('1 of 18', 'Blanks with a Cq', True), ('0', 'Wells with two melt peaks', False)])
            + f'<div class="grid" style="max-width:860px">{cell(fig, "How well each sample’s 3 wells agree", 418)}{cell(fig_melt(), "Melt curves · TMPRSS2", 418)}</div>'
            + tb)
    checks = (chk('warn', f'Plate 1, B5 (R1881_2, KLK3) is {gap:.1f} cycles from its two partners, which agree within {abs(w[0] - w[2]):.2f}. One well out of three that far off is '
                  'usually a pipetting slip. Leaving it out is suggested, not done: tick it, and the reason goes into the report.')
              + chk('warn', f'TMPRSS2’s blank G5 comes up at cycle 37.9, {37.92 - last:.1f} cycles after the latest sample, and melts at 74.5 °C, not 81.9: primers sticking to each '
                    'other, not sample. It can’t change the result.')
              + chk('ok', 'The other 17 blanks have no Cq.')
              + chk('ok', 'No sample well is later than cycle 35.')
              + chk('ok', 'Each target melts at one temperature in every sample well, within 0.4 °C.'))
    notes = notes_col(2, checks, 'one well far from its two partners is a slip; three wells that all disagree are a problem with the sample or the primers, and leaving '
                      'one out won’t mend it. A blank that comes up within 5 cycles of the samples means the target’s wells can’t be trusted.')
    ft = foot('warn', '2 warnings: look at them, then continue.', [btn('Leave Out a Well…'), btn('Continue', 'pri')])
    rows_ = rail_rows(Q_RAIL, Q_LATER, ['ok', 'ok', 'ok', 'onwarn'],
                      ['3 plates, 198 wells, from a QuantStudio 5', '3 genes of interest, 3 reference genes', '3 groups, 3 samples each', '2 warnings'])
    return guide('replicates', Q_PROJECT, Q_FACTS, ['wells.tsv'], rows_, main, notes, ft)


def fig_refs():
    out = []
    panels = [(58, 180), (204, 326), (350, 472)]
    y0, y1 = 30, 296
    for (x0, x1), t in zip(panels, REFS):
        vals = {g: [sample_cq(t, s) for s, gg, _ in SAMPLES if gg == g] for g in GROUPS}
        mid = round(mean([x for v in vals.values() for x in v]) * 2) / 2
        lo, hi = mid - 1.5, mid + 1.5
        out.append(frame(x0, y0, x1, y1))

        def yy(v, lo=lo, hi=hi):
            return y1 - (v - lo) / (hi - lo) * (y1 - y0)
        for k in [mid - 1, mid, mid + 1]:
            out.append(ytick(x0, yy(k), f'{k:g}'))
        out.append(f'<text x="{(x0 + x1) / 2}" y="{y0 - 8}" font-size="12" font-style="italic" fill="#000" text-anchor="middle">{t}</text>')
        bw = (x1 - x0) / 3
        for i, g in enumerate(GROUPS):
            cx = x0 + (i + .5) * bw
            m = mean(vals[g])
            out.append(f'<line x1="{cx - 11:.1f}" x2="{cx + 11:.1f}" y1="{yy(m):.1f}" y2="{yy(m):.1f}" stroke="#000" stroke-width="1.6"/>')
            for j, x in enumerate(vals[g]):
                out.append(f'<circle cx="{cx + (j - 1) * 6:.1f}" cy="{yy(x):.1f}" r="3.4" fill="{NPG[g]}" stroke="#000" stroke-width=".7"/>')
            out.append(xlab(cx + 8, y1, g, 10.5, 38))
    out.append(ylab('Cq of each sample (mean of its wells)', 58, y0, y1, 42))
    return fig_frame(''.join(out))


def fig_m(m):
    x0, y0, x1, y1 = 58, 16, 466, 296
    out = [frame(x0, y0, x1, y1), ylab('Stability (geNorm’s M): lower is steadier', x0, y0, y1)]
    lo, hi = 0, .7

    def yy(v):
        return y1 - (v - lo) / (hi - lo) * (y1 - y0)
    for k in [0, .1, .2, .3, .4, .5, .6]:
        out.append(ytick(x0, yy(k), f'{k:.1f}'))
    out.append(f'<line x1="{x0}" x2="{x1}" y1="{yy(.5):.1f}" y2="{yy(.5):.1f}" stroke="#888" stroke-width=".8" stroke-dasharray="4 3"/>'
               f'<text x="{x1 - 6}" y="{yy(.5) - 5:.1f}" font-size="10.5" fill="#555" text-anchor="end">0.5: steady below this line</text>')
    order = sorted(REFS, key=lambda t: -m[t])
    bw = (x1 - x0 - 60) / 3
    for i, t in enumerate(order):
        x = x0 + 30 + i * bw
        out.append(f'<rect x="{x + 22:.1f}" y="{yy(m[t]):.1f}" width="{bw - 44:.1f}" height="{y1 - yy(m[t]):.1f}" fill="#8491B4" stroke="#000" stroke-width=".6"/>'
                   f'<text x="{x + bw / 2:.1f}" y="{yy(m[t]) - 6:.1f}" font-size="11" fill="#000" text-anchor="middle">{m[t]:.2f}</text>'
                   f'<text x="{x + bw / 2:.1f}" y="{y1 + 16}" font-size="11" font-style="italic" fill="#000" text-anchor="middle">{t}</text>')
    return fig_frame(''.join(out))


def reference_genes():
    m = genorm_m()
    rows = []
    worst = 0.0
    for t in REFS:
        others = [r for r in REFS if r != t]
        rel = {g: mean([sample_cq(t, s) - mean([sample_cq(o, s) for o in others]) for s, gg, _ in SAMPLES if gg == g]) for g in GROUPS}
        raw = mean([sample_cq(t, s) for s in SNAMES])
        d1, d2 = rel['R1881'] - rel['Vehicle'], rel['Enza'] - rel['Vehicle']
        worst = max(worst, abs(d1), abs(d2))
        rows.append((f'<i>{t}</i>', f'{raw:.2f}', f'{d1:+.2f}'.replace('-', '−'), f'{d2:+.2f}'.replace('-', '−'), f'{m[t]:.2f}', cbx()))
    tb = table(['Reference gene', 'Mean Cq', 'Shift with R1881', 'Shift with Enza', 'Stability (M)', 'Use'], rows,
               [None, 110, 150, 150, 130, 60], 'tight', align=['', 'r', 'r', 'r', 'r', 'c'])
    tb += '<span class="mu line1">Shift: how far the gene’s Cq moves between Vehicle and the group, measured against the other two reference genes, in cycles.</span>'
    main = ('<div class="gtitle">Reference genes</div>'
            '<div class="prose line1">A reference gene shows how much RNA each sample gave, so it must not change with the treatment. This step checks that before any target '
            'is divided by it.</div>'
            f'<span class="line1">Between the groups, none of <i>GAPDH</i>, <i>HPRT1</i> and <i>TBP</i> moves against the other two by more than {worst:.2f} cycles. '
            'All three are used, as their average.</span>'
            f'<div class="grid" style="max-width:860px">{cell(fig_refs(), "Each reference gene, by group", 418)}{cell(fig_m(m), "How steady each one is against the others", 418)}</div>'
            + tb)
    checks = (chk('ok', f'No reference gene moves against the other two by more than 0.5 cycles between the groups (the largest shift is {worst:.2f}).')
              + chk('ok', f'All three are steady against each other: M from {min(m.values()):.2f} to {max(m.values()):.2f}, under 0.5.')
              + chk('ok', '3 reference genes are in use. The MIQE guidelines ask for more than one, each shown to be steady.'))
    cards = (scard('What this guards against', '<span class="mu">If the treatment changes a reference gene, every target looks changed the other way. One reference gene '
                   'can’t show that it moved; two or more can, because they would have to move together.</span>')
             + scard('With only one reference gene', '<span class="mu">Sandhill goes on, with a warning carried into Compare groups and the report, and shows that gene’s Cq '
                     'by group so a shift can at least be seen.</span>'))
    notes = notes_col(0, checks, 'in the left figure, a group that sits higher in every panel only had less RNA, which is what reference genes are for. A group that steps '
                      'up or down in one panel alone means that gene answers to the treatment: untick it.', cards)
    ft = foot('ok', '3 reference genes in use.', [btn('Continue', 'pri')])
    rows_ = rail_rows(Q_RAIL, Q_LATER, ['ok', 'ok', 'ok', 'warn', 'on'],
                      ['3 plates, 198 wells, from a QuantStudio 5', '3 genes of interest, 3 reference genes', '3 groups, 3 samples each', '2 warnings, 1 well left out',
                       'GAPDH, HPRT1 and TBP, all steady'])
    return guide('reference-genes', Q_PROJECT, Q_FACTS, ['wells.tsv', 'samples.tsv'], rows_, main, notes, ft)


def fig_fold(res):
    out = []
    panels = [(62, 190), (204, 332), (346, 474)]
    for (x0, x1), t in zip(panels, ['KLK3', 'TMPRSS2', 'FKBP5']):
        vals, comp = res[t]
        out.append(dots_panel(vals, comp, x0, 62, x1, 300, -1, 7, title=None, show_y=(t == 'KLK3'), ticks=[-1, 0, 1, 2, 3, 4, 5, 6]))
        out.append(f'<text x="{(x0 + x1) / 2}" y="22" font-size="12" font-style="italic" fill="#000" text-anchor="middle">{t}</text>')
    out.append(ylab('Relative expression, fold of Vehicle', 62, 62, 300, 40))
    out.append('<text x="240" y="346" font-size="10.5" fill="#444" text-anchor="middle">Dots: 3 samples. Line: their mean on this scale. Bar: its 95% interval.</text>')
    return fig_frame(''.join(out))


def fig_forest(res):
    x0, y0, x1, y1 = 150, 20, 462, 286
    out = [frame(x0, y0, x1, y1), f'<text x="{(x0 + x1) / 2}" y="{y1 + 34}" font-size="12" fill="#000" text-anchor="middle">Fold change against Vehicle</text>']
    lo, hi = -1, 6

    def xx(v):
        return x0 + (v - lo) / (hi - lo) * (x1 - x0)
    for k in range(-1, 7):
        out.append(f'<line x1="{xx(k):.1f}" x2="{xx(k):.1f}" y1="{y1}" y2="{y1 + 4}" stroke="#000" stroke-width=".8"/>' + xlab(xx(k), y1, f'{2 ** k:g}'))
    out.append(f'<line x1="{xx(0):.1f}" x2="{xx(0):.1f}" y1="{y0}" y2="{y1}" stroke="#888" stroke-width=".8" stroke-dasharray="4 3"/>')
    rowh = (y1 - y0) / 6
    k = 0
    for t in ['KLK3', 'TMPRSS2', 'FKBP5']:
        for g in ['R1881', 'Enza']:
            d, a, b, p = res[t][1][g]
            y = y0 + (k + .5) * rowh
            out.append(f'<line x1="{xx(a):.1f}" x2="{xx(b):.1f}" y1="{y:.1f}" y2="{y:.1f}" stroke="#000" stroke-width="1.2"/>'
                       f'<circle cx="{xx(d):.1f}" cy="{y:.1f}" r="4.4" fill="{NPG[g]}" stroke="#000" stroke-width=".7"/>'
                       f'<text x="{x0 - 8}" y="{y + 4:.1f}" font-size="11" fill="#000" text-anchor="end"><tspan font-style="italic">{t}</tspan> · {g}</text>')
            k += 1
    return fig_frame(''.join(out))


def fold_change():
    res = qpcr_results()
    rows, ps = [], []
    for t in ['KLK3', 'TMPRSS2', 'FKBP5']:
        for g in ['R1881', 'Enza']:
            ps.append(res[t][1][g][3])
    adj = holm(ps)
    k = 0
    for t in ['KLK3', 'TMPRSS2', 'FKBP5']:
        for g in ['R1881', 'Enza']:
            d, a, b, p = res[t][1][g]
            rows.append((f'<i>{t}</i>', f'{g} against Vehicle', f'{d:+.2f}'.replace('-', '−'), ffold(2 ** d), f'{ffold(2 ** a)} to {ffold(2 ** b)}', fp(p), fp(adj[k])))
            k += 1
    d, a, b, p = res['KLK3'][1]['R1881']
    d2, a2, b2, p2 = res['KLK3'][1]['Enza']
    tb = table(['Target', 'Comparison', 'Doublings', 'Fold change', '95% interval', 'p', 'Adjusted p'], rows, [110, None, 80, 100, 130, 96, 96], 'tight', align=['', '', 'r', 'r', 'r', 'r', 'r'])
    main = ('<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">Each target against the reference genes in every sample, then each group against Vehicle. A sample’s 3 wells are averaged first, so a '
            'group of 3 samples is 3 values.</div>'
            f'<span class="line1"><i>KLK3</i> is {ffold(2 ** d)} times Vehicle with R1881 (95% interval {ffold(2 ** a)} to {ffold(2 ** b)}) and {ffold(2 ** d2)} times with '
            f'enzalutamide added ({ffold(2 ** a2)} to {ffold(2 ** b2)}). <i>TMPRSS2</i> and <i>FKBP5</i> follow the same pattern.</span>'
            '<div class="frow"><span>Efficiency</span><span class="pills"><span class="pill on">100% for every target</span><span class="pill">From my standards</span>'
            '<span class="pill">Typed in</span></span><span class="mu">No dilution series was on these plates.</span></div>'
            f'<div class="grid" style="max-width:860px">{cell(fig_fold(res), "Each target, by group", 418, btn("Options…"))}'
            f'{cell(fig_forest(res), "Every fold change with its interval", 418, btn("Options…"))}</div>'
            + tb)
    checks = (chk('warn', 'Efficiency is taken as 100% for every target: each cycle doubles the DNA. If you measured your primers, say so above: a target at 90% would '
                  'change its fold changes.')
              + chk('ok', '3 samples in each group; the tests use 3 values a group, not 9 wells.')
              + chk('ok', 'The tests are on each sample’s relative expression in doublings (log2), where the spread is even. Fold changes and their intervals are worked out from them.')
              + chk('ok', '6 comparisons; each p-value is also adjusted for the 6 (Holm’s method).')
              + chk('ok', '1 well left out (plate 1, B5). The reason is in the report.'))
    notes = notes_col(1, checks, 'the dots before the p-value: three samples that agree are worth more than a small p. On this scale each step up is a doubling. '
                      'Vehicle’s own dots show how much samples differ before any treatment.')
    ft = foot('warn', '3 targets compared across 3 groups. 1 warning: the efficiency is assumed.', [btn('Change…'), btn('Continue', 'pri')])
    rows_ = rail_rows(Q_RAIL, Q_LATER, ['ok', 'ok', 'ok', 'warn', 'ok', 'onwarn'],
                      ['3 plates, 198 wells, from a QuantStudio 5', '3 genes of interest, 3 reference genes', '3 groups, 3 samples each', '2 warnings, 1 well left out',
                       'GAPDH, HPRT1 and TBP, all steady', '3 targets, 3 groups'])
    return guide('fold-change', Q_PROJECT, Q_FACTS, ['wells.tsv', 'samples.tsv', 'fold-changes.tsv'], rows_, main, notes, ft)


# ---------------------------------------------------------------- Start an Analysis


def welcome(body):
    def it(icon, label, on=False):
        return f'<div class="it{" on" if on else ""}">{ic(icon)}<span>{label}</span></div>'

    def dev(icon, label):
        return f'<div class="it dev">{ic(icon)}<span class="grow">{label}</span><span class="dot2"></span></div>'
    side = ('<div class="wside3"><div class="hd">Start</div>' + it('history', 'Recent') + it('plan', 'Start an Analysis', True) + it('package', 'R and Python') +
            '<div class="hd gap">Devices</div>' + dev('device.mac', 'This Mac') + dev('device.linux', 'lab-server') + it('add', 'Connect to Server…') +
            '<div class="hd gap">Settings</div>' + it('settings', 'General') + it('agent', 'Agents') + it('cpu', 'Resources and Storage') + it('lock', 'Trusted Folders') +
            '<div class="brand"><span><b>Sandhill</b> <span class="mu">0.1.0</span></span><span class="sm">Elegance in discovery.</span></div></div>')
    head = ('<div><div class="wtitle">Start an Analysis</div><div class="wln">Sandhill guides you through it step by step: each step says what it is for, '
            'what it found and what to look at, and you keep a report of it all.</div></div>')
    return f'<div class="wcol">{head}{body}</div>', side


def choice(t, d, hov=False):
    return f'<div class="choice{" hov" if hov else ""}"><div class="t"><span class="h2b">{t}</span><span class="d">{d}</span></div>{ic("chevron.right", "s12")}</div>'


def wel_window(wid, body, h):
    col, side = welcome(body)
    return (f'<div class="sh wel" id="{wid}-win" style="height:{h}px"><span class="lights2"><i></i><i></i><i></i></span>'
            f'{side}<div class="wmain3">{col}</div></div>')


SEQ_KINDS = (choice('Bulk RNA-seq', 'Gene expression across samples, from a count table or from the sequencer’s FASTQ files.') +
             choice('Single-cell RNA-seq', 'Cells and their genes, starting from Cell Ranger output or FASTQ files.') +
             choice('Bulk ATAC-seq', 'Open chromatin across samples, from the sequencer’s FASTQ files: nf-core/atacseq finds the peaks on a server, and the steps after it are in R.') +
             choice('ChIP-seq, CUT&amp;RUN or CUT&amp;Tag', 'Where a protein or a histone mark sits on the DNA, from the sequencer’s FASTQ files: nf-core finds the peaks on a server, '
                    'and the steps after it are in R.'))
IMAGES_KIND = choice('Immunofluorescence images', 'Stained cells or tissue from a confocal or widefield microscope: Sandhill reads the microscope’s own files and checks every '
                     'picture before anything is measured.')
WESTERN = ('Western blot', 'Protein bands from a gel imager’s own pictures: Sandhill finds the lanes and bands, evens out the loading and compares the groups.')
QPCR = ('RT-qPCR', 'Gene expression from a real-time PCR machine’s export: Sandhill checks the replicates, the blanks and the reference genes, then works out the fold changes.')


def start_groups():
    def page(on):
        pills = ''.join(f'<span class="pill{" on" if i == on else ""}">{t}</span>' for i, t in enumerate(['Sequencing', 'Images, blots and qPCR']))
        rows = SEQ_KINDS if on == 0 else IMAGES_KIND + choice(*WESTERN, hov=True) + choice(*QPCR)
        return f'<div class="h2b">What kind of data?</div><span class="pillrow">{pills}</span>{rows}<div class="brow">{btn("Back")}</div>'
    return wel_window('start-groups', page(1), 600), wel_window('start-groups-b', page(0), 600)


def start_seven():
    body = ('<div class="h2b">What kind of data?</div>' + SEQ_KINDS + IMAGES_KIND + choice(*WESTERN, hov=True) + choice(*QPCR) + f'<div class="brow">{btn("Back")}</div>')
    return wel_window('start-seven', body, 808)


# ---------------------------------------------------------------- RT-qPCR, phase 1: the screens phase 0 changed
#
# Drawn on 2026-12-08 after Juanjose's answers to phase 0 (Q1043 to Q1051): a Bio-Rad CFX export whose Sample and
# Target columns were typed the other way round (as in phase 0's Kerwin files), three wells of another target among
# them, the plain table's column chooser taking wide tables, and Replicates and blanks with the rule for a well far
# from both of its partners. Six plates, one target each, as Kerwin's were. The wells are a copy of their own, so the
# approved drawings above keep every number they had; every number shown here is rounded half up.

CSS += r'''
  /* ---- RT-qPCR phase 1 (2026-12-08): a question asked in the step, and a button that can't be pressed yet ---- */
  .ask { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; padding: 8px 10px; border: .5px solid var(--hair); border-radius: 12px; max-width: 860px; }
  .ask .h { display: flex; align-items: center; gap: 6px; font-weight: 600; }
  .ask > span:not(.h) { color: var(--gmu); }
  .btn.dis { opacity: .5; }
'''

P1_WELLS = make_wells()  # the same made-up wells, in a copy of their own
P1_FAR = ('FKBP5', 'Enza_3')  # plate 3, A9 to C9: C9 far from both partners, which themselves differ by 1.51 (Kerwin's 38.27 beside 14.07 and 15.58)
P1_WELLS[P1_FAR] = [P1_WELLS[P1_FAR][0], round(P1_WELLS[P1_FAR][0] + 1.51, 2), 36.41]
P1_EXTRA = [24.93, 24.81, 25.06]  # plate 1, D5 to D7: R1881_2 measured with another primer pair (KLK2), under the same names
P1_MELT = {'KLK3': 82.6, 'KLK2': 84.6}
P1_FACTS = 'RT-qPCR · human · 6 plates, 9 samples, 6 targets · on This Mac'
P1_WHERE = 'in /Volumes/Lab/qPCR/2026-11-18 LNCaP R1881'
P1_NPG = ['#E64B35', '#4DBBD5', '#00A087', '#3C5488', '#F39B7F', '#8491B4', '#91D1C2', '#DC0000', '#7E6148']


def p1_file(t):
    return f'{t} - Quantification Cq Results.xlsx'


def p1_used(pi):
    return '33 of 96' if pi == 0 else '30 of 96'


def tint(hexc, a):
    r, g, b = (int(hexc[i:i + 2], 16) for i in (1, 3, 5))
    return f'rgba({r},{g},{b},{a})'


def p1_plate(pi, swapped, sel=()):
    """Plate pi (one target) as the CFX file has it: rows A to C the 3 wells of each sample, columns 1 to 9 the samples,
    D1 to D3 the blanks, and on plate 1 three more wells, D5 to D7. Before the swap each well's sample is the Sample
    column (Sample 1 to 3) and its colour the Target column's name; after it, the sample and the plate's one target."""
    t = TARGETS[pi]
    out = ['<div class="plate" style="grid-template-columns:22px repeat(12, 1fr)"><span></span>'
           + ''.join(f'<span class="hd">{c}</span>' for c in range(1, 13))]
    for r, row in enumerate('ABCDEFGH'):
        out.append(f'<span class="hd">{row}</span>')
        for c in range(12):
            cls, top, val, style = 'empty', '', '', ''
            if r < 3 and c < 9:
                top, val = (SNAMES[c] if swapped else f'Sample {r + 1}'), hu(P1_WELLS[(t, SNAMES[c])][r])
                cls, style = ('t0', '') if swapped else ('', f'background:{tint(P1_NPG[c], .22)}')
            elif r == 3 and c < 3:
                cls, top = 'blank' + (' t0' if swapped else ''), 'NTC'
                val = '37.92' if (pi == 1 and c == 1) else '–'
            elif pi == 0 and r == 3 and 4 <= c <= 6:
                k = c - 4
                top, val = ('R1881_2' if swapped else f'Sample {k + 1}'), hu(P1_EXTRA[k])
                cls, style = ('t0', '') if swapped else ('', f'background:{tint(P1_NPG[4], .22)}')
            if (r, c) in sel:
                cls += ' sel'
            st = f' style="{style}"' if style else ''
            inner = f'<span class="s">{top}</span><b>{val}</b>' if top else ''
            out.append(f'<span class="well {cls}"{st}>{inner}</span>')
    out.append('</div>')
    return ''.join(out)


def p1_pills(on=0):
    plates = ''.join(f'<span class="pill{" on" if i == on else ""}">Plate {i + 1}</span>' for i in range(6))
    return (f'<div class="frow"><span class="pills">{plates}</span><span class="mu">Colour by</span><span class="pills"><span class="pill on">Target</span>'
            f'<span class="pill">Sample</span><span class="pill">Group</span></span><span class="grow"></span>{btn("Paste a Layout…")}</div>')


P1_HEAD = ('<div class="gtitle">Your plates</div>'
           '<div class="prose line1">Check that Sandhill read each plate as the machine exported it: which well holds which sample and which target. Select wells to change '
           'them. Nothing is worked out until the plates are right.</div>'
           f'<span class="mu line1">{LINKED}</span>'
           f'<div style="font-weight:600">6 plates, 183 wells in use, from a Bio-Rad CFX, {P1_WHERE}</div>')
P1_BLANKS = '<span>Dashed: a blank. NTC has water in place of the sample.</span><span>–: no Cq</span>'


def plates_swap():
    rows = [(p1_file(t), 'CFX, Cq Results', p1_used(i), '9 sample names', field(t, style='min-width:76px') + '<span class="tagg">Guess</span>')
            for i, t in enumerate(TARGETS)]
    tb = table(['File', 'Read as', 'Wells in use', 'The Target column holds', 'Target on this plate'], rows, [None, 132, 90, 172, 176],
               align=['', '', 'r', '', ''])
    ask = ('<div class="ask">'
           f'<span class="h"><span class="warn">{ic("warning", "s12")}</span>Sample and Target look the wrong way round on all 6 plates</span>'
           '<span class="line1">The Target column holds 9 names, Veh_1 to Enza_3, and the Sample column only Sample 1, Sample 2 and Sample 3. Swap them, and each plate’s '
           'wells take the target in its row below, guessed from the file’s name.</span>'
           f'<div class="brow">{btn("Keep Them as Read")}{btn("Swap Sample and Target", "pri")}<span class="mu">Kept in the record; Undo the Swap puts them back.</span></div>'
           '</div>')
    legend = f'<div class="lg"><span>Coloured by the Target column, which holds 9 names.</span>{P1_BLANKS}</div>'
    main = P1_HEAD + ask + tb + p1_pills() + p1_plate(0, False) + legend
    checks = (chk('warn', 'Sample and Target look the wrong way round on all 6 plates. Until they are swapped or kept as read, each plate holds only Sample 1, Sample 2 '
                  'and Sample 3, and no sample can be told from another.')
              + chk('ok', 'All 6 files are Bio-Rad CFX exports. The Cq of each well was read from their Quantification Cq Results.')
              + chk('ok', 'The CFX numbered 9 replicate groups in Content (Unkn-1 to Unkn-9), and each holds one of the 9 names in the Target column: one more sign '
                    'that those names are the samples.')
              + chk('ok', 'Each plate has 3 NTC wells.')
              + chk('ok', 'Each plate’s melt peaks are in its Melt Curve Peak Results; Replicates and blanks checks them.'))
    cards = (scard('Each plate’s target', '<span class="mu">These files name their gene only in the file’s name, so Sandhill guessed each plate’s target from there. '
                   'A file or a folder can be named wrongly: check each one against your notebook.</span>')
             + scard('The machine’s own numbers', '<span class="mu">Sandhill uses the Cq the CFX worked out, with each plate’s threshold, and says so in the methods. '
                     'It doesn’t fit the curves again.</span>'))
    notes = notes_col(1, checks, 'each well’s sample should be a name you gave a tube, not its place in a group; each plate’s target should be the gene whose '
                      'primers went on that plate.', cards)
    ft = foot('warn', 'Swap Sample and Target, or keep them as read, to continue.', [btn('Add Plates…'), btn('Continue', 'pri dis')])
    rows_ = rail_rows(Q_RAIL, Q_LATER, ['now'], ['6 plates, 183 wells, from a Bio-Rad CFX'])
    return guide('plates-swap', Q_PROJECT, P1_FACTS, [], rows_, main, notes, ft, h=1000)


def plates_another():
    rows = [(p1_file(t), 'CFX, Cq Results', p1_used(i), t, '9, and NTC') for i, t in enumerate(TARGETS)]
    tb = table(['File', 'Read as', 'Wells in use', 'Target', 'Samples'], rows, [None, 132, 90, 172, 176], align=['', '', 'r', '', ''])
    done = (f'<div class="brow"><span class="ok">{ic("step.done", "s12")}</span><span>Sample and Target swapped on all 6 plates, with each plate’s target as typed.</span>'
            f'{btn("Undo the Swap")}</div>')
    legend = f'<div class="lg"><span><i class="sq" style="background:rgba(60,84,136,.55)"></i>KLK3</span>{P1_BLANKS}</div>'
    pick = (f'<div class="frow"><b>D5–D7</b><span class="mu">3 wells</span><span class="mu">Sample</span>{field("R1881_2")}<span class="mu">Target</span>'
            f'{field("KLK3", dd=True)}<span class="mu">Holds</span>{field("Sample", dd=True)}<span class="mu">Cq</span>'
            f'<span>{", ".join(hu(x) for x in P1_EXTRA)}</span><span class="grow"></span>{btn("These Wells Are Another Target…")}</div>')
    other = (f'<div class="frow"><span>Which target do D5, D6 and D7 hold?</span>{field("KLK2", style="min-width:120px")}{btn("Cancel")}{btn("Change 3 Wells")}'
             '<span class="mu">A target new to this analysis: Targets asks whether it is used. The Cq stays the machine’s.</span></div>')
    main = P1_HEAD + done + tb + p1_pills() + p1_plate(0, True, {(3, 4), (3, 5), (3, 6)}) + legend + pick + other
    checks = (chk('warn', f'Plate 1: R1881_2 has 6 wells of KLK3, and every other sample 3. Three of them, D5, D6 and D7, melt at {P1_MELT["KLK2"]} °C, while KLK3’s '
                  f'other 27 wells melt at {P1_MELT["KLK3"]} °C, and no other plate’s target melts there. They may hold another target; they are selected below, to say which.')
              + chk('ok', 'Sample and Target swapped on all 6 plates, with each plate’s target as typed.')
              + chk('ok', 'Each target has 3 NTC wells.')
              + chk('ok', 'Each target’s 9 samples are all on one plate.'))
    cards = scard('Wells of another target', '<span class="mu">Select the wells, then These Wells Are Another Target… under the plate, and type its name. '
                  'The change is kept in the record and listed in the report; Undo puts the wells back.</span>')
    notes = notes_col(1, checks, 'the plate should look the way you pipetted it: one target on each plate, the blanks where you put them, and no well that should be '
                      'empty holding a number.', cards)
    ft = foot('warn', '1 warning: look at it, then continue.', [btn('Add Plates…'), btn('Continue', 'pri')])
    rows_ = rail_rows(Q_RAIL, Q_LATER, ['now'], ['6 plates, 183 wells, from a Bio-Rad CFX'])
    return guide('plates-another', Q_PROJECT, P1_FACTS, [], rows_, main, notes, ft, h=1000)


def table_columns(kind):
    """The plain-table column chooser on a wide table: one Cq column for each target (Kerwin's own table), or one for each
    replicate (Wang's), where only the person can say whether those columns are wells or experiments."""
    lay = ['One row per well', 'One column per target', 'One column per replicate']
    on = 1 if kind == 'target' else 2
    laid = ('<div class="frow"><span>Laid out as</span><span class="pills">'
            + ''.join(f'<span class="pill{" on" if i == on else ""}">{n}</span>' for i, n in enumerate(lay))
            + '</span><span class="tagg">Guess</span></div>')
    guess = '<span class="tagg">Guess</span>'
    if kind == 'target':
        name, lines, ncol = 'LNCaP_R1881_Cq.csv', 28, 8
        rows = [('Sample', 'Veh_1, Veh_1, Veh_1', field('The sample', dd=True) + guess, ('–', 'mu'))]
        rows += [(t, ', '.join(hu(x) for x in P1_WELLS[(t, 'Veh_1')]), field('Cq', dd=True) + guess, field(t)) for t in TARGETS]
        rows += [('Notes', 'pipetted again, –, –', field('Not used', dd=True) + guess, ('–', 'mu'))]
        tb = table(['Column in the file', 'First values', 'It holds', 'Target'], rows, [150, 190, 190, None], align=['', '', '', ''])
        first = [(f'line {ln + 2}', 'Veh_1', t, hu(P1_WELLS[(t, 'Veh_1')][ln])) for ln in range(2) for t in TARGETS[:3]]
        after = ('<div style="font-weight:600">Read as 162 wells: 9 samples in 3 rows each, 6 targets</div>'
                 '<span class="mu line1">Rows with the same sample are its wells, measured again. The table has no well column, so there is no plate to draw: '
                 'each well is named by its line in the file. The first wells, as Sandhill reads them:</span>'
                 + '<div style="max-width:520px">' + table(['Well', 'Sample', 'Target', 'Cq'], first, [110, 130, 150, None], align=['', '', '', 'r']) + '</div>')
        ask = ''
        checks = (chk('warn', 'How the table is laid out, and what each column holds, are guesses from its headings: 6 of them are names of genes. Check them, then '
                      'Confirm.')
                  + chk('warn', 'This table has no blanks (NTC or No-RT), so nothing shows whether a target’s wells were contaminated. The report will say the '
                        'blanks weren’t given.')
                  + chk('ok', f'Read as a comma-separated table: {lines} lines with an old Mac’s line ends (a lone CR), and a point before the decimals.')
                  + chk('ok', 'Every sample has 3 rows, and every row a Cq for all 6 targets.'))
        cards = (scard('What one row is', '<span class="mu">Rows with the same sample are one sample’s wells, measured again, and are averaged into one value. Give '
                       'each experiment its own name (Veh_1, Veh_2) and a sample’s wells the same one; otherwise experiments are averaged together, or wells '
                       'are counted as samples.</span>')
                 + scard('Columns', '<span class="mu">Once confirmed, Sandhill checks the table as it checks a plate.</span>' + btn('Confirm the Columns', 'pri')))
        n_warn, ft = 2, foot('warn', 'Confirm the columns to continue.', [btn('Add Plates…'), btn('Continue', 'pri')])
        facts, summary = 'RT-qPCR · human · 1 table, 9 samples, 6 targets · on This Mac', '1 table, 9 samples, 6 targets'
        look = 'the first values of each column should be what you typed or copied: Cq values between about 15 and 35 under each gene, and sample names under Sample.'
    else:
        name, lines, ncol = 'qPCR_by_experiment.csv', 19, 5
        first = TARGETS[:3]
        rows = [('Group', 'Vehicle, Vehicle, Vehicle', field('The group', dd=True) + guess),
                ('Gene', ', '.join(first), field('The target', dd=True) + guess)]
        rows += [(f'Exp {r}', ', '.join(hu(mean(P1_WELLS[(t, f'Veh_{r}')])) for t in first), field('Cq', dd=True) + guess) for r in (1, 2, 3)]
        tb = table(['Column in the file', 'First values', 'It holds'], rows, [150, 190, None], align=['', '', ''])
        ask = ('<div class="ask">'
               f'<span class="h"><span class="warn">{ic("warning", "s12")}</span>What are Exp 1, Exp 2 and Exp 3?</span>'
               '<span class="line1">Sandhill can’t tell from the table, and the answer decides what one sample is.</span>'
               f'<div class="brow">{btn("Repeat Wells of One Sample")}{btn("Separate Experiments")}</div></div>')
        after = '<span class="mu line1">Read as 18 rows: 3 groups, 6 targets and 3 Cq columns. The samples wait for your answer above.</span>'
        checks = (chk('warn', 'Say what Exp 1, Exp 2 and Exp 3 are: one sample’s wells measured again, or separate experiments. It decides how many samples each group '
                      'has.')
                  + chk('warn', 'This table has no blanks (NTC or No-RT), so nothing shows whether a target’s wells were contaminated. The report will say the '
                        'blanks weren’t given.')
                  + chk('ok', f'Read as a comma-separated table: {lines} lines, the first starting with a byte-order mark.')
                  + chk('ok', 'Every group has a Cq for all 6 targets in all 3 columns.'))
        cards = (scard('Repeat wells of one sample', '<span class="mu">Each group is one sample, its 3 wells averaged for each gene: Vehicle, R1881 and Enza, 1 sample '
                       'each. A group with one sample can’t be tested.</span>')
                 + scard('Separate experiments', '<span class="mu">Each value is a sample of its own: Vehicle in experiment 1, and so on. 9 samples, 3 in each group, '
                         'matched by experiment. Each is already one value, so Replicates and blanks has no wells to compare.</span>'))
        n_warn, ft = 2, foot('warn', 'Say what the Cq columns are to continue.', [btn('Add Plates…'), btn('Continue', 'pri dis')])
        facts, summary = 'RT-qPCR · human · 1 table, 3 groups, 6 targets · on This Mac', '1 table, 3 groups, 6 targets'
        look = 'the first values of each column should be what you typed or copied: Cq values between about 15 and 35 under each Exp, and the genes under Gene.'
    main = ('<div class="gtitle">Your plates</div>'
            '<div class="prose line1">This file is a table, not a machine’s export. Say how it is laid out and what each column holds; Sandhill then checks it as it '
            'checks a plate.</div>'
            f'<span class="mu line1">{LINKED}</span>'
            f'<div style="font-weight:600">1 table, {P1_WHERE}</div>'
            f'<span class="mu">{name} · {lines} lines · {ncol} columns</span>'
            + laid + f'<div style="max-width:800px">{tb}</div>' + ask + after)
    notes = notes_col(n_warn, checks, look, cards)
    rows_ = rail_rows(Q_RAIL, Q_LATER, ['now'], [summary])
    return guide(f'table-{kind}s', Q_PROJECT, facts, [], rows_, main, notes, ft)


def replicates_far():
    fig, med = fig_spread(P1_WELLS)
    w = P1_WELLS[('KLK3', 'R1881_2')]
    gap = w[1] - mean([w[0], w[2]])
    f = P1_WELLS[P1_FAR]
    near = min(abs(f[2] - f[0]), abs(f[2] - f[1]))
    apart = abs(f[1] - f[0])
    last = max(max(P1_WELLS[('TMPRSS2', s)]) for s in SNAMES)
    leave = f'{cbx(False)} <span>Leave out</span><span class="tagg">Suggested</span>'
    rows = [('Plate 3', 'C9', 'Enza_3', 'FKBP5', hu(f[2]), f'its partners: {hu(f[0])} and {hu(f[1])}', f'{hu(near, 1)} cycles or more from both', leave),
            ('Plate 1', 'B5', 'R1881_2', 'KLK3', hu(w[1]), f'its partners: {hu(w[0])} and {hu(w[2])}', f'{hu(gap, 1)} cycles after its two partners', leave),
            ('Plate 2', 'D2', 'NTC', 'TMPRSS2', '37.92', f'the latest sample: {hu(last)}', f'{hu(37.92 - last, 1)} cycles after the samples', ('Not a sample', 'mu'))]
    tb = table(['Plate', 'Well', 'Holds', 'Target', 'Cq', 'Beside it', 'Why it is listed', 'In the results'], rows, [58, 42, 72, 80, 50, 196, None, 156],
               align=['', '', '', '', 'r', '', '', ''])
    main = ('<div class="gtitle">Replicates and blanks</div>'
            '<div class="prose line1">Before anything is worked out: do each sample’s 3 wells agree, are the blanks empty, and does each target give one product?</div>'
            f'<span class="line1">162 sample wells and 18 blanks. 2 wells are far from their partners; 17 of 18 blanks have no Cq, and the one that has comes up '
            f'{hu(37.92 - last, 1)} cycles after the samples; each target melts at one temperature.</span>'
            + tiles([(hu(med), 'Median spread of 3 wells', False), ('2', 'Wells far from their partners', True), ('1 of 18', 'Blanks with a Cq', True),
                     ('0', 'Wells with two melt peaks', False)])
            + f'<div class="grid" style="max-width:860px">{cell(fig, "How well each sample’s 3 wells agree", 418)}{cell(fig_melt("D2"), "Melt curves · TMPRSS2", 418)}</div>'
            + tb)
    checks = (chk('warn', f'Plate 3, C9 (Enza_3, FKBP5) is {hu(f[2])}: {hu(near, 1)} cycles or more from both of its partners, which differ by {hu(apart)} '
                  'themselves. A well more than 3 cycles from both of the others is suggested for leaving out even then: tick it, and the reason goes into the '
                  f'report. The two left still differ by {hu(apart)} cycles, so Sandhill can’t tell which is right: Enza_3 keeps both, with a warning carried to '
                  'the results.')
              + chk('warn', f'Plate 1, B5 (R1881_2, KLK3) is {hu(gap, 1)} cycles from its two partners, which agree within {hu(abs(w[0] - w[2]))}. One well out of three that '
                    'far off is usually a pipetting slip. Leaving it out is suggested, not done: tick it, and the reason goes into the report.')
              + chk('warn', f'TMPRSS2’s blank D2 comes up at cycle 37.9, {hu(37.92 - last, 1)} cycles after the latest sample, and melts at 74.5 °C, not 81.9: primers '
                    'sticking to each other, not sample. It can’t change the result.')
              + chk('ok', 'The other 17 blanks have no Cq.')
              + chk('ok', 'No sample well but C9 is later than cycle 35.')
              + chk('ok', 'Each target melts at one temperature in every sample well, within 0.4 °C.'))
    notes = notes_col(3, checks, 'one well far from its two partners is usually a slip, and so is one more than 3 cycles from both, even when the other two disagree; '
                      'leaving it out won’t mend those two. A blank that comes up within 5 cycles of the samples means the target’s wells can’t be trusted.')
    ft = foot('warn', '3 warnings: look at them, then continue.', [btn('Leave Out a Well…'), btn('Continue', 'pri')])
    rows_ = rail_rows(Q_RAIL, Q_LATER, ['ok', 'ok', 'ok', 'onwarn'],
                      ['6 plates, 183 wells, from a Bio-Rad CFX', '3 genes of interest, 3 reference genes; KLK2 not used', '3 groups, 3 samples each', '3 warnings'])
    return guide('replicates-far', Q_PROJECT, P1_FACTS, ['wells.tsv'], rows_, main, notes, ft)


# ---------------------------------------------------------------- Q1141: the whole band (2026-12-09)
# AR as many antibodies show it: a doublet, its upper peak (about 112 kDa)
# three fifths of the band and its lower one (about 100 kDa) two fifths,
# joined by a shallow dip. The box from dip to dip holds the upper peak;
# The whole band holds both, out to where the band falls back to a tenth
# of its height above the background.

AR_UP, AR_LOW = 112, 100


def ar_numbers(whole):
    return [v if v is None else round(v if whole else v * .58) for v in BANDS['AR']]


def blot_ar(w, h, uid, sel, whole, top=24):
    bottom = h - 12
    pad_l, pitch = lane_geom(w)
    nums = ar_numbers(whole)
    out = [f'<svg class="bvimg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{blot_defs(uid)}',
           f'<rect width="{w}" height="{h}" fill="var(--panel)"/>',
           f'<rect x="{pad_l - 4}" y="0" width="{w - pad_l + 4}" height="{h}" fill="url(#g{uid})"/>',
           f'<rect x="{pad_l + sel * pitch:.1f}" y="0" width="{pitch:.1f}" height="{h}" fill="#2F5FA8" fill-opacity=".10"/>']
    g = [f'<g filter="url(#b{uid})">']
    yu, yl = kda_y(AR_UP, top, bottom), kda_y(AR_LOW, top, bottom)
    for i in range(1, 12):
        if LANE_GROUP[i] is None:
            continue
        cx = pad_l + (i + .5) * pitch
        bw = pitch * .70
        v = BANDS['AR'][i] / 1500
        for y, share in ((yu, .6), (yl, .4)):
            th = 4.5 + 3.5 * min(1, v)
            g.append(f'<rect x="{cx - bw / 2:.1f}" y="{y - th / 2:.1f}" width="{bw:.1f}" height="{th:.1f}" rx="2" fill="#000" '
                     f'fill-opacity="{min(.95, .12 + 1.3 * v * share):.2f}"/>')
        y2 = kda_y(45, top, bottom)
        g.append(f'<rect x="{cx - bw / 2:.1f}" y="{y2 - 2:.1f}" width="{bw:.1f}" height="4" rx="2" fill="#000" fill-opacity="{.07 * LOAD[i]:.2f}"/>')
    g.append('</g>')
    out.append(''.join(g))
    for k in MARKER_KDA:
        y = kda_y(k, top, bottom)
        out.append(f'<text class="m" x="{pad_l - 10}" y="{y + 4:.1f}" text-anchor="end">{k}</text>'
                   f'<line x1="{pad_l - 7}" x2="{pad_l - 4}" y1="{y:.1f}" y2="{y:.1f}" stroke="var(--mu)" stroke-width="1"/>')
    out.append(f'<text class="m" x="{pad_l - 10}" y="11" text-anchor="end">kDa</text>')
    for i in range(13):
        x = pad_l + i * pitch
        out.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="0" y2="{h}" stroke="#2F5FA8" stroke-opacity=".45" stroke-width="1"/>')
    a, b = (yu - 8, yl + 8) if whole else (yu - 7, (yu + yl) / 2)
    for i in range(1, 10):
        x = pad_l + i * pitch + pitch * .09
        out.append(f'<rect x="{x:.1f}" y="{a:.1f}" width="{pitch * .82:.1f}" height="{b - a:.1f}" rx="2" fill="none" stroke="#2F5FA8" '
                   f'stroke-width="{1.6 if i == sel else 1}"/>')
        out.append(f'<text x="{x + pitch * .41:.1f}" y="{yl + 21:.1f}" text-anchor="middle" fill="#1b1b1b" font-weight="{600 if i == sel else 400}">{nums[i]:,}</text>')
    out.append('</svg>')
    return ''.join(out)


def profile_ar(w, h, lane, whole):
    """AR's lane: two joined peaks; the box's area shaded, dip to dip or the whole band."""
    x0, x1, y0, y1 = 82, w - 22, 14, h - 24
    n = 420
    v = BANDS['AR'][lane] / 1500
    peaks = [(45, .07 * LOAD[lane], 3.2), (AR_UP, .60 * v, 2.3), (AR_LOW, .40 * v, 2.3)]
    pos = [kda_y(k, 0, 1) for k, _, _ in peaks]
    ys, base = [], []
    rnd = random.Random(lane + 40)
    for i in range(n):
        u = i / (n - 1)
        b = .10 + .05 * math.sin(u * 2.4) + .03 * u
        val = b
        for (k, amp, wd), pp in zip(peaks, pos):
            val += amp * math.exp(-.5 * ((u - pp) / (wd / 190)) ** 2)
        ys.append(val + rnd.uniform(-.004, .004))
        base.append(b - .008)
    top = max(ys) * 1.16
    iu, il = round(pos[1] * (n - 1)), round(pos[2] * (n - 1))
    dip = min(range(iu, il + 1), key=lambda i: ys[i])
    if whole:
        cut = .1 * (ys[iu] - base[iu])
        a = iu
        while a > 0 and ys[a - 1] - base[a - 1] > cut:
            a -= 1
        b = il
        while b < n - 1 and ys[b + 1] - base[b + 1] > cut:
            b += 1
    else:
        a = iu
        while a > 0 and ys[a - 1] < ys[a]:
            a -= 1
        b = dip

    def px(i):
        return x0 + i / (n - 1) * (x1 - x0)

    def py(val):
        return y1 - val / top * (y1 - y0)
    area = ' '.join(f'{px(i):.1f},{py(ys[i]):.1f}' for i in range(a, b + 1)) + ' ' + ' '.join(f'{px(i):.1f},{py(base[i]):.1f}' for i in range(b, a - 1, -1))
    out = [f'<svg class="prof" width="{w}" height="{h}" viewBox="0 0 {w} {h}">',
           f'<line x1="{x0}" x2="{x1}" y1="{y1}" y2="{y1}" stroke="var(--fa)"/><line x1="{x0}" x2="{x0}" y1="{y0}" y2="{y1}" stroke="var(--fa)"/>',
           f'<polygon points="{area}" fill="#2F5FA8" fill-opacity=".30"/>',
           '<polyline points="' + ' '.join(f'{px(i):.1f},{py(base[i]):.1f}' for i in range(n)) + '" fill="none" stroke="var(--mu)" stroke-width="1" stroke-dasharray="4 3"/>',
           '<polyline points="' + ' '.join(f'{px(i):.1f},{py(ys[i]):.1f}' for i in range(n)) + '" fill="none" stroke="var(--text)" stroke-width="1.3" stroke-linejoin="round"/>',
           f'<line x1="{px(a):.1f}" x2="{px(a):.1f}" y1="{y0 + 8}" y2="{y1}" stroke="#2F5FA8" stroke-width="1"/>'
           f'<line x1="{px(b):.1f}" x2="{px(b):.1f}" y1="{y0 + 8}" y2="{y1}" stroke="#2F5FA8" stroke-width="1"/>']
    for k in [250, 150, 100, 75, 50, 37, 25, 20, 15]:
        x = x0 + kda_y(k, 0, 1) * (x1 - x0)
        out.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{y1}" y2="{y1 + 4}" stroke="var(--fa)"/><text x="{x:.1f}" y="{y1 + 16}" text-anchor="middle">{k}</text>')
    out.append(f'<text x="{x0 - 22}" y="{y1 + 16}" text-anchor="end">kDa</text>')
    out.append(f'<text transform="translate(58,{(y0 + y1) / 2}) rotate(-90)" text-anchor="middle">Brightness</text>')
    out.append(f'<text class="t" x="{px((a + b) // 2):.1f}" y="{y0 + 4}" text-anchor="middle" font-weight="600">AR</text>')
    if not whole:
        out.append(f'<text x="{px(il) + 6:.1f}" y="{py(ys[il]) - 8:.1f}">not in the box</text>')
    out.append(f'<text x="{px(round(pos[0] * (n - 1))):.1f}" y="{py(ys[round(pos[0] * (n - 1))]) - 6:.1f}" text-anchor="middle">not measured</text>')
    out.append(f'<text x="{x1 - 4}" y="{py(base[n - 30]) - 5:.1f}" text-anchor="end">background</text>')
    out.append('</svg>')
    return ''.join(out)


def bands_whole(open_menu):
    """Bands with AR selected: Q1141's choice under the profile, open (the box dip to dip), or chosen (the whole band)."""
    sel = 5
    whole = not open_menu
    ar = ar_numbers(whole)
    num = lambda vals, warn=(): [('–', 'mu')] + [(f'{vals[i]:,}', 'w' if i in warn else '') for i in range(1, 10)] + [('–', 'mu')] * 2
    names = [('M', 'mu')] + LANES[1:10] + [('–', 'mu')] * 2
    bar = (seg(['PSA', 'AR', 'GAPDH', 'Total protein'], 1) + '<span class="mu">Background</span>' + field('Under the lane’s profile', dd=True)
           + '<span class="grow"></span>' + btn('Add a Band') + btn('Find the Bands Again') + f'<span class="ib">{ic("fit")}</span>')
    body = (lane_header(VIEW_W, sel) + blot_ar(VIEW_W, 228, 'wb' + ('m' if open_menu else 'w'), sel, whole)
            + lane_grid(VIEW_W, [('Sample', names), ('PSA', num(BANDS['PSA'])), ('AR', num(ar)), ('GAPDH', num(BANDS['GAPDH'], SATURATED)),
                                 ('Total', num(BANDS['Total']))], sel))
    choice = 'The whole band' if whole else 'From dip to dip'
    menu = ''
    if open_menu:
        menu = ('<div class="wpop" style="right:8px;top:30px">'
                f'<div class="mrow"><span class="lead">{ic("check", "s12")}</span><span>From dip to dip<small>The box stops at the nearest dip on each side of '
                'the peak you clicked.</small></span></div>'
                '<div class="mrow tint"><span class="lead"></span><span>The whole band<small>The box runs out to where the band falls back to its '
                'background, so a band with two peaks is measured whole.</small></span></div></div>')
    prof = (f'<div class="bv" style="width:{VIEW_W}px;position:relative;overflow:visible"><div class="bvbar"><b>Lane 6 · R1881_2</b>'
            '<span class="mu">from the top of the picture to the bottom</span><span class="grow"></span>'
            f'<span class="mu">AR {ar[sel]:,}</span><span class="mu" style="margin-left:10px">AR’s box, in every lane</span>{field(choice, dd=True)}</div>'
            f'{profile_ar(VIEW_W, 150, sel, whole)}{menu}</div>')
    main = ('<div class="gtitle">Bands</div>'
            '<div class="prose line1">Click the band to measure in one lane; Sandhill finds it in the others. A band’s number is its light added up, after taking away the '
            'background under it. The numbers under the picture are in thousands.</div>'
            + view(bar, body) + prof)
    gapdh = chk('warn', 'GAPDH: the bands in lanes 5 to 7 hold pixels at the top value. Their numbers are too low, so Normalise will suggest total protein.')
    if whole:
        checks = (gapdh + chk('ok', 'AR: the whole band in each of the 9 sample lanes, both of its peaks, as you chose.')
                  + chk('ok', 'PSA: one band in each of the 9 sample lanes, at 33 kDa by the marker.')
                  + chk('ok', 'Every band stands at least 3 times above its background.'))
        fixed = '<span class="mu">AR: the whole band, in every lane. Kept, and listed in the report.</span>'
        count, ft = 1, foot('warn', '1 warning: look at it, then continue.', [btn('Continue', 'pri')])
    else:
        checks = (gapdh + chk('warn', 'AR: in every lane a second peak sits just below the box, joined to it by a shallow dip. If both are AR, as a doublet is, '
                              'choose The whole band under the profile.')
                  + chk('ok', 'PSA: one band in each of the 9 sample lanes, at 33 kDa by the marker.')
                  + chk('ok', 'Every band stands at least 3 times above its background.'))
        fixed = '<span class="mu">Nothing yet. Drag a box or its edges on the profile; every fix is kept and listed in the report.</span>'
        count, ft = 2, foot('warn', '2 warnings: look at them, then continue.', [btn('Continue', 'pri')])
    cards = (scard('How a band is measured', '<span class="mu">Its box runs from the dip above the band to the dip below it on the lane’s profile, or, with The whole '
                   'band, out to where the band falls back to its background. The background is the line a ball would roll along under the profile.</span>')
             + scard('Fixed by hand', fixed))
    notes = notes_col(count, checks, 'each box should hold the whole band and nothing else. A band with two peaks may be one protein in two forms, '
                      'or two proteins: the antibody’s sheet says which.', cards)
    rows_ = rail_rows(W_RAIL, W_LATER, ['warn', 'ok', 'ok', 'onwarn'],
                      ['4 pictures of 1 membrane, 16-bit, 1 warning', '12 lanes: a marker, 9 samples, 2 empty', '3 groups, 3 experiments',
                       f'3 proteins and total protein, {count} warning{"s" if count > 1 else ""}'])
    return guide('bands-whole-menu' if open_menu else 'bands-whole', W_PROJECT, W_FACTS, ['lanes.tsv', 'bands.tsv'], rows_, main, notes, ft)


# ---------------------------------------------------------------- Phase 5 (2026-12-09): before the experiment, and what was left
#
# Drawn after Juanjose's answer Q1157 ("start now, drawings first"), only where a screen differs from the approved
# ones: Experiment design for both Guides (a first step, as Bulk RNA-seq's is), the loading order and the plate
# layout it writes, both read back by Lanes and Your plates; calibrating between plates; the linear range from a
# dilution series, in Normalise; the raw curves as an RDES table, in the Report. Question 6 (Q1021) said Bio-Rad's
# .scn files aren't read, so nothing is drawn for them. The data is the same made-up LNCaP study; the gel gains a
# dilution series of a pooled lysate (40 to 2.5 µg), the samples are loaded at 20 µg.

CSS += r'''
  /* ---- Phase 5: Experiment design's questions and suggestions (as built for Bulk RNA-seq) ---- */
  .ghd { font-weight: 600; margin-top: 6px; }
  .qs { display: flex; flex-direction: column; gap: 2px; }
  .qrow { display: flex; align-items: center; gap: 8px; min-height: 27px; flex-wrap: wrap; }
  .qrow .lab { width: 118px; flex: none; }
  .qrow.sub .lab { color: var(--mu); padding-left: 10px; }
  .qrow .mu { color: var(--gmu); }
  .tick { width: 14px; height: 14px; border-radius: 4px; border: .5px solid var(--hair); display: inline-flex; align-items: center; justify-content: center; }
  .tick.on { background: var(--acc); border-color: var(--acc); color: #fff; }
  .grp { display: grid; grid-template-columns: 120px 70px 1fr; gap: 0; font-size: 13px; border: .5px solid var(--hair); border-radius: 6px; overflow: hidden; min-width: 420px; }
  .grp span { padding: 3px 8px; border-top: 1px solid var(--line); }
  .grp span.hd { color: var(--mu); border-top: 0; }
  .sumline { font-weight: 600; }
  .sug { display: grid; grid-template-columns: 118px 1fr; gap: 6px 8px; max-width: 820px; }
  .sug > .k { padding-top: 5px; border-top: 1px solid var(--line); }
  .sug > .v { display: flex; flex-direction: column; gap: 1px; min-width: 0; padding-top: 5px; border-top: 1px solid var(--line); }
  .sug .v b { font-weight: 600; }
  .sug .v .why { color: var(--gmu); }
  .sug .v .src { display: flex; gap: 4px; flex-wrap: wrap; align-items: center; color: var(--mu); }
  .sug .v .src a { color: var(--acc); text-decoration: none; }
  .rot { font-size: 10px; line-height: 14px; font-weight: 600; padding: 0 5px; border-radius: 4px; border: .5px solid var(--hair); color: var(--mu); white-space: nowrap; }
  .new { font-size: 10px; line-height: 14px; font-weight: 600; padding: 0 5px; border-radius: 4px; background: var(--tint); color: var(--text); white-space: nowrap; margin-left: 6px; }
  /* the loading order: one gel as a strip of lanes */
  .gelstrip { display: grid; gap: 0; border: .5px solid var(--hair); border-radius: 6px; overflow: hidden; font-size: 11px; max-width: 860px; }
  .gelstrip span { padding: 3px 1px; text-align: center; border-left: 1px solid var(--line); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .gelstrip span.h { text-align: left; color: var(--mu); border-left: 0; padding-left: 8px; }
  .gelstrip span.r2 { border-top: 1px solid var(--line); }
  .gelstrip span.dil { background: var(--ink3); }
  .gelstrip span.mu { color: var(--mu); }
  .files { display: flex; flex-direction: column; gap: 3px; }
  .files .f { display: flex; gap: 8px; align-items: center; }
  .files .f .mu { color: var(--gmu); }
  .well.planned b { color: var(--mu); font-weight: 400; }
  .well.flag { outline: 1.5px solid var(--warn); outline-offset: -1.5px; }
'''

W_RAIL5 = ['Experiment design'] + W_RAIL
W_LATER5 = ['before the experiment: samples, gel and loading'] + W_LATER
Q_RAIL5 = ['Experiment design'] + Q_RAIL
Q_LATER5 = ['before the experiment: genes, plates and wells'] + Q_LATER
W_PLAN_FACTS = 'Western blot · human · 9 samples planned on 1 gel · on This Mac'
Q_PLAN_FACTS = 'RT-qPCR · human · 9 samples, 6 genes planned · on This Mac'
DIL = [40, 20, 10, 5, 2.5]  # µg of the pooled lysate, lanes 11 to 15
LOAD_UG = 20


def pills5(items, on):
    return '<span class="pills">' + ''.join(f'<span class="pill{" on" if i == on else ""}">{t}</span>' for i, t in enumerate(items)) + '</span>'


def qrow(lab, inner, note='', sub=False):
    return (f'<div class="qrow{" sub" if sub else ""}"><span class="lab">{lab}</span>{inner}'
            + (f'<span class="mu">{note}</span>' if note else '') + '</div>')


def tick(on, text):
    return f'<span class="tick{" on" if on else ""}">{ic("check", "s12") if on else ""}</span><span>{text}</span>'


def groups_table(note):
    rows = ''.join(f'<span>{g}</span><span>3</span><span class="mu">{", ".join(s for s, gg, _ in SAMPLES if gg == g)}</span>' for g in GROUPS)
    return (f'<div class="grp"><span class="hd">Group</span><span class="hd">Samples</span><span class="hd">{note}</span>{rows}</div>')


def sug(k, v, why, srcs=(), rot=False):
    links = ' · '.join(f'<a>{s}</a>' for s in srcs)
    src = (f'<span class="src">{links}{" " if links else ""}{"<span class=rot>rule of thumb</span>" if rot else ""}</span>' if (srcs or rot) else '')
    return f'<span class="k">{k}</span><span class="v"><b>{v}</b><span class="why">{why}</span>{src}</span>'


def plan_start():
    pills = pills5(['Sequencing', 'Blots and qPCR'], 1)
    body = ('<div class="h2b">What will you plan?</div>'
            f'<span class="pillrow">{pills}</span>'
            + choice('Western blot', 'Before the gel: Sandhill suggests the loading control, a dilution series and how many experiments, and writes the loading order '
                     'that Lanes reads back.', hov=True)
            + choice('RT-qPCR', 'Before the plates: Sandhill suggests the reference genes, the blanks and how to spread the genes over plates, and writes the plate '
                     'layout that Your plates reads back.')
            + '<div class="wln mu" style="margin-top:4px">Planning for single-cell RNA-seq and microscope images comes later.</div>'
            + f'<div class="brow">{btn("Back")}</div>')
    return wel_window('plan-start', body, 560)


def design_western():
    qs = ('<div class="ghd">Your samples</div><div class="qs">'
          + qrow('Samples', pills5(['Cells', 'Tissue'], 0))
          + qrow('Organism', pills5(['Human', 'Mouse', 'Other…'], 0))
          + '<div class="qrow" style="align-items:flex-start"><span class="lab" style="padding-top:4px">Groups</span>'
          + groups_table('Names for the tubes') + '</div>'
          + qrow('', tick(True, 'Each sample from its own experiment: cells grown and treated on another day'))
          + '</div><div class="ghd">The protein and the blot</div><div class="qs">'
          + qrow('Protein', field('PSA', style='min-width:120px') + pills5(['As it is', 'A modified form (phospho…)'], 0))
          + qrow('Imager', pills5(['Film', 'Camera', 'Fluorescence'], 2), 'A LI-COR Odyssey or a Typhoon: two colours at once.')
          + qrow('Loading control', pills5(['Total-protein stain', 'A housekeeping protein', 'Not decided'], 0))
          + qrow('Lanes on a gel', pills5(['10', '12', '15', '17'], 2))
          + qrow('', tick(True, 'A dilution series on the gel'))
          + '</div>')
    sugs = ('<div class="ghd">What Sandhill suggests</div>'
            '<div class="sumline">Total-protein stain · a dilution series, 40 to 2.5 µg · 20 µg a lane · 3 experiments, every group on the gel · the Odyssey’s 16-bit file</div>'
            '<div class="sug">'
            + sug('Loading control', 'A total-protein stain on the same membrane, read before the antibodies',
                  'It adds up everything in the lane, so a treatment that changes one protein can’t tilt it. The Journal of Biological Chemistry asks for it, or for a '
                  'control shown to stay steady.', ['JBC', 'Nature'])
            + sug('Dilution series', 'One pooled lysate at 40, 20, 10, 5 and 2.5 µg, in lanes 11 to 15',
                  'It shows the amounts over which each antibody’s signal follows the protein loaded; outside them, differences shrink or vanish. Normalise reads it.',
                  ['Butler 2019', 'Taylor 2014'])
            + sug('Load', '20 µg in each sample lane', 'The middle of the series, so every sample can be checked against it. No load is safe for every protein: '
                  'published ones run from 0.5 to 50 µg.', ['Janes 2015', 'Taylor 2013'], rot=True)
            + sug('Experiments', '3, every group on the gel', 'Groups are compared within a gel; each experiment is a replicate, and three is what most journals ask '
                  'for.', ['Nature', 'EMBO J'])
            + sug('Order', 'The marker in lane 1; each experiment’s groups side by side, in the same order', 'Lanes next to each other ran under the same conditions, '
                  'and a fixed order is easy to read back.', rot=True)
            + sug('The picture', 'Keep the Odyssey’s own file: Image Studio, Export, 16-bit TIFF', 'Sandhill measures the imager’s own pixels; a picture saved for a '
                  'figure has had its brightness changed.', ['Janes 2015'])
            + sug('Antibodies', 'Note each one’s maker, catalogue number, lot and RRID', 'Journals ask for them in the methods; Your blots takes them.', ['JBC'])
            + '</div>')
    main = ('<div class="gtitle">Experiment design</div>'
            '<div class="prose line1">Before the gel: say what you will measure, and Sandhill suggests how to load and image it, each suggestion with its reason '
            'and source. It writes the loading order, which Lanes reads back once the pictures come.</div>' + qs + sugs)
    checks = (chk('ok', 'The plan fits one gel of 15 lanes: a marker, 9 samples and 5 steps of the series.')
              + chk('ok', 'Every group is on the gel in each of the 3 experiments.'))
    cards = scard('Advice, not orders', '<span class="mu">Your lab’s own way comes first: change any answer and the suggestions follow. Every rule names its '
                  'source, with the day it was checked.</span>')
    notes = notes_col(0, checks, 'the summary line: it is what the loading order is made from. A dilution series costs five lanes once and tells you, for '
                      'every later gel with these antibodies, which loads to trust.', cards)
    ft = foot('ring', 'Make the loading order to print and load the gel from.', [btn('Make the Loading Order', 'pri')])
    rows_ = rail_rows(W_RAIL5, W_LATER5, ['now', '', '', '', '', '', '', ''], ['3 groups, 3 experiments, 1 gel', 'waiting for the pictures'])
    return guide('design-western', 'LNCaP R1881 blots', W_PLAN_FACTS, [], rows_, main, notes, ft)


def gel_strip(names, holds, amounts):
    n = len(names)
    cols = '94px ' + ' '.join(['1fr'] * n)
    cells = '<span class="h">Lane</span>' + ''.join(f'<span class="{"dil" if holds[i] == "Series" else ""}">{i + 1}</span>' for i in range(n))
    for label, vals in (('Holds', holds), ('Sample', names), ('Load', amounts)):
        cells += f'<span class="h r2">{label}</span>' + ''.join(
            f'<span class="r2{" dil" if holds[i] == "Series" else ""}{" mu" if v in ("–", "") else ""}">{v}</span>' for i, v in enumerate(vals))
    return f'<div class="gelstrip" style="grid-template-columns:{cols}">{cells}</div>'


PLAN_NAMES = ['Ladder'] + [s for r in (1, 2, 3) for s, _, rr in SAMPLES if rr == r] + ['Pool'] * 5
PLAN_HOLDS = ['Marker'] + ['Sample'] * 9 + ['Series'] * 5
PLAN_LOADS = ['5 µl'] + [f'{LOAD_UG} µg'] * 9 + [f'{d:g} µg' for d in DIL]


def design_western_sheet():
    sheet = ('<div class="ghd">The loading order <span class="new">written</span></div>'
             '<div class="prose line1">Gel 1, from the left with the wells at the top, as you load it. Lanes reads it back when the pictures come.</div>'
             + gel_strip(PLAN_NAMES, PLAN_HOLDS, PLAN_LOADS)
             + '<div class="mu" style="color:var(--gmu)">Shaded: the dilution series, one pooled lysate made from equal parts of the 9 samples.</div>'
             '<div class="files">'
             f'<div class="f">{ic("table", "s12 mu")}<b>design/loading-order.pdf</b><span class="mu">to print: each gel, its lanes, the loads, and a line for each '
             'antibody’s lot</span></div>'
             f'<div class="f">{ic("table", "s12 mu")}<b>design/loading-order.tsv</b><span class="mu">lane, what it holds, sample, group, experiment and load: what Lanes '
             'reads back</span></div>'
             f'<div class="f">{ic("table", "s12 mu")}<b>design/samples.tsv</b><span class="mu">the samples, groups and experiments, for Your samples</span></div></div>')
    sugs = ('<div class="ghd">What Sandhill suggests</div>'
            '<div class="sumline">Total-protein stain · a dilution series, 40 to 2.5 µg · 20 µg a lane · 3 experiments, every group on the gel · the Odyssey’s 16-bit file</div>'
            '<div class="sug">'
            + sug('Antibodies', 'Note each one’s maker, catalogue number, lot and RRID', 'Journals ask for them in the methods; Your blots takes them.', ['JBC'])
            + '</div>')
    main = ('<div class="gtitle">Experiment design</div>'
            '<div class="prose line1">Before the gel: say what you will measure, and Sandhill suggests how to load and image it, each suggestion with its reason '
            'and source. It writes the loading order, which Lanes reads back once the pictures come.</div>' + sugs + sheet)
    checks = (chk('ok', 'The plan fits one gel of 15 lanes: a marker, 9 samples and 5 steps of the series.')
              + chk('ok', 'Every group is on the gel in each of the 3 experiments.')
              + chk('ok', 'The loading order is written; change an answer and Make the Loading Order Again.'))
    cards = scard('When the pictures come', '<span class="mu">Your blots asks for them here. Lanes then names each lane from this order and says where the '
                  'pictures and the plan differ.</span>' + btn('Add the Pictures…'))
    notes = notes_col(0, checks, 'that the lanes are in the order you will really load them. A lane moved at the bench is easiest to fix here, before the '
                      'pictures are read.', cards)
    ft = foot('ok', 'The loading order is written. Add the pictures when the blot is imaged.', [btn('Make the Loading Order Again'), btn('Continue', 'pri')])
    rows_ = rail_rows(W_RAIL5, W_LATER5, ['now', '', '', '', '', '', '', ''], ['3 groups, 3 experiments, 1 gel; loading order written', 'waiting for the pictures'])
    return guide('design-western-sheet', 'LNCaP R1881 blots', W_PLAN_FACTS, ['loading-order.tsv'], rows_, main, notes, ft)


def design_qpcr():
    qs = ('<div class="ghd">Your samples</div><div class="qs">'
          + qrow('Organism', pills5(['Human', 'Mouse', 'Other…'], 0))
          + '<div class="qrow" style="align-items:flex-start"><span class="lab" style="padding-top:4px">Groups</span>'
          + groups_table('Names for the tubes') + '</div>'
          + '</div><div class="ghd">The genes and the plates</div><div class="qs">'
          + qrow('Genes of interest', field('KLK3, TMPRSS2, FKBP5', style='min-width:240px'))
          + qrow('Reference genes', field('GAPDH, HPRT1, TBP', style='min-width:240px'), 'Two or three; Reference genes checks them on these samples.')
          + qrow('Plate', pills5(['96 wells', '384 wells'], 0))
          + qrow('Chemistry', pills5(['A dye (SYBR Green)', 'Probes (TaqMan)'], 0))
          + qrow('Efficiency', pills5(['Measure it', 'Measured before', 'Not measured'], 0))
          + '</div>')
    sugs = ('<div class="ghd">What Sandhill suggests</div>'
            '<div class="sumline">3 wells per sample and gene · NTC and No-RT for every gene · each gene’s samples on one plate: 3 plates, and a 4th for efficiency</div>'
            '<div class="sug">'
            + sug('Reference genes', 'Your 3, checked on these samples before anything is divided by them', 'A reference gene that moves with the treatment moves every '
                  'fold change; two or three, steady together, are safer than one.', ['MIQE 2009', 'geNorm'])
            + sug('Wells', '3 wells for each sample and gene', 'Enough to see one well that slipped, and to leave it out with two to spare.', rot=True)
            + sug('Blanks', '3 NTC wells for every gene, and 3 No-RT', 'Water in place of the sample shows contamination; RNA never copied into DNA shows DNA left '
                  'in the RNA. MIQE 2.0 calls the second desirable.', ['MIQE 2009', 'MIQE 2.0'])
            + sug('Plates', 'Every sample of a gene on one plate: 2 genes to a plate, 3 plates', 'Differences between plates then never fall between the samples '
                  'being compared.', ['qBase 2007'])
            + sug('Efficiency', 'A 4th plate: a pooled cDNA in 5 tenfold steps, 3 wells a step, for each primer pair', 'Each pair’s efficiency goes into its fold '
                  'changes; without it Sandhill assumes 100% and says so in the report.', ['QuantStudio guide', 'MIQE 2.0'])
            + sug('Melt curve', 'After every run', 'With a dye, one peak per well shows one product; Replicates and blanks checks it.', ['MIQE 2009'])
            + '</div>')
    main = ('<div class="gtitle">Experiment design</div>'
            '<div class="prose line1">Before the plates: say what you will measure, and Sandhill suggests how to lay out the wells, each suggestion with its reason '
            'and source. It writes the plate layout, which Your plates reads back once the export comes.</div>' + qs + sugs)
    checks = (chk('ok', '6 genes on 3 plates of 96: 54 sample wells and 12 blanks each.')
              + chk('ok', 'Each gene’s 9 samples are all on one plate.'))
    cards = scard('Advice, not orders', '<span class="mu">Your lab’s own way comes first: change any answer and the suggestions follow. Every rule names its '
                  'source, with the day it was checked.</span>')
    notes = notes_col(0, checks, 'the summary line: it is what the plate layout is made from. Putting each gene’s samples on one plate costs nothing and '
                      'saves calibrating between plates later.', cards)
    ft = foot('ring', 'Make the plate layout to print and pipette from.', [btn('Make the Plate Layout', 'pri')])
    rows_ = rail_rows(Q_RAIL5, Q_LATER5, ['now', '', '', '', '', '', '', ''], ['9 samples, 6 genes, 4 plates', 'waiting for the export'])
    return guide('design-qpcr', 'LNCaP R1881 qPCR', Q_PLAN_FACTS, [], rows_, main, notes, ft)


def plate_plan(pi, cq=False, flag=None, sel=None):
    """A plate as planned (each well's sample, its target by colour, blanks dashed), or with the Cq read back."""
    t0, t1 = PLATES[pi][1]
    out = ['<div class="plate" style="grid-template-columns:22px repeat(12, 1fr)"><span></span>'
           + ''.join(f'<span class="hd">{c}</span>' for c in range(1, 13))]
    for r, row in enumerate('ABCDEFGH'):
        out.append(f'<span class="hd">{row}</span>')
        for c in range(12):
            cls, top, val = 'empty', '', ''
            if r < 6 and c < 9:
                t = t0 if r < 3 else t1
                cls = 't0' if r < 3 else 't1'
                top = SNAMES[c]
                val = f'{WELLS[(t, SNAMES[c])][r % 3]:.2f}' if cq else (t if r % 3 == 0 else '')
            elif r >= 6 and c < 6:
                cls = ('t0' if c < 3 else 't1') + ' blank'
                top = 'NTC' if r == 6 else 'No-RT'
                val = ('–' if cq else (t0 if c < 3 else t1) if c % 3 == 0 else '')
            if not cq:
                cls += ' planned'
            if (r, c) == flag:
                cls, top, val = 'empty flag', 'not planned', '31.42'
            if (r, c) == sel:
                cls += ' sel'
            inner = f'<span class="s">{top}</span><b>{val}</b>' if top else ''
            out.append(f'<span class="well {cls}">{inner}</span>')
    out.append('</div>')
    return ''.join(out)


def design_qpcr_sheet():
    t0, t1 = PLATES[0][1]
    legend = (f'<div class="lg"><span><i class="sq" style="background:rgba(60,84,136,.55)"></i>{t0}</span><span><i class="sq" style="background:rgba(243,155,127,.8)"></i>{t1}</span>'
              '<span>Dashed: a blank, NTC (water) or No-RT (RNA never copied into DNA).</span></div>')
    sheet = ('<div class="ghd">The plate layout <span class="new">written</span></div>'
             '<div class="frow"><span class="pills"><span class="pill on">Plate 1 · KLK3, TMPRSS2</span><span class="pill">Plate 2 · FKBP5, GAPDH</span>'
             '<span class="pill">Plate 3 · HPRT1, TBP</span><span class="pill">Plate 4 · efficiency</span></span></div>'
             + plate_plan(0) + legend
             + '<div class="files">'
             f'<div class="f">{ic("table", "s12 mu")}<b>design/plate-layout.pdf</b><span class="mu">to print and pipette from: each plate, its wells, and the master '
             'mixes to make</span></div>'
             f'<div class="f">{ic("table", "s12 mu")}<b>design/plate-layout.tsv</b><span class="mu">plate, well, sample, target and what it holds: what Your plates '
             'reads back, and what Paste a Layout… takes</span></div>'
             f'<div class="f">{ic("table", "s12 mu")}<b>design/samples.tsv</b><span class="mu">the samples and groups, for Your samples</span></div></div>')
    main = ('<div class="gtitle">Experiment design</div>'
            '<div class="prose line1">Before the plates: say what you will measure, and Sandhill suggests how to lay out the wells, each suggestion with its reason '
            'and source. It writes the plate layout, which Your plates reads back once the export comes.</div>'
            '<div class="ghd">What Sandhill suggests</div>'
            '<div class="sumline">3 wells per sample and gene · NTC and No-RT for every gene · each gene’s samples on one plate: 3 plates, and a 4th for efficiency</div>'
            + sheet)
    checks = (chk('ok', '6 genes on 3 plates of 96: 54 sample wells and 12 blanks each.')
              + chk('ok', 'Each gene’s 9 samples are all on one plate.')
              + chk('ok', 'The plate layout is written; change an answer and Make the Plate Layout Again.'))
    cards = scard('When the export comes', '<span class="mu">Your plates asks for it here. Each well then takes its sample and gene from this layout, and Sandhill '
                  'says where the export and the plan differ.</span>' + btn('Add the Export…'))
    notes = notes_col(0, checks, 'each plate as you will pipette it: rows A to C one gene, D to F the other, the blanks in G and H. A row moved at the bench is '
                      'easiest to fix here.', cards)
    ft = foot('ok', 'The plate layout is written. Add the export when the plates have run.', [btn('Make the Plate Layout Again'), btn('Continue', 'pri')])
    rows_ = rail_rows(Q_RAIL5, Q_LATER5, ['now', '', '', '', '', '', '', ''], ['9 samples, 6 genes, 4 plates; layout written', 'waiting for the export'])
    return guide('design-qpcr-sheet', 'LNCaP R1881 qPCR', Q_PLAN_FACTS, ['plate-layout.tsv'], rows_, main, notes, ft)


# ---- Lanes, reading the loading order back: 15 lanes, the series in 11 to 15

N15 = 15


def geom15(w, pad_l=82, pad_r=10):
    return pad_l, (w - pad_l - pad_r) / N15


def blot15(w, h, uid, top=24):
    bottom = h - 12
    pad_l, pitch = geom15(w)
    out = [f'<svg class="bvimg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{blot_defs(uid)}',
           f'<rect width="{w}" height="{h}" fill="var(--panel)"/>', f'<rect x="{pad_l - 4}" y="0" width="{w - pad_l + 4}" height="{h}" fill="url(#g{uid})"/>']
    g = [f'<g filter="url(#s{uid})">']
    for i in range(N15):
        cx = pad_l + (i + .5) * pitch
        bw = pitch * .70
        if i == 0:
            for k in MARKER_KDA:
                y = kda_y(k, top, bottom)
                g.append(f'<rect x="{cx - bw / 2 + 3:.1f}" y="{y - 1.6:.1f}" width="{bw - 6:.1f}" height="3.2" rx="1" fill="#000" fill-opacity="{.62 if k in (75, 25) else .4}"/>')
            continue
        load = LOAD[i] if i < 10 else DIL[i - 10] / LOAD_UG
        for (pk, op, th) in total_pattern():
            y = kda_y(pk, top, bottom)
            g.append(f'<rect x="{cx - bw / 2:.1f}" y="{y - th / 2:.1f}" width="{bw:.1f}" height="{th:.1f}" rx="1" fill="#000" fill-opacity="{min(.75, op * load * 1.05):.2f}"/>')
        g.append(f'<rect x="{cx - bw / 2:.1f}" y="{top}" width="{bw:.1f}" height="{bottom - top}" fill="#000" fill-opacity="{.07 * load:.3f}"/>')
    g.append('</g>')
    out.append(''.join(g))
    for k in MARKER_KDA:
        y = kda_y(k, top, bottom)
        out.append(f'<text class="m" x="{pad_l - 10}" y="{y + 4:.1f}" text-anchor="end">{k}</text>'
                   f'<line x1="{pad_l - 7}" x2="{pad_l - 4}" y1="{y:.1f}" y2="{y:.1f}" stroke="var(--mu)" stroke-width="1"/>')
    out.append(f'<text class="m" x="{pad_l - 10}" y="11" text-anchor="end">kDa</text>')
    for i in range(N15 + 1):
        x = pad_l + i * pitch
        out.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="0" y2="{h}" stroke="#2F5FA8" stroke-opacity=".45" stroke-width="1"/>')
    out.append('</svg>')
    return ''.join(out)


def header15(w):
    pad_l, pitch = geom15(w)
    cells = ''.join(f'<text class="m" x="{pad_l + (i + .5) * pitch:.1f}" y="14" text-anchor="middle">{i + 1}</text>' for i in range(N15))
    return f'<svg class="bvimg" width="{w}" height="20"><rect width="{w}" height="20" fill="var(--panel)"/><text class="m" x="{pad_l - 10}" y="14" text-anchor="end">Lane</text>{cells}</svg>'


def grid15(w, rows):
    pad_l, pitch = geom15(w)
    cols = f'{pad_l - 4}px ' + ' '.join(f'{pitch:.2f}px' for _ in range(N15)) + ' 1fr'
    out = [f'<div class="lgrid" style="grid-template-columns:{cols};font-size:11px">']
    for ri, (label, cells) in enumerate(rows):
        first = ' first' if ri == 0 else ''
        out.append(f'<span class="h{first}">{label}</span>')
        for c in cells:
            cls = ''
            if isinstance(c, tuple):
                c, cls = c
            out.append(f'<span class="{cls}{first}">{c}</span>')
        out.append(f'<span class="{first.strip()}"></span>')
    out.append('</div>')
    return ''.join(out)


def lanes_from_plan():
    holds = ['Marker'] + ['Sample'] * 9 + ['Series'] * 5
    names = [('–', 'mu')] + LANES[1:10] + ['Pool'] * 5
    groups = [('–', 'mu')] + [g for g in LANE_GROUP[1:10]] + [('–', 'mu')] * 5
    loads = [('–', 'mu')] + [f'{LOAD_UG}'] * 9 + [f'{d:g}' for d in DIL]
    bar = (seg(['Total protein', 'PSA', 'AR', 'GAPDH'], 0) + '<span class="mu">15 lanes, found on Total protein; the plan has 15</span><span class="grow"></span>'
           + btn('Add a Lane') + btn('Find the Lanes Again') + f'<span class="ib">{ic("fit")}</span>')
    body = (header15(VIEW_W) + blot15(VIEW_W, 286, 'lp')
            + grid15(VIEW_W, [('Holds', holds), ('Sample', names), ('Group', groups), ('Load, µg', loads)]))
    main = ('<div class="gtitle">Lanes</div>'
            '<div class="prose line1">Sandhill found the lanes on the total-protein picture and named them from your loading order. Drag an edge to move it, and change '
            'any lane that was loaded differently. The same lanes are used on every picture of this membrane.</div>'
            + view(bar, body)
            + f'<div class="brow">{btn("Use the Loading Order Again")}<span class="mu">From Experiment design, gel 1: puts back any name changed here.</span></div>')
    checks = (chk('ok', '15 lanes found, as the loading order has: the marker, 9 samples and 5 steps of the series.')
              + chk('ok', 'Each lane’s sample, group, experiment and load come from the loading order; nothing is guessed from names.')
              + chk('ok', 'Lanes 11 to 15 hold the series, 40 to 2.5 µg: Normalise finds each antibody’s range from them.')
              + chk('ok', 'Lane 1 looks like a size marker, as planned.'))
    cards = (scard('Marker sizes', '<span class="mu">Lane 1, from the top: 250, 150, 100, 75, 50, 37, 25, 20 and 15 kDa.</span>' + btn('Change the Sizes…'))
             + scard('Samples', '<span class="mu">Vehicle, R1881 and Enza: 3 lanes each, one from each of 3 experiments, as planned. The series isn’t a sample: '
                     'it is never compared.</span>' + btn('Confirm the Lanes and Samples', 'pri')))
    notes = notes_col(0, checks, 'every blue line should run between two lanes. If the gel was loaded in another order than planned, change the lanes here: '
                      'the plan stays as it was, and the report says both.', cards)
    ft = foot('ring', 'Confirm the lanes and samples to continue.', [btn('Continue', 'pri')])
    rows_ = rail_rows(W_RAIL5, W_LATER5, ['ok', 'warn', 'now'],
                      ['3 groups, 3 experiments, 1 gel; loading order written', '4 pictures of 1 membrane, 16-bit, 1 warning', '15 lanes: a marker, 9 samples, a series of 5'])
    return guide('lanes-from-plan', W_PROJECT, 'Western blot · human · 1 membrane, 4 pictures · planned · on This Mac', ['loading-order.tsv', 'lanes.tsv'], rows_, main, notes, ft)


def plates_from_plan():
    rows = [(f.replace('.xlsx', '.csv').replace('plate', 'cfx_plate'), 'Bio-Rad CFX, Quantification Cq Results', '66 of 96' if i else '67 of 96',
             ', '.join(ts), 'from the plan', 'Amplification') for i, (f, ts) in enumerate(PLATES)]
    tb = table(['File', 'Read as', 'Wells with a Cq', 'Targets', 'Samples', 'Curves in the file'], rows, [None, 190, 106, 112, 104, 120],
               align=['', '', 'r', '', '', ''])
    t0, t1 = PLATES[0][1]
    legend = (f'<div class="lg"><span><i class="sq" style="background:rgba(60,84,136,.55)"></i>{t0}</span><span><i class="sq" style="background:rgba(243,155,127,.8)"></i>{t1}</span>'
              '<span>Dashed: a blank. Orange edge: the export and the plan differ.</span><span>–: no Cq</span></div>')
    pick = ('<div class="frow"><b>C10</b><span class="mu">The plan leaves it empty; the machine read a Cq of 31.42.</span><span class="mu">Holds</span>'
            f'{field("Not used", dd=True)}<span class="mu">or say which sample and target it held</span></div>')
    main = ('<div class="gtitle">Your plates</div>'
            '<div class="prose line1">Each well took its sample and target from your plate layout; the Cq comes from the export. Check the wells where the two differ. '
            'Nothing is worked out until the plates are right.</div>'
            f'<span class="mu line1">{LINKED}</span>'
            '<div style="font-weight:600">3 plates, 199 wells with a Cq, from a Bio-Rad CFX96, named from the plan</div>'
            + tb
            + '<div class="frow"><span class="pills"><span class="pill on">Plate 1</span><span class="pill">Plate 2</span><span class="pill">Plate 3</span></span>'
              '<span class="mu">Colour by</span><span class="pills"><span class="pill on">Target</span><span class="pill">Sample</span><span class="pill">Group</span></span>'
              f'<span class="grow"></span>{btn("Use the Plate Layout Again")}</div>'
            + plate_plan(0, cq=True, flag=(2, 9)) + legend + pick)
    checks = (chk('warn', 'Plate 1, well C10: the plan leaves it empty, but the machine read a Cq of 31.42. A sample put in the wrong well, or a splash: '
                  'say what it held, or leave it out.')
              + chk('ok', 'The export names no samples, as is common: every other well took its sample and target from the plate layout.')
              + chk('ok', 'Every planned well has a Cq except the NTC and No-RT wells, as planned.')
              + chk('ok', 'Each target’s 9 samples are all on one plate, as planned.'))
    notes = notes_col(1, checks, 'the orange wells only: the rest are as planned. A well filled at the bench but not in the plan shows here; one planned but '
                      'never filled shows as a missing Cq.')
    ft = foot('warn', '1 warning: look at it, then continue.', [btn('Continue', 'pri')])
    rows_ = rail_rows(Q_RAIL5, Q_LATER5, ['ok', 'onwarn'], ['9 samples, 6 genes, 4 plates; layout written', '3 plates, 199 wells, 1 warning'])
    return guide('plates-from-plan', Q_PROJECT, 'RT-qPCR · human · 3 plates, 9 samples, 6 targets · planned · on This Mac', ['plate-layout.tsv', 'wells.tsv'],
                 rows_, main, notes, ft)


# ---- Calibrating between plates: 24 samples, KLK3 and GAPDH on both plates, 3 samples on both to tie them

CAL = {'KLK3': [('Veh_1', 28.02, 28.41), ('R1881_1', 23.10, 23.44), ('Enza_1', 25.61, 26.02)],
       'GAPDH': [('Veh_1', 18.35, 18.61), ('R1881_1', 18.41, 18.70), ('Enza_1', 18.30, 18.53)]}


def plates_calibrate():
    rows = [('plate1_samples1-4.csv', 'Bio-Rad CFX, Quantification Cq Results', '84 of 96', 'KLK3, GAPDH', '12, and NTC'),
            ('plate2_samples5-8.csv', 'Bio-Rad CFX, Quantification Cq Results', '96 of 96', 'KLK3, GAPDH', '12, 3 from plate 1, and NTC')]
    tb = table(['File', 'Read as', 'Wells in use', 'Targets', 'Samples'], rows, [None, 230, 100, 110, 190], align=['', '', 'r', '', ''])
    crow = []
    shift = {}
    for t, cal in CAL.items():
        d = [b - a for _, a, b in cal]
        shift[t] = mean(d)
        for i, (s, a, b) in enumerate(cal):
            crow.append((t if i == 0 else '', s, f'{a:.2f}', f'{b:.2f}', f'{b - a:+.2f}'))
        crow.append(('', ('Plate 2 runs later by', 'mu'), '', '', (f'<b>{shift[t]:.2f}</b>', '')))
    ctb = table(['Target', 'Shared sample', 'Mean Cq, plate 1', 'Mean Cq, plate 2', 'Plate 2 − plate 1'], crow, [90, 150, 130, 130, None],
                'tight', align=['', '', 'r', 'r', 'r'])
    left = shift['KLK3'] - shift['GAPDH']
    main = ('<div class="gtitle">Your plates</div>'
            '<div class="prose line1">Check that Sandhill read each plate as the machine exported it. Select wells to change them. Nothing is worked out until the '
            'plates are right.</div>'
            '<div style="font-weight:600">2 plates, 180 wells in use, from a Bio-Rad CFX96</div>' + tb
            + '<div class="ghd">Calibrating between plates <span class="new">new</span></div>'
              '<div class="prose line1">Each gene is on both plates, so its samples are compared across plates. Three samples were run on both: the difference they '
              'show is the plates’, not the samples’, and is taken off plate 2’s wells of that gene before anything is compared.</div>'
            + '<div class="frow"><span>Calibrate between plates</span>' + pills5(['On', 'Off'], 0)
            + '<span class="mu">Shared samples, found by name on both plates: Veh_1, R1881_1, Enza_1.</span></div>'
            + ctb)
    checks = (chk('warn', 'KLK3 and GAPDH are each split over 2 plates, so samples of one gene are compared across plates. The 3 shared samples tie the plates together.')
              + chk('ok', f'Plate 2 runs later than plate 1: KLK3 by {shift["KLK3"]:.2f} cycles, GAPDH by {shift["GAPDH"]:.2f}. Each is taken off plate 2’s wells of '
                    'that gene.')
              + chk('ok', 'The shared samples agree with each other within 0.07 cycles for each gene, so the plates’ difference is clear.'))
    cards = scard('Why it matters less than it looks', f'<span class="mu">Each sample’s KLK3 is divided by its own GAPDH on the same plate, which already takes out what '
                  f'the two genes share ({shift["GAPDH"]:.2f}). Calibrating takes out the rest: {left:.2f} cycles here. Putting each gene on one plate needs none.</span>')
    notes = notes_col(1, checks, 'the shared samples’ differences: they should agree with each other. One far from the others is a pipetting slip on one plate, '
                      'and a reason to look at that sample’s wells before trusting the calibration.', cards)
    ft = foot('warn', '1 warning: look at it, then continue.', [btn('Continue', 'pri')])
    rows_ = rail_rows(Q_RAIL, Q_LATER, ['onwarn'], ['2 plates, 180 wells, calibrated between plates'])
    return guide('plates-calibrate', 'LNCaP R1881 qPCR, 24 samples', 'RT-qPCR · human · 2 plates, 24 samples, 2 targets · on This Mac', ['wells.tsv', 'calibration.tsv'],
                 rows_, main, notes, ft)


# ---- The linear range, from the dilution series in lanes 11 to 15

SERIES = {'Total protein': [41500 * d / LOAD_UG * f for d, f in zip(DIL, [.97, 1.02, 1.04, .96, 1.03])],
          'PSA': [740 * (d / LOAD_UG) ** .985 * f for d, f in zip(DIL, [1.04, .97, 1.03, 1.05, .95])],
          'GAPDH': [4650, 3900, 2550, 1240, 680]}
SERIES_COL = {'Total protein': '#000000', 'PSA': '#3C5488', 'GAPDH': '#F39B7F'}


def r2(xs, ys):
    mx, my = mean(xs), mean(ys)
    sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    sxx = sum((x - mx) ** 2 for x in xs)
    syy = sum((y - my) ** 2 for y in ys)
    return sxy * sxy / (sxx * syy)


def fig_linear():
    x0, y0, x1, y1 = 58, 16, 466, 290
    out = [frame(x0, y0, x1, y1), ylab('Signal, times its 2.5 µg lane', x0, y0, y1),
           f'<text x="{(x0 + x1) / 2}" y="{y1 + 34}" font-size="12" fill="#000" text-anchor="middle">Protein loaded (µg)</text>']
    lx = [math.log2(d) for d in DIL]
    xl, xh = math.log2(2), math.log2(50)

    def xx(d):
        return x0 + (math.log2(d) - xl) / (xh - xl) * (x1 - x0)

    def yy(f):
        return y1 - (math.log2(f) - 0) / (math.log2(20) - 0) * (y1 - y0)
    for d in DIL[::-1]:
        out.append(f'<line x1="{xx(d):.1f}" x2="{xx(d):.1f}" y1="{y1}" y2="{y1 + 4}" stroke="#000" stroke-width=".8"/>' + xlab(xx(d), y1, f'{d:g}'))
    for f in [1, 2, 4, 8, 16]:
        out.append(ytick(x0, yy(f), f'{f}'))
    out.append(f'<line x1="{xx(2.5):.1f}" y1="{yy(1):.1f}" x2="{xx(40):.1f}" y2="{yy(16):.1f}" stroke="#888" stroke-width=".9" stroke-dasharray="4 3"/>')
    out.append(f'<line x1="{xx(LOAD_UG):.1f}" x2="{xx(LOAD_UG):.1f}" y1="{y0}" y2="{y1}" stroke="#bbb" stroke-width="1"/>'
               f'<text x="{xx(LOAD_UG) - 4:.1f}" y="{y0 + 12}" font-size="10.5" fill="#555" text-anchor="end">the samples’ 20 µg</text>')
    for name, vals in SERIES.items():
        v = vals[::-1]  # 2.5 µg first
        rel = [a / v[0] for a in v]
        pts = ' '.join(f'{xx(d):.1f},{yy(f):.1f}' for d, f in zip(DIL[::-1], rel))
        col = SERIES_COL[name]
        out.append(f'<polyline points="{pts}" fill="none" stroke="{col}" stroke-width="1.2"/>')
        for d, f in zip(DIL[::-1], rel):
            out.append(f'<circle cx="{xx(d):.1f}" cy="{yy(f):.1f}" r="3.8" fill="{col}" stroke="#000" stroke-width=".6"/>')
    ly = y0 + 14
    for name in SERIES:
        out.append(f'<circle cx="{x0 + 16}" cy="{ly - 4}" r="4" fill="{SERIES_COL[name]}" stroke="#000" stroke-width=".6"/>'
                   f'<text x="{x0 + 26}" y="{ly}" font-size="11" fill="#000">{name}</text>')
        ly += 16
    out.append(f'<line x1="{x0 + 10}" x2="{x0 + 24}" y1="{ly - 4}" y2="{ly - 4}" stroke="#888" stroke-width=".9" stroke-dasharray="4 3"/>'
               f'<text x="{x0 + 30}" y="{ly}" font-size="10.5" fill="#555">in step with the amount</text>')
    return fig_frame(''.join(out))


def normalise_linear():
    vals = {k: v[::-1] for k, v in SERIES.items()}  # 2.5 µg first
    lx = [math.log2(d) for d in DIL[::-1]]
    fits = {k: r2(lx, [math.log2(a) for a in v]) for k, v in vals.items()}
    g = vals['GAPDH']
    gap = g[3] / g[2]  # 20 µg against 10 µg
    gfit = r2(lx[:3], [math.log2(a) for a in g[:3]])
    rows = []
    gm = 2 ** mean([math.log2(BANDS['PSA'][i] / BANDS['Total'][i]) for i in range(1, 10) if LANE_GROUP[i] == 'Vehicle'])
    for i in range(1, 10):
        ratio = BANDS['PSA'][i] / BANDS['Total'][i]
        rows.append((f'{i + 1}', LANES[i], dot(NPG[LANE_GROUP[i]]) + LANE_GROUP[i], f'{BANDS["PSA"][i]:,}', f'{BANDS["Total"][i]:,}', f'{ratio * 1000:.1f}', f'{ratio / gm:.2f}'))
    tb = table(['Lane', 'Sample', 'Group', 'PSA', 'Total protein', 'PSA ÷ total protein × 1,000', 'Fold of Vehicle'], rows[:4] + ['<tr><td colspan="7" class="mu">… 5 more lanes</td></tr>'],
               [52, 110, 120, 90, 110, None, 120], 'tight', align=['c', '', '', 'r', 'r', 'r', 'r'])
    main = ('<div class="gtitle">Normalise</div>'
            '<div class="prose line1">No two lanes hold exactly the same amount of protein. Each band is divided by its own lane’s loading control, so that what is left is '
            'the protein and not the loading.</div>'
            '<div class="frow"><span>Divide each band by its lane’s</span><span class="pills"><span class="pill on">Total protein</span><span class="pill">GAPDH</span>'
            '<span class="pill">Nothing</span></span><span class="mu">Suggested: GAPDH stops following the amount above 10 µg.</span></div>'
            f'<div class="grid" style="max-width:860px">{cell(fig_linear(), "Signal against the amount loaded: lanes 11 to 15", 380)}'
            f'{cell(fig_gapdh(), "GAPDH against total protein", 380)}</div>'
            + tb)
    checks = (chk('warn', f'GAPDH follows the amount only from 2.5 to 10 µg (R² {gfit:.3f}): at 20 µg it gives {gap:.1f} times its 10 µg signal, not 2. '
                  'The samples’ 20 µg is outside its range, so dividing by it would flatten real differences.')
              + chk('ok', f'Total protein follows the amount from 2.5 to 40 µg (R² {fits["Total protein"]:.3f}): the samples’ 20 µg is inside.')
              + chk('ok', f'PSA follows the amount from 2.5 to 40 µg (R² {fits["PSA"]:.3f}): every sample’s PSA is inside its range.'))
    cards = scard('The linear range', '<span class="mu">From the dilution series in lanes 11 to 15: the amounts over which each antibody’s signal doubles when the '
                  'protein does. The report gives each range, as the Journal of Biological Chemistry asks; without a series it says the range wasn’t measured.</span>')
    notes = notes_col(1, checks, 'the left figure: each line should follow the dashed one up to the samples’ 20 µg. A line that bends away below it is an antibody '
                      'or a camera that ran out of room.', cards)
    ft = foot('warn', 'Normalised to total protein. 1 warning says why not GAPDH.', [btn('Change…'), btn('Continue', 'pri')])
    rows_ = rail_rows(W_RAIL5, W_LATER5, ['ok', 'warn', 'ok', 'ok', 'warn', 'onwarn'],
                      ['3 groups, 3 experiments, 1 gel; loading order written', '4 pictures of 1 membrane, 16-bit, 1 warning', '15 lanes: a marker, 9 samples, a series of 5',
                       '3 groups, 3 experiments', '3 proteins and total protein, 1 warning', 'Divided by total protein'])
    return guide('normalise-linear', W_PROJECT, 'Western blot · human · 1 membrane, 4 pictures · planned · on This Mac', ['lanes.tsv', 'bands.tsv', 'linear-range.tsv'],
                 rows_, main, notes, ft)


# ---- The raw curves, written as an RDES table beside the report

def curve(cq, n):
    top = 7400 + 1900 * ((cq * 7.3) % 1)
    return [round(96 + 0.35 * c + 3 * math.sin(c * 1.7 + cq) + top / (1 + math.exp(-(c - cq - 1.2) / 1.25)), 0) for c in range(1, n + 1)]


def report_rdes():
    head = ['Well', 'Sample', 'Target', 'Type', 'Cq', '1', '2', '3', '…', '38', '39', '40']
    rows = []
    for r, (row, s) in enumerate([('A', 'Veh_1'), ('A', 'R1881_1'), ('A', 'Enza_1'), ('G', 'NTC')]):
        if s == 'NTC':
            cq, typ, vals = '', 'ntc', [104, 103, 105, 112, 118, 121]
        else:
            q = WELLS[('KLK3', s)][0]
            cq, typ = f'{q:.2f}', 'unkn'
            v = curve(q, 40)
            vals = [v[0], v[1], v[2], v[37], v[38], v[39]]
        well = f'{row}{SNAMES.index(s) + 1 if s != "NTC" else 1}'
        rows.append((well, s, 'KLK3', typ, cq, f'{vals[0]:,.0f}', f'{vals[1]:,.0f}', f'{vals[2]:,.0f}', '…', f'{vals[3]:,.0f}', f'{vals[4]:,.0f}', f'{vals[5]:,.0f}'))
    tb = table(head, rows, [56, 84, 66, 52, 58, 64, 64, 64, 30, 64, 64, None], 'tight', align=['', '', '', '', 'r', 'r', 'r', 'r', 'c', 'r', 'r', 'r'])
    made = ('<div class="files">'
            f'<div class="f">{ic("table", "s12 mu")}<b>report.html</b><span class="mu">the report, with the methods and the MIQE list</span></div>'
            f'<div class="f">{ic("table", "s12 mu")}<b>slides.pptx</b> · <b>scripts/</b><span class="mu">as before</span></div>'
            f'<div class="f">{ic("table", "s12 mu")}<b>results/qpcr/wells.tsv</b> · <b>samples.tsv</b> · <b>fold-changes.tsv</b><span class="mu">the tables</span></div>'
            f'<div class="f">{ic("table", "s12 mu")}<b>results/qpcr/raw-curves.rdes.tsv</b><span class="new">new</span><span class="mu">every well’s fluorescence, cycle by '
            'cycle, as an RDES table: one row a well, one column a cycle</span></div></div>')
    main = ('<div class="gtitle">Report</div>'
            '<div class="prose line1">The report gathers every step’s figures, tables and checks, the methods written from the record, and the MIQE list. Nothing in it '
            'is worked out again: it places what the steps saved.</div>'
            '<div class="ghd">What it writes</div>' + made
            + '<div class="ghd">The raw curves</div>'
              '<div class="prose line1">MIQE 2.0 asks that the raw fluorescence be kept and given on request, and names RDES, a plain table, as one way. These came in the '
              'export’s Amplification sheet; the methods say where they are.</div>' + tb)
    checks = (chk('ok', 'The raw curves of all 198 wells, 40 cycles each, written as an RDES table, as MIQE 2.0 asks.')
              + chk('ok', 'Each row keeps the well’s sample, target, type and Cq, so the table stands on its own.')
              + chk('ok', 'The methods give the machine’s threshold and say the raw curves are in raw-curves.rdes.tsv.'))
    cards = scard('When an export has no curves', '<span class="mu">A CFX Quantification Summary holds only the Cq. The report then says the curves weren’t in '
                  'the export, and how to get them: in CFX Maestro, Export, All Data Sheets, then Add the Export Again.</span>')
    notes = notes_col(0, checks, 'the MIQE list’s rows to fill in by hand: the RNA’s quality, the primers and the kit. The raw curves are for the journal and '
                      'for anyone checking the Cq later; Sandhill doesn’t work them out again.', cards)
    ft = foot('ok', 'The report is written.', [btn('Open the Report'), btn('Show in Finder')])
    rows_ = rail_rows(Q_RAIL, Q_LATER, ['ok', 'ok', 'ok', 'warn', 'ok', 'warn', 'now'],
                      ['3 plates, 198 wells, from a QuantStudio 5', '3 genes of interest, 3 reference genes', '3 groups, 3 samples each', '2 warnings, 1 well left out',
                       'GAPDH, HPRT1 and TBP, all steady', '3 targets, 3 groups', 'report, slides, scripts and the raw curves'])
    return guide('report-rdes', Q_PROJECT, Q_FACTS, ['wells.tsv', 'samples.tsv', 'raw-curves.rdes.tsv'], rows_, main, notes, ft)


PHASE5 = [
    ('plan-start', 'Phase 5 · Start an Analysis: planning a blot or a plate', lambda: plan_start(),
     'An experiment I’m planning offers Western blot and RT-qPCR beside sequencing, under their own pill.'),
    ('design-western', 'Phase 5 · Western blot · Experiment design', lambda: design_western(),
     'The questions on one page, as Bulk RNA-seq’s are, and the suggestions under them, each with why and its source.'),
    ('design-western-sheet', 'Phase 5 · Western blot · Experiment design: the loading order', lambda: design_western_sheet(),
     'After Make the Loading Order: gel 1’s lanes as loaded, the dilution series shaded, and the files it writes.'),
    ('design-qpcr', 'Phase 5 · RT-qPCR · Experiment design', lambda: design_qpcr(),
     'The genes, the plate and the chemistry, and the suggestions: reference genes, wells, blanks, plates and efficiency.'),
    ('design-qpcr-sheet', 'Phase 5 · RT-qPCR · Experiment design: the plate layout', lambda: design_qpcr_sheet(),
     'After Make the Plate Layout: each plate as planned, to print and pipette from, and the files it writes.'),
    ('lanes-from-plan', 'Phase 5 · Western blot · Lanes, named from the loading order', lambda: lanes_from_plan(),
     'The lanes found on the picture, each named from the plan: the samples, their groups and experiments, and the series with its loads.'),
    ('plates-from-plan', 'Phase 5 · RT-qPCR · Your plates, named from the plate layout', lambda: plates_from_plan(),
     'An export with no names: every well takes its sample and target from the plan, and the one well where they differ is shown.'),
    ('plates-calibrate', 'Phase 5 · RT-qPCR · Your plates: calibrating between plates', lambda: plates_calibrate(),
     'Two genes split over two plates, tied by three samples run on both; the plates’ difference, gene by gene, taken off plate 2.'),
    ('normalise-linear', 'Phase 5 · Western blot · Normalise: the linear range', lambda: normalise_linear(),
     'The dilution series in lanes 11 to 15: each antibody’s signal against the amount loaded, and GAPDH leaving its range below the samples’ load.'),
    ('report-rdes', 'Phase 5 · RT-qPCR · Report: the raw curves as an RDES table', lambda: report_rdes(),
     'The report’s files with the new table of raw curves, and its first rows.'),
]


# ---------------------------------------------------------------- the file


def drawings():
    a, b = start_groups()
    return [
        ('blots', 'Western blot · Your blots: bringing in the pictures', blots(),
         'The imager’s own pictures of one membrane, what each shows, and the brightest pixel of each. GAPDH ran out of range; a picture saved for a figure is set aside.'),
        ('lanes', 'Western blot · Lanes', lanes(),
         'The lanes found on the total-protein picture, numbered, with what each holds under it. The same lanes serve every picture of the membrane.'),
        ('bands', 'Western blot · Bands, with their numbers', bands(),
         'The PSA picture: a box around each band, its number under it, every picture’s numbers lane by lane, and the selected lane’s profile with the background '
         'under it and the band’s area shaded.'),
        ('normalise', 'Western blot · Normalise', normalise(),
         'Each band divided by its lane’s total protein. The two figures show why not GAPDH here: it stops rising in the three most loaded lanes.'),
        ('western-figure', 'Western blot · Compare groups: the figure', western_figure(),
         'The blot as a paper shows it, with the treatments over the lanes and the sizes at the right, beside each protein’s values by group.'),
        ('plates', 'RT-qPCR · Your plates: bringing in a plate', plates(),
         'Three exports from the machine, and plate 1 as it was pipetted: each well’s sample and Cq, coloured by target, blanks dashed. One well is selected.'),
        ('replicates', 'RT-qPCR · Replicates and blanks', replicates(),
         'How well each sample’s three wells agree, the blanks, and the melt curves, with the two wells that need a look.'),
        ('reference-genes', 'RT-qPCR · Reference genes', reference_genes(),
         'Each reference gene’s Cq by group, and how steady each is against the others, before any target is divided by them.'),
        ('fold-change', 'RT-qPCR · Compare groups: the fold-change figure', fold_change(),
         'Every sample as a dot on a doubling scale, each group’s mean and interval, and all the fold changes in one figure and one table.'),
        ('start-groups', 'Start an Analysis: two short lists', f'{a}<div style="height:16px"></div>{b}',
         'What kind of data? with two pills. Images, blots and qPCR holds the three kinds that start from a bench instrument; Sequencing holds the four that start from reads.'),
        ('start-seven', 'Start an Analysis: one list of seven', start_seven(),
         'The same page with every kind in one list: seven rows, more than Welcome’s height shows without scrolling.'),
        ('plates-swap', 'RT-qPCR phase 1 · Your plates: Sample and Target the wrong way round', plates_swap(),
         'Six Bio-Rad CFX exports, one target each, whose Target column holds the samples and Sample column the well’s place in its group. One action '
         'swaps them; each plate’s target is typed once, guessed from the file’s name.'),
        ('plates-another', 'RT-qPCR phase 1 · Your plates: three wells of another target', plates_another(),
         'After the swap: three wells on plate 1 melt apart from the plate’s target, and the sample has three wells too many. They are selected, and '
         'the person says which target they hold.'),
        ('table-targets', 'RT-qPCR phase 1 · Your plates: a table with one Cq column for each target', table_columns('target'),
         'A plain table, not a machine’s export, with one row for each well and one Cq column for each gene. The layout and the columns are guessed '
         'from the headings and confirmed.'),
        ('table-replicates', 'RT-qPCR phase 1 · Your plates: a table with one Cq column for each replicate', table_columns('replicate'),
         'A plain table with one Cq column for each replicate. Only the person can say whether those columns are one sample’s wells or separate '
         'experiments, and the step waits for the answer.'),
        ('bands-whole-menu', 'Western blot · Bands: a band with two peaks, and the box’s choice (Q1141)', bands_whole(True),
         'AR as a doublet. Its box, from dip to dip, holds the upper peak only; the lower one sits just below it in every lane. Under the profile, '
         'AR’s box offers From dip to dip or The whole band.'),
        ('bands-whole', 'Western blot · Bands: The whole band chosen for AR (Q1141)', bands_whole(False),
         'The same blot after choosing The whole band: every lane’s AR box holds both peaks, its numbers grow, and the choice is listed as a fix by hand.'),
        ('replicates-far', 'RT-qPCR phase 1 · Replicates and blanks: a well far from both of its partners', replicates_far(),
         'C9 is more than 3 cycles from both of its partners, which themselves differ by 1.51: leaving it out is suggested, and the two left keep '
         'their warning. B5 and the blank are as before.'),
    ] + [(fid, title, make(), cap) for fid, title, make, cap in PHASE5]


def write_drawings():
    figs = ''.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in SYMS.items())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Western blot and RT-qPCR: drawings</title>
<style>{CSS}</style>
</head>
<body>
<!-- Drawings for docs/design/western-qpcr-plan.md. Not a Live page. Each mockup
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
