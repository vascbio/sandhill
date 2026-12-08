"""Drawings for docs/design/chip-cut-plan.md (ChIP-seq, CUT&RUN and CUT&Tag).

Writes, beside this file:

- drawings.html: every mockup at its real size, dark by default, light under
  [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see one
  drawing alone (how the PNGs are made);
- with --png, <id>-light.png and <id>-dark.png for each drawing (one and a
  half pixels to the point, so the page for Juanjose stays under Ghostex's
  size limit), made by a headless Chromium named in the CHROME environment
  variable (started with a fresh profile folder under PROFILES, a mock
  keychain and the basic password store).

Run it from anywhere with a plain interpreter: /usr/bin/python3 -I build.py

The window, the Guide and the Signal tab are drawn as the built ones are in
docs/design/ui/guide-side-columns/drawings.html and
docs/design/ui/genome-browser/build.py (app/src/look.rs at Interface size 14,
Glass off); Welcome as in docs/design/ui/atacseq/screens-page.html. Every
word inside a mockup is one Sandhill would show. The data is made up, on
human studies: LNCaP cells (Vehicle against R1881, an androgen) and K562
cells; the gene positions are GRCh38's to a few hundred bases.
"""

import math
import os
import random
import re
import subprocess
import sys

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


for n in ['close', 'more', 'arrow.up', 'arrow.down', 'check', 'device.linux', 'settings', 'agent', 'cpu', 'lock',
          'theme.light', 'theme.dark']:
    SYMS.setdefault(n, system_icon(n))
# The Signal tab's mark, as built: the wave of the catalog's file.signal icon, as a line.
SYMS['signal'] = (' viewBox="0 0 16 16"><g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" '
                  'stroke-linejoin="round" transform="matrix(0.666667 0 0 0.666667 0 0)">'
                  '<path d="M2 19c2.2 0 2.4-9 4.6-9s2.4 5 4.6 5 2.4-11 4.6-11 2.6 15 6.2 15" /></g></symbol>')


def ic(name, cls=''):
    return f'<svg class="ic {cls}" aria-hidden="true"><use href="#i-{name}"/></svg>'


CSS = BASE_CSS + r'''
  /* ---- Colours the drawings add: the Signal's (as built) and the control's grey ---- */
  .sh { --float: #1C1C1C; --fedge: rgba(255,255,255,.12); --g0: #59AAEB; --g1: #FE8321; --up: #FF6B62; --down: #59AAEB;
    --ctl: rgba(250,250,250,.42); --reg: rgba(250,250,250,.38); --gene: rgba(250,250,250,.86);
    --band: rgba(141,172,213,.16); --bandl: rgba(141,172,213,.55); --ink3: rgba(250,250,250,.03); --ink40: rgba(250,250,250,.4); }
  [data-gx-theme=light] .sh { --float: #FFFFFF; --fedge: rgba(0,0,0,.10); --g0: #1F77B4; --g1: #FF7F0E; --up: #E41A1C; --down: #1F78B4;
    --ctl: rgba(10,10,10,.38); --reg: rgba(10,10,10,.34); --gene: rgba(10,10,10,.82);
    --band: rgba(20,40,68,.10); --bandl: rgba(20,40,68,.45); --ink3: rgba(10,10,10,.03); --ink40: rgba(10,10,10,.4); }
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
  .nf { display: inline-block; vertical-align: middle; height: 19px; line-height: 17px; padding: 0 6px; border: 1px solid var(--line); border-radius: 6px; background: var(--mid);
    font-variant-numeric: tabular-nums; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .nf.n { width: 34px; text-align: center; }
  .nf.dd { padding-right: 4px; display: inline-flex; align-items: center; gap: 4px; }
  .nf.dd svg { color: var(--mu); }
  .tbl { border: 1px solid var(--line); border-radius: 6px; overflow: hidden; font-size: 12px; }
  .tbl table { border-collapse: collapse; width: 100%; table-layout: fixed; }
  .tbl th, .tbl td { padding: 0 8px; height: 27px; text-align: left; white-space: nowrap; border-top: 1px solid var(--line); font-size: 12px; font-weight: 400;
    vertical-align: middle; overflow: hidden; text-overflow: ellipsis; }
  .tbl thead th { border-top: 0; background: var(--ink6); font-weight: 600; }
  .tbl tbody tr:nth-child(even) td { background: var(--ink3); }
  .tbl td.r, .tbl th.r { text-align: right; font-variant-numeric: tabular-nums; }
  .tbl tr.subh td { background: var(--ink6) !important; font-weight: 600; }
  .tbl tr.subh td span { font-weight: 400; color: var(--mu); margin-left: 8px; }
  .tbl td.mu, .tbl td .mu { color: var(--mu); }
  .tbl td.w { color: var(--warn); }
  .tbl td .dot, .lg .dot { width: 8px; height: 8px; border-radius: 50%; display: inline-block; margin-right: 6px; }
  .scards { display: flex; flex-direction: column; gap: 6px; }
  .scard { display: flex; flex-direction: column; align-items: flex-start; gap: 4px; padding: 8px; border: 1px solid var(--line); border-radius: 12px; }
  .scard .h { font-weight: 600; }
  .scard span.mu { color: var(--gmu); }
  .brow { display: flex; gap: 8px; align-items: center; }
  .brow > span.mu { color: var(--gmu); }
  .mlist { display: flex; flex-direction: column; gap: 4px; max-width: 760px; }
  .mlist span { color: var(--gmu); }

  /* ---- The Signal tab, as built (docs/design/ui/genome-browser) ---- */
  .gb { flex: 1; min-height: 0; display: flex; flex-direction: column; font-size: 12px; line-height: 16px; }
  .gbbar { height: 34px; flex: none; display: flex; align-items: center; gap: 6px; padding: 0 8px 0 12px; border-bottom: 1px solid var(--line); white-space: nowrap; }
  .gbfield { width: 232px; height: 23px; border: 1px solid var(--line); border-radius: 6px; background: var(--panel); display: flex; align-items: center; gap: 6px; padding: 0 8px; font-size: 13px; flex: none; }
  .gbfield svg { color: var(--mu); }
  .gbpos { font-variant-numeric: tabular-nums; padding: 0 2px 0 6px; }
  .gbseg { display: inline-flex; height: 23px; padding: 2px; border-radius: 12px; background: var(--cap); flex: none; }
  .gbseg span { height: 19px; padding: 0 9px; border-radius: 10px; font-size: 13px; display: inline-flex; align-items: center; color: var(--mu); }
  .gbseg span.on { background: var(--capon); color: var(--text); box-shadow: var(--raise-sh); }
  .gbtracks { position: relative; flex: none; }
  .gbrow { display: flex; }
  .gbrow + .gbrow { border-top: 1px solid var(--ink6); }
  .gbgut { width: 150px; flex: none; position: relative; border-right: 1px solid var(--line); padding: 5px 30px 0 12px; overflow: hidden; }
  .gbgut .nm { display: flex; align-items: center; gap: 6px; font-weight: 600; white-space: nowrap; }
  .gbgut .nm.thin { font-weight: 400; }
  .gbgut .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; }
  .gbgut .su { color: var(--mu); white-space: nowrap; padding-left: 14px; display: block; }
  .gbgut .sc { position: absolute; right: 5px; font-size: 11px; line-height: 12px; color: var(--mu); font-variant-numeric: tabular-nums; }
  .gbgut .sc.t { top: 3px; } .gbgut .sc.b { bottom: 2px; }
  .gbplot { flex: 1; min-width: 0; position: relative; }
  .gbplot svg { display: block; }
  .gbplot text { font: 11px -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; fill: var(--mu); font-variant-numeric: tabular-nums; }
  .gbplot text.gn { fill: var(--text); font-size: 12px; font-style: italic; }
  .gbband { position: absolute; top: 0; bottom: 0; background: var(--band); box-shadow: inset 1px 0 0 var(--bandl), inset -1px 0 0 var(--bandl); pointer-events: none; }
  .gbcur { position: absolute; top: 0; bottom: 0; width: 1px; background: var(--fa); }
  .gbtip { position: absolute; height: 24px; display: flex; align-items: center; gap: 8px; padding: 0 8px; border-radius: 6px; white-space: nowrap; z-index: 3;
    background: var(--float); border: 1px solid var(--fedge); box-shadow: 0 4px 14px rgba(0,0,0,.16); font-size: 12px; font-variant-numeric: tabular-nums; }
  .gbtip i { width: 8px; height: 8px; border-radius: 50%; display: inline-block; margin-right: 4px; }
  .gbthead { height: 32px; flex: none; display: flex; align-items: center; gap: 8px; padding: 0 8px 0 12px; border-top: 1px solid var(--line); white-space: nowrap; }
  .gbthead b { font-size: 13px; }
  .gbtbl { flex: 1; min-height: 0; overflow: hidden; font-variant-numeric: tabular-nums; }
  .gbtr { height: 24px; display: flex; align-items: center; padding: 0 12px; white-space: nowrap; }
  .gbtr.h { height: 25px; color: var(--mu); border-top: 1px solid var(--line); border-bottom: 1px solid var(--line); }
  .gbtr.on { background: var(--acc16); }
  .gbtr > span { flex: none; overflow: hidden; text-overflow: ellipsis; padding-right: 12px; }
  .gbtr > span.r { text-align: right; }
  .gbtr .gn { font-style: italic; }
  .tri { display: inline-block; width: 0; height: 0; border-left: 4.5px solid transparent; border-right: 4.5px solid transparent; vertical-align: 1px; margin-right: 6px; }
  .tri.up { border-bottom: 7px solid var(--up); } .tri.down { border-top: 7px solid var(--down); }
  .gbfoot { height: 28px; flex: none; display: flex; align-items: center; gap: 8px; padding: 0 12px; border-top: 1px solid var(--line); color: var(--mu); white-space: nowrap; }
  .ib.sq { width: 23px; height: 23px; }
  .ib.txt { font-size: 15px; color: var(--text); }
  .btn.h23 { height: 23px; }

  /* ---- Welcome (welcome/mod.rs): 1036 wide, as in docs/design/ui/atacseq/screens-page.html ---- */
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
  .choice { display: flex; align-items: center; gap: 12px; padding: 8px 12px; border: 1px solid var(--line); border-radius: 12px; }
  .choice.hov { background: var(--ink6); }
  .choice .t { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .choice .t .d { font-size: 12px; line-height: 16px; color: var(--wmu); }
  .choice > svg { color: var(--wmu); }
  .h2b { font-weight: 600; }
  .wel .btn { height: 25px; padding: 0 12px; }
  .wel .pill { height: 23px; padding: 0 10px; }
  .wel .pillrow { display: inline-flex; gap: 2px; padding: 2px; border-radius: 99px; background: var(--cap); align-self: flex-start; }
'''

# ---------------------------------------------------------------- helpers


def fmt(n):
    return f'{n:,}'


def nice_max(v):
    for m in [1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25, 30, 40, 50]:
        if v <= m:
            return m
    return math.ceil(v / 10) * 10


def signal(n, start, end, peaks, idx, seed, scale=1.0, floor_h=1.0):
    """One value per screen column: hills at the peaks over a low, ragged floor."""
    rnd = random.Random(seed)
    span = end - start
    vals = []
    walk = 0.0
    for i in range(n):
        x = start + (i + .5) * span / n
        v = 0.0
        for p in peaks:
            c, sd, hs = p[0], p[1], p[2]
            h = hs[idx] * scale
            d = (x - c) / sd
            if abs(d) < 5:
                v += h * math.exp(-.5 * d * d) * (1 + .10 * math.sin(d * 3.1 + c % 7))
        walk = .82 * walk + .18 * rnd.random()
        floor = (.10 + .34 * walk + (.5 * rnd.random() if rnd.random() < .035 else 0)) * floor_h
        v = v * (1 + .16 * (rnd.random() - .5)) + floor * scale
        vals.append(max(0.0, v))
    return vals


def area(vals, w, h, ymax, colour, opacity=1.0):
    n = len(vals)
    step = w / n
    d = [f'M0,{h}']
    for i, v in enumerate(vals):
        y = h - min(v, ymax) / ymax * (h - 4)
        d.append(f'V{y:.1f}H{(i + 1) * step:.1f}')
    d.append(f'V{h}Z')
    return f'<path d="{"".join(d)}" fill="{colour}" fill-opacity="{opacity}"/>'


class View:
    def __init__(self, chrom, start, end, width):
        self.chrom, self.start, self.end, self.w = chrom, start, end, width

    def x(self, bp):
        return (bp - self.start) / (self.end - self.start) * self.w

    def label(self):
        span = self.end - self.start
        size = f'{span / 1000:.0f} kb' if span >= 10000 else f'{span:,} bp'
        return f'{self.chrom}:{fmt(self.start)}–{fmt(self.end)}', size


def ruler(v, tick):
    out = [f'<svg width="{v.w}" height="22">']
    b = math.ceil(v.start / tick) * tick
    while b < v.end:
        x = v.x(b)
        out.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="15" y2="22" stroke="var(--fa)"/>')
        if 40 < x < v.w - 40:
            out.append(f'<text x="{x:.1f}" y="11" text-anchor="middle">{fmt(b)}</text>')
        b += tick
    minor = tick // 5
    b = math.ceil(v.start / minor) * minor
    while b < v.end:
        if b % tick:
            x = v.x(b)
            out.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="19" y2="22" stroke="var(--fa)"/>')
        b += minor
    out.append('</svg>')
    return ''.join(out)


def bars(v, items, h, kind):
    """Regions as bars. items: (start, end[, 'up'|'down'])."""
    out = [f'<svg width="{v.w}" height="{h}">']
    for it in items:
        x0, x1 = v.x(it[0]), v.x(it[1])
        wd = max(3.0, x1 - x0)
        if kind == 'reg':
            out.append(f'<rect x="{x0:.1f}" y="{h / 2 - 3}" width="{wd:.1f}" height="6" rx="1.5" fill="var(--reg)"/>')
        else:
            col = 'var(--up)' if it[2] == 'up' else 'var(--down)'
            out.append(f'<rect x="{x0:.1f}" y="{h / 2 - 4}" width="{wd:.1f}" height="8" rx="1.5" fill="{col}"/>')
            cx = x0 + wd / 2
            if it[2] == 'up':
                out.append(f'<path d="M{cx - 4:.1f},{h / 2 - 6}h8l-4,-5z" fill="{col}"/>')
            else:
                out.append(f'<path d="M{cx - 4:.1f},{h / 2 + 6}h8l-4,5z" fill="{col}"/>')
    out.append('</svg>')
    return ''.join(out)


def genes(v, gl, h):
    out = [f'<svg width="{v.w}" height="{h}">']
    for g in gl:
        name, s, e, strand, exons, lane = g
        y = 14 + lane * 26
        x0, x1 = max(-2, v.x(s)), min(v.w + 2, v.x(e))
        out.append(f'<line x1="{x0:.1f}" x2="{x1:.1f}" y1="{y}" y2="{y}" stroke="var(--gene)" stroke-width="1"/>')
        xx = x0 + 18
        while xx < x1 - 10:
            dx = 3 if strand == '+' else -3
            out.append(f'<path d="M{xx - dx:.1f},{y - 3}l{dx},3l{-dx},3" fill="none" stroke="var(--gene)" stroke-width="1"/>')
            xx += 34
        for (a, b, thick) in exons:
            ax, bx = v.x(a), v.x(b)
            if bx < 0 or ax > v.w:
                continue
            hh = 10 if thick else 6
            out.append(f'<rect x="{ax:.1f}" y="{y - hh / 2}" width="{max(2.0, bx - ax):.1f}" height="{hh}" fill="var(--gene)"/>')
        lx = min(max(x0, 4), v.w - 60)
        arrow = '→' if strand == '+' else '←'
        out.append(f'<text class="gn" x="{lx + 2:.1f}" y="{y + 19}">{name} <tspan font-style="normal" fill="var(--mu)">{arrow}</tspan></text>')
    out.append('</svg>')
    return ''.join(out)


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
TABS_SIGNAL = [('skill', 'Guide', False, False), ('signal', 'Signal', True, True)]


def window(wid, project, body, tabs, h=H):
    return (f'<div class="sh win" id="{wid}-win" style="width:{W}px;height:{h}px">{titlebar(W, project, tabs)}'
            f'<div class="cols" style="height:{h - 39}px"><div class="mid" style="width:{W}px">{body}{CONSOLE}</div></div></div>')


def rail(rows):
    out = ''
    for st, nm, su in rows:
        if st == 'skip':
            mk = '<span class="mk"><i class="ring faint"></i></span>'
        elif st in ('ok', 'on'):
            mk = f'<span class="mk ok">{ic("step.done")}</span>'
        elif st in ('warn', 'onwarn'):
            mk = f'<span class="mk warn">{ic("warning")}</span>'
        elif st == 'now':
            mk = '<span class="mk"><i class="ring on"></i></span>'
        else:
            mk = '<span class="mk"><i class="ring"></i></span>'
        cls = ' on' if st in ('on', 'onwarn', 'now') else ' skip' if st == 'skip' else ''
        out += f'<div class="srow{cls}">{mk}<span class="tx"><span class="nm">{nm}</span><span class="su">{su}</span></span></div>'
    return out


def guide(wid, project, facts, chips, rail_rows, main, notes, foot, h=H):
    ch = ''.join(f'<span class="gchip">{ic("table", "s12 mu")}<span>{c}</span></span>' for c in chips)
    body = f'''<div class="guide">
  <div class="ghead"><span class="facts">{facts}</span><span class="grow"></span>{ch}</div>
  <div class="gbody"><div class="rail" style="width:232px">{rail(rail_rows)}</div><div class="gmain"><div class="gscroll"><div class="gin">
    <div class="step"><div class="main">{main}</div><div class="notes">{notes}</div></div></div></div>
    <div class="gfoot">{foot}</div></div></div>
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


def figure(fid, title, inner, caption):
    return f'<figure class="drawing" id="{fid}"><h2>{title}</h2>{inner}<figcaption>{caption}</figcaption></figure>'


# ---------------------------------------------------------------- figures (as R would draw them: white, black axes)


def fig_frame(inner):
    return f'<svg class="fig" viewBox="0 0 480 360" preserveAspectRatio="xMidYMid meet" role="img"><rect width="480" height="360" fill="#fff"/>{inner}</svg>'


def axes(x0, y0, x1, y1, xl, yl):
    return (f'<rect x="{x0}" y="{y0}" width="{x1 - x0}" height="{y1 - y0}" fill="none" stroke="#000" stroke-width=".8"/>'
            f'<text x="{(x0 + x1) / 2}" y="{y1 + 34}" font-size="12" fill="#333" text-anchor="middle">{xl}</text>'
            f'<text font-size="12" fill="#333" text-anchor="middle" transform="translate(16,{(y0 + y1) / 2}) rotate(-90)">{yl}</text>')


def xticks(x0, x1, y1, ticks):
    lo, hi = ticks[0][0], ticks[-1][0]
    out = ''
    for v, lab in ticks:
        x = x0 + (v - lo) / (hi - lo) * (x1 - x0)
        out += f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{y1}" y2="{y1 + 4}" stroke="#000" stroke-width=".8"/><text x="{x:.1f}" y="{y1 + 16}" font-size="11" fill="#333" text-anchor="middle">{lab}</text>'
    return out


def yticks(x0, y0, y1, ticks):
    lo, hi = ticks[0][0], ticks[-1][0]
    out = ''
    for v, lab in ticks:
        y = y1 - (v - lo) / (hi - lo) * (y1 - y0)
        out += f'<line x1="{x0 - 4}" x2="{x0}" y1="{y:.1f}" y2="{y:.1f}" stroke="#000" stroke-width=".8"/><text x="{x0 - 7}" y="{y + 4:.1f}" font-size="11" fill="#333" text-anchor="end">{lab}</text>'
    return out


def legend(items, y=350, x=None):
    width = sum(26 + 6.2 * len(n) for n, _ in items)
    x = x if x is not None else (480 - width) / 2
    out = ''
    for name, col in items:
        out += f'<circle cx="{x:.0f}" cy="{y - 4}" r="4" fill="{col}"/><text x="{x + 8:.0f}" y="{y}" font-size="11" fill="#333">{name}</text>'
        x += 26 + 6.2 * len(name)
    return out


def fig_bars(names, values, colours, ylab, ymax, ticks, line=None, legend_items=None, fmtv=None):
    x0, y0, x1, y1 = 60, 14, 466, 258
    out = [axes(x0, y0, x1, y1, '', ylab), yticks(x0, y0, y1, ticks)]
    n = len(names)
    bw = (x1 - x0 - 12) / n
    for i, (nm, v, c) in enumerate(zip(names, values, colours)):
        x = x0 + 8 + i * bw
        hh = min(v, ymax) / ymax * (y1 - y0)
        out.append(f'<rect x="{x:.1f}" y="{y1 - hh:.1f}" width="{bw - 8:.1f}" height="{hh:.1f}" fill="{c}" fill-opacity=".9"/>')
        out.append(f'<text font-size="10.5" fill="#333" text-anchor="end" transform="translate({x + bw / 2:.1f},{y1 + 10}) rotate(-38)">{nm}</text>')
    if line is not None:
        v, lab = line
        y = y1 - v / ymax * (y1 - y0)
        out.append(f'<line x1="{x0}" x2="{x1}" y1="{y:.1f}" y2="{y:.1f}" stroke="#444" stroke-width=".8" stroke-dasharray="4 3"/>'
                   f'<rect x="{x0 + 3}" y="{y - 15:.1f}" width="{7 * len(lab) + 6}" height="13" fill="#fff" fill-opacity=".85"/>'
                   f'<text x="{x0 + 6}" y="{y - 4:.1f}" font-size="10.5" fill="#444">{lab}</text>')
    if legend_items:
        out.append(legend(legend_items))
    return fig_frame(''.join(out))


def polyline(pts, col, width=1.6, dash=None):
    d = ' '.join(f'{x:.1f},{y:.1f}' for x, y in pts)
    da = f' stroke-dasharray="{dash}"' if dash else ''
    return f'<polyline points="{d}" fill="none" stroke="{col}" stroke-width="{width}"{da} stroke-linejoin="round"/>'


# ---------------------------------------------------------------- the Signal tab with a control track

# chr19, the kallikrein genes around KLK3 (GRCh38). Heights: (Vehicle, R1881, input DNA).
AR_PEAKS = [
    (50850700, 210, (0.5, 9.6, 0.0)), (50854700, 200, (0.4, 4.1, 0.0)), (50866500, 190, (0.3, 1.6, 0.0)),
    (50870100, 220, (0.5, 6.3, 0.0)), (50873350, 200, (0.6, 3.4, 0.0)), (50842500, 200, (2.2, 2.3, 0.0)),
    (50881900, 210, (1.9, 0.4, 0.0)),
]
AR_REGIONS = [(50842150, 50842860), (50850350, 50851060), (50854380, 50855040), (50866190, 50866800),
              (50869740, 50870470), (50873020, 50873690), (50881560, 50882250)]
AR_CHANGED = [(50850350, 50851060, 'up'), (50854380, 50855040, 'up'), (50869740, 50870470, 'up'),
              (50873020, 50873690, 'up'), (50881560, 50882250, 'down')]
KLK_GENES = [
    ('KLK3', 50854915, 50860764, '+', [(50854915, 50855020, 0), (50856250, 50856410, 1), (50858070, 50858360, 1),
                                         (50858510, 50858650, 1), (50860010, 50860230, 1), (50860230, 50860764, 0)], 0),
    ('KLKP1', 50862900, 50866700, '+', [(50862900, 50863150, 0), (50864600, 50864760, 0), (50866300, 50866700, 0)], 0),
    ('KLK2', 50873433, 50880567, '+', [(50873433, 50873560, 0), (50875260, 50875420, 1), (50877080, 50877370, 1),
                                         (50877490, 50877630, 1), (50879760, 50879930, 1), (50879930, 50880567, 0)], 0),
]
AR_ROWS = [  # change, fold, adjusted p, place, width, nearest gene, where
    ('up', '31.4', '2 × 10⁻¹⁴⁸', 'chr6:35,601,290–35,601,902', '613', 'FKBP5', 'Other intron'),
    ('up', '24.9', '5 × 10⁻¹³¹', 'chr19:50,850,350–50,851,060', '711', 'KLK3', 'Between genes'),
    ('up', '19.2', '8 × 10⁻¹¹⁷', 'chr21:41,544,340–41,544,990', '651', 'TMPRSS2', 'Between genes'),
    ('up', '16.8', '3 × 10⁻¹⁰²', 'chr8:23,675,470–23,676,120', '651', 'NKX3-1', 'Downstream'),
    ('up', '14.1', '6 × 10⁻⁹⁴', 'chr19:50,869,740–50,870,470', '731', 'KLK2', 'Between genes'),
    ('up', '12.7', '1 × 10⁻⁸⁸', 'chr6:134,318,260–134,318,900', '641', 'SGK1', 'Between genes'),
    ('up', '11.9', '4 × 10⁻⁸¹', 'chr20:57,668,150–57,668,820', '671', 'PMEPA1', 'First intron'),
    ('down', '10.3', '9 × 10⁻⁷⁴', 'chr19:50,881,560–50,882,250', '691', 'KLK4', 'Promoter'),
    ('up', '9.8', '2 × 10⁻⁷⁰', 'chr11:114,121,700–114,122,400', '701', 'ZBTB16', 'Other intron'),
    ('up', '9.1', '7 × 10⁻⁶⁶', 'chr7:88,307,060–88,307,690', '631', 'STEAP4', 'Promoter'),
    ('up', '8.6', '3 × 10⁻⁶¹', 'chr5:95,941,420–95,942,050', '631', 'ELL2', 'First intron'),
    ('up', '8.2', '5 × 10⁻⁵⁸', 'chr8:133,270,950–133,271,640', '691', 'NDRG1', 'Between genes'),
    ('up', '7.7', '1 × 10⁻⁵³', 'chr19:50,873,020–50,873,690', '671', 'KLK2', 'Promoter'),
    ('up', '7.4', '6 × 10⁻⁵¹', 'chr15:82,731,130–82,731,780', '651', 'HOMER2', 'First intron'),
    ('down', '7.0', '2 × 10⁻⁴⁷', 'chr4:68,566,340–68,566,880', '541', 'UGT2B17', 'Promoter'),
    ('up', '6.8', '8 × 10⁻⁴⁵', 'chr1:9,651,160–9,651,800', '641', 'TMEM201', 'Between genes'),
]
COLS = [('Change', 92, ''), ('Fold change', 96, 'r'), ('Adjusted p', 112, 'r'), ('Region', 232, ''), ('Width (bases)', 104, 'r'),
        ('Nearest gene', 118, ''), ('Where', 240, '')]


def track_row(name, colour, vals, w, h, ymax, sub=None, thin=False, opacity=1.0):
    nm = f'<span class="nm{" thin" if thin else ""}"><i class="dot" style="background:{colour}"></i>{name}</span>'
    su = f'<span class="su">{sub}</span>' if sub else ''
    return (f'<div class="gbrow"><div class="gbgut">{nm}{su}<span class="sc t">{ymax}</span><span class="sc b">0</span></div>'
            f'<div class="gbplot"><svg width="{w}" height="{h}">{area(vals, w, h, ymax, colour, opacity)}</svg></div></div>')


def plain_row(name, inner, sub=None):
    su = f'<span class="su" style="padding-left:0">{sub}</span>' if sub else ''
    return f'<div class="gbrow"><div class="gbgut" style="padding-right:8px"><span class="nm thin">{name}</span>{su}</div><div class="gbplot">{inner}</div></div>'


def changed_table(picked, count):
    head = '<div class="gbtr h">' + ''.join(f'<span class="{c}" style="width:{w}px">{n}</span>' for n, w, c in COLS) + '</div>'
    rows = []
    for i, r in enumerate(AR_ROWS[:count]):
        ch, fold, p, place, width, gene, where = r
        cells = [f'<i class="tri {ch}"></i>{"Gained" if ch == "up" else "Lost"}', f'{fold}-fold', p, place, width, f'<span class="gn">{gene}</span>', where]
        rows.append(f'<div class="gbtr{" on" if picked == i else ""}">' +
                    ''.join(f'<span class="{c}" style="width:{w}px">{cell}</span>' for cell, (n, w, c) in zip(cells, COLS)) + '</div>')
    return head + ''.join(rows)


def signal_tab(wid, every_sample):
    tw = W - 151
    v = View('chr19', 50840000, 50884000, tw)
    place, size = v.label()
    n = int(v.w // 2)
    groups = [('Vehicle', 'var(--g0)', 0), ('R1881', 'var(--g1)', 1)]
    vals = {}
    for g, col, gi in groups:
        vals[g] = signal(n, v.start, v.end, AR_PEAKS, gi, 21 + gi, floor_h=.55)
        for r in range(2):
            vals[f'{g}_AR_{r + 1}'] = signal(n, v.start, v.end, AR_PEAKS, gi, 200 + 10 * gi + r, [1.1, .9][r], floor_h=.6)
        vals[f'{g}_input'] = signal(n, v.start, v.end, AR_PEAKS, 2, 300 + gi, floor_h=1.5)
    ymax = nice_max(max(max(x) for x in vals.values()) * 1.04)
    rows = [plain_row(v.chrom, ruler(v, 5000))]
    th, rh = (64, 34) if every_sample else (112, 46)
    for g, col, gi in groups:
        rows.append(track_row(g, col, vals[g], v.w, th, ymax, sub='2 samples together'))
        if every_sample:
            for r in range(2):
                rows.append(track_row(f'{g}_AR_{r + 1}', col, vals[f'{g}_AR_{r + 1}'], v.w, rh, ymax, thin=True, opacity=.72))
        rows.append(track_row(f'{g}_input', 'var(--ctl)', vals[f'{g}_input'], v.w, rh, ymax, sub='Control: input DNA', thin=True))
    rows += [plain_row('Peaks', bars(v, AR_REGIONS, 22, 'reg')),
             plain_row('Changed regions', bars(v, AR_CHANGED, 30, 'chg')),
             plain_row('Genes', genes(v, KLK_GENES, 46), sub='GENCODE 50')]
    bp = 50850700
    x = 151 + v.x(bp)
    over = f'<div class="gbcur" style="left:{x:.1f}px"></div>'
    over += (f'<div class="gbtip" style="left:{x + 10:.1f}px;top:{150 if not every_sample else 92}px"><span>{v.chrom}:{fmt(bp)}</span>'
             f'<span><i style="background:var(--g0)"></i>Vehicle 0.6</span><span><i style="background:var(--g1)"></i>R1881 9.4</span>'
             f'<span><i style="background:var(--ctl)"></i>Input DNA 0.3</span></div>')
    bar = f'''<div class="gbbar"><span class="gbfield">{ic("search")}<span>KLK3</span></span><span class="gbpos">{place}</span><span class="mu">{size}</span>
      <span class="ib sq txt">−</span><span class="ib sq txt">+</span><span class="grow"></span>
      <span class="gbseg"><span class="{'' if every_sample else 'on'}">Groups</span><span class="{'on' if every_sample else ''}">Every sample</span></span>
      <span class="btn h23">Save as Figure…</span><span class="ib sq">{ic('more')}</span></div>'''
    thead = f'''<div class="gbthead"><b>Changed regions</b><span class="gbseg"><span class="on">All</span><span>Gained</span><span>Lost</span></span>
      <span class="mu">Biggest change first</span><span class="grow"></span><span class="mu">2 of 9,800</span><span class="ib sq">{ic('arrow.up')}</span><span class="ib sq">{ic('arrow.down')}</span></div>'''
    footer = '''<div class="gbfoot"><span>R1881 against Vehicle · 9,412 gained · 388 lost</span><span class="grow"></span><span>Signal per million reads · GRCh38 · on lab-server</span></div>'''
    band = f'<div class="gbband" style="left:{151 + v.x(50850350):.1f}px;width:{v.x(50851060) - v.x(50850350):.1f}px"></div>'
    body = (f'<div class="gb">{bar}<div class="gbtracks">{"".join(rows)}{band}{over}</div>{thead}'
            f'<div class="gbtbl">{changed_table(1, 16)}</div>{footer}</div>')
    return window(wid, 'LNCaP AR ChIP-seq', body, TABS_SIGNAL)


# ---------------------------------------------------------------- Start an Analysis: one row or three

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


OLD_KINDS = (choice('Bulk RNA-seq', 'Gene expression across samples, from a count table or from the sequencer’s FASTQ files.') +
             choice('Single-cell RNA-seq', 'Cells and their genes, starting from Cell Ranger output or FASTQ files.') +
             choice('Bulk ATAC-seq', 'Open chromatin across samples, from the sequencer’s FASTQ files: nf-core/atacseq finds the peaks on a server, and the steps after it are in R.'))
IMAGES_KIND = choice('Immunofluorescence images', 'Stained cells or tissue from a confocal or widefield microscope: Sandhill reads the microscope’s own files and checks every picture before anything is measured.')


def start_three():
    body = ('<div class="h2b">What kind of data?</div>' + OLD_KINDS +
            choice('ChIP-seq', 'Where a protein or a histone mark sits on the DNA, with input DNA as the control: nf-core/chipseq finds the peaks on a server.', True) +
            choice('CUT&amp;RUN', 'The same question from fewer cells, cut out by an enzyme tied to the antibody: nf-core/cutandrun finds the peaks on a server.') +
            choice('CUT&amp;Tag', 'The same question with adapters pasted in beside the antibody: nf-core/cutandrun finds the peaks on a server.') +
            IMAGES_KIND + f'<div class="brow">{btn("Back")}</div>')
    return wel_window('start-three', body, 760)


def start_one():
    body = ('<div class="h2b">What kind of data?</div>' + OLD_KINDS +
            choice('ChIP-seq, CUT&amp;RUN or CUT&amp;Tag', 'Where a protein or a histone mark sits on the DNA, from the sequencer’s FASTQ files: nf-core finds the peaks on a server, and the steps after it are in R.', True) +
            IMAGES_KIND + f'<div class="brow">{btn("Back")}</div>')
    first = wel_window('start-one', body, 600)
    body2 = ('<div class="h2b">Which method made the libraries?</div>'
             '<span style="color:var(--wmu)">It decides which nf-core pipeline finds the peaks, what the control is, and what Read quality checks.</span>'
             '<span class="pillrow"><span class="pill on">ChIP-seq</span><span class="pill">CUT&amp;RUN</span><span class="pill">CUT&amp;Tag</span></span>'
             '<span style="color:var(--wmu)">ChIP-seq: the DNA is fixed, broken up and pulled down with the antibody. Its control is input DNA, and every sample needs one. nf-core/chipseq finds the peaks.</span>'
             f'<div class="brow">{btn("Back")}{btn("Continue", "pri")}</div>')
    second = wel_window('start-one-b', body2, 600)
    return first, second


# ---------------------------------------------------------------- Your reads: antibody and control columns

RAIL_NAMES = ['Experiment design', 'Your reads', 'Find the peaks', 'Read quality', 'Your samples', 'Quality check', 'Nearby genes',
              'Find changed regions', 'Motifs', 'Pathways', 'Report']
RAIL_LATER = ['', '', '', '', 'the groups and anything else that differs', 'do the samples look as expected',
              'which gene each peak is near', 'the peaks that differ between groups', 'which proteins’ DNA words mark the peaks',
              'what the genes near changed peaks do', 'figures, tables and methods in one document']


def rail_rows(states, sums):
    rows = []
    for i, nm in enumerate(RAIL_NAMES):
        st = states[i] if i < len(states) else ''
        su = sums[i] if i < len(sums) and sums[i] else RAIL_LATER[i]
        rows.append((st, f'{i + 1} {nm}', su))
    return rows


def reads_table(samples, controls, control_word, guess, layout_col):
    def field(v, cls='', dd=False):
        return f'<span class="nf {cls}{" dd" if dd else ""}">{v}{ic("chevron.down", "s12") if dd else ""}</span>'
    tag = '<span class="tagg">Guess</span>' if guess else ''
    body = ''
    for (name, group, rep, ab, ctl, files, size) in samples:
        body += (f'<tr><td>{cbx()}</td><td>{name}{tag}</td><td>{field(group)}</td><td>{field(rep, "n")}</td><td>{field(ab)}</td>'
                 f'<td>{field(ctl, dd=True)}</td><td>{layout_col}</td><td class="mu">{files}</td><td class="r">{size}</td><td>{ic("more")}</td></tr>')
    body += f'<tr class="subh"><td colspan="10">Controls<span>{control_word}</span></td></tr>'
    for (name, kind, files, size) in controls:
        body += (f'<tr><td>{cbx()}</td><td>{name}{tag}</td><td class="mu">–</td><td class="mu">–</td><td>{field(kind, dd=True)}</td>'
                 f'<td class="mu">–</td><td>{layout_col}</td><td class="mu">{files}</td><td class="r">{size}</td><td>{ic("more")}</td></tr>')
    cols = [58, 172, 84, 78, 100, 118, 98, None, 58, 26]
    cg = ''.join(f'<col style="width:{c}px">' if c else '<col>' for c in cols)
    head = (f'<th><span class="stt">{cbx()}Use</span></th><th>Sample</th><th>Group</th><th>Replicate</th><th>Antibody</th><th>Control</th>'
            '<th>Reads</th><th>Files</th><th class="r">Size</th><th></th>')
    return f'<div class="tbl"><table><colgroup>{cg}</colgroup><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table></div>'


def scard(h, body):
    return f'<div class="scard"><span class="h">{h}</span>{body}</div>'


def target_row(on, guess_line):
    kinds = ['Transcription factor', 'Histone mark, sharp', 'Histone mark, broad']
    pills = ''.join(f'<span class="pill{" on" if k == on else ""}">{k}</span>' for k in kinds)
    return f'<div class="frow"><span>The antibody is against a</span><span class="pills">{pills}</span><span class="mu">{guess_line}</span></div>'


ORGANISM = ('<div class="frow"><span>Organism</span><span class="pills"><span class="pill on">Human</span><span class="pill">Mouse</span><span class="pill">Other…</span></span>'
            '<span class="mu">It picks the reference: GENCODE 50 for human, M39 for mouse.</span></div>')
LINKED = 'Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.'


def reads_chip():
    samples = [('Veh_AR_1', 'Vehicle', 1, 'AR', 'Veh_input', 'Veh_AR_1_S1_R1_001.fastq.gz', '1.9 GB'),
               ('Veh_AR_2', 'Vehicle', 2, 'AR', 'Veh_input', 'Veh_AR_2_S2_R1_001.fastq.gz', '2.1 GB'),
               ('R1881_AR_1', 'R1881', 1, 'AR', 'R1881_input', 'R1881_AR_1_S3_R1_001.fastq.gz', '2.0 GB'),
               ('R1881_AR_2', 'R1881', 2, 'AR', 'R1881_input', 'R1881_AR_2_S4_R1_001.fastq.gz', '2.2 GB')]
    controls = [('Veh_input', 'Input DNA', 'Veh_input_S5_R1_001.fastq.gz', '2.4 GB'),
                ('R1881_input', 'Input DNA', 'R1881_input_S6_R1_001.fastq.gz', '2.3 GB')]
    main = ('<div class="gtitle">Your reads</div>'
            '<div class="prose line1">Check that Sandhill found each sample’s files, its group, its antibody and its control. They are set here, before the peaks are found: '
            'nf-core/chipseq finds each sample’s peaks against its control, and merges the peaks of one antibody.</div>'
            f'<span class="mu line1">{LINKED}</span>'
            '<div style="font-weight:600">4 samples and 2 controls, single-end, 12.9 GB, in /data/lncap-ar-chip</div>'
            + ORGANISM + target_row('Transcription factor', 'Guessed from “AR”: sharp peaks, and the Motifs step applies.')
            + reads_table(samples, controls, 'Input DNA: what the antibody’s signal is measured against. Not compared between groups.', True, 'Single · 1 lane'))
    notes = ('<div class="checks">' + chk('ok', 'Every sample and control has its reads, 76 bases long.')
             + chk('warn', 'The groups, the antibody and each sample’s control are guesses from the names. Check them, then Confirm.') + '</div>'
             '<div class="scards" style="margin-top:8px">'
             + scard('Groups', '<span class="mu">Vehicle: replicates 1 and 2.<br>R1881: replicates 1 and 2.</span><span class="mu">Guessed from the names. Type in a row to change it.</span>')
             + scard('Controls', '<span class="mu">Veh_input is the control of the 2 Vehicle samples.<br>R1881_input is the control of the 2 R1881 samples.</span>'
                     '<span class="mu">Every sample needs a control: nf-core/chipseq finds no peaks without one.</span>' + btn('Confirm the Groups and Controls', 'pri'))
             + scard('Checksums', '<span class="mu">MD5.txt is beside the reads: Sandhill compares all 6 files with it before the pipeline starts.</span>')
             + '</div>')
    ft = foot('warn', 'Confirm the groups and controls to continue.', [btn('Continue', 'pri')])
    rows = rail_rows(['skip', 'now'], ['Skipped: started from the reads', '4 samples and 2 controls, single-end, 12.9 GB'])
    return guide('reads-chip', 'LNCaP AR ChIP-seq', 'ChIP-seq · human · 4 samples and 2 controls · on lab-server', [], rows, main, notes, ft, h=760)


def reads_cut():
    samples = [('DMSO_K27me3_1', 'DMSO', 1, 'H3K27me3', 'IgG_1', 'DMSO_K27me3_1_S1_R1_001.fastq.gz, …R2…', '0.6 GB'),
               ('DMSO_K27me3_2', 'DMSO', 2, 'H3K27me3', 'IgG_1', 'DMSO_K27me3_2_S2_R1_001.fastq.gz, …R2…', '0.7 GB'),
               ('EZH2i_K27me3_1', 'EZH2i', 1, 'H3K27me3', 'IgG_1', 'EZH2i_K27me3_1_S3_R1_001.fastq.gz, …R2…', '0.6 GB'),
               ('EZH2i_K27me3_2', 'EZH2i', 2, 'H3K27me3', 'IgG_1', 'EZH2i_K27me3_2_S4_R1_001.fastq.gz, …R2…', '0.5 GB')]
    controls = [('IgG_1', 'IgG', 'IgG_1_S5_R1_001.fastq.gz, …R2…', '0.3 GB')]
    main = ('<div class="gtitle">Your reads</div>'
            '<div class="prose line1">Check that Sandhill found each sample’s files, its group, its antibody and its control. They are set here, before the peaks are found: '
            'nf-core/cutandrun finds each sample’s peaks against its control, and merges the peaks of one antibody.</div>'
            f'<span class="mu line1">{LINKED}</span>'
            '<div style="font-weight:600">4 samples and 1 control, paired-end, 2.7 GB, in /data/k562-ezh2i-cuttag</div>'
            + ORGANISM + target_row('Histone mark, broad', 'Guessed from “K27me3”: wide peaks, and no Motifs step.')
            + '<div class="frow"><span>Spike-in</span><span class="pills"><span class="pill">None</span><span class="pill on"><i>E. coli</i>&nbsp;DNA</span></span>'
              '<span class="mu">Pick it if you added it to every tube, or if your own enzyme carries enough of it. It lets a change across the whole genome show.</span></div>'
            + reads_table(samples, controls, 'IgG: an antibody that binds nothing in particular. Not compared between groups.', True, 'Paired · 1 lane'))
    notes = ('<div class="checks">' + chk('ok', 'Every sample and control has a read 1 and a read 2, 2×50 bases.')
             + chk('warn', 'The groups, the antibody and each sample’s control are guesses from the names. Check them, then Confirm.') + '</div>'
             '<div class="scards" style="margin-top:8px">'
             + scard('Groups', '<span class="mu">DMSO: replicates 1 and 2.<br>EZH2i: replicates 1 and 2.</span><span class="mu">Guessed from the names. Type in a row to change it.</span>')
             + scard('Controls', '<span class="mu">IgG_1 is the control of all 4 samples.</span>' + btn('Confirm the Groups and Controls', 'pri'))
             + scard('Spike-in', '<span class="mu">Each sample’s reads from <i>E. coli</i> DNA are counted, and the tracks and comparisons are scaled by them. '
                     'Read quality warns if any sample has fewer than 1,000.</span>')
             + '</div>')
    ft = foot('warn', 'Confirm the groups and controls to continue.', [btn('Continue', 'pri')])
    rows = rail_rows(['skip', 'now'], ['Skipped: started from the reads', '4 samples and 1 control, paired-end, 2.7 GB'])
    return guide('reads-cut', 'K562 EZH2i CUT&amp;Tag', 'CUT&amp;Tag · human · 4 samples and 1 control · on lab-server', [], rows, main, notes, ft, h=760)


# ---------------------------------------------------------------- Read quality, one page for each kind

C0, C1, CG = '#1F77B4', '#FF7F0E', '#9A9A9A'


def fig_fingerprint(samples):
    """deepTools' fingerprint: the share of reads against the share of the genome, ranked. samples: (name, colour, bend, dash)."""
    x0, y0, x1, y1 = 60, 14, 466, 268
    out = [axes(x0, y0, x1, y1, 'Genome, from the emptiest places to the fullest', 'Share of the sample’s reads'),
           xticks(x0, x1, y1, [(0, '0'), (.25, '25%'), (.5, '50%'), (.75, '75%'), (1, '100%')]),
           yticks(x0, y0, y1, [(0, '0'), (.5, '50%'), (1, '100%')]),
           f'<line x1="{x0}" y1="{y1}" x2="{x1}" y2="{y0}" stroke="#bbb" stroke-width=".8" stroke-dasharray="3 3"/>']
    for name, col, bend, dash in samples:
        pts = []
        for i in range(0, 101):
            t = i / 100
            y = t ** bend
            pts.append((x0 + t * (x1 - x0), y1 - y * (y1 - y0)))
        out.append(polyline(pts, col, 1.6, dash))
    out.append(legend([('Vehicle', C0), ('R1881', C1), ('Input DNA', CG)]))
    return fig_frame(''.join(out))


def fig_crosscor(samples, read_len, frag):
    """Strand cross-correlation: a hill at the fragment length, a smaller one at the read length."""
    x0, y0, x1, y1 = 60, 14, 466, 268
    out = [axes(x0, y0, x1, y1, 'Shift between the two strands (bases)', 'Cross-correlation'),
           xticks(x0, x1, y1, [(0, '0'), (100, '100'), (200, '200'), (300, '300'), (400, '400')])]
    for name, col, height, phantom, dash in samples:
        pts = []
        for sft in range(0, 401, 4):
            v = .30 + height * math.exp(-.5 * ((sft - frag) / 46) ** 2) + phantom * math.exp(-.5 * ((sft - read_len) / 7) ** 2) - .00018 * sft
            pts.append((x0 + sft / 400 * (x1 - x0), y1 - v * (y1 - y0)))
        out.append(polyline(pts, col, 1.6, dash))
    fx = x0 + frag / 400 * (x1 - x0)
    rx = x0 + read_len / 400 * (x1 - x0)
    out.append(f'<line x1="{fx:.0f}" x2="{fx:.0f}" y1="{y0}" y2="{y1}" stroke="#999" stroke-width=".7" stroke-dasharray="2 3"/><text x="{fx + 4:.0f}" y="{y0 + 13}" font-size="10.5" fill="#444">fragment length</text>')
    out.append(f'<line x1="{rx:.0f}" x2="{rx:.0f}" y1="{y0}" y2="{y1}" stroke="#999" stroke-width=".7" stroke-dasharray="2 3"/><text x="{rx - 4:.0f}" y="{y0 + 13}" font-size="10.5" fill="#444" text-anchor="end">read length</text>')
    out.append(legend([('Vehicle', C0), ('R1881', C1), ('Input DNA', CG)]))
    return fig_frame(''.join(out))


def fig_fragments(samples, sawtooth, legend_items):
    """Fragment sizes. samples: (colour, short, mono, di, dash)."""
    x0, y0, x1, y1 = 60, 14, 466, 268
    out = [axes(x0, y0, x1, y1, 'Fragment length (bases)', 'Share of fragments'),
           xticks(x0, x1, y1, [(0, '0'), (100, '100'), (200, '200'), (300, '300'), (400, '400'), (500, '500'), (600, '600')])]
    for col, short, mono, di, dash in samples:
        pts = []
        for L in range(20, 601, 3):
            v = (short * math.exp(-.5 * ((L - 70) / 24) ** 2) + mono * math.exp(-.5 * ((L - 172) / 30) ** 2)
                 + di * math.exp(-.5 * ((L - 345) / 42) ** 2) + .25 * di * math.exp(-.5 * ((L - 520) / 50) ** 2))
            if sawtooth and L < 330:
                v *= 1 + .13 * math.sin(2 * math.pi * L / 10.4)
            pts.append((x0 + L / 600 * (x1 - x0), y1 - min(v, 1.02) * (y1 - y0) * .92))
        out.append(polyline(pts, col, 1.5, dash))
    out.append(f'<line x1="{x0 + 120 / 600 * (x1 - x0):.0f}" x2="{x0 + 120 / 600 * (x1 - x0):.0f}" y1="{y0}" y2="{y1}" stroke="#999" stroke-width=".7" stroke-dasharray="2 3"/>'
               f'<text x="{x0 + 120 / 600 * (x1 - x0) + 4:.0f}" y="{y0 + 13}" font-size="10.5" fill="#444">120</text>')
    out.append(legend(legend_items))
    return fig_frame(''.join(out))


def cell(svg, name, width):
    return f'<div class="cell" style="width:{width}px"><div class="fr">{svg}</div><div class="cname"><span>{name}</span></div></div>'


def qtable(head, rows, widths, sub=None, control_rows=()):
    cg = ''.join(f'<col style="width:{c}px">' if c else '<col>' for c in widths)
    th = ''.join(f'<th class="{"r" if i else ""}">{h}</th>' for i, h in enumerate(head))

    def tr(r):
        tds = ''
        for i, c in enumerate(r):
            cls = 'r' if i else ''
            if isinstance(c, tuple):
                c, extra = c
                cls += ' ' + extra
            tds += f'<td class="{cls}">{c}</td>'
        return f'<tr>{tds}</tr>'
    body = ''.join(tr(r) for r in rows)
    if control_rows:
        body += f'<tr class="subh"><td colspan="{len(head)}">Controls<span>{sub}</span></td></tr>' + ''.join(tr(r) for r in control_rows)
    return f'<div class="tbl"><table><colgroup>{cg}</colgroup><thead><tr>{th}</tr></thead><tbody>{body}</tbody></table></div>'


def dot(col):
    return f'<i class="dot" style="background:{col}"></i>'


def quality_page(wid, project, facts, prose, sentence, tiles, figs, table, reports, notes_list, checks, look, rail_sums, warn=True, h=1372):
    tl = ''.join('<div class="tile"><b' + (' class="warn"' if w else '') + f'>{v}</b><span>{lab}</span></div>' for v, lab, w in tiles)
    grid = ''.join(cell(svg, name, 418) for svg, name in figs)
    rep = ''.join(f'<div class="brow">{btn(b)}<span class="mu">{line}</span></div>' for b, line in reports)
    nl = '<div class="mlist">' + ''.join(f'<span>{n}</span>' for n in notes_list) + '</div>'
    main = (f'<div class="gtitle">Read quality</div><div class="prose line1">{prose}</div><span class="line1">{sentence}</span>'
            f'<div class="tiles">{tl}</div><div class="grid" style="max-width:860px">{grid}</div>{table}{rep}{nl}')
    notes = (f'<div class="checks"><b>{"1 warning" if warn else "No warnings"}</b>{checks}</div>'
             f'<div class="look" style="margin-top:8px"><b>What to look at</b><span>{look}</span></div>')
    ft = foot('warn' if warn else 'ok', 'Ready to continue' if not warn else '1 warning. You can leave a sample out, or continue.',
              [btn('Leave Out a Sample…'), btn('Continue', 'pri')])
    rows = rail_rows(['skip', 'ok', 'ok', 'onwarn' if warn else 'on'], ['Skipped: started from the reads'] + rail_sums)
    return guide(wid, project, facts, [], rows, main, notes, ft, h)


def quality_chip():
    names = ['Veh_AR_1', 'Veh_AR_2', 'R1881_AR_1', 'R1881_AR_2', 'Veh_input', 'R1881_input']
    cols = [C0, C0, C1, C1, CG, CG]
    figs = [
        (fig_fingerprint([('Veh_input', CG, 1.35, None), ('R1881_input', CG, 1.4, '5 3'), ('Veh_AR_1', C0, 1.9, None), ('Veh_AR_2', C0, 1.55, '5 3'),
                          ('R1881_AR_1', C1, 3.3, None), ('R1881_AR_2', C1, 3.0, '5 3')]), 'Fingerprint'),
        (fig_crosscor([('Veh_input', CG, .03, .10, None), ('Veh_AR_1', C0, .16, .09, None), ('Veh_AR_2', C0, .07, .10, '5 3'),
                       ('R1881_AR_1', C1, .42, .08, None), ('R1881_AR_2', C1, .38, .08, '5 3')], 76, 190), 'Strand cross-correlation'),
        (fig_bars(names[:4], [1.8, 0.9, 7.4, 6.6], cols[:4], 'Reads in peaks (%)', 10, [(0, '0'), (5, '5'), (10, '10')], line=(1, '1%'),
                  legend_items=[('Vehicle', C0), ('R1881', C1)]), 'Reads in peaks'),
        (fig_bars(names, [22.4, 14.2, 24.6, 23.1, 26.8, 25.9], cols, 'Usable reads (millions)', 30, [(0, '0'), (10, '10'), (20, '20'), (30, '30')],
                  line=(20, '20 million'), legend_items=[('Vehicle', C0), ('R1881', C1), ('Input DNA', CG)]), 'Usable reads'),
    ]
    head = ['Sample', 'Reads', 'Aligned', 'Usable reads', 'Not duplicates', 'Reads in peaks', 'NSC', 'RSC', 'Peaks']
    rows = [[dot(C0) + 'Veh_AR_1', '31.2 M', '98.1%', '22.4 M', '0.91', '1.8%', '1.06', '0.92', '6,214'],
            [dot(C0) + 'Veh_AR_2', '28.0 M', '97.8%', ('14.2 M', 'w'), '0.74', ('0.9%', 'w'), ('1.03', 'w'), '0.81', '2,870'],
            [dot(C1) + 'R1881_AR_1', '33.9 M', '98.3%', '24.6 M', '0.92', '7.4%', '1.31', '1.42', '41,906'],
            [dot(C1) + 'R1881_AR_2', '32.5 M', '98.0%', '23.1 M', '0.90', '6.6%', '1.27', '1.35', '38,115']]
    crow = [[dot(CG) + 'Veh_input', '34.1 M', '98.4%', '26.8 M', '0.95', ('–', 'mu'), '1.01', '0.31', ('–', 'mu')],
            [dot(CG) + 'R1881_input', '33.0 M', '98.2%', '25.9 M', '0.95', ('–', 'mu'), '1.01', '0.28', ('–', 'mu')]]
    table = qtable(head, rows, [None, 76, 76, 96, 104, 104, 64, 64, 76], 'Input DNA has no peaks of its own; its numbers show the background.', crow)
    checks = (chk('warn', 'Veh_AR_2: 14.2 million usable reads, 0.9% of them in peaks, and NSC 1.03. Its antibody pulled down little.')
              + chk('ok', 'The other three samples have 20 million usable reads or more, as ENCODE asks for a transcription factor.')
              + chk('ok', 'Reads in peaks are above 1% in three of four samples.')
              + chk('ok', 'Both controls are as deep as their samples.'))
    look = ('in the fingerprint, an antibody’s line should bend away from the control’s: the more it bends, the more of its reads sit in few places. '
            'In the cross-correlation, the hill at the fragment length should stand above the one at the read length. '
            'Vehicle has little androgen receptor on the DNA, so lower numbers there are expected; two replicates that differ this much are not.')
    return quality_page(
        'quality-chip', 'LNCaP AR ChIP-seq', 'ChIP-seq · human · 4 samples and 2 controls · on lab-server',
        'How good each library is, before its peaks are trusted: enough reads, few copies, and signal that stands out of the background.',
        '4 samples and 2 controls, 28.0 to 34.1 million reads each; 14.2 to 24.6 million usable in the samples; 0.9 to 7.4% of reads in peaks.',
        [('22.8 M', 'Median usable reads', False), ('4.2%', 'Median reads in peaks', False), ('1', 'Warning', True)], figs, table,
        [('Open MultiQC’s Report', 'Every tool’s measurements and figures, in the Viewer.'),
         ('Show the Signal', 'Each group’s signal along the genome, with its control in grey, in a tab beside the Guide.')],
        ['NSC and RSC come from the strand cross-correlation: ENCODE’s guidelines flag NSC under 1.05 and RSC under 0.8.',
         'Not duplicates stands in for ENCODE’s library complexity (NRF): above 0.9 is ideal, 0.8 to 0.9 compliant, 0.5 to 0.8 acceptable.',
         'Reads in peaks counts each read once across the antibody’s merged peaks.'],
        checks, look, ['4 samples and 2 controls, single-end, 12.9 GB', 'Peaks in 4 of 4 samples in 3h 05m', '1 warning: Veh_AR_2'])


def quality_cut(kind):
    tag = kind == 'tag'
    if tag:
        names = ['DMSO_K27me3_1', 'DMSO_K27me3_2', 'EZH2i_K27me3_1', 'EZH2i_K27me3_2', 'IgG_1']
        leg = [('DMSO', C0), ('EZH2i', C1), ('IgG', CG)]
        frag = fig_fragments([(CG, .50, .30, .08, None), (C0, .10, .95, .34, None), (C0, .12, .90, .31, '5 3'), (C1, .16, .80, .26, None), (C1, .18, .78, .24, '5 3')], True, leg)
        figs = [(frag, 'Fragment sizes'),
                (fig_bars(names, [0.21, 0.24, 0.92, 1.05, 3.8], [C0, C0, C1, C1, CG], 'Reads from the spike-in (%)', 4, [(0, '0'), (2, '2'), (4, '4')], legend_items=leg), 'Spike-in share'),
                (fig_bars(names[:4], [46, 44, 21, 19], [C0, C0, C1, C1], 'Fragments in peaks (%)', 60, [(0, '0'), (20, '20'), (40, '40'), (60, '60')], legend_items=leg[:2]), 'Fragments in peaks'),
                (fig_bars(names, [12, 14, 31, 35, 78], [C0, C0, C1, C1, CG], 'Duplicates (%)', 100, [(0, '0'), (50, '50'), (100, '100')], legend_items=leg), 'Duplicates')]
        head = ['Sample', 'Read pairs', 'Aligned', 'Duplicates', 'Usable fragments', 'In peaks', 'Spike-in reads', 'Peaks']
        rows = [[dot(C0) + 'DMSO_K27me3_1', '6.4 M', '96.8%', '12%', '5.3 M', '46%', '13,400 · 0.21%', '48,210'],
                [dot(C0) + 'DMSO_K27me3_2', '7.1 M', '97.0%', '14%', '5.8 M', '44%', '17,000 · 0.24%', '50,934'],
                [dot(C1) + 'EZH2i_K27me3_1', '6.0 M', '96.1%', '31%', '3.9 M', '21%', '55,200 · 0.92%', '17,402'],
                [dot(C1) + 'EZH2i_K27me3_2', '5.2 M', '95.7%', '35%', '3.2 M', '19%', '54,600 · 1.05%', '15,866']]
        crow = [[dot(CG) + 'IgG_1', '2.9 M', '93.5%', '78%', '0.6 M', ('–', 'mu'), '110,200 · 3.8%', ('–', 'mu')]]
        checks = (chk('ok', 'Every sample has 1,000 spike-in reads or more (13,400 to 110,200), enough to scale by.')
                  + chk('ok', 'The EZH2i samples have about 4 times the spike-in share of the DMSO samples: the antibody brought down less DNA there. '
                              'The tracks and Find changed regions are scaled by the spike-in, so a loss across the whole genome shows.')
                  + chk('ok', 'Every sample has 3 million usable fragments or more.')
                  + chk('ok', 'Fragment sizes show the nucleosome pattern in every sample.')
                  + chk('ok', 'IgG’s duplicates are high, as expected of a control with little DNA; nf-core removes them from the control only.'))
        look = ('in the fragment sizes, a histone mark shows hills near 180 and 360 bases, one and two nucleosomes, with a ripple every 10 bases from the way Tn5 cuts. '
                'IgG should look different: mostly short fragments and few of them. The spike-in share tells how much DNA the antibody brought down: '
                'a sample with less of the mark has a larger share.')
        return quality_page(
            'quality-cuttag', 'K562 EZH2i CUT&amp;Tag', 'CUT&amp;Tag · human · 4 samples and 1 control · on lab-server',
            'How good each library is, before its peaks are trusted: enough fragments, of the sizes the method makes, and signal that stands out of the control’s.',
            '4 samples and 1 control, 2.9 to 7.1 million read pairs each; 3.2 to 5.8 million usable fragments in the samples; 19 to 46% of fragments in peaks.',
            [('4.6 M', 'Median usable fragments', False), ('33%', 'Median fragments in peaks', False), ('0', 'Warnings', False)], figs,
            qtable(head, rows, [None, 84, 72, 84, 128, 76, 128, 72], 'IgG has no peaks of its own; its numbers show the background.', crow),
            [('Open MultiQC’s Report', 'Every tool’s measurements and figures, in the Viewer.'),
             ('Show the Signal', 'Each group’s signal along the genome, with its control in grey, in a tab beside the Guide.')],
            ['CUT&amp;Tag has no ENCODE standard. The marks here come from the method’s authors and from nf-core, and are advice, not pass lines.',
             'Duplicates are kept in the samples, as nf-core does by default: the enzyme often cuts the same place in different cells.',
             'The spike-in is <i>E. coli</i> DNA, named in Your reads. Its reads are only counted, never analysed.'],
            checks, look, ['4 samples and 1 control, paired-end, 2.7 GB', 'Peaks in 4 of 4 samples in 1h 10m', 'No warnings'], warn=False)
    names = ['K562_CTCF_1', 'K562_CTCF_2', 'HepG2_CTCF_1', 'HepG2_CTCF_2', 'K562_IgG', 'HepG2_IgG']
    leg = [('K562', C0), ('HepG2', C1), ('IgG', CG)]
    frag = fig_fragments([(CG, .40, .42, .16, None), (CG, .42, .40, .15, '5 3'), (C0, .92, .40, .08, None), (C0, .88, .44, .09, '5 3'), (C1, .85, .46, .10, None), (C1, .90, .42, .08, '5 3')], False, leg)
    figs = [(frag, 'Fragment sizes'),
            (fig_bars(names, [6, 7, 8, 6, 12, 11], [C0, C0, C1, C1, CG, CG], 'Duplicates (%)', 20, [(0, '0'), (10, '10'), (20, '20')], legend_items=leg), 'Duplicates'),
            (fig_bars(names[:4], [14.2, 13.1, 11.8, 12.6], [C0, C0, C1, C1], 'Fragments in peaks (%)', 20, [(0, '0'), (10, '10'), (20, '20')], legend_items=leg[:2]), 'Fragments in peaks'),
            (fig_bars(names, [8.9, 8.1, 7.4, 9.6, 5.8, 6.2], [C0, C0, C1, C1, CG, CG], 'Usable fragments (millions)', 12, [(0, '0'), (4, '4'), (8, '8'), (12, '12')], legend_items=leg), 'Usable fragments')]
    head = ['Sample', 'Read pairs', 'Aligned', 'Duplicates', 'Usable fragments', 'Under 120 bases', 'In peaks', 'Peaks']
    rows = [[dot(C0) + 'K562_CTCF_1', '10.2 M', '95.9%', '6%', '8.9 M', '58%', '14.2%', '36,408'],
            [dot(C0) + 'K562_CTCF_2', '9.4 M', '96.2%', '7%', '8.1 M', '55%', '13.1%', '34,771'],
            [dot(C1) + 'HepG2_CTCF_1', '8.6 M', '95.1%', '8%', '7.4 M', '52%', '11.8%', '31,015'],
            [dot(C1) + 'HepG2_CTCF_2', '11.0 M', '95.8%', '6%', '9.6 M', '56%', '12.6%', '33,290']]
    crow = [[dot(CG) + 'K562_IgG', '7.1 M', '94.0%', '12%', '5.8 M', '27%', ('–', 'mu'), ('–', 'mu')],
            [dot(CG) + 'HepG2_IgG', '7.5 M', '94.4%', '11%', '6.2 M', '26%', ('–', 'mu'), ('–', 'mu')]]
    checks = (chk('ok', 'Every sample has 3 million usable fragments or more.')
              + chk('ok', 'More than half of each sample’s fragments are under 120 bases: the size a transcription factor protects.')
              + chk('ok', 'Duplicates are under 20% in every sample.')
              + chk('ok', 'Both controls have far fewer fragments in the samples’ peaks than the samples do.'))
    look = ('in the fragment sizes, a transcription factor leaves mostly short fragments, under 120 bases; a histone mark leaves hills near 150 and 300, one and two nucleosomes. '
            'IgG should look like neither. Two replicates should have about as many peaks as each other.')
    return quality_page(
        'quality-cutrun', 'CTCF CUT&amp;RUN', 'CUT&amp;RUN · human · 4 samples and 2 controls · on lab-server',
        'How good each library is, before its peaks are trusted: enough fragments, of the sizes the method makes, and signal that stands out of the control’s.',
        '4 samples and 2 controls, 7.1 to 11.0 million read pairs each; 7.4 to 9.6 million usable fragments in the samples; 11.8 to 14.2% of fragments in peaks.',
        [('8.5 M', 'Median usable fragments', False), ('12.9%', 'Median fragments in peaks', False), ('0', 'Warnings', False)], figs,
        qtable(head, rows, [None, 88, 76, 88, 132, 124, 80, 80], 'IgG has no peaks of its own; its numbers show the background.', crow),
        [('Open MultiQC’s Report', 'Every tool’s measurements and figures, in the Viewer.'),
         ('Show the Signal', 'Each group’s signal along the genome, with its control in grey, in a tab beside the Guide.')],
        ['CUT&amp;RUN has no ENCODE standard. The marks here come from the method’s authors and from nf-core, and are advice, not pass lines.',
         'No spike-in was named in Your reads, so samples are compared by their own size. A protein or mark that changes across the whole genome would look unchanged.'],
        checks, look, ['4 samples and 2 controls, paired-end, 4.1 GB', 'Peaks in 4 of 4 samples in 1h 25m', 'No warnings'], warn=False)


# ---------------------------------------------------------------- the file


def drawings():
    one, one_b = start_one()
    return [
        ('signal', 'The Signal tab with the control as a grey track', signal_tab('signal', False),
         'ChIP-seq of the androgen receptor in LNCaP cells, typed KLK3. Under each group’s track sits its control, input DNA, in grey on the '
         'same scale: a real peak stands far above it. Peaks, the changed regions (gained red, lost blue) and the genes are as in ATAC-seq’s Signal.'),
        ('signal-samples', 'Every sample, each group’s control under its samples', signal_tab('signal-samples', True),
         'Every sample on: each sample under its group, then the group’s control in grey.'),
        ('reads-chip', 'Your reads for ChIP-seq: the antibody and the control', reads_chip(),
         'The sample table gains Antibody and Control. Controls are listed under the samples; each sample names its control.'),
        ('reads-cut', 'Your reads for CUT&amp;Tag: IgG as the control, and the spike-in', reads_cut(),
         'The same table for CUT&amp;Tag or CUT&amp;RUN: the control is IgG, the reads are paired, and one more row asks about a spike-in (None at first; picked here).'),
        ('quality-chip', 'Read quality for ChIP-seq', quality_chip(),
         'ChIP-seq’s own measures: the fingerprint against the control, the strand cross-correlation with NSC and RSC, reads in peaks and usable reads, each beside ENCODE’s line.'),
        ('quality-cutrun', 'Read quality for CUT&amp;RUN', quality_cut('run'),
         'CUT&amp;RUN’s measures: fragment sizes (short for a transcription factor), duplicates, fragments in peaks and usable fragments. No spike-in was named, and a note says what that means.'),
        ('quality-cuttag', 'Read quality for CUT&amp;Tag', quality_cut('tag'),
         'CUT&amp;Tag’s measures: the nucleosome pattern with Tn5’s ripple, duplicates, and, because a spike-in was named in Your reads, each sample’s spike-in reads.'),
        ('start-three', 'Start an Analysis: a row for each method', start_three(),
         'What kind of data? with one row for each method: seven rows, more than Welcome’s height shows without scrolling.'),
        ('start-one', 'Start an Analysis: one row named for all three, then the method', f'{one}<div style="height:16px"></div>{one_b}',
         'One row for the three methods, then a page that asks which.'),
    ]


def write_drawings():
    figs = ''.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in SYMS.items())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ChIP-seq, CUT&amp;RUN and CUT&amp;Tag: drawings</title>
<style>{CSS}</style>
</head>
<body>
<!-- Drawings for docs/design/chip-cut-plan.md. Not a Live page. Each mockup
     is at its real size, Interface size 14, Glass off: dark on .sh, light
     under [data-gx-theme=light]. Open with #<id>-light or #<id>-dark to see
     one drawing alone (how the PNGs beside it are made). The data is made
     up, on human studies; build.py makes this file. -->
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
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.5', f'--window-size={mw},{mh}',
                            f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=90)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        only = [a for a in sys.argv[1:] if not a.startswith('--')]
        write_pngs(only)
