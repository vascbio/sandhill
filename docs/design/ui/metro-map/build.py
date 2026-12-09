# Builds docs/design/ui/metro-map/drawings.html, live-map.html and
# metro-map-page.html (from page-template.html): Sandhill mockups for the
# metro map plan (docs/design/metro-map-plan.md).
#
# Run with: /usr/bin/python3 -I build.py <repo> <nf-core-rnaseq_metro_map_animated.svg>
#
# The second argument is nf-core/rnaseq's own map at the commit Sandhill
# pins (f24c6c0e9469d04975d87c3a8bf9020800978782, release 3.28.0),
# docs/images/nf-core-rnaseq_metro_map_animated.svg. It is read as data
# (its manifest, its lines and its labels) and never run or shown as it
# is. The Bulk RNA-seq map below is drawn from it; the Bulk ATAC-seq map
# is placed by hand in this file, since nf-core/atacseq ships no such
# data. Every run shown is made up.
import hashlib, json, math, os, re, sys

REPO = sys.argv[1]
MAP_SVG = sys.argv[2]
HERE = os.path.join(REPO, 'docs/design/ui/metro-map')
MAP_SHA256 = '6552a01a14b19881caf5dd56835bfe1805d5d5d7e5733c93b337d43bcd9a4945'

raw = open(MAP_SVG, 'rb').read()
GOT_SHA = hashlib.sha256(raw).hexdigest()
svg_src = raw.decode('utf-8')

src = open(os.path.join(REPO, 'docs/design/ui/guide-side-columns/drawings.html')).read()
BASE_CSS = src[src.find('<style>') + 7: src.find('</style>')]
BASE_CSS = BASE_CSS[:BASE_CSS.find('/* Option 1')]
SYMS = dict(re.findall(r'<symbol id="i-([^"]+)"(.*?</symbol>)', src, flags=re.S))


def system_icon(name):
    s = open(os.path.join(REPO, 'docs/design/ui/icons/system', name + '.svg')).read()
    inner = s[s.find('>') + 1: s.rfind('</svg>')]
    return ' viewBox="0 0 16 16">' + inner + '</symbol>'


for n in ['fit', 'close', 'step.failed', 'doc.log', 'device.server', 'window.pop-out', 'zoom']:
    SYMS.setdefault(n, system_icon(n))
SYMS['map'] = (' viewBox="0 0 16 16"><g fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">'
               '<path d="M2 4.5h4.2c1.2 0 1.6.5 2.2 1.5l1.2 2c.6 1 1 1.5 2.2 1.5H14"/><path d="M2 11.5h4"/>'
               '<circle cx="4.2" cy="4.5" r="1.3" fill="var(--mid)"/><circle cx="12" cy="9.5" r="1.3" fill="var(--mid)"/><circle cx="4" cy="11.5" r="1.3" fill="var(--mid)"/></g></symbol>')


def ic(name, cls=''):
    return f'<svg class="ic {cls}" aria-hidden="true"><use href="#i-{name}"/></svg>'


SPIN = ('<svg class="spin" viewBox="0 0 16 16" aria-hidden="true"><circle class="t" cx="8" cy="8" r="6"/>'
        '<g class="rot"><circle class="a" cx="8" cy="8" r="6" stroke-dasharray="9.42 37.7" transform="rotate(-90 8 8)"/></g></svg>')

CSS = BASE_CSS + r'''
  /* ---- The metro map (new in this plan) ---- */
  .sh { --busy: #22D3EE; --err: #F87171; --float: #1C1C1C; --fedge: rgba(255,255,255,.12); --track: rgba(250,250,250,.14);
    --dim: rgba(250,250,250,.11); --dimst: rgba(250,250,250,.22); --sec: rgba(250,250,250,.045); --secl: rgba(250,250,250,.09);
    --seclab: rgba(250,250,250,.62); --stw: rgba(250,250,250,.45); --l0: #34C57E; --l1: #6FB1F0; --dotfill: #FFFFFF; }
  [data-gx-theme=light] .sh { --busy: #06B6D4; --err: #EF4444; --float: #FFFFFF; --fedge: rgba(0,0,0,.10); --track: rgba(10,10,10,.12);
    --dim: rgba(10,10,10,.10); --dimst: rgba(10,10,10,.22); --sec: rgba(10,10,10,.035); --secl: rgba(10,10,10,.08);
    --seclab: rgba(10,10,10,.58); --stw: rgba(10,10,10,.42); --l0: #2DB572; --l1: #4A90D9; --dotfill: #FFFFFF; }
  .spin { width: 12px; height: 12px; display: block; flex: none; overflow: hidden; }
  .spin circle { fill: none; stroke: var(--busy); stroke-width: 2; }
  .spin circle.t { opacity: .25; }
  .spin circle.a { stroke-linecap: round; }
  .spin .rot { transform-origin: 8px 8px; }
  .live .spin .rot { animation: sh-spin 1s linear infinite; }
  @keyframes sh-spin { to { transform: rotate(360deg); } }
  .err { color: var(--err); display: inline-flex; }
  .num { font-variant-numeric: tabular-nums; }
  .topl { font-weight: 600; font-size: 13px; line-height: 18px; }
  .subl { color: var(--gmu); }
  .pbar { width: 480px; max-width: 100%; height: 4px; border-radius: 2px; background: var(--track); overflow: hidden; display: block; margin-top: 2px; }
  .pbar i { display: block; height: 100%; border-radius: 2px; background: var(--acc); }
  .okl { display: flex; gap: 4px; align-items: center; }
  .mapbox { border: 1px solid var(--line); border-radius: 6px; background: var(--panel); overflow: hidden; align-self: flex-start; }
  .mapbox svg.mm { display: block; }
  .mapfoot { height: 27px; display: flex; align-items: center; gap: 12px; padding: 0 8px; border-top: 1px solid var(--line); white-space: nowrap; color: var(--gmu); }
  .mapfoot .lg { display: inline-flex; align-items: center; gap: 5px; }
  .mapfoot .lg svg { display: block; }
  .mm text { font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", sans-serif; }
  .mm .secb { fill: var(--sec); stroke: var(--secl); stroke-width: 1; }
  .mm .secb.off { fill: none; stroke-dasharray: 3 3; }
  .mm .secl { fill: var(--seclab); font-weight: 600; }
  .mm .secl.off { fill: var(--dimst); }
  .mm .ln { fill: none; stroke-linecap: round; stroke-linejoin: round; }
  .mm .ln.dim { stroke: var(--dim); }
  .mm .ln.ahead { opacity: .36; }
  .mm .stn { fill: var(--panel); stroke: var(--stw); stroke-width: 1.25; }
  .mm .stn.off { stroke: var(--dimst); stroke-width: 1; }
  .mm .stn.run { stroke: var(--busy); stroke-width: 1.75; }
  .mm .stn.part, .mm .stn.done { stroke: var(--ok); }
  .mm .stn.reuse { stroke: var(--ok); }
  .mm .stn.fail { stroke: var(--err); fill: var(--err); }
  .mm .fill { fill: var(--ok); }
  .mm .fill.reuse { opacity: .42; }
  .mm .halo { fill: none; stroke: var(--err); stroke-width: 2; opacity: .38; }
  .mm .dot { fill: var(--dotfill); stroke: var(--busy); stroke-width: 1.75; }
  .mm .lab { fill: var(--text); font-weight: 500; }
  .mm .lab.wait { fill: var(--gmu); font-weight: 400; }
  .mm .lab.off { fill: var(--dimst); font-weight: 400; }
  .mm .lab.fail { fill: var(--err); font-weight: 600; }
  .mm .lab .n { fill: var(--gmu); font-weight: 400; font-variant-numeric: tabular-nums; }
  .mm .doc { fill: var(--panel); stroke: var(--stw); stroke-width: 1; stroke-linejoin: round; }
  .mm .doc.off { stroke: var(--dimst); }
  .mm .doct { fill: var(--gmu); font-weight: 600; }
  .mm .sel { fill: none; stroke: var(--acc); stroke-width: 1.5; }
  .tblx { border: 1px solid var(--line); border-radius: 6px; overflow: hidden; align-self: flex-start; font-size: 12px; }
  .tr { height: 28px; display: flex; align-items: center; padding: 0 8px; border-bottom: 1px solid var(--line); white-space: nowrap; }
  .tr:last-child { border-bottom: 0; }
  .tr.h { background: var(--ink6); font-weight: 600; }
  .tr.odd { background: rgba(128,128,128,.035); }
  .tr > span { flex: none; padding-right: 6px; overflow: hidden; text-overflow: ellipsis; display: inline-flex; align-items: center; gap: 4px; }
  .tr > span.r { justify-content: flex-end; font-variant-numeric: tabular-nums; }
  .failbox { display: flex; flex-direction: column; gap: 4px; max-width: 640px; }
  .failbox .m { display: flex; gap: 4px; align-items: flex-start; }
  .failbox .m > span:first-child { margin-top: 2px; }
  .failbox .bts { display: flex; gap: 6px; padding-left: 16px; }
  .fold { display: flex; align-items: center; gap: 4px; font-weight: 600; }
  .fold svg { color: var(--mu); }
  .mapbar { height: 34px; flex: none; display: flex; align-items: center; gap: 8px; padding: 0 8px 0 12px; border-bottom: 1px solid var(--line); white-space: nowrap; font-size: 13px; }
  .ib.sq { width: 23px; height: 23px; }
  .ib.txt { font-size: 15px; color: var(--text); }
  .btn.h23 { height: 23px; }
  .maptab { flex: 1; min-height: 0; display: flex; flex-direction: column; font-size: 12px; line-height: 16px; }
  .mapstage { position: relative; flex: none; background: var(--panel); border-bottom: 1px solid var(--line); }
  .pop { position: absolute; width: 296px; border-radius: 12px; background: var(--float); border: 1px solid var(--fedge); box-shadow: 0 10px 30px rgba(0,0,0,.22), 0 2px 6px rgba(0,0,0,.10); padding: 8px 0 6px; z-index: 4; font-size: 12px; line-height: 16px; }
  .pop .ph2 { padding: 2px 12px 6px; display: flex; flex-direction: column; gap: 1px; }
  .pop .ph2 b { font-size: 13px; }
  .pop .ph2 span { color: var(--gmu); }
  .pop .pr { height: 24px; display: flex; align-items: center; gap: 6px; padding: 0 8px 0 12px; white-space: nowrap; }
  .pop .pr .nm { width: 78px; flex: none; }
  .pop .pr .stt { flex: 1; min-width: 0; display: inline-flex; align-items: center; gap: 4px; color: var(--gmu); }
  .pop .pr .tm { color: var(--gmu); font-variant-numeric: tabular-nums; }
  .pop .pr .btn { height: 19px; font-size: 12px; }
  .pop .sepl { height: 1px; background: var(--fedge); margin: 4px 0; }
  .maptab .under { flex: 1; min-height: 0; padding: 8px 12px; display: flex; flex-direction: column; gap: 6px; overflow: hidden; }
  .sheet { padding: 12px 16px 14px; background: var(--mid); border-radius: 12px; width: 800px; display: flex; flex-direction: column; gap: 8px; font-size: 12px; line-height: 16px; position: relative; }
  .sheet .rowx { display: flex; gap: 0; }
  .sheet .it { width: 130px; padding-right: 14px; flex: none; display: flex; flex-direction: column; gap: 4px; align-items: flex-start; }
  .sheet .it span { color: var(--gmu); }
  .sheet .it b { font-weight: 600; }
  .picbox { border: 1px solid var(--line); border-radius: 6px; overflow: hidden; align-self: flex-start; position: relative; line-height: 0; }
  .picbox img { display: block; }
  .picbox img.l { display: none; } [data-gx-theme=light] .picbox img.l { display: block; } [data-gx-theme=light] .picbox img.d { display: none; }
  .picbox svg { position: absolute; left: 0; top: 0; }
  .narrow { background: var(--mid); border-radius: 12px; padding: 8px 12px; display: flex; flex-direction: column; gap: 6px; font-size: 12px; line-height: 16px; }
'''

# ---------------------------------------------------------------- nf-core's map, read as data


def pts_of(d):
    return [float(v) for v in re.findall(r'-?\d+\.?\d*', d)]


def read_rnaseq():
    man = json.loads(re.search(r'<metadata id="diagram-manifest"[^>]*><!\[CDATA\[(.*?)\]\]></metadata>', svg_src, re.S).group(1))
    nodes = {n['id']: dict(n) for n in man['nodes']}
    secs = []
    for m in re.finditer(r'<rect x="([\d.]+)" y="([\d.]+)" width="([\d.]+)" height="([\d.]+)"[^>]*class="nf-metro-section-box" data-section-id="(\w+)"', svg_src):
        x, y, w, h, sid = m.groups()
        label = next(r['label'] for r in man['regions'] if r['id'] == sid)
        secs.append(dict(id=sid, x=float(x), y=float(y), w=float(w), h=float(h), label=label))
    pieces = []
    for m in re.finditer(r'<path d="([^"]+)"[^>]*data-line-id="(\w+)"', svg_src):
        d, line = m.groups()
        p = pts_of(d)
        pieces.append(dict(d=d, line=line, p0=(p[0], p[1]), p1=(p[-2], p[-1])))
    labels = {}
    for m in re.finditer(r'<text x="([\d.]+)" y="([\d.]+)"[^>]*text-anchor="(\w+)" dominant-baseline="(\w+)" data-station-id="(\w+)"[^>]*>([^<]*)<', svg_src):
        x, y, anchor, base, sid, text = m.groups()
        labels[sid] = dict(x=float(x), y=float(y), anchor=anchor, base=base, text=text.replace('&amp;', '&'))
    return dict(nodes=nodes, secs=secs, pieces=pieces, labels=labels, title='nf-core/rnaseq 3.28.0',
                crop=(14, 38, 1977, 692), files={'fastq_in': 'FASTQ', 'report_final': 'HTML', 'report_quant': 'HTML', 'report_bowtie2': 'HTML'},
                file_side={'fastq_in': -1, 'report_final': -1, 'report_quant': 1, 'report_bowtie2': 1},
                lines={'star_salmon': 'var(--l0)'}, legend_at=(30, 520))


def node_at(m, pt, tol=0.6):
    for n in m['nodes'].values():
        if abs(n['x'] - pt[0]) <= n['w'] / 2 + tol and abs(n['y'] - pt[1]) <= n['h'] / 2 + tol:
            return n['id']
    return None


def chains(m, line, route):
    """For one line: the pieces from each stop of the route to the next,
    through the stations the run passes and the joins between sections."""
    on = {sid for sid, _ in route}
    mine = []
    for p in m['pieces']:
        if p['line'] != line:
            continue
        a, b = node_at(m, p['p0']), node_at(m, p['p1'])
        if (a and a not in on) or (b and b not in on):
            continue
        mine.append(dict(p, a=a, b=b))
    out = {}
    used = set()
    prev = None
    for sid, kind in route:
        if kind != 'stop':
            continue
        if prev is not None:
            # walk from prev to sid
            run, at_node, at_pt, guard = [], prev, None, 0
            while guard < 60:
                guard += 1
                nxt = None
                for i, p in enumerate(mine):
                    if i in used:
                        continue
                    if (at_node and p['a'] == at_node) or (at_pt and not p['a'] and abs(p['p0'][0] - at_pt[0]) < .6 and abs(p['p0'][1] - at_pt[1]) < .6):
                        nxt = i
                        break
                if nxt is None:
                    break
                used.add(nxt)
                p = mine[nxt]
                run.append(p)
                if p['b'] == sid:
                    break
                at_node, at_pt = (p['b'], None) if p['b'] else (None, p['p1'])
            out[sid] = run
        prev = sid
    return out, [p for i, p in enumerate(mine) if i in used]


def flatten(d):
    """A path's points, its curves in short straight steps."""
    toks = re.findall(r'[MLQ]|-?\d+\.?\d*', d)
    pts, i, cur = [], 0, None
    while i < len(toks):
        c = toks[i]
        if c == 'M' or c == 'L':
            cur = (float(toks[i + 1]), float(toks[i + 2]))
            pts.append(cur)
            i += 3
        elif c == 'Q':
            c1 = (float(toks[i + 1]), float(toks[i + 2]))
            e = (float(toks[i + 3]), float(toks[i + 4]))
            for k in range(1, 9):
                t = k / 8
                pts.append(((1 - t) ** 2 * cur[0] + 2 * (1 - t) * t * c1[0] + t * t * e[0],
                            (1 - t) ** 2 * cur[1] + 2 * (1 - t) * t * c1[1] + t * t * e[1]))
            cur = e
            i += 5
        else:
            i += 1
    return pts


def along(points, share):
    seg = [math.dist(points[i], points[i + 1]) for i in range(len(points) - 1)]
    want = sum(seg) * share
    for i, s in enumerate(seg):
        if want <= s or i == len(seg) - 1:
            t = 0 if s == 0 else min(1, want / s)
            return (points[i][0] + (points[i + 1][0] - points[i][0]) * t, points[i][1] + (points[i + 1][1] - points[i][1]) * t)
        want -= s
    return points[-1]


# ---------------------------------------------------------------- the Bulk ATAC-seq map, placed by hand

def rounded(points, r=10):
    """A line through the points with rounded corners, in nf-core's M/L/Q form."""
    d = f'M{points[0][0]:.1f},{points[0][1]:.1f}'
    for i in range(1, len(points) - 1):
        p0, p1, p2 = points[i - 1], points[i], points[i + 1]
        l1, l2 = math.dist(p0, p1), math.dist(p1, p2)
        rr = min(r, l1 / 2, l2 / 2)
        a = (p1[0] + (p0[0] - p1[0]) * rr / l1, p1[1] + (p0[1] - p1[1]) * rr / l1)
        b = (p1[0] + (p2[0] - p1[0]) * rr / l2, p1[1] + (p2[1] - p1[1]) * rr / l2)
        d += f' L{a[0]:.1f},{a[1]:.1f} Q{p1[0]:.1f},{p1[1]:.1f},{b[0]:.1f},{b[1]:.1f}'
    d += f' L{points[-1][0]:.1f},{points[-1][1]:.1f}'
    return d


def make_atac():
    Y1, Y2 = 132, 348
    st = [  # id, label, x, y, lines, label side (+1 below, -1 above), region
        ('fastq_in', 'fastq_in', 70, Y1, 'L', 0, 'pre'), ('fastqc', 'FastQC', 140, Y1, 'L', -1, 'pre'), ('trim', 'Trim Galore!', 210, Y1, 'L', 1, 'pre'),
        ('bowtie2', 'Bowtie2', 400, 82, 'x', -1, 'align'), ('bwa', 'BWA', 400, Y1, 'L', -1, 'align'), ('chromap', 'Chromap', 400, 182, 'x', 1, 'align'),
        ('star', 'STAR', 400, 222, 'x', 1, 'align'), ('merge', 'Picard', 570, Y1, 'L', -1, 'align'), ('filter', 'Filtering', 640, Y1, 'LR', 1, 'align'),
        ('metrics', 'Picard metrics', 790, Y1, 'L', -1, 'alqc'), ('preseq', 'Preseq', 880, Y1, 'L', 1, 'alqc'),
        ('bigwig', 'bigWig tracks', 1030, Y1, 'LR', -1, 'tracks'), ('deeptools', 'deepTools', 1110, Y1, 'L', 1, 'tracks'),
        ('macs3', 'MACS3', 1110, Y2, 'LR', -1, 'peaks'), ('homer', 'HOMER', 1030, Y2, 'LR', 1, 'peaks'), ('ataqv', 'ataqv', 950, Y2, 'L', -1, 'peaks'),
        ('consensus', 'Shared regions', 790, Y2, 'LR', 1, 'peaks'), ('featurecounts', 'featureCounts', 690, Y2, 'LR', -1, 'peaks'),
        ('deseq2', 'DESeq2', 600, Y2, 'LR', 1, 'peaks'),
        ('igv', 'IGV session', 440, Y2, 'L', -1, 'report'), ('multiqc', 'MultiQC', 360, Y2, 'L', 1, 'report'), ('report', 'report', 290, Y2, 'L', 0, 'report'),
    ]
    nodes, labels = {}, {}
    for sid, label, x, y, lines, side, region in st:
        both = lines == 'LR'
        nodes[sid] = dict(id=sid, label=label, x=x, y=y + (3 if both else 0), w=10, h=18 if both else 12, rx=5, region=region,
                          groups=['lib', 'rep'] if both else (['lib'] if lines == 'L' else ['other']))
        if side:
            labels[sid] = dict(x=x, y=y + (22 if side > 0 else -16), anchor='middle', base='hanging' if side > 0 else 'auto', text=label)
    secs = [dict(id='pre', x=28, y=56, w=226, h=200, label='Pre-processing'), dict(id='align', x=290, y=56, w=400, h=200, label='Alignment and filtering'),
            dict(id='alqc', x=726, y=56, w=212, h=200, label='Alignment quality'), dict(id='tracks', x=974, y=56, w=246, h=200, label='Tracks'),
            dict(id='peaks', x=540, y=292, w=680, h=118, label='Peaks, shared regions and counts'), dict(id='report', x=246, y=292, w=258, h=118, label='Report')]
    pieces = []

    def add(line, pts, r=10):
        d = rounded(pts, r) if len(pts) > 2 else f'M{pts[0][0]:.1f},{pts[0][1]:.1f} L{pts[1][0]:.1f},{pts[1][1]:.1f}'
        pieces.append(dict(d=d, line=line, p0=pts[0], p1=pts[-1]))

    lib = ['fastq_in', 'fastqc', 'trim']
    for a, b in zip(lib, lib[1:]):
        add('lib', [(nodes[a]['x'], Y1), (nodes[b]['x'], Y1)])
    for sid, line in [('bowtie2', 'other'), ('bwa', 'lib'), ('chromap', 'other'), ('star', 'other')]:
        y = nodes[sid]['y']
        if y == Y1:
            add(line, [(210, Y1), (400, Y1)])
            add(line, [(400, Y1), (570, Y1)])
        else:
            add(line, [(210, Y1), (300, Y1), (340, y), (400, y)], 14)
            add(line, [(400, y), (460, y), (500, Y1), (570, Y1)], 14)
    for a, b in [('merge', 'filter'), ('filter', 'metrics'), ('metrics', 'preseq'), ('preseq', 'bigwig'), ('bigwig', 'deeptools')]:
        add('lib', [(nodes[a]['x'], Y1), (nodes[b]['x'], Y1)])
    add('lib', [(1110, Y1), (1186, Y1), (1186, Y2), (1110, Y2)], 16)
    for a, b in [('macs3', 'homer'), ('homer', 'ataqv'), ('ataqv', 'consensus'), ('consensus', 'featurecounts'), ('featurecounts', 'deseq2'),
                 ('deseq2', 'igv'), ('igv', 'multiqc'), ('multiqc', 'report')]:
        add('lib', [(nodes[a]['x'], Y2), (nodes[b]['x'], Y2)])
    o = 6  # the groups' line runs beside the samples' line
    add('rep', [(640, Y1 + o), (1030, Y1 + o)])
    add('rep', [(1030, Y1 + o), (1178, Y1 + o), (1178, Y2 + o), (1110, Y2 + o)], 12)
    add('rep', [(1110, Y2 + o), (1030, Y2 + o)])
    add('rep', [(1030, Y2 + o), (790, Y2 + o)])
    add('rep', [(790, Y2 + o), (690, Y2 + o)])
    add('rep', [(690, Y2 + o), (600, Y2 + o)])
    return dict(nodes=nodes, secs=secs, pieces=pieces, labels=labels, title='nf-core/atacseq 2.2.0dev', crop=(18, 28, 1230, 420),
                files={'fastq_in': 'FASTQ', 'report': 'HTML'}, file_side={'fastq_in': -1, 'report': -1},
                lines={'lib': 'var(--l0)', 'rep': 'var(--l1)'}, legend_at=None)


# ---------------------------------------------------------------- drawing a map

def tr_d(d, f):
    toks = re.findall(r'[MLQ]|-?\d+\.?\d*', d)
    out, nums = [], []
    for t in toks:
        if t in 'MLQ':
            out.append(t)
        else:
            nums.append(float(t))
            if len(nums) == 2:
                x, y = f(nums[0], nums[1])
                out.append(f'{x:.1f},{y:.1f}')
                nums = []
    return ' '.join(out)


def tw(text, fs, bold=False):
    wide = sum(1.25 if c in 'MWm' else (.45 if c in 'il.!1 ,/' else (.78 if c.isupper() else 1)) for c in text)
    return wide * fs * (.56 if bold else .53)


_clip = [0]


def metro(m, runs, states, width, live=False, all_labels=False, fs=12, pad=8, select=None, stopped=False):
    """The map as Sandhill draws it. runs: (line, route) for each line the
    run takes; states: station -> (kind, done, total). Returns (svg, height, place)
    where place(station) is its point on the picture."""
    x0, y0, x1, y1 = m['crop']
    s = (width - 2 * pad) / (x1 - x0)
    H = (y1 - y0) * s + 2 * pad
    f = lambda x, y: ((x - x0) * s + pad, (y - y0) * s + pad)
    lw = max(1.6, 3 * s)
    o = []
    stops, on_route, route_pieces, into = {}, set(), [], {}
    for line, route in runs:
        ch, used = chains(m, line, route)
        for sid, kind in route:
            on_route.add(sid)
            if kind == 'stop':
                stops[sid] = True
        for sid, run in ch.items():
            into.setdefault(sid, []).append((line, run))
        route_pieces += [id(p) for p in used]
        for p in used:
            p['_on'] = True
    used_secs = {m['nodes'][sid]['region'] for sid in stops}
    # sections
    for sec in m['secs']:
        x, y = f(sec['x'], sec['y'])
        off = '' if sec['id'] in used_secs else ' off'
        o.append(f'<rect class="secb{off}" x="{x:.1f}" y="{y:.1f}" width="{sec["w"] * s:.1f}" height="{sec["h"] * s:.1f}" rx="6"/>')
        sfs = max(10, min(13, 16 * s + 3))
        o.append(f'<text class="secl{off}" x="{x + 2:.1f}" y="{y - 5:.1f}" font-size="{sfs:.1f}">{sec["label"].replace("&", "&amp;")}</text>')
    # the routes this run doesn't take
    for p in m['pieces']:
        if not p.get('_on'):
            o.append(f'<path class="ln dim" d="{tr_d(p["d"], f)}" stroke-width="{lw * .8:.2f}"/>')
    # this run's lines: faint ahead, solid once the stop they lead into has work done
    dots = []
    for sid, lst in into.items():
        kind, done, total = states.get(sid, ('wait', 0, 0))
        for line, run in lst:
            solid = kind in ('done', 'reuse', 'part', 'fail') or (kind == 'run' and done > 0)
            d = ' '.join(tr_d(p['d'], f) for p in run)
            o.append(f'<path class="ln{"" if solid else " ahead"}" d="{d}" stroke="{m["lines"][line]}" stroke-width="{lw:.2f}"/>')
            if kind == 'run' and not stopped and line == runs[0][0]:
                pts = []
                for p in run:
                    pts += [f(*q) for q in flatten(p['d'])]
                dots.append((pts, d, sid))
    for p in m['pieces']:
        p.pop('_on', None)
    # stations
    place = {}
    for sid, n in m['nodes'].items():
        cx, cy = f(n['x'], n['y'])
        w, h = max(n['w'] * s, 6), max(n['h'] * s, 8)
        rx = min(w, h) / 2
        place[sid] = (cx, cy, w, h)
        x, y = cx - w / 2, cy - h / 2
        if sid in m['files']:
            side = m['file_side'][sid]
            dw, dh = max(11, 28 * s), max(13, 32 * s)
            dx = cx + side * (w / 2 + 3) - (dw if side < 0 else 0)
            dy = cy - dh / 2
            c = dw * .3
            off = '' if sid in on_route else ' off'
            o.append(f'<path class="doc{off}" d="M{dx:.1f},{dy:.1f} h{dw - c:.1f} l{c:.1f},{c:.1f} v{dh - c:.1f} h{-dw:.1f} z"/>')
            if s >= .6 and sid in on_route:
                o.append(f'<text class="doct" x="{dx + dw / 2:.1f}" y="{dy + dh * .68:.1f}" text-anchor="middle" font-size="{6.4 * s + .8:.1f}">{m["files"][sid]}</text>')
        if sid not in stops:
            o.append(f'<rect class="stn off" x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" rx="{rx:.1f}"/>')
            continue
        kind, done, total = states.get(sid, ('wait', 0, 0))
        if stopped and kind == 'run':
            kind = 'part' if done else 'wait'
        if kind == 'fail':
            o.append(f'<rect class="halo" x="{x - 3.5:.1f}" y="{y - 3.5:.1f}" width="{w + 7:.1f}" height="{h + 7:.1f}" rx="{rx + 3.5:.1f}"/>')
        o.append(f'<rect class="stn {kind}" x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" rx="{rx:.1f}"/>')
        share = 1 if kind in ('done', 'reuse') else (done / total if total and kind in ('run', 'part') else 0)
        if share > 0 and kind != 'fail':
            _clip[0] += 1
            cid = f'c{_clip[0]}'
            ins = .9
            o.append(f'<clipPath id="{cid}"><rect x="{x + ins:.1f}" y="{y + ins:.1f}" width="{w - 2 * ins:.1f}" height="{h - 2 * ins:.1f}" rx="{max(0, rx - ins):.1f}"/></clipPath>')
            fh = (h - 2 * ins) * share
            o.append(f'<rect class="fill{" reuse" if kind == "reuse" else ""}" clip-path="url(#{cid})" x="{x:.1f}" y="{y + h - ins - fh:.1f}" width="{w:.1f}" height="{fh + 1:.1f}"/>')
        if select == sid:
            o.append(f'<rect class="sel" x="{x - 4:.1f}" y="{y - 4:.1f}" width="{w + 8:.1f}" height="{h + 8:.1f}" rx="{rx + 4:.1f}"/>')
    # the travelling dots: one for each running stop, on the stretch that leads into it
    for pts, d, sid in dots:
        px, py = along(pts, .62)
        r = max(2.4, 3 * s + .9)
        if live:
            o.append(f'<circle class="dot" r="{r:.1f}"><animateMotion dur="1.6s" repeatCount="indefinite" path="{d}"/></circle>')
        else:
            o.append(f'<circle class="dot" cx="{px:.1f}" cy="{py:.1f}" r="{r:.1f}"/>')
    # labels: failed first, then running, then the rest; one that would cover another is left out
    order = {'fail': 0, 'run': 1, 'part': 2, 'done': 3, 'reuse': 3, 'wait': 4}
    cands = []
    for sid, lb in m['labels'].items():
        n = m['nodes'][sid]
        if sid in stops:
            kind, done, total = states.get(sid, ('wait', 0, 0))
            if stopped and kind == 'run':
                kind = 'part' if done else 'wait'
            cands.append((order[kind], sid, kind, done, total))
        elif all_labels:
            cands.append((9, sid, 'off', 0, 0))
    cands.sort(key=lambda c: (c[0], m['nodes'][c[1]]['x']))
    placed = []
    for _, sid, kind, done, total in cands:
        lb, n = m['labels'][sid], m['nodes'][sid]
        cx, cy, w, h = place[sid]
        text = lb['text']
        count = f' {done}/{total}' if kind in ('run', 'part') and total > 1 and done else ''
        if kind == 'fail':
            count = ' failed'
        width_ = tw(text, fs, True) + tw(count, fs)
        if lb['anchor'] == 'end':
            bx1 = cx - w / 2 - 5
            bx0, by0 = bx1 - width_, cy - fs * .6
            tx, ty, anchor = bx1, cy + fs * .36, 'end'
        else:
            gap = max(abs(lb['y'] - n['y']) * s - (0 if lb['base'] == 'auto' else 0), h / 2 + 4)
            bx0 = cx - width_ / 2
            if lb['base'] == 'auto':
                by0 = cy - gap - fs * .95
                ty = cy - gap - fs * .12
            else:
                by0 = cy + gap - fs * .05
                ty = cy + gap + fs * .82
            tx, anchor = cx, 'middle'
        box = (bx0 - 3, by0, bx0 + width_ + 3, by0 + fs * 1.1)
        if any(not (box[2] < b[0] or box[0] > b[2] or box[3] < b[1] or box[1] > b[3]) for b in placed):
            continue
        if box[0] < 1 or box[2] > width - 1:
            continue
        placed.append(box)
        cls = {'fail': 'fail', 'wait': 'wait', 'off': 'off'}.get(kind, '')
        extra = f'<tspan class="n">{count}</tspan>' if count and kind != 'fail' else (count if count else '')
        o.append(f'<text class="lab {cls}" x="{tx:.1f}" y="{ty:.1f}" text-anchor="{anchor}" font-size="{fs}">{text.replace("&", "&amp;")}{extra}</text>')
    return f'<svg class="mm" width="{width:.0f}" height="{H:.0f}" viewBox="0 0 {width:.0f} {H:.0f}">{"".join(o)}</svg>', H, place


def glyph(kind, share=0.0):
    """A station as the legend shows it."""
    w, h = 7, 14
    o = []
    if kind == 'fail':
        o.append(f'<rect class="halo" x="0.5" y="0.5" width="{w + 6}" height="{h + 6}" rx="6.5"/>')
    o.append(f'<rect class="stn {kind}" x="3.5" y="3.5" width="{w}" height="{h}" rx="3.5"/>')
    sh = 1 if kind in ('done', 'reuse') else share
    if sh and kind != 'fail':
        _clip[0] += 1
        cid = f'c{_clip[0]}'
        o.append(f'<clipPath id="{cid}"><rect x="4.4" y="4.4" width="{w - 1.8}" height="{h - 1.8}" rx="2.6"/></clipPath>')
        fh = (h - 1.8) * sh
        o.append(f'<rect class="fill{" reuse" if kind == "reuse" else ""}" clip-path="url(#{cid})" x="3.5" y="{3.5 + h - .9 - fh:.1f}" width="{w}" height="{fh + 1:.1f}"/>')
    return f'<svg class="mm" width="14" height="21" viewBox="0 0 14 21">{"".join(o)}</svg>'


def legend(reused=False, failed=False):
    items = [('done', 0, 'Done'), ('run', .6, 'Running'), ('wait', 0, 'Waiting')]
    if reused:
        items.insert(1, ('reuse', 0, 'Reused'))
    if failed:
        items.append(('fail', 0, 'Failed'))
    items.append(('off', 0, 'Not in this run'))
    return ''.join(f'<span class="lg">{glyph(k, sh)}<span>{name}</span></span>' for k, sh, name in items)


# ---------------------------------------------------------------- the runs (made up)

RNA = read_rnaseq()
ATAC = make_atac()

RNA_ROUTE = [('fastq_in', 'stop'), ('cat_fastq', 'stop'), ('fastqc_raw', 'stop'), ('umi_tools_extract', 'pass'), ('trimgalore', 'stop'),
             ('fastqc_trimmed', 'pass'), ('bbsplit', 'pass'), ('ribodetector', 'pass'), ('fastqc_filtered', 'pass'), ('infer_strandedness', 'stop'),
             ('star', 'stop'), ('umi_tools_dedup', 'pass'), ('salmon_quant', 'stop'), ('tximport_ga', 'stop'), ('summarized_exp_ga', 'stop'),
             ('picard', 'stop'), ('bedtools', 'stop'), ('bedgraph', 'stop'), ('stringtie', 'stop'), ('rseqc', 'stop'), ('preseq', 'pass'),
             ('qualimap', 'stop'), ('dupradar', 'stop'), ('featurecounts', 'stop'), ('deseq2_pca', 'stop'), ('kraken2', 'pass'),
             ('multiqc_final', 'stop'), ('report_final', 'stop')]
RNA_RUNS = [('star_salmon', RNA_ROUTE)]
N = 8
RNA_PART = {'fastq_in': ('done', 8, 8), 'cat_fastq': ('done', 8, 8), 'fastqc_raw': ('done', 8, 8), 'trimgalore': ('done', 8, 8),
            'infer_strandedness': ('done', 8, 8), 'star': ('run', 5, 8), 'salmon_quant': ('run', 4, 8), 'picard': ('run', 3, 8),
            'bedtools': ('part', 3, 8), 'bedgraph': ('run', 2, 8), 'stringtie': ('part', 3, 8), 'rseqc': ('run', 2, 8),
            'qualimap': ('part', 2, 8), 'dupradar': ('part', 2, 8), 'featurecounts': ('run', 2, 8)}
RNA_FAILED = dict({k: ('done', 8, 8) for k in ['fastq_in', 'cat_fastq', 'fastqc_raw', 'trimgalore', 'infer_strandedness']},
                  **{k: ('part', 7, 8) for k in ['salmon_quant', 'picard', 'bedtools', 'bedgraph', 'stringtie', 'rseqc', 'qualimap', 'dupradar', 'featurecounts']},
                  star=('fail', 7, 8))
RNA_RESUMED = dict({k: ('reuse', 8, 8) for k in ['fastq_in', 'cat_fastq', 'fastqc_raw', 'trimgalore', 'infer_strandedness']},
                   **{k: ('part', 7, 8) for k in ['salmon_quant', 'picard', 'bedtools', 'bedgraph', 'stringtie', 'rseqc', 'qualimap', 'dupradar', 'featurecounts']},
                   star=('run', 7, 8))

ATAC_LIB = [('fastq_in', 'stop'), ('fastqc', 'stop'), ('trim', 'stop'), ('bwa', 'stop'), ('merge', 'stop'), ('filter', 'stop'), ('metrics', 'stop'),
            ('preseq', 'pass'), ('bigwig', 'stop'), ('deeptools', 'stop'), ('macs3', 'stop'), ('homer', 'stop'), ('ataqv', 'stop'),
            ('consensus', 'stop'), ('featurecounts', 'stop'), ('deseq2', 'stop'), ('igv', 'stop'), ('multiqc', 'stop'), ('report', 'stop')]
ATAC_REP = [('filter', 'stop'), ('bigwig', 'stop'), ('macs3', 'stop'), ('homer', 'stop'), ('consensus', 'stop'), ('featurecounts', 'stop'), ('deseq2', 'stop')]
ATAC_RUNS = [('lib', ATAC_LIB), ('rep', ATAC_REP)]
ATAC_PART = {'fastq_in': ('done', 6, 6), 'fastqc': ('done', 6, 6), 'trim': ('done', 6, 6), 'bwa': ('run', 3, 6), 'merge': ('run', 2, 6),
             'filter': ('part', 2, 6), 'metrics': ('run', 1, 6), 'bigwig': ('part', 1, 8), 'deeptools': ('run', 0, 6), 'macs3': ('part', 1, 8)}

SAMPLES = ['Control_1', 'Control_2', 'Control_3', 'Control_4', 'TGFb_1', 'TGFb_2', 'TGFb_3', 'TGFb_4']


def state_cell(kind, words):
    if kind == 'ok':
        return f'<span class="ok">{ic("step.done", "s12")}</span>{words}'
    if kind == 'err':
        return f'<span class="err">{ic("step.failed", "s12")}</span>{words}'
    if kind == 'busy':
        return f'{SPIN}{words}'
    return f'<span class="mu">{words}</span>'


def rna_rows(rows, study, stopped=False):
    wn, ws, wr, wa = 168, 252, 90, 73
    out = f'<div class="tr h"><span style="width:{wn}px">Sample</span><span style="width:{ws}px">State</span><span class="r" style="width:{wr}px">Read pairs</span><span class="r" style="width:{wa}px">Aligned</span></div>'
    for i, (name, kind, words, reads, al) in enumerate(rows):
        out += (f'<div class="tr{" odd" if i % 2 else ""}"><span style="width:{wn}px">{name}</span><span style="width:{ws}px">{state_cell(kind, words)}</span>'
                f'<span class="r" style="width:{wr}px">{reads}</span><span class="r" style="width:{wa}px">{al}</span></div>')
    out += f'<div class="tr h"><span style="width:{wn}px">The study</span><span style="width:{ws}px">State</span><span style="width:{wr}px"></span><span style="width:{wa}px"></span></div>'
    for i, (name, kind, words) in enumerate(study):
        out += f'<div class="tr{" odd" if i % 2 else ""}"><span style="width:{wn}px">{name}</span><span style="width:{ws}px">{state_cell(kind, words)}</span><span style="width:{wr}px"></span><span style="width:{wa}px"></span></div>'
    return f'<div class="tblx">{out}</div>'


ROWS_PART = [('Control_1', 'ok', 'Done', '31.2 million', '91.4%'), ('Control_2', 'ok', 'Done', '28.7 million', '90.8%'),
             ('Control_3', 'busy', 'Measuring quality', '', ''), ('Control_4', 'busy', 'Counting', '', ''), ('TGFb_1', 'busy', 'Measuring quality', '', ''),
             ('TGFb_2', 'busy', 'Aligning', '', ''), ('TGFb_3', 'busy', 'Aligning', '', ''), ('TGFb_4', 'wait', 'Waiting', '', '')]
STUDY_WAIT = [('Adding up the counts', 'wait', 'Waiting'), ('Comparing the samples', 'wait', 'Waiting'), ('Making the report', 'wait', 'Waiting')]
ROWS_FAILED = [(n, 'ok', 'Done', r, a) for n, r, a in [('Control_1', '31.2 million', '91.4%'), ('Control_2', '28.7 million', '90.8%'), ('Control_3', '33.0 million', '92.1%'),
                                                       ('Control_4', '29.9 million', '91.0%'), ('TGFb_1', '30.4 million', '90.2%'), ('TGFb_2', '27.5 million', '89.7%')]]
ROWS_FAILED += [('TGFb_3', 'err', 'Failed · out of memory', '', ''), ('TGFb_4', 'ok', 'Done', '32.6 million', '91.8%')]
STUDY_STOPPED = [('Adding up the counts', 'wait', 'Stopped'), ('Comparing the samples', 'wait', 'Stopped'), ('Making the report', 'wait', 'Stopped')]

EXPLAIN = ('nf-core/rnaseq 3.28.0 with nf-core’s default settings: Trim Galore trims each sample’s reads, STAR aligns them to the human genome, '
           'and Salmon counts them from the alignments. It keeps the alignments and measures each library along the genome. Your FASTQ files are only read, never changed.')
EXPLAIN_ATAC = ('nf-core/atacseq 2.2.0dev with nf-core’s defaults and narrow peaks: Trim Galore trims each sample’s reads, BWA aligns them to the human genome, '
                'and MACS3 finds each sample’s peaks. Reads on mitochondrial DNA or in problem regions, duplicates and reads placed in several places are left out first. '
                'Your FASTQ files are only read, never changed.')

# ---------------------------------------------------------------- the window


def titlebar(width, project, tabs, right_side=0):
    mid_w = width - right_side
    bg = f'<i class="md" style="width:{mid_w}px"></i>' + (f'<i class="sd" style="width:{right_side}px"></i>' if right_side else '')
    t = ''.join(f'<span class="ttab{" on" if on else ""}">{ic(icon)}<span>{name}</span>{ic("close", "s12 mu") if x else ""}</span>' for (icon, name, on, x) in tabs)
    return f'''<div class="tb"><div class="tbbg">{bg}</div><div class="lights"><i></i><i></i><i></i></div>
  <span class="tbtn" style="left:78px">{ic('layout.left', 'l16')}</span>
  <div class="tbrow" style="left:112px"><span class="cap proj">{ic('folder')}<b>{project}</b></span>{t}<span class="tplus">{ic('add', 'l12')}</span></div>
  <div class="tbright"><span class="tbtn2">{ic('layout.bottom', 'l16')}</span><span class="tbtn2">{ic('layout.right', 'l16')}</span><span class="tgap"></span><span class="tbtn2">{ic('search', 'l16')}</span><span class="tbtn2">{ic('menu', 'l16')}</span></div>
</div><div class="tbline"></div>'''


CONSOLE = f'''<div class="con"><div class="chead"><span class="ctrk"><span class="on">Console</span><span>Terminal</span><span>Jobs</span></span><span class="grow"></span><span class="kp"><span class="rdot"></span>R 4.5</span><span class="ib">{ic('pane.fold')}</span></div>
  <div class="cin"><span class="pr">&gt;</span><span class="caret"></span></div></div>'''

SIDE = f'''<div class="side" style="width:454px"><div class="itabs"><div class="trk"><span class="on">{ic('chat', 'l16')}</span><span>{ic('viewer', 'l16')}</span><span>{ic('help', 'l16')}</span></div></div>
  <div class="ph"><span class="pn">New conversation</span><span class="ib">{ic('edit.compose')}</span><span class="ib">{ic('history')}</span></div>
  <div class="convo"></div>
  <div class="cbox"><div class="ct">Ask Claude…</div><div class="ca"><span class="ib">{ic('add')}</span><span class="pl">Guide</span><span class="pl"><i class="cring"></i>4%</span><span class="grow"></span><span class="pl model"><i class="mdot"></i>Opus 5.5</span><span class="send">{ic('send', 's12')}</span></div></div>
</div>'''


def window(wid, w, h, body, project, tabs, right=True, live=False):
    right_w = 454 if right else 0
    cols = f'<div class="mid" style="width:{w - right_w}px">{body}{CONSOLE}</div>' + (SIDE if right else '')
    return (f'<div class="sh win{" live" if live else ""}" id="{wid}-win" style="width:{w}px;height:{h}px">{titlebar(w, project, tabs, right_w)}'
            f'<div class="cols" style="height:{h - 39}px">{cols}</div></div>')


def rail(rows):
    rr = ''
    for st, nm, su in rows:
        if st == 'skip':
            mk = '<span class="mk"><i class="ring faint"></i></span>'
        elif st == 'ok':
            mk = f'<span class="mk ok">{ic("step.done")}</span>'
        elif st == 'run':
            mk = f'<span class="mk">{SPIN}</span>'
        elif st == 'err':
            mk = f'<span class="mk err">{ic("step.failed")}</span>'
        else:
            mk = '<span class="mk"><i class="ring"></i></span>'
        on = ' on' if st in ('run', 'err') else ''
        rr += f'<div class="srow{on}{" skip" if st == "skip" else ""}">{mk}<span class="tx"><span class="nm">{nm}</span><span class="su">{su}</span></span></div>'
    return f'<div class="rail" style="width:232px">{rr}</div>'


def rna_rail(count_state, count_line):
    return rail([('skip', '1 Experiment design', 'Skipped: started from the reads'), ('ok', '2 Your reads', '8 samples · 16 files'),
                 (count_state, '3 Count the reads', count_line), ('', '4 Read quality', 'how well each library was sequenced and aligned'),
                 ('', '5 Your samples', 'which sample belongs to which group'), ('', '6 Quality check', 'whether the samples group as expected'),
                 ('', '7 Find changed genes', 'which genes differ between the groups'), ('', '8 Pathways', 'what the changed genes do'),
                 ('', '9 Report', 'figures, tables and methods in one document')])


def map_block(m, runs, states, width, title, route_words, live=False, reused=False, failed=False, stopped=False):
    svg, H, _ = metro(m, runs, states, width, live=live, stopped=stopped)
    return (f'<div class="fold">{ic("chevron.down", "s12")}<span>Map</span></div>'
            f'<div class="mapbox" style="width:{width + 2}px">{svg}<div class="mapfoot">{legend(reused, failed)}<span class="grow"></span>'
            f'<span>{title} · {route_words}</span><span class="btn">Open the Map</span></div></div>')


def guide_page(wid, facts, chips, rail_html, title, inner, foot, project, right=True, live=False, w=1512, h=945):
    chips_html = ''.join(f'<span class="gchip">{ic("table", "s12 mu")}<span>{c}</span></span>' for c in chips)
    body = f'''<div class="guide"><div class="ghead"><span class="facts">{facts}</span><span class="grow"></span>{chips_html}</div>
  <div class="gbody">{rail_html}<div class="gmain"><div class="gscroll"><div class="gin"><div class="gtitle">{title}</div>{inner}</div></div>
    <div class="gfoot">{foot}</div></div></div></div>'''
    return window(wid, w, h, body, project, [('skill', 'Guide', True, False)], right, live)


RUN_FOOT = f'<span class="msg">{SPIN}<span>Full pipeline: 2 of 8 samples done · <span class="num">1h 12m</span> so far</span></span><span class="btn">Show Log</span><span class="btn">Stop</span>'


def rna_running(wid, right, live=False):
    width = 800 if right else 1100
    inner = (f'<div class="prose" style="max-width:680px">{EXPLAIN}</div>'
             f'<div><div class="topl">2 of 8 samples done · 2 aligning · <span class="num">1h 12m</span> so far · about <span class="num">1h 40m</span> left</div><span class="pbar"><i style="width:25%"></i></span></div>'
             f'<div class="okl"><span class="ok">{ic("step.done", "s12")}</span><span>Human reference ready: GENCODE 50, with the STAR index kept on lab-server.</span></div>'
             + map_block(RNA, RNA_RUNS, RNA_PART, width, 'nf-core/rnaseq 3.28.0', 'STAR and Salmon', live=live)
             + rna_rows(ROWS_PART, STUDY_WAIT))
    return guide_page(wid, 'Bulk RNA-seq · human · 8 samples · on lab-server', ['samples.csv'], rna_rail('run', '2 of 8 samples done · 2 aligning'),
                      'Count the reads', inner, RUN_FOOT, 'Fibroblasts TGF-β', right, live)


def rna_failed():
    width = 800
    fail = (f'<div class="failbox"><div class="m"><span class="err">{ic("step.failed", "s12")}</span><span><b>STAR ran out of memory aligning TGFb_3.</b> The server has 64 GB; the pipeline could use 56 GB.</span></div>'
            f'<div class="bts"><span class="btn">Use the Quick Count</span><span class="btn">Show the Step’s Log</span></div></div>')
    inner = (f'<div class="prose" style="max-width:680px">{EXPLAIN}</div>'
             f'<div class="topl">The pipeline stopped. 7 of 8 samples are done.</div>' + fail
             + map_block(RNA, RNA_RUNS, RNA_FAILED, width, 'nf-core/rnaseq 3.28.0', 'STAR and Salmon', failed=True, stopped=True)
             + rna_rows(ROWS_FAILED, STUDY_STOPPED))
    foot = f'<span class="msg"><span class="err">{ic("step.failed")}</span><span>The pipeline stopped after <span class="num">2h 41m</span></span></span><span class="btn">Show Log</span><span class="btn pri">Continue Counting</span>'
    return guide_page('failed', 'Bulk RNA-seq · human · 8 samples · on lab-server', ['samples.csv'], rna_rail('err', 'Stopped. 7 of 8 samples are done.'),
                      'Count the reads', inner, foot, 'Fibroblasts TGF-β')


def atac_running():
    width = 800
    wn, wg, ws, w1, w2, w3 = 128, 96, 196, 96, 128, 76
    rows = [('Vehicle_1', 'Vehicle', 'ok', 'Done', '41.8 million', '29.6 million', '88,412'), ('Vehicle_2', 'Vehicle', 'busy', 'Measuring quality', '39.2 million', '', ''),
            ('Vehicle_3', 'Vehicle', 'busy', 'Filtering', '44.0 million', '', ''), ('R1881_1', 'R1881', 'busy', 'Aligning', '', '', ''),
            ('R1881_2', 'R1881', 'busy', 'Aligning', '', '', ''), ('R1881_3', 'R1881', 'wait', 'Waiting', '', '', '')]
    t = (f'<div class="tr h"><span style="width:{wn}px">Sample</span><span style="width:{wg}px">Group</span><span style="width:{ws}px">State</span>'
         f'<span class="r" style="width:{w1}px">Read pairs</span><span class="r" style="width:{w2}px">Usable fragments</span><span class="r" style="width:{w3}px">Peaks</span></div>')
    for i, (n, g, k, wds, a, b, c) in enumerate(rows):
        t += (f'<div class="tr{" odd" if i % 2 else ""}" style="height:24px"><span style="width:{wn}px">{n}</span><span style="width:{wg}px">{g}</span><span style="width:{ws}px">{state_cell(k, wds)}</span>'
              f'<span class="r" style="width:{w1}px">{a}</span><span class="r" style="width:{w2}px">{b}</span><span class="r" style="width:{w3}px">{c}</span></div>')
    t += f'<div class="tr h"><span style="width:{wn + wg}px">The study</span><span style="width:{ws + w1 + w2 + w3}px">State</span></div>'
    for i, n in enumerate(['One track for each group', 'The regions the samples share', 'Comparing the samples', 'Making the report']):
        t += f'<div class="tr{" odd" if i % 2 else ""}" style="height:24px"><span style="width:{wn + wg}px">{n}</span><span style="width:{ws + w1 + w2 + w3}px"><span class="mu">Waiting</span></span></div>'
    inner = (f'<div class="prose" style="max-width:680px">{EXPLAIN_ATAC}</div>'
             f'<div><div class="topl">1 of 6 samples done · 2 aligning · <span class="num">48m</span> so far</div><span class="pbar"><i style="width:16.7%"></i></span></div>'
             f'<div class="okl"><span class="ok">{ic("step.done", "s12")}</span><span>Human reference ready: GENCODE 50, with the BWA index kept on lab-server.</span></div>'
             + map_block(ATAC, ATAC_RUNS, ATAC_PART, width, 'nf-core/atacseq 2.2.0dev', 'BWA and MACS3, narrow peaks')
             + f'<div class="tblx">{t}</div>')
    r = rail([('skip', '1 Experiment design', 'Skipped: started from the reads'), ('ok', '2 Your reads', '6 samples · 2 groups'),
              ('run', '3 Find the peaks', '1 of 6 samples done · 2 aligning'), ('', '4 Read quality', 'how well each library worked'),
              ('', '5 Your samples', 'which sample belongs to which group'), ('', '6 Quality check', 'whether the samples group as expected'),
              ('', '7 Nearby genes', 'which genes the open regions sit at'), ('', '8 Find changed regions', 'which regions differ between the groups'),
              ('', '9 Motifs', 'which proteins’ DNA words mark the changed regions'), ('', '10 Pathways', 'what the genes near changed regions do'),
              ('', '11 Report', 'figures, tables and methods in one document')])
    foot = f'<span class="msg">{SPIN}<span>Find the peaks: 1 of 6 samples done · <span class="num">48m</span> so far</span></span><span class="btn">Show Log</span><span class="btn">Stop</span>'
    return guide_page('atac', 'Bulk ATAC-seq · human · 6 samples · on lab-server', ['samples.csv'], r, 'Find the peaks', inner, foot, 'LNCaP R1881 ATAC')


def map_tab(live=False):
    W, H = 1512, 945
    width = W
    svg, MH, place = metro(RNA, RNA_RUNS, RNA_PART, width, live=live, all_labels=True, fs=11.5, pad=14, select='star')
    cx, cy, w, h = place['star']
    rows = [('Control_1', 'ok', 'Done', '14m 08s'), ('Control_2', 'ok', 'Done', '13m 21s'), ('Control_3', 'ok', 'Done', '15m 40s'), ('Control_4', 'ok', 'Done', '12m 55s'),
            ('TGFb_1', 'ok', 'Done', '14m 32s'), ('TGFb_2', 'busy', 'Running', '9m 12s'), ('TGFb_3', 'busy', 'Running', '4m 03s'), ('TGFb_4', 'wait', 'Waiting', '')]
    pr = ''.join(f'<div class="pr"><span class="nm">{n}</span><span class="stt">{state_cell(k, wd)}</span><span class="tm">{tm}</span>'
                 + (f'<span class="btn">Log</span>' if k != 'wait' else '<span style="width:38px"></span>') + '</div>' for n, k, wd, tm in rows)
    pop = (f'<div class="pop" style="left:{cx - 24:.0f}px;top:{cy + 22:.0f}px"><div class="ph2"><b>STAR</b><span>Aligns each sample’s reads to the genome. 5 of 8 samples done, 2 running.</span></div>'
           f'<div class="sepl"></div>{pr}</div>')
    # Sandhill's legend where nf-core's own sits: the bottom-left corner
    x0, y0, x1, y1 = RNA['crop']
    s = (width - 28) / (x1 - x0)
    lx, ly = (30 - x0) * s + 14, (500 - y0) * s + 14
    leg_items = [('done', 0, 'Done', 'every sample has finished this step'), ('run', .6, 'Running', 'the fill is the share of samples done; a dot travels in'),
                 ('reuse', 0, 'Reused', 'kept from the run before; not run again'), ('wait', 0, 'Waiting', 'not started yet'),
                 ('fail', 0, 'Failed', 'a sample’s step failed here'), ('off', 0, 'Not in this run', 'other routes and steps these settings skip')]
    leg = ''.join(f'<div style="display:flex;align-items:center;gap:8px;height:22px">{glyph(k, sh)}<b style="font-weight:500;width:96px">{n}</b><span class="mu">{d}</span></div>' for k, sh, n, d in leg_items)
    legbox = f'<div style="position:absolute;left:{lx:.0f}px;top:{ly:.0f}px;font-size:12px;line-height:16px">{leg}</div>'
    bar = (f'<div class="mapbar"><b>nf-core/rnaseq 3.28.0</b><span class="mu">STAR and Salmon · nf-core’s default settings</span><span class="grow"></span>'
           f'{SPIN}<span>2 of 8 samples done · <span class="num">1h 12m</span> so far</span><span style="width:8px"></span>'
           f'<span class="ib sq txt">−</span><span class="ib sq txt">+</span><span class="btn h23">Fit</span></div>')
    under = f'<div class="under">{rna_rows(ROWS_PART, STUDY_WAIT)}</div>'
    body = f'<div class="maptab">{bar}<div class="mapstage" style="height:{MH:.0f}px">{svg}{legbox}{pop}</div>{under}</div>'
    return window('tab', W, H, body, 'Fibroblasts TGF-β', [('skill', 'Guide', False, False), ('map', 'Pipeline map', True, True)], right=False, live=live)


def states_sheet():
    """Each look, enlarged: a short stretch of line into one station."""
    def one(kind, done, total, name, words, line='ahead', dot=False):
        o = []
        solid = '' if line == 'solid' else ' ahead'
        if kind == 'off':
            o.append('<path class="ln dim" d="M4,24 L112,24" stroke-width="3"/>')
        else:
            o.append(f'<path class="ln{solid}" d="M4,24 L112,24" stroke="var(--l0)" stroke-width="3.4"/>')
        x, y, w, h = 76, 8, 12, 32
        if kind == 'fail':
            o.append(f'<rect class="halo" x="{x - 4}" y="{y - 4}" width="{w + 8}" height="{h + 8}" rx="10"/>')
        o.append(f'<rect class="stn {kind}" x="{x}" y="{y}" width="{w}" height="{h}" rx="6"/>')
        share = 1 if kind in ('done', 'reuse') else (done / total if total else 0)
        if share and kind != 'fail':
            _clip[0] += 1
            cid = f'c{_clip[0]}'
            o.append(f'<clipPath id="{cid}"><rect x="{x + 1.2}" y="{y + 1.2}" width="{w - 2.4}" height="{h - 2.4}" rx="4.8"/></clipPath>')
            fh = (h - 2.4) * share
            o.append(f'<rect class="fill{" reuse" if kind == "reuse" else ""}" clip-path="url(#{cid})" x="{x}" y="{y + h - 1.2 - fh:.1f}" width="{w}" height="{fh + 1:.1f}"/>')
        if dot:
            o.append('<circle class="dot" cx="48" cy="24" r="4"/>')
        return f'<div class="it"><svg class="mm" width="120" height="48" viewBox="0 0 120 48">{"".join(o)}</svg><b>{name}</b><span>{words}</span></div>'
    row1 = (one('wait', 0, 8, 'Waiting', 'No sample has started this step.') + one('run', 5, 8, 'Running', '5 of 8 samples done; a dot travels in.', 'solid', True)
            + one('part', 3, 8, 'Part done', '3 of 8 done, none running here now.', 'solid') + one('done', 8, 8, 'Done', 'Every sample finished.', 'solid')
            + one('reuse', 8, 8, 'Reused', 'Kept from the run before.', 'solid') + one('fail', 7, 8, 'Failed', 'A sample’s step failed for good.', 'solid'))
    row2 = (one('off', 0, 0, 'Not in this run', 'Another route, or a step these settings skip.') +
            '<div class="it" style="width:640px;justify-content:flex-end;padding-bottom:2px"><span>With the Mac’s Reduce Motion on, no dot moves: a running station keeps its outline and its fill, and the dot stands still on its stretch.</span></div>')
    return f'<div class="sh sheet" id="states-win"><div class="rowx">{row1}</div><div class="rowx">{row2}</div></div>'


def picture_option():
    """Question 2's other way: nf-core's own picture, with marks on top."""
    width = 800
    x0, y0, x1, y1 = 0, 0, 2028, 708
    s = width / 2028
    H = 708 * s
    o = []
    for sid, kind in RNA_ROUTE:
        if kind != 'stop':
            continue
        n = RNA['nodes'][sid]
        st, done, total = RNA_PART.get(sid, ('wait', 0, 0))
        col = {'done': 'var(--ok)', 'part': 'var(--ok)', 'run': 'var(--busy)', 'wait': 'none', 'fail': 'var(--err)'}[st]
        if col == 'none':
            continue
        w, h = n['w'] * s + 7, n['h'] * s + 7
        o.append(f'<rect x="{n["x"] * s - w / 2:.1f}" y="{n["y"] * s - h / 2:.1f}" width="{w:.1f}" height="{h:.1f}" rx="{min(w, h) / 2:.1f}" fill="none" stroke="{col}" stroke-width="2.2"/>')
    over = f'<svg width="{width}" height="{H:.0f}" viewBox="0 0 {width} {H:.0f}">{"".join(o)}</svg>'
    return (f'<div class="sh narrow" id="picture-win" style="width:826px"><div class="fold">{ic("chevron.down", "s12")}<span>Map</span></div>'
            f'<div class="picbox" style="width:{width + 2}px"><img class="d" src="nfcore-rnaseq-map-dark.png" width="{width}" height="{H:.0f}" alt="">'
            f'<img class="l" src="nfcore-rnaseq-map-light.png" width="{width}" height="{H:.0f}" alt="">{over}</div></div>')


def resumed_crop():
    width = 800
    return (f'<div class="sh narrow" id="resumed-win" style="width:826px"><div><div class="topl">7 of 8 samples done · 1 aligning · <span class="num">6m</span> so far</div>'
            f'<div class="subl">Continued: 78 finished steps were reused.</div><span class="pbar"><i style="width:87.5%"></i></span></div>'
            + map_block(RNA, RNA_RUNS, RNA_RESUMED, width, 'nf-core/rnaseq 3.28.0', 'STAR and Salmon', reused=True) + '</div>')


def narrow_crop():
    return (f'<div class="sh narrow" id="narrow-win" style="width:520px"><div><div class="topl">2 of 8 samples done · 2 aligning · <span class="num">1h 12m</span> so far</div><span class="pbar" style="width:100%"><i style="width:25%"></i></span></div>'
            f'<div style="display:flex;align-items:center;gap:8px"><span class="mu">The map needs a wider window to be read here.</span><span class="btn">Open the Map</span></div>'
            + f'<div style="width:496px;overflow:hidden">{rna_rows(ROWS_PART[:4], [])}</div></div>')


def figure(fid, title, inner, caption):
    return f'<figure class="drawing" id="{fid}"><h2>{title}</h2>{inner}<figcaption>{caption}</figcaption></figure>'


figs = [
    figure('run', 'A Bulk RNA-seq run part way, the AI shown (1512)', rna_running('run', True),
           'Count the reads while nf-core/rnaseq runs: the map sits between the top line and the rows, 800 points wide. '
           'This run’s route is in colour; the routes it doesn’t take and the steps its settings skip are grey. Made-up data.'),
    figure('run-wide', 'The same run, the AI hidden (1512)', rna_running('run-wide', False),
           'With more room the map grows to 1,100 points and more labels fit.'),
    figure('failed', 'A run that stopped: STAR failed for one sample', rna_failed(),
           'The failed station is red with a ring, and its name is always shown. The rest stay as they were when the pipeline stopped.'),
    figure('resumed', 'Continue Counting: the steps kept from the run before', resumed_crop(),
           'Reused stations are paler than ones done in this run; STAR runs again for the one sample.'),
    figure('tab', 'The map in its own tab, a station clicked', map_tab(),
           'Open the Map: every label, Sandhill’s legend where nf-core’s own sits, and a clicked station’s samples with each one’s log.'),
    figure('atac', 'A Bulk ATAC-seq run part way (the map placed by hand for this drawing)', atac_running(),
           'How Find the peaks would look with a map Sandhill writes itself: the samples’ line in green, the groups’ line in blue, the other aligners grey.'),
    figure('states', 'Each station’s look', states_sheet(), 'Enlarged. The fill rises with the share of samples done.'),
    figure('picture', 'For comparison: nf-core’s own picture with marks on top', picture_option(),
           'Question 2’s other way: the release’s picture as it is (every route in colour, its own text and legend), with a ring on each station this run has reached.'),
    figure('narrow', 'A narrow window', narrow_crop(), 'Under 640 points of room the page keeps its rows and offers the map’s own tab.'),
]


def page(title, body, note):
    return f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>{CSS}</style>
</head>
<body>
<!-- {note} -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true">
{"".join(f'<symbol id="i-{k}"{v}' for k, v in SYMS.items())}
</svg>
{body}
<script>
(function () {{
  var m = /^#(.+)-(light|dark)$/.exec(location.hash);
  var theme = m ? m[2] : (/light/.test(location.hash) ? 'light' : 'dark');
  if (theme === 'light') document.documentElement.setAttribute('data-gx-theme', 'light');
  if (m) {{
    document.body.classList.add('solo');
    document.querySelectorAll('figure.drawing').forEach(function (f) {{ if (f.id !== m[1]) f.remove(); }});
    var el = document.querySelector('figure.drawing > div');
    if (el) document.documentElement.setAttribute('data-size', el.offsetWidth + 'x' + el.offsetHeight);
  }}
}})();
</script>
</body>
</html>
'''


NOTE = ('Drawings for docs/design/metro-map-plan.md. Not a Live page. Each mockup is at its real size, Interface size 14, Glass off: '
        'dark on .sh, light under [data-gx-theme=light]. Open with #<id>-light or #<id>-dark to see one drawing alone (how the PNGs beside it are made). '
        'The Bulk RNA-seq map is drawn from nf-core/rnaseq 3.28.0\'s own map (MIT, see NOTICE); the Bulk ATAC-seq map is placed by hand. Every run is made up.')
open(os.path.join(HERE, 'drawings.html'), 'w').write(page('Metro map: drawings', ''.join(figs), NOTE))

# The moving map alone, for the page for Juanjose: dots travel, spinners turn.
svg, MH, _ = metro(RNA, RNA_RUNS, RNA_PART, 1100, live=True)
live_doc = (f'<div class="sh live" id="live-win" style="background:var(--mid);border-radius:12px;box-shadow:inset 0 0 0 1px var(--wedge);padding:10px 12px;width:1126px;display:flex;flex-direction:column;gap:6px;font-size:12px;line-height:16px">'
            f'<div><div class="topl">2 of 8 samples done · 2 aligning · <span class="num">1h 12m</span> so far · about <span class="num">1h 40m</span> left</div><span class="pbar"><i style="width:25%"></i></span></div>'
            f'<div class="mapbox" style="width:1102px">{svg}<div class="mapfoot">{legend()}<span class="grow"></span><span>nf-core/rnaseq 3.28.0 · STAR and Salmon</span><span class="btn">Open the Map</span></div></div></div>')
open(os.path.join(HERE, 'live-map.html'), 'w').write(page('Metro map: the moving map', f'<figure class="drawing" id="live">{live_doc}</figure>',
                                                           'The moving map alone, for metro-map-page.html. Made by build.py.'))
# The page for Juanjose: the template's words, with the moving map and its styles put in.
tpl = open(os.path.join(HERE, 'page-template.html')).read()
mock_css = CSS[CSS.find('/* ---- Sandhill (app/src/look.rs'):]
mock_css = '  ' + mock_css[mock_css.find('.sh {'):]
tpl = tpl.replace('{{CSS}}', mock_css).replace('{{SYMBOLS}}', '').replace('{{LIVE_MAP}}', live_doc)
open(os.path.join(HERE, 'metro-map-page.html'), 'w').write(tpl)
print('map sha256', GOT_SHA, 'as pinned' if GOT_SHA == MAP_SHA256 else 'NOT the pinned file')
print('wrote drawings.html, live-map.html and metro-map-page.html')
