# Builds docs/design/ui/genome-browser/drawings.html: Sandhill mockups for
# the genome browser plan. Run with /usr/bin/python3 -I build.py <repo> [igvjs-capture.png]
# The signal is made up; gene positions are GRCh38's, to the nearest few
# hundred bases.
import math, os, random, re, sys

REPO = sys.argv[1]
IGV_PNG = sys.argv[2] if len(sys.argv) > 2 else None
OUT = os.path.join(REPO, 'docs/design/ui/genome-browser/drawings.html')

src = open(os.path.join(REPO, 'docs/design/ui/guide-side-columns/drawings.html')).read()
BASE_CSS = src[src.find('<style>') + 7: src.find('</style>')]
BASE_CSS = BASE_CSS[:BASE_CSS.find('/* Option 1')]
SYMS = dict(re.findall(r'<symbol id="i-([^"]+)"(.*?</symbol>)', src, flags=re.S))


def system_icon(name):
    s = open(os.path.join(REPO, 'docs/design/ui/icons/system', name + '.svg')).read()
    inner = s[s.find('>') + 1: s.rfind('</svg>')]
    return ' viewBox="0 0 16 16">' + inner + '</symbol>'


for n in ['fit', 'close', 'doc.save', 'more', 'pane.left', 'arrow.up', 'arrow.down', 'previous', 'next',
          'check', 'device.server', 'edit.copy', 'settings', 'refresh', 'window.pop-out']:
    SYMS.setdefault(n, system_icon(n))
# The Signal tab's mark: the wave of the catalog's file.signal icon, as a line.
SYMS['signal'] = (' viewBox="0 0 16 16"><g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" '
                  'stroke-linejoin="round" transform="matrix(0.666667 0 0 0.666667 0 0)">'
                  '<path d="M2 19c2.2 0 2.4-9 4.6-9s2.4 5 4.6 5 2.4-11 4.6-11 2.6 15 6.2 15" /></g></symbol>')


def ic(name, cls=''):
    return f'<svg class="ic {cls}" aria-hidden="true"><use href="#i-{name}"/></svg>'


CSS = BASE_CSS + r'''
  /* ---- The genome browser (new in this plan) ---- */
  .sh { --float: #1C1C1C; --fedge: rgba(255,255,255,.12); --g0: #59AAEB; --g1: #FE8321; --up: #FF6B62; --down: #59AAEB;
    --reg: rgba(250,250,250,.38); --gene: rgba(250,250,250,.86); --band: rgba(141,172,213,.16); --bandl: rgba(141,172,213,.55); }
  [data-gx-theme=light] .sh { --float: #FFFFFF; --fedge: rgba(0,0,0,.10); --g0: #1F77B4; --g1: #FF7F0E; --up: #E41A1C; --down: #1F78B4;
    --reg: rgba(10,10,10,.34); --gene: rgba(10,10,10,.82); --band: rgba(20,40,68,.10); --bandl: rgba(20,40,68,.45); }
  .ttab .x { color: var(--mu); margin-left: 2px; }
  .gb { flex: 1; min-height: 0; display: flex; flex-direction: column; font-size: 12px; line-height: 16px; }
  .gbbar { height: 34px; flex: none; display: flex; align-items: center; gap: 6px; padding: 0 8px 0 12px; border-bottom: 1px solid var(--line); white-space: nowrap; }
  .gbfield { width: 232px; height: 23px; border: 1px solid var(--line); border-radius: 6px; background: var(--panel); display: flex; align-items: center; gap: 6px; padding: 0 8px; font-size: 13px; flex: none; }
  .gbfield svg { color: var(--mu); }
  .gbfield.focus { border-color: var(--acc); }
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
  .gbgut .su { color: var(--mu); white-space: nowrap; padding-left: 14px; }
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
  .gbfoot .tx { color: var(--text); }
  .ib.sq { width: 23px; height: 23px; }
  .ib.txt { font-size: 15px; color: var(--text); }
  .btn.h23 { height: 23px; }
  .sigrow { display: flex; align-items: center; gap: 8px; }
  .mini { font-variant-numeric: tabular-nums; border: 1px solid var(--gedge); border-radius: 8px; overflow: hidden; }
  .mini .gbtr { height: 22px; padding: 0 8px; }
  .mini .gbtr.h { border-top: 0; }
  .mini .go { color: var(--mu); display: inline-flex; }

  /* The plot window (app/src/plot_window): preview and a 260-point settings column */
  .pwin { background: var(--mid); display: flex; flex-direction: column; border-radius: 12px; overflow: hidden; font-size: 13px;
    box-shadow: 0 0 0 .5px rgba(0,0,0,.5), 0 18px 50px rgba(0,0,0,.35); position: relative; }
  .pwin::after { content: ''; position: absolute; inset: 0; border-radius: 12px; box-shadow: inset 0 0 0 1px var(--wedge); pointer-events: none; }
  body.solo .pwin { box-shadow: none; }
  .pstrip { height: 32px; flex: none; display: flex; align-items: center; gap: 6px; padding: 4px 12px; }
  .ptitle { font-size: 14px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; display: flex; gap: 8px; align-items: baseline; }
  .ptitle .fa2 { font-size: 12px; color: var(--mu); }
  .xb { width: 16px; height: 16px; border-radius: 50%; background: var(--cap); color: var(--mu); display: inline-flex; align-items: center; justify-content: center; flex: none; }
  .xb svg.ic { width: 10px; height: 10px; }
  .pbody { flex: 1 1 auto; min-height: 0; display: flex; }
  .pprev { flex: 1 1 auto; min-width: 0; padding: 8px; display: flex; flex-direction: column; gap: 6px; }
  .pp { flex: 1 1 auto; min-height: 0; display: flex; align-items: center; justify-content: center; }
  .pp svg { max-width: 100%; height: auto; display: block; border-radius: 4px; }
  .pset { width: 260px; flex: none; background: var(--panel); padding: 12px; display: flex; flex-direction: column; gap: 10px; border-left: 1px solid var(--line); }
  .pset .grp { display: flex; flex-direction: column; gap: 4px; }
  .pset b { font-weight: 500; }
  .sm { font-size: 12px; line-height: 16px; }
  .row2 { display: flex; gap: 4px; align-items: flex-end; }
  .fld { flex: 1 1 0; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .in { height: 26px; border: 1px solid var(--line); border-radius: 6px; padding: 0 6px; display: block; line-height: 24px; font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .unit { height: 26px; padding: 0 8px; display: inline-flex; align-items: center; font-size: 12px; }
  .ckb { display: flex; align-items: center; gap: 6px; }
  .box2 { width: 14px; height: 14px; border-radius: 4px; border: 1px solid var(--fa); display: inline-flex; align-items: center; justify-content: center; flex: none; }
  .box2.on { background: var(--acc); border-color: var(--acc); color: var(--onacc); }
  .box2 svg.ic { width: 10px; height: 10px; }
  .savebtn { height: 28px; border-radius: 6px; background: var(--acc); color: var(--onacc); display: flex; align-items: center; justify-content: center; font-weight: 500; }

  /* igv.js in a web view: its own page, always light */
  .webview { flex: 1; min-height: 0; background: #fff; overflow: hidden; position: relative; }
  .webview img { display: block; width: 100%; }
'''

# ---------------------------------------------------------------- data

def nice_max(v):
    for m in [1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25, 30, 40, 50]:
        if v <= m:
            return m
    return math.ceil(v / 10) * 10


def signal(n, start, end, peaks, idx, seed, scale=1.0):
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
                # a slightly flat-topped hill with shoulders
                v += h * math.exp(-.5 * d * d) * (1 + .10 * math.sin(d * 3.1 + c % 7))
        walk = .82 * walk + .18 * rnd.random()
        floor = .10 + .34 * walk + (.5 * rnd.random() if rnd.random() < .035 else 0)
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


def fmt(n):
    return f'{n:,}'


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
    first = math.ceil(v.start / tick) * tick
    b = first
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
    """Gene models: one transcript a gene, exons as boxes, the name with its direction."""
    out = [f'<svg width="{v.w}" height="{h}">']
    for g in gl:
        name, s, e, strand, exons, lane = g
        y = 14 + lane * 26
        x0, x1 = max(-2, v.x(s)), min(v.w + 2, v.x(e))
        out.append(f'<line x1="{x0:.1f}" x2="{x1:.1f}" y1="{y}" y2="{y}" stroke="var(--gene)" stroke-width="1"/>')
        # direction marks along the gene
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


# chr19, the kallikrein genes around KLK3 (GRCh38)
KLK_PEAKS = [  # centre, sd, (Vehicle, R1881)
    (50842500, 230, (3.0, 2.9)), (50846300, 200, (2.2, 2.4)), (50850700, 260, (1.2, 9.4)),
    (50854820, 280, (2.1, 7.2)), (50866500, 220, (1.5, 3.9)), (50870100, 240, (0.9, 5.5)),
    (50873350, 270, (2.4, 8.1)), (50881900, 230, (2.7, 1.0)), (50877600, 180, (1.1, 1.3)),
]
KLK_REGIONS = [(50842050, 50842960), (50845900, 50846700), (50850402, 50851090), (50854300, 50855350),
               (50866080, 50866930), (50869640, 50870560), (50872820, 50873900), (50877300, 50877900), (50881450, 50882360)]
KLK_CHANGED = [(50850402, 50851090, 'up'), (50854300, 50855350, 'up'), (50869640, 50870560, 'up'),
               (50872820, 50873900, 'up'), (50881450, 50882360, 'down')]
KLK_GENES = [
    ('KLK3', 50854915, 50860764, '+', [(50854915, 50855020, 0), (50856250, 50856410, 1), (50858070, 50858360, 1),
                                         (50858510, 50858650, 1), (50860010, 50860230, 1), (50860230, 50860764, 0)], 0),
    ('KLKP1', 50862900, 50866700, '+', [(50862900, 50863150, 0), (50864600, 50864760, 0), (50866300, 50866700, 0)], 0),
    ('KLK2', 50873433, 50880567, '+', [(50873433, 50873560, 0), (50875260, 50875420, 1), (50877080, 50877370, 1),
                                         (50877490, 50877630, 1), (50879760, 50879930, 1), (50879930, 50880567, 0)], 0),
]
# chr21, upstream of TMPRSS2 (the gene runs right to left)
TMP_PEAKS = [
    (41531250, 260, (4.6, 5.0)), (41544660, 250, (0.8, 6.6)), (41527300, 200, (1.4, 1.6)),
    (41538900, 210, (1.0, 2.6)), (41549700, 220, (2.1, 2.0)), (41534800, 170, (.9, 1.1)),
]
TMP_REGIONS = [(41526950, 41527650), (41530700, 41531800), (41538500, 41539300), (41544300, 41545030), (41549300, 41550100)]
TMP_CHANGED = [(41544300, 41545030, 'up')]
TMP_GENES = [
    ('TMPRSS2', 41464300, 41531116, '-', [(41524700, 41524830, 1), (41527900, 41528100, 1), (41530950, 41531116, 0)], 0),
]

ROWS = [  # change, fold, adjusted p, place, width, nearest gene, where
    ('up', '11.3', '3 × 10⁻²¹²', 'chr6:35,601,204–35,601,988', '785', 'FKBP5', 'Inside the gene (intron 5)'),
    ('up', '9.6', '1 × 10⁻¹⁸⁷', 'chr19:50,850,402–50,851,090', '689', 'KLK3', '4 kb before the gene'),
    ('up', '8.1', '6 × 10⁻¹⁶⁴', 'chr21:41,544,300–41,545,030', '731', 'TMPRSS2', '13 kb before the gene'),
    ('up', '7.4', '2 × 10⁻¹⁵⁰', 'chr8:23,675,410–23,676,198', '789', 'NKX3-1', '3 kb after the gene'),
    ('down', '6.8', '8 × 10⁻¹³¹', 'chr4:68,566,310–68,566,902', '593', 'UGT2B17', 'Promoter'),
    ('up', '6.5', '4 × 10⁻¹²⁸', 'chr19:50,872,820–50,873,900', '1,081', 'KLK2', 'Promoter'),
    ('up', '6.1', '9 × 10⁻¹¹⁷', 'chr6:134,318,220–134,318,940', '721', 'SGK1', '2 kb before the gene'),
    ('up', '5.9', '5 × 10⁻¹⁰⁹', 'chr20:57,668,105–57,668,870', '766', 'PMEPA1', 'Inside the gene (intron 1)'),
    ('down', '5.6', '2 × 10⁻⁹⁸', 'chr1:20,471,930–20,472,512', '583', 'CAMK2N1', '9 kb after the gene'),
    ('up', '5.4', '7 × 10⁻⁹⁵', 'chr11:114,121,640–114,122,455', '816', 'ZBTB16', 'Inside the gene (intron 2)'),
    ('up', '5.2', '3 × 10⁻⁹⁰', 'chr7:88,307,015–88,307,731', '717', 'STEAP4', 'Promoter'),
    ('up', '5.0', '6 × 10⁻⁸⁶', 'chr5:95,941,380–95,942,090', '711', 'ELL2', 'Inside the gene (intron 1)'),
    ('down', '4.9', '1 × 10⁻⁸¹', 'chr7:50,512,640–50,513,214', '575', 'DDC', 'Inside the gene (intron 4)'),
    ('up', '4.7', '8 × 10⁻⁷⁹', 'chr8:133,270,905–133,271,690', '786', 'NDRG1', '30 kb before the gene'),
    ('up', '4.6', '2 × 10⁻⁷⁴', 'chr1:9,651,120–9,651,840', '721', 'TMEM201', 'Between genes'),
    ('up', '4.4', '4 × 10⁻⁷¹', 'chr19:50,869,640–50,870,560', '921', 'KLK2', '3 kb before the gene'),
    ('down', '4.3', '9 × 10⁻⁶⁹', 'chr8:53,250,470–53,251,033', '564', 'OPRK1', 'Promoter'),
    ('up', '4.2', '3 × 10⁻⁶⁶', 'chr15:82,731,090–82,731,822', '733', 'HOMER2', 'Inside the gene (intron 1)'),
]
COLS = [('Change', 92, ''), ('Fold change', 96, 'r'), ('Adjusted p', 112, 'r'), ('Region', 232, ''), ('Width (bases)', 104, 'r'),
        ('Nearest gene', 118, ''), ('Where', 240, '')]

# ---------------------------------------------------------------- the window

def titlebar(width, tabs, right_side=0):
    mid_w = width - right_side
    bg = f'<i class="md" style="width:{mid_w}px"></i>' + (f'<i class="sd" style="width:{right_side}px"></i>' if right_side else '')
    t = ''.join(f'<span class="ttab{" on" if on else ""}">{ic(icon)}<span>{name}</span>{ic("close", "s12 x") if x else ""}</span>'
                for (icon, name, on, x) in tabs)
    return f'''<div class="tb">
  <div class="tbbg">{bg}</div>
  <div class="lights"><i></i><i></i><i></i></div>
  <span class="tbtn" style="left:78px">{ic('layout.left', 'l16')}</span>
  <div class="tbrow" style="left:112px"><span class="cap proj">{ic('folder')}<b>LNCaP R1881 ATAC</b></span>{t}<span class="tplus">{ic('add', 'l12')}</span></div>
  <div class="tbright"><span class="tbtn2">{ic('layout.bottom', 'l16')}</span><span class="tbtn2">{ic('layout.right', 'l16')}</span><span class="tgap"></span><span class="tbtn2">{ic('search', 'l16')}</span><span class="tbtn2">{ic('menu', 'l16')}</span></div>
</div><div class="tbline"></div>'''


CONSOLE = f'''<div class="con"><div class="chead"><span class="ctrk"><span class="on">Console</span><span>Terminal</span><span>Jobs</span></span><span class="grow"></span><span class="kp"><span class="rdot"></span>R 4.5</span><span class="ib">{ic('pane.fold')}</span></div>
  <div class="cin"><span class="pr">&gt;</span><span class="caret"></span></div></div>'''


def track_row(name, colour, vals, w, h, ymax, sub=None, thin=False, opacity=1.0):
    nm = f'<span class="nm{" thin" if thin else ""}"><i class="dot" style="background:{colour}"></i>{name}</span>'
    su = f'<span class="su">{sub}</span>' if sub else ''
    return (f'<div class="gbrow"><div class="gbgut">{nm}{su}<span class="sc t">{ymax}</span><span class="sc b">0</span></div>'
            f'<div class="gbplot"><svg width="{w}" height="{h}">{area(vals, w, h, ymax, colour, opacity)}</svg></div></div>')


def plain_row(name, inner, sub=None, h=None):
    su = f'<span class="su" style="padding-left:0">{sub}</span>' if sub else ''
    return f'<div class="gbrow"><div class="gbgut" style="padding-right:8px"><span class="nm thin">{name}</span>{su}</div><div class="gbplot">{inner}</div></div>'


def table(picked=None, count=17):
    head = '<div class="gbtr h">' + ''.join(f'<span class="{c}" style="width:{w}px">{n}</span>' for n, w, c in COLS) + '</div>'
    rows = []
    for i, r in enumerate(ROWS[:count]):
        ch, fold, p, place, width, gene, where = r
        word = 'Opened' if ch == 'up' else 'Closed'
        cells = [f'<i class="tri {ch}"></i>{word}', f'{fold}-fold', p, place, width, f'<span class="gn">{gene}</span>', where]
        rows.append(f'<div class="gbtr{" on" if picked == i else ""}">' +
                    ''.join(f'<span class="{c}" style="width:{w}px">{cell}</span>' for cell, (n, w, c) in zip(cells, COLS)) + '</div>')
    return head + ''.join(rows)


def browser(v, field, peaks, regions, changed, genelist, tick, replicates, picked, band, tip, track_h, rep_h=40, typing=False):
    place, size = v.label()
    n = int(v.w // 2)  # one value for every two points of width
    tracks = []
    all_vals = {}
    for gi, (g, col) in enumerate([('Vehicle', 'var(--g0)'), ('R1881', 'var(--g1)')]):
        all_vals[g] = signal(n, v.start, v.end, peaks, gi, 11 + gi)
        if replicates:
            for r in range(3):
                all_vals[f'{g}_{r + 1}'] = signal(n, v.start, v.end, peaks, gi, 100 + 10 * gi + r, [1.08, .86, 1.0][r] if gi else [.95, 1.1, .97][r])
    ymax = nice_max(max(max(x) for x in all_vals.values()) * 1.04)
    for gi, (g, col) in enumerate([('Vehicle', 'var(--g0)'), ('R1881', 'var(--g1)')]):
        tracks.append(track_row(g, col, all_vals[g], v.w, track_h, ymax, sub='3 samples together'))
        if replicates:
            for r in range(3):
                tracks.append(track_row(f'{g}_{r + 1}', col, all_vals[f'{g}_{r + 1}'], v.w, rep_h, ymax, thin=True, opacity=.72))
    rows = [plain_row(v.chrom, ruler(v, tick))] + tracks + [
        plain_row('Open regions', bars(v, regions, 22, 'reg')),
        plain_row('Changed regions', bars(v, changed, 30, 'chg')),
        plain_row('Genes', genes(v, genelist, 46), sub='GENCODE 50'),
    ]
    over = ''
    if band:
        x0 = 151 + v.x(band[0])
        over += f'<div class="gbband" style="left:{x0:.1f}px;width:{max(4, v.x(band[1]) - v.x(band[0])):.1f}px"></div>'
    if tip:
        bp, a, b, ty = tip
        x = 151 + v.x(bp)
        over += f'<div class="gbcur" style="left:{x:.1f}px"></div>'
        over += (f'<div class="gbtip" style="left:{x + 10:.1f}px;top:{ty}px"><span>{v.chrom}:{fmt(bp)}</span>'
                 f'<span><i style="background:var(--g0)"></i>Vehicle {a}</span><span><i style="background:var(--g1)"></i>R1881 {b}</span></div>')
    fld = (f'<span class="gbfield{" focus" if typing else ""}">{ic("search")}<span>{field}</span></span>')
    bar = f'''<div class="gbbar">{fld}<span class="gbpos">{place}</span><span class="mu">{size}</span>
      <span class="ib sq txt">−</span><span class="ib sq txt">+</span><span class="grow"></span>
      <span class="gbseg"><span class="{'' if replicates else 'on'}">Groups</span><span class="{'on' if replicates else ''}">Every sample</span></span>
      <span class="btn h23">Save as Figure…</span><span class="ib sq">{ic('more')}</span></div>'''
    if picked is None:
        nav = '<span class="mu">24,316 regions</span>'
    else:
        nav = f'<span class="mu">{picked + 1} of 24,316</span>'
    thead = f'''<div class="gbthead"><b>Changed regions</b><span class="gbseg"><span class="on">All</span><span>Opened</span><span>Closed</span></span>
      <span class="mu">Biggest change first</span><span class="grow"></span>{nav}<span class="ib sq">{ic('arrow.up')}</span><span class="ib sq">{ic('arrow.down')}</span></div>'''
    foot = f'''<div class="gbfoot"><span>R1881 against Vehicle · 18,904 opened · 5,412 closed</span><span class="grow"></span><span>Signal per million reads · GRCh38 · on lab-server</span></div>'''
    return (f'<div class="gb">{bar}<div class="gbtracks">{"".join(rows)}{over}</div>{thead}<div class="gbtbl">{table(picked)}</div>{foot}</div>')


def window(wid, w, h, body, tabs, right=None):
    right_w = 454 if right else 0
    mid_w = w - right_w
    cols = f'<div class="mid" style="width:{mid_w}px">{body}{CONSOLE}</div>' + (right or '')
    return (f'<div class="sh win" id="{wid}-win" style="width:{w}px;height:{h}px">{titlebar(w, tabs, right_w)}'
            f'<div class="cols" style="height:{h - 39}px">{cols}</div></div>')


def figure(fid, title, inner, caption):
    return f'<figure class="drawing" id="{fid}"><h2>{title}</h2>{inner}<figcaption>{caption}</figcaption></figure>'


TABS_SIGNAL = [('skill', 'Guide', False, False), ('signal', 'Signal', True, True)]
W, H = 1512, 945
TW = W - 151

# 1. At a gene
v1 = View('chr19', 50840000, 50884000, TW)
d_gene = window('gene', W, H, browser(v1, 'KLK3', KLK_PEAKS, KLK_REGIONS, KLK_CHANGED, KLK_GENES, 5000, False, None, None,
                                      (50850700, '1.3', '9.2', 168), 132), TABS_SIGNAL)

# 2. Stepping through the changed regions
v2 = View('chr21', 41524000, 41552000, TW)
d_step = window('step', W, H, browser(v2, 'Gene or place', TMP_PEAKS, TMP_REGIONS, TMP_CHANGED, TMP_GENES, 5000, True, 2,
                                      (41544300, 41545030), None, 84, 38), TABS_SIGNAL)

# ---------------------------------------------------------------- the Guide's step

def fig_frame(inner):
    return f'<svg class="fig" viewBox="0 0 480 360" preserveAspectRatio="xMidYMid meet" role="img"><rect width="480" height="360" fill="#fff"/>{inner}</svg>'


def axes(x0, y0, x1, y1, xl, yl):
    return (f'<rect x="{x0}" y="{y0}" width="{x1 - x0}" height="{y1 - y0}" fill="none" stroke="#000" stroke-width=".8"/>'
            f'<text x="{(x0 + x1) / 2}" y="{y1 + 34}" font-size="12" fill="#333" text-anchor="middle">{xl}</text>'
            f'<text font-size="12" fill="#333" text-anchor="middle" transform="translate(16,{(y0 + y1) / 2}) rotate(-90)">{yl}</text>')


def fig_ma():
    rnd = random.Random(5)
    pts = []
    for i in range(900):
        a = rnd.gauss(4.2, 1.5)
        m = rnd.gauss(0, .55 + 1.6 / (1 + max(a, .2)))
        if rnd.random() < .16:
            m += rnd.choice([1, 1, 1, -1]) * rnd.uniform(1.1, 3.4)
        col = '#E41A1C' if m > 1 and a > 1.6 else '#1F78B4' if m < -1 and a > 1.6 else '#BDBDBD'
        x = 60 + (min(max(a, 0), 9) / 9) * 400
        y = 150 - max(min(m, 4.4), -4.4) / 4.6 * 132
        pts.append((col, f'<circle cx="{x:.1f}" cy="{y:.1f}" r="1.6" fill="{col}" fill-opacity=".8"/>'))
    pts.sort(key=lambda p: p[0] != '#BDBDBD')
    return fig_frame(axes(56, 14, 466, 290, 'Mean signal in the region (log2)', 'log2 fold change, R1881 against Vehicle') +
                     '<line x1="56" x2="466" y1="150" y2="150" stroke="#666" stroke-width=".6"/>' + ''.join(p[1] for p in pts) +
                     '<circle cx="150" cy="346" r="4" fill="#E41A1C"/><text x="158" y="350" font-size="11" fill="#333">Opened</text>'
                     '<circle cx="222" cy="346" r="4" fill="#1F78B4"/><text x="230" y="350" font-size="11" fill="#333">Closed</text>'
                     '<circle cx="290" cy="346" r="4" fill="#BDBDBD"/><text x="298" y="350" font-size="11" fill="#333">Not changed</text>')


def fig_volcano():
    rnd = random.Random(8)
    pts = []
    for i in range(900):
        m = rnd.gauss(0, 1.05)
        if rnd.random() < .2:
            m = rnd.choice([1, 1, 1, -1]) * rnd.uniform(1.0, 3.6)
        p = abs(m) * rnd.uniform(4, 28) + rnd.uniform(0, 2)
        col = '#E41A1C' if m > 1 and p > 8 else '#1F78B4' if m < -1 and p > 8 else '#BDBDBD'
        x = 261 + max(min(m, 4.2), -4.2) / 4.4 * 200
        y = 290 - min(p, 108) / 112 * 270
        pts.append((col, f'<circle cx="{x:.1f}" cy="{y:.1f}" r="1.6" fill="{col}" fill-opacity=".8"/>'))
    pts.sort(key=lambda p: p[0] != '#BDBDBD')
    labs = [('FKBP5', 432, 30), ('KLK3', 405, 52), ('TMPRSS2', 380, 78), ('NKX3-1', 352, 100), ('UGT2B17', 70, 96), ('CAMK2N1', 92, 128)]
    lt = ''.join(f'<text x="{x}" y="{y}" font-size="10.5" fill="#111" font-style="italic" text-anchor="middle">{n}</text>' for n, x, y in labs)
    return fig_frame(axes(56, 14, 466, 290, 'log2 fold change, R1881 against Vehicle', '−log10 adjusted p') + ''.join(p[1] for p in pts) + lt)


def fig_heat():
    rnd = random.Random(3)
    out = []
    names = ['Vehicle_1', 'Vehicle_2', 'Vehicle_3', 'R1881_1', 'R1881_2', 'R1881_3']
    for r in range(30):
        up = r < 22
        for c in range(6):
            z = (1 if (c >= 3) == up else -1) * rnd.uniform(.5, 1.5) + rnd.gauss(0, .18)
            t = max(-1.5, min(1.5, z)) / 1.5
            if t > 0:
                col = f'rgb({255 - int(27 * t)},{255 - int(229 * t)},{255 - int(227 * t)})'
            else:
                col = f'rgb({255 - int(224 * -t)},{255 - int(135 * -t)},{255 - int(75 * -t)})'
            out.append(f'<rect x="{110 + c * 46}" y="{16 + r * 9.2:.1f}" width="45" height="8.6" fill="{col}"/>')
    for c, nme in enumerate(names):
        out.append(f'<text font-size="11" fill="#333" text-anchor="end" transform="translate({138 + c * 46},{304}) rotate(-40)">{nme}</text>')
    out.append('<text x="404" y="30" font-size="11" fill="#333">z-score</text>')
    for i, col in enumerate(['#E41A1C', '#F4A9A8', '#FFFFFF', '#A5C8E1', '#1F78B4']):
        out.append(f'<rect x="404" y="{38 + i * 18}" width="14" height="18" fill="{col}" stroke="#ddd" stroke-width=".4"/>')
    out.append('<text x="422" y="50" font-size="11" fill="#333">1.5</text><text x="422" y="124" font-size="11" fill="#333">−1.5</text>')
    return fig_frame(''.join(out))


def fig_signal_small():
    """The step's own picture of the signal: the six most changed regions."""
    out = []
    names = [('FKBP5', 1.0, 9.8), ('KLK3', 1.2, 9.4), ('TMPRSS2', .8, 6.6), ('NKX3-1', 1.4, 7.9), ('UGT2B17', 7.2, 1.1), ('KLK2', 2.4, 8.1)]
    for k, (nme, a, b) in enumerate(names):
        cx, cy = 34 + (k % 3) * 148, 30 + (k // 3) * 156
        w, h = 132, 52
        out.append(f'<text x="{cx}" y="{cy - 6}" font-size="11.5" fill="#111" font-style="italic">{nme}</text>')
        for gi, (col, hh) in enumerate([('#1F77B4', a), ('#FF7F0E', b)]):
            y0 = cy + gi * (h + 6)
            vals = signal(66, 0, 6000, [(3000, 330, (hh, hh)), (900, 250, (1.6, 1.7))], 0, 40 + k * 3 + gi)
            out.append(f'<g transform="translate({cx},{y0})">{area(vals, w, h, 10, col)}<line x1="0" x2="{w}" y1="{h}" y2="{h}" stroke="#000" stroke-width=".6"/></g>')
        out.append(f'<rect x="{cx + 55}" y="{cy + 2 * h + 12}" width="22" height="5" fill="{"#1F78B4" if a > b else "#E41A1C"}"/>')
    out.append('<circle cx="170" cy="346" r="4" fill="#1F77B4"/><text x="178" y="350" font-size="11" fill="#333">Vehicle</text>'
               '<circle cx="240" cy="346" r="4" fill="#FF7F0E"/><text x="248" y="350" font-size="11" fill="#333">R1881</text>')
    return fig_frame(''.join(out))


def cell(svg, name, width):
    return f'<div class="cell" style="width:{width}px"><div class="fr">{svg}</div><div class="cname"><span>{name}</span><span class="btn">Options…</span></div></div>'


def guide_step():
    rail = [('skip', '1 Experiment design', 'Skipped: started from the reads'), ('ok', '2 Your reads', '6 samples · 2 groups'),
            ('ok', '3 Find the peaks', '6 of 6 samples · 142,318 regions'), ('ok', '4 Read quality', 'No warnings'),
            ('ok', '5 Your samples', 'Vehicle, R1881 · 3 samples each'), ('ok', '6 Quality check', 'No warnings'),
            ('ok', '7 Nearby genes', '31% of regions at promoters'), ('on', '8 Find changed regions', '18,904 opened · 5,412 closed'),
            ('', '9 Motifs', 'which proteins\' DNA words mark the changed regions'), ('', '10 Pathways', 'what the genes near changed regions do'),
            ('', '11 Report', 'figures, tables and methods in one document')]
    rr = ''
    for st, nm, su in rail:
        if st == 'skip':
            mk = '<span class="mk"><i class="ring faint"></i></span>'
        elif st in ('ok', 'on'):
            mk = f'<span class="mk ok">{ic("step.done")}</span>'
        else:
            mk = '<span class="mk"><i class="ring"></i></span>'
        rr += f'<div class="srow{" on" if st == "on" else ""}{" skip" if st == "skip" else ""}">{mk}<span class="tx"><span class="nm">{nm}</span><span class="su">{su}</span></span></div>'
    fw = 262
    grid = (cell(fig_ma(), 'MA plot', fw) + cell(fig_volcano(), 'Volcano', fw) + cell(fig_heat(), 'Most changed regions', fw) +
            cell(fig_signal_small(), 'Signal at the most changed regions', fw))
    cols = [('Change', 86, ''), ('Fold change', 84, 'r'), ('Region', 206, ''), ('Nearest gene', 96, ''), ('', 28, 'r')]
    mini = '<div class="gbtr h">' + ''.join(f'<span class="{c}" style="width:{w}px">{n}</span>' for n, w, c in cols) + '</div>'
    for i, r in enumerate(ROWS[:4]):
        ch, fold, p, place, width, gene, where = r
        cells = [f'<i class="tri {ch}"></i>{"Opened" if ch == "up" else "Closed"}', f'{fold}-fold', place, f'<span class="gn">{gene}</span>',
                 f'<span class="go">{ic("signal", "s12")}</span>']
        mini += '<div class="gbtr">' + ''.join(f'<span class="{c}" style="width:{w}px">{cell_}</span>' for cell_, (n, w, c) in zip(cells, cols)) + '</div>'
    notes = f'''<div class="notes" style="width:248px"><div class="checks"><b>No warnings</b>
      <div class="ck"><span class="ok">{ic('step.done', 's12')}</span><span>24,316 of 142,318 regions changed: adjusted p below 0.05 and more than 2-fold.</span></div>
      <div class="ck"><span class="ok">{ic('step.done', 's12')}</span><span>The MA plot is centred on zero.</span></div></div>
      <div class="look"><b>What to look at</b><span>in the MA plot, the cloud should sit on the zero line; in the Signal, a region called opened should be visibly higher in R1881 in every sample, not in one alone.</span></div></div>'''
    res = f'''<div class="res"><div class="tiles"><div class="tile"><b>18,904</b><span>Opened</span></div><div class="tile"><b>5,412</b><span>Closed</span></div><div class="tile"><b>142,318</b><span>Tested</span></div></div>
      <div class="grid" style="max-width:566px">{grid}</div>
      <div class="sigrow"><b>Most changed regions</b><span class="grow"></span><span class="btn">Open the Table</span><span class="btn">Show the Signal</span></div>
      <div class="mini">{mini}</div></div>'''
    body = f'''<div class="guide">
  <div class="ghead"><span class="facts">Bulk ATAC-seq · human · 6 samples · on lab-server</span><span class="grow"></span><span class="gchip">{ic('table', 's12 mu')}<span>region_counts.tsv</span></span><span class="gchip">{ic('table', 's12 mu')}<span>samples.csv</span></span></div>
  <div class="gbody"><div class="rail" style="width:232px">{rr}</div><div class="gmain"><div class="gscroll"><div class="gin"><div class="gtitle">Find changed regions</div>
    <div class="prose">Which open regions differ between the groups: opened means more signal in R1881 than in Vehicle, closed means less.</div>
    <div class="split">{res}{notes}</div></div></div>
    <div class="gfoot"><span class="msg"><span class="ok">{ic('step.done')}</span><span>Ready to continue</span></span><span class="btn">Change…</span><span class="btn pri">Continue</span></div></div></div>
  </div>'''
    side = f'''<div class="side" style="width:454px"><div class="itabs"><div class="trk"><span class="on">{ic('chat', 'l16')}</span><span>{ic('viewer', 'l16')}</span><span>{ic('help', 'l16')}</span></div></div>
  <div class="ph"><span class="pn">Regions near KLK3</span><span class="ib">{ic('edit.compose')}</span><span class="ib">{ic('history')}</span></div>
  <div class="convo">
    <div class="me">Did anything open near KLK3?</div>
    <div class="wk">Worked for 9s{ic('chevron.right', 's12')}</div>
    <p class="rd">Yes. Two regions opened with R1881: one 4 kb before <i>KLK3</i> (9.6-fold), the known androgen-responsive enhancer, and one at its promoter (5.1-fold). Press Show the Signal and type KLK3 to see both.</p>
  </div>
  <div class="cbox"><div class="ct">Ask Claude…</div><div class="ca"><span class="ib">{ic('add')}</span><span class="pl">Guide</span><span class="pl"><i class="cring"></i>9%</span><span class="grow"></span><span class="pl model"><i class="mdot"></i>Opus 5.5</span><span class="send">{ic('send', 's12')}</span></div></div>
</div>'''
    return window('guide', W, H, body, [('skill', 'Guide', True, False)], side)


# ---------------------------------------------------------------- the saved figure

def paper_figure():
    """What R draws for Save as Figure: the same stretch, as a figure for a paper."""
    w, h = 700, 412
    x0, x1 = 86, 676
    v = View('chr19', 50840000, 50884000, x1 - x0)
    out = [f'<svg viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img"><rect width="{w}" height="{h}" fill="#fff"/>']
    out.append(f'<text x="{x0}" y="24" font-size="14" fill="#111" font-weight="600">Signal at KLK3</text>')
    out.append(f'<text x="{x1}" y="24" font-size="11" fill="#555" text-anchor="end">chr19:50,840,000–50,884,000 (GRCh38)</text>')
    n = 295
    th = 104
    for gi, (g, col) in enumerate([('Vehicle', '#1F77B4'), ('R1881', '#FF7F0E')]):
        y = 40 + gi * (th + 14)
        vals = signal(n, v.start, v.end, KLK_PEAKS, gi, 11 + gi)
        out.append(f'<g transform="translate({x0},{y})">{area(vals, v.w, th, 10, col)}</g>')
        out.append(f'<line x1="{x0}" x2="{x0}" y1="{y + 4}" y2="{y + th}" stroke="#000" stroke-width=".8"/><line x1="{x0}" x2="{x1}" y1="{y + th}" y2="{y + th}" stroke="#000" stroke-width=".8"/>')
        for tv in (0, 5, 10):
            ty = y + th - tv / 10 * (th - 4)
            out.append(f'<line x1="{x0 - 4}" x2="{x0}" y1="{ty}" y2="{ty}" stroke="#000" stroke-width=".8"/><text x="{x0 - 7}" y="{ty + 4}" font-size="11" fill="#333" text-anchor="end">{tv}</text>')
        out.append(f'<text x="{x0 + 8}" y="{y + 16}" font-size="12" fill="#111" font-weight="600">{g}</text>')
    out.append(f'<text font-size="12" fill="#333" text-anchor="middle" transform="translate(24,{40 + th + 7}) rotate(-90)">Signal (per million reads)</text>')
    yb = 40 + 2 * (th + 14) + 4
    out.append(f'<text x="{x0 - 7}" y="{yb + 9}" font-size="11" fill="#333" text-anchor="end">Changed</text>')
    for (a, b, d) in KLK_CHANGED:
        out.append(f'<rect x="{x0 + v.x(a):.1f}" y="{yb}" width="{max(4, v.x(b) - v.x(a)):.1f}" height="9" fill="{"#E41A1C" if d == "up" else "#1F78B4"}"/>')
    yg = yb + 34
    out.append(f'<text x="{x0 - 7}" y="{yg + 4}" font-size="11" fill="#333" text-anchor="end">Genes</text>')
    for (name, s, e, strand, exons, lane) in KLK_GENES:
        out.append(f'<line x1="{x0 + v.x(s):.1f}" x2="{x0 + v.x(e):.1f}" y1="{yg}" y2="{yg}" stroke="#111" stroke-width="1"/>')
        for (a, b, thick) in exons:
            hh = 10 if thick else 6
            out.append(f'<rect x="{x0 + v.x(a):.1f}" y="{yg - hh / 2}" width="{max(2, v.x(b) - v.x(a)):.1f}" height="{hh}" fill="#111"/>')
        out.append(f'<text x="{x0 + v.x(s):.1f}" y="{yg + 20}" font-size="11.5" fill="#111" font-style="italic">{name} →</text>')
    ya = yg + 34
    out.append(f'<line x1="{x0}" x2="{x1}" y1="{ya}" y2="{ya}" stroke="#000" stroke-width=".8"/>')
    for b in range(50840000, 50884001, 10000):
        xx = x0 + v.x(b)
        out.append(f'<line x1="{xx:.1f}" x2="{xx:.1f}" y1="{ya}" y2="{ya + 4}" stroke="#000" stroke-width=".8"/><text x="{xx:.1f}" y="{ya + 17}" font-size="11" fill="#333" text-anchor="middle">{b / 1e6:.2f} Mb</text>')
    out.append(f'<circle cx="{x0 + 190}" cy="{h - 14}" r="4" fill="#E41A1C"/><text x="{x0 + 198}" y="{h - 10}" font-size="11" fill="#333">Opened with R1881</text>'
               f'<circle cx="{x0 + 320}" cy="{h - 14}" r="4" fill="#1F78B4"/><text x="{x0 + 328}" y="{h - 10}" font-size="11" fill="#333">Closed with R1881</text>')
    out.append('</svg>')
    return ''.join(out)


def plot_window():
    return f'''<div class="sh pwin" id="figure-win" style="width:1000px;height:560px">
  <div class="pstrip"><span class="ib">{ic('previous')}</span><span class="ib">{ic('next')}</span><span class="ptitle grow">Signal at KLK3 · Find changed regions<span class="fa2">5 of 5</span></span><span class="ib">{ic('edit.copy')}</span><span class="ib">{ic('settings')}</span><span class="xb">{ic('close')}</span></div>
  <div class="pbody">
    <div class="pprev"><div class="pp">{paper_figure()}</div><span class="mu sm">Drag the title to move. Drag an edge to resize.</span></div>
    <div class="pset">
      <div class="grp"><b class="sm">Format</b><div class="gbseg" style="align-self:flex-start"><span>PNG</span><span>SVG</span><span class="on">PDF</span></div></div>
      <div class="grp"><b class="sm">Size</b><div class="row2"><div class="fld"><span class="mu sm">Width</span><span class="in">7.00</span></div><div class="fld"><span class="mu sm">Height</span><span class="in">4.50</span></div><span class="unit">in</span></div>
        <div class="fld"><span class="mu sm">Resolution (dpi)</span><span class="in">300</span></div></div>
      <div class="grp"><b class="sm">Save to</b><div class="row2"><div class="fld"><span class="mu sm">Folder</span><span class="in">results/figures</span></div><span class="btn" style="height:26px">Choose…</span></div>
        <div class="fld"><span class="mu sm">File name</span><span class="in">signal-KLK3</span></div></div>
      <span class="mu sm">Save draws this figure again in R from the tracks on lab-server, in the project's colours, at the size picked.</span>
      <span class="grow"></span><span class="savebtn">Save</span>
    </div>
  </div>
</div>'''


# ---------------------------------------------------------------- igv.js, for comparison

def igv_window():
    if IGV_PNG and os.path.exists(IGV_PNG):
        inner = '<div class="webview"><img src="igvjs-capture.png" alt="igv.js 3.8.10 drawing two human ATAC-seq bigWig tracks"></div>'
    else:
        inner = '<div class="webview"></div>'
    bar = f'''<div class="gbbar"><span class="gbfield">{ic("search")}<span>GATA1</span></span><span class="gbpos">chrX:48,762,000–48,806,000</span><span class="mu">44 kb</span>
      <span class="ib sq txt">−</span><span class="ib sq txt">+</span><span class="grow"></span>
      <span class="gbseg"><span class="on">Groups</span><span>Every sample</span></span>
      <span class="btn h23">Save as Figure…</span><span class="ib sq">{ic('more')}</span></div>'''
    return window('igvjs', W, H, f'<div class="gb">{bar}{inner}</div>', TABS_SIGNAL)


figs = [
    figure('gene', 'The Signal tab at a gene', d_gene,
           'Typed KLK3: each group\'s signal on one scale, the open regions, the changed ones (red opened, blue closed) and the genes. '
           'The pointer reads the heights. Below, the changed regions, biggest first. Made-up signal on GRCh38 positions.'),
    figure('step', 'Stepping through the changed regions', d_step,
           'Row 3 picked, Every sample on: the view goes to the region, marks it, and shows each sample under its group. '
           'The arrows or ↑ and ↓ go to the next region.'),
    figure('guide', 'Find changed regions, with the way in', guide_step(),
           'The step keeps a still picture of the signal at the six most changed regions, drawn in R, and gets Show the Signal; '
           'the mark at the end of a row opens the Signal at that region.'),
    figure('figure', 'Save as Figure: R draws the view for a paper', plot_window(),
           'The plot window with the figure R drew of the stretch on screen, in the project\'s colours. Save draws it again at the size picked.'),
    figure('igvjs', 'For comparison: igv.js in the same tab', igv_window(),
           'A real capture of igv.js 3.8.10 with its own bar switched off and Sandhill\'s bar above it: two public human ATAC-seq tracks from ENCODE '
           '(GM12878 ENCFF180ZAY, K562 ENCFF600FDO) at GATA1. Its labels, gear buttons, grips, colours and fonts are its own, and it stays a white page in Dark.'),
]

doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Genome browser: drawings</title>
<style>{CSS}</style>
</head>
<body>
<!-- Drawings for docs/design/done/genome-browser-plan.md. Not a Live page.
     Each mockup is at its real size, Interface size 14, Glass off: dark on
     .sh, light under [data-gx-theme=light]. Open with #<id>-light or
     #<id>-dark to see one drawing alone (how the PNGs beside it are made).
     The signal is made-up human data (LNCaP cells, Vehicle against R1881);
     the gene positions are GRCh38's, to a few hundred bases. -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true">
{"".join(f'<symbol id="i-{k}"{v}' for k, v in SYMS.items())}
</svg>
{"".join(figs)}
<script>
(function () {{
  var m = /^#(.+)-(light|dark)$/.exec(location.hash);
  var theme = m ? m[2] : (/light/.test(location.hash) ? 'light' : 'dark');
  if (theme === 'light') document.documentElement.setAttribute('data-gx-theme', 'light');
  if (m) {{
    document.body.classList.add('solo');
    document.querySelectorAll('figure.drawing').forEach(function (f) {{ if (f.id !== m[1]) f.remove(); }});
  }}
}})();
</script>
</body>
</html>
'''
os.makedirs(os.path.dirname(OUT), exist_ok=True)
open(OUT, 'w').write(doc)
print('wrote', OUT, len(doc))
