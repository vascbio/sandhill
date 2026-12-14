"""Drawings for the metro map's empty space (docs/design/metro-map-plan.md,
"The empty space, 2026-12-13"): today's maps, and each way of giving them
less empty room, at their real size.

Writes, beside this file:

- drawings.html: every drawing at its real size, dark by default, light
  under [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see
  one drawing alone (how the PNGs are made);
- with --png, <id>-light.png and <id>-dark.png for each drawing (one and a
  half pixels to the point), made by a headless Chromium named in the CHROME
  environment variable, each started with a fresh profile folder under
  PROFILES, a mock keychain and the basic password store;
- with --measure, the empty space of each map and option, printed.

Run it with a plain interpreter: /usr/bin/python3 -I build.py [--png] [--measure]

The maps are drawn from the app's own map files the way
app/src/quick/guided/reads/metro.rs draws them (names and section titles at
look::small(), 12 points, whatever the scale; stations, lines and boxes at
the map's scale), placed the way metro.rs's `fit` and
app/src/panes/pipeline_map.rs's `frame_in` place them. Today's files are
crates/daemon/assets/quick/metro/*.json; maps/ beside this file holds the
layouts nf-metro 2.1.0 drew on 2026-12-13 from the sources beside them
(three and three, and its tighter gaps), converted by
tools/metro-map/convert.py. "Packed" layouts are made here, from nf-metro's,
the way the converter would make them (each box drawn round its stations and
names, the boxes moved closer, the lines between boxes drawn again). The
runs' states are the states of the real runs pictured in phases 3 to 5
(runs/), and the check aid's made-up Bulk RNA-seq run; rooms are those of
today's app at 1,512 and 2,560 points (Files shown, the right column shut).
"""

import json
import math
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UI = os.path.abspath(os.path.join(HERE, '..', '..'))
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..', '..'))

src = open(os.path.join(UI, 'running-indicator', 'drawings.html'), encoding='utf-8').read()
BASE_CSS = src[src.find('<style>') + 7: src.find('</style>')]

SMALL = 12.0   # look::small() at Interface size 14
PAD = 8.0      # metro.rs PAD
MOST = 1100.0  # metro.rs MOST: the widest the page draws a map

# ---- The maps ---------------------------------------------------------------------


def load(path):
    return json.load(open(path, encoding='utf-8'))


def today(name):
    return load(os.path.join(REPO, 'crates/daemon/assets/quick/metro', f'nf-core-{name}.json'))


def drawn(name):
    return load(os.path.join(HERE, 'maps', f'nf-core-{name}.json'))


def quick_map(room=None):
    """The quick count's small map (metro.rs QUICK): six stations on one line,
    or (room given) the same line across `room` points."""
    y = 62.0
    xs = [52.0, 142.0, 262.0, 382.0, 502.0, 592.0]
    sec_w = 608.0
    if room:
        sec_w = room - 2 * PAD - 2 * 10.0
        step = (sec_w - 68.0) / 5
        xs = [18.0 + 34.0 + i * step for i in range(6)]
    names = ['', 'fastp', 'Salmon', 'tximport', 'MultiQC', '']
    ids = ['fastq_in', 'fastp', 'salmon', 'tximport', 'multiqc', 'report']
    stations = []
    for i, (sid, x, nm) in enumerate(zip(ids, xs, names)):
        st = dict(id=sid, x=x, y=y, w=10.0, h=22.0, section='quick')
        if i in (0, 5):
            st['file'] = 'FASTQ' if i == 0 else 'HTML'
        if nm:
            st['name'] = dict(x=x, y=y - 17 if i % 2 == 1 else y + 17, anchor='middle',
                              baseline='auto' if i % 2 == 1 else 'hanging', text=nm)
        stations.append(st)
    stretches = [dict(line='quick', start=ids[i], end=ids[i + 1], d=f'M{xs[i]:.1f},{y:.1f} L{xs[i + 1]:.1f},{y:.1f}')
                 for i in range(5)]
    return dict(sections=[dict(id='quick', label="Sandhill's quick count", x=18.0, y=30.0, w=sec_w, h=64.0)],
                stations=stations, stretches=stretches, max_scale=1.0)


# ---- The runs ---------------------------------------------------------------------


def run_from(name):
    r = load(os.path.join(HERE, 'runs', f'{name}.json'))
    return dict(stations={s['id']: s for s in r['stations']}, lines=[r['line']] + list(r.get('more_lines') or []),
                running=True)


# The check aid's `quick guided-pipeline running` (app/src/quick/checks.rs),
# as docs/design/ui/static-running-mark/build.py draws it.
RNA_ROUTE = [('fastq_in', True), ('cat_fastq', False), ('fastqc_raw', True), ('umi_tools_extract', False),
             ('trimgalore', True), ('fastqc_trimmed', False), ('bbsplit', False), ('ribodetector', False),
             ('fastqc_filtered', False), ('infer_strandedness', True), ('star', True), ('umi_tools_dedup', False),
             ('salmon_quant', True), ('tximport_ga', True), ('summarized_exp_ga', True), ('picard', True),
             ('bedtools', True), ('bedgraph', True), ('stringtie', True), ('rseqc', True), ('preseq', False),
             ('qualimap', True), ('dupradar', True), ('featurecounts', True), ('deseq2_pca', True),
             ('kraken2', False), ('multiqc_final', True), ('report_final', True)]
RNA_AT = {'fastq_in': (8, 0), 'fastqc_raw': (8, 0), 'trimgalore': (8, 0), 'infer_strandedness': (8, 0),
          'star': (5, 2), 'salmon_quant': (4, 1), 'picard': (3, 1), 'bedtools': (3, 0), 'stringtie': (3, 0),
          'bedgraph': (2, 1), 'rseqc': (2, 1), 'qualimap': (2, 0), 'dupradar': (2, 0), 'featurecounts': (2, 0)}
RNA_STUDY = {'tximport_ga', 'summarized_exp_ga', 'deseq2_pca', 'multiqc_final', 'report_final'}


def rna_run():
    st = {}
    for sid, stop in RNA_ROUTE:
        if not stop:
            st[sid] = dict(id=sid, route='pass', state='not_in_run', done=0, total=0)
            continue
        total = 1 if sid in RNA_STUDY else 8
        done, busy = RNA_AT.get(sid, (0, 0))
        state = 'running' if busy else ('done' if done >= total else ('part_done' if done else 'waiting'))
        st[sid] = dict(id=sid, route='stop', state=state, done=done, total=total)
    return dict(stations=st, lines=['star_salmon'], running=True)


def quick_run():
    def s(sid, state, done, total):
        return dict(id=sid, route='stop', state=state, done=done, total=total)
    return dict(stations={'fastq_in': s('fastq_in', 'done', 1, 1), 'fastp': s('fastp', 'running', 5, 8),
                          'salmon': s('salmon', 'running', 4, 8), 'tximport': s('tximport', 'waiting', 0, 1),
                          'multiqc': s('multiqc', 'waiting', 0, 1), 'report': s('report', 'waiting', 0, 1)},
                lines=['quick'], running=True)


# ---- Paths ------------------------------------------------------------------------

NUM = r'-?\d+(?:\.\d+)?(?:e-?\d+)?'


def parse(d):
    """A path of M, L and Q into subpaths: each a start point and its segments
    ('L', end) or ('Q', control, end)."""
    toks = re.findall(r'[MLQ]|' + NUM, d)
    subs, i = [], 0
    while i < len(toks):
        c = toks[i]
        if c == 'M':
            subs.append([(float(toks[i + 1]), float(toks[i + 2]))])
            i += 3
        elif c == 'L':
            subs[-1].append(('L', (float(toks[i + 1]), float(toks[i + 2]))))
            i += 3
        elif c == 'Q':
            subs[-1].append(('Q', (float(toks[i + 1]), float(toks[i + 2])), (float(toks[i + 3]), float(toks[i + 4]))))
            i += 5
        else:
            raise ValueError(d)
    return subs


def points(sub):
    out = [sub[0]]
    for seg in sub[1:]:
        out.append(seg[-1])
    return out


def moved(sub, dx, dy):
    t = lambda p: (p[0] + dx, p[1] + dy)  # noqa: E731
    return [t(sub[0])] + [tuple([seg[0]] + [t(p) for p in seg[1:]]) for seg in sub[1:]]


def write(subs):
    out = []
    for sub in subs:
        out.append(f'M{sub[0][0]:.1f},{sub[0][1]:.1f}')
        for seg in sub[1:]:
            out.append(' '.join([seg[0]] + [f'{p[0]:.1f},{p[1]:.1f}' for p in seg[1:]]).replace(seg[0] + ' ', seg[0], 1))
    return ' '.join(out)


def rounded(pts, r=10.0):
    """An axis-aligned polyline through `pts` with rounded corners."""
    clean = [pts[0]]
    for p in pts[1:]:
        if math.dist(p, clean[-1]) > 0.01:
            clean.append(p)
    pts = []
    for p in clean:  # drop points in the middle of a straight run
        if len(pts) >= 2 and (abs(pts[-2][0] - pts[-1][0]) < .01 and abs(pts[-1][0] - p[0]) < .01
                              or abs(pts[-2][1] - pts[-1][1]) < .01 and abs(pts[-1][1] - p[1]) < .01):
            pts[-1] = p
        else:
            pts.append(p)
    sub = [pts[0]]
    for i in range(1, len(pts) - 1):
        a, c, b = pts[i - 1], pts[i], pts[i + 1]
        rr = min(r, math.dist(a, c) / 2, math.dist(c, b) / 2)
        u = ((c[0] - a[0]) / math.dist(a, c), (c[1] - a[1]) / math.dist(a, c))
        v = ((b[0] - c[0]) / math.dist(c, b), (b[1] - c[1]) / math.dist(c, b))
        sub.append(('L', (c[0] - u[0] * rr, c[1] - u[1] * rr)))
        sub.append(('Q', c, (c[0] + v[0] * rr, c[1] + v[1] * rr)))
    sub.append(('L', pts[-1]))
    return sub


# ---- Packing: each box round its stations, the boxes closer ----------------------

NAME_UNITS = 14.0   # nf-metro's own name size, in the map's units


def name_box(nm, size=NAME_UNITS):
    tw = 0.56 * size * len(nm['text'])
    x0 = {'middle': nm['x'] - tw / 2, 'end': nm['x'] - tw}.get(nm['anchor'], nm['x'])
    top = {'hanging': nm['y'], 'central': nm['y'] - size / 2}.get(nm['baseline'], nm['y'] - size)
    return (x0, top, x0 + tw, top + size)


def inside(p, box, tol=0.6):
    x, y, w, h = box
    return x - tol <= p[0] <= x + w + tol and y - tol <= p[1] <= y + h + tol


def direction(a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    if abs(dx) >= abs(dy):
        return (1 if dx > 0 else -1, 0)
    return (0, 1 if dy > 0 else -1)


def pack(m, mx=14.0, my=12.0, gx=24.0, gy=30.0):
    """nf-metro's layout with each box drawn round its stations and names
    (`mx`, `my` units of margin) and the boxes `gx` apart in a row, the rows
    `gy` apart (room for a title); the lines inside a box move with it, and
    the lines between boxes are drawn again with rounded corners."""
    secs = {s['id']: (s['x'], s['y'], s['w'], s['h']) for s in m['sections']}
    sec_of = {st['id']: st['section'] for st in m['stations']}
    # What each box holds: its stations, their names and its own lines.
    content = {}
    for st in m['stations']:
        w, h = (22.0, 28.0) if st.get('file') else (st['w'], st['h'])
        rects = [(st['x'] - w / 2, st['y'] - h / 2, st['x'] + w / 2, st['y'] + h / 2)]
        if st.get('name'):
            rects.append(name_box(st['name']))
        content.setdefault(st['section'], []).extend(rects)
    parsed = []
    mid = lambda sub: points(sub)[len(points(sub)) // 2]  # noqa: E731
    for s in m['stretches']:
        subs = parse(s['d'])
        a, b = sec_of[s['start']], sec_of[s['end']]
        if a == b:
            for sub in subs:
                for p in points(sub):
                    content[a].append((p[0], p[1], p[0], p[1]))
        else:
            # A line's bends inside a box stay in it; only its straight
            # piece to the old edge is cut.
            ina = [sub for sub in subs if inside(mid(sub), secs[a]) and not inside(mid(sub), secs[b])]
            inb = [sub for sub in subs if inside(mid(sub), secs[b]) and not inside(mid(sub), secs[a])]
            for k, sub in enumerate(ina):
                pts = points(sub)
                if k == len(ina) - 1 and sub[-1][0] == 'L':
                    pts = pts[:-1]
                content[a].extend((p[0], p[1], p[0], p[1]) for p in pts)
            for k, sub in enumerate(inb):
                pts = points(sub)
                if k == 0 and len(sub) > 1 and sub[1][0] == 'L':
                    pts = pts[1:]
                content[b].extend((p[0], p[1], p[0], p[1]) for p in pts)
        parsed.append((s, subs, a, b))
    new = {}
    for sid, rects in content.items():
        x0 = min(r[0] for r in rects) - mx
        y0 = min(r[1] for r in rects) - my
        x1 = max(r[2] for r in rects) + mx
        y1 = max(r[3] for r in rects) + my
        new[sid] = [x0, y0, x1 - x0, y1 - y0]
    # Rows: boxes whose old middles are close; each row keeps its lines' height.
    order = sorted(secs, key=lambda k: secs[k][1] + secs[k][3] / 2)
    rows = []
    for k in order:
        mid = secs[k][1] + secs[k][3] / 2
        if rows and abs(mid - rows[-1]['mid']) < 90:
            rows[-1]['ids'].append(k)
        else:
            rows.append(dict(mid=mid, ids=[k]))
    # A row runs right to left when its lines do (its boxes' first station
    # right of its last).
    def rl(ids):
        sts = [st for st in m['stations'] if st['section'] in ids]
        lines = [s for s in m['stretches'] if sec_of[s['start']] in ids and sec_of[s['end']] in ids]
        back = sum(1 for s in lines if next(t for t in sts if t['id'] == s['end'])['x'] <
                   next(t for t in sts if t['id'] == s['start'])['x'])
        return back * 2 > len(lines)
    off = {}
    y = 0.0
    widths = []
    for row in rows:
        ids = sorted(row['ids'], key=lambda k: secs[k][0])
        top = min(new[k][1] for k in ids)
        dy = y - top
        for k in ids:
            off[k] = [0.0, dy]
        y = max(new[k][1] + new[k][3] for k in ids) + dy + gy
        widths.append(sum(new[k][2] for k in ids) + gx * (len(ids) - 1))
        row['ids'] = ids
    full = max(widths)
    for row, width in zip(rows, widths):
        ids = row['ids']
        x = full - width if rl(ids) else 0.0
        for k in ids:
            off[k][0] = x - new[k][0]
            x += new[k][2] + gx
    out = dict(m)
    out['sections'] = [dict(s, x=new[s['id']][0] + off[s['id']][0], y=new[s['id']][1] + off[s['id']][1],
                            w=new[s['id']][2], h=new[s['id']][3]) for s in m['sections']]
    nbox = {s['id']: (s['x'], s['y'], s['w'], s['h']) for s in out['sections']}
    stations = []
    for st in m['stations']:
        dx, dy = off[st['section']]
        st2 = dict(st, x=st['x'] + dx, y=st['y'] + dy)
        if st.get('name'):
            st2['name'] = dict(st['name'], x=st['name']['x'] + dx, y=st['name']['y'] + dy)
        stations.append(st2)
    out['stations'] = stations
    # The lines: inside a box they move with it; between boxes, their part in
    # each box is cut at the box's new edge and joined again.
    joins = {}
    stretches = []
    for s, subs, a, b in parsed:
        if a == b:
            stretches.append(dict(s, d=write([moved(sub, *off[a]) for sub in subs])))
            continue
        mid = lambda sub: points(sub)[len(points(sub)) // 2]  # noqa: E731
        pa = [moved(sub, *off[a]) for sub in subs if inside(mid(sub), secs[a]) and not inside(mid(sub), secs[b])]
        pb = [moved(sub, *off[b]) for sub in subs if inside(mid(sub), secs[b]) and not inside(mid(sub), secs[a])]
        pa, da = cut_out(pa, nbox[a])
        pb, db = cut_in(pb, nbox[b])
        joins.setdefault((a, b), []).append((s, pa, pb, da, db))
    for (a, b), group in joins.items():
        for s, pa, pb, da, db, path in route(group):
            stretches.append(dict(s, d=write(pa + [path] + pb)))
    out['stretches'] = stretches
    return out


def cut_out(subs, box):
    """The part of a line in the box it leaves: its last straight piece ends
    at the box's new edge. Returns the parts and the way it leaves."""
    if not subs:
        return subs, (1, 0)
    last = subs[-1]
    pts = points(last)
    d = direction(pts[-2], pts[-1])
    x, y, w, h = box
    end = pts[-1]
    edge = {(1, 0): (x + w, end[1]), (-1, 0): (x, end[1]), (0, 1): (end[0], y + h), (0, -1): (end[0], y)}[d]
    if last[-1][0] == 'L':
        start = pts[-2]
        # Shortened or lengthened along its own way to the new edge, never
        # backwards past where it starts.
        if (edge[0] - start[0]) * d[0] + (edge[1] - start[1]) * d[1] > 0:
            last = last[:-1] + [('L', edge)]
            subs = subs[:-1] + [last]
    return subs, d


def cut_in(subs, box):
    if not subs:
        return subs, (1, 0)
    first = subs[0]
    pts = points(first)
    d = direction(pts[0], pts[1])
    x, y, w, h = box
    st = pts[0]
    edge = {(1, 0): (x, st[1]), (-1, 0): (x + w, st[1]), (0, 1): (st[0], y), (0, -1): (st[0], y + h)}[d]
    if first[1][0] == 'L':
        nxt = pts[1]
        if (nxt[0] - edge[0]) * d[0] + (nxt[1] - edge[1]) * d[1] > 0:
            first = [edge] + first[1:]
            subs = [first] + subs[1:]
    return subs, d


def crosses(p, q):
    """Whether two polylines of points cross (their segments meet)."""
    def seg_hit(a, b, c, d):
        def orient(p, q, r):
            v = (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
            return 0 if abs(v) < 1e-6 else (1 if v > 0 else -1)
        return (orient(a, b, c) * orient(a, b, d) < 0) and (orient(c, d, a) * orient(c, d, b) < 0)
    return any(seg_hit(p[i], p[i + 1], q[j], q[j + 1]) for i in range(len(p) - 1) for j in range(len(q) - 1))


def route(group, stub=10.0, gap=4.0):
    """The joins of the lines between two boxes: out of the first box its own
    way, then along, then into the second its own way; side by side lines
    turn one inside the other."""
    def corners(P, da, Q, db, shift):
        P1 = (P[0] + da[0] * stub, P[1] + da[1] * stub)
        Q1 = (Q[0] - db[0] * stub, Q[1] - db[1] * stub)
        if da[0] and db[0]:   # out level, in level
            if da == db and abs(P[1] - Q[1]) < 0.5:
                return [P, Q]
            if da == db:      # the same way: turn just out of the first box
                c = P1[0] + shift
            else:             # back again: turn beyond both
                c = (max(P1[0], Q1[0]) if da[0] > 0 else min(P1[0], Q1[0])) + shift
            return [P, (c, P[1]), (c, Q[1]), Q]
        if da[1] and db[1]:   # out down or up, in the same
            if da == db and abs(P[0] - Q[0]) < 0.5:
                return [P, Q]
            if da == db:
                c = P1[1] + shift
            else:
                c = (max(P1[1], Q1[1]) if da[1] > 0 else min(P1[1], Q1[1])) + shift
            return [P, (P[0], c), (Q[0], c), Q]
        if da[0]:             # out level, in down or up: one corner
            return [P, (Q[0], P[1]), Q]
        return [P, (P[0], Q[1]), Q]   # out down or up, in level
    out = []
    ends = []
    for s, pa, pb, da, db in group:
        P = points(pa[-1])[-1] if pa else None
        Q = points(pb[0])[0] if pb else None
        ends.append((s, pa, pb, da, db, P, Q))
    best = None
    for sign in (1, -1):
        trial = []
        # Rank side by side lines across their way out.
        rank = sorted(range(len(ends)), key=lambda i: (ends[i][5][1] if ends[i][3][0] else ends[i][5][0]))
        for r, i in enumerate(rank):
            s, pa, pb, da, db, P, Q = ends[i]
            shift = sign * gap * (r - (len(rank) - 1) / 2)
            trial.append((i, corners(P, da, Q, db, shift)))
        polys = [t[1] for t in trial]
        clash = sum(crosses(polys[i], polys[j]) for i in range(len(polys)) for j in range(i + 1, len(polys)))
        if best is None or clash < best[0]:
            best = (clash, trial)
    for i, poly in sorted(best[1]):
        s, pa, pb, da, db, P, Q = ends[i]
        out.append((s, pa, pb, da, db, rounded(poly)))
    return out


# ---- Drawing a map (metro.rs `draw`) -----------------------------------------------


def frame_of(m, rule='today'):
    """The part of the map drawn, in its units, and the margins in points."""
    xs0 = min(s['x'] for s in m['sections'])
    ys0 = min(s['y'] for s in m['sections'])
    xs1 = max(s['x'] + s['w'] for s in m['sections'])
    ys1 = max(s['y'] + s['h'] for s in m['sections'])
    if rule == 'today':   # metro.rs crop: 8 units round the boxes, 32 above; PAD round it
        return (xs0 - 8, ys0 - 32, xs1 + 8, ys1 + 8), (PAD, PAD, PAD, PAD)
    # The boxes and every line, with the room for the titles in points.
    key = hash(''.join(s['d'] for s in m['stretches']))
    if key not in EXTENT:
        pts = [p for s in m['stretches'] for sub in parse(s['d']) for p in points(sub)]
        EXTENT[key] = (min(p[0] for p in pts), min(p[1] for p in pts), max(p[0] for p in pts), max(p[1] for p in pts))
    lx0, ly0, lx1, ly1 = EXTENT[key]
    return (min(xs0, lx0 - 2), min(ys0, ly0 - 2), max(xs1, lx1 + 2), max(ys1, ly1 + 2)), (PAD, 22.0, PAD, PAD)


EXTENT = {}


def size_at(m, s, rule='today'):
    (x0, y0, x1, y1), (l, t, r, b) = frame_of(m, rule)
    return (x1 - x0) * s + l + r, (y1 - y0) * s + t + b


def scale_for(m, width, rule='today', most=1.0):
    (x0, y0, x1, y1), (l, t, r, b) = frame_of(m, rule)
    return min((width - l - r) / (x1 - x0), most)


RANK = {'failed': 0, 'running': 1, 'part_done': 2, 'done': 3, 'reused': 3, 'waiting': 4, 'not_in_run': 5}
UID = [0]


def chain(m, run, line, sid):
    """metro.rs `stretches_on`: the stretches of `line` into `sid` from the
    stop before it."""
    out, to = [], sid
    route = lambda i: run['stations'].get(i, {}).get('route', 'off')  # noqa: E731
    for _ in range(12):
        s = next((s for s in m['stretches'] if s['line'] == line and s['end'] == to and route(s['start']) != 'off'), None)
        if not s:
            break
        out.append(s)
        if route(s['start']) == 'stop':
            return list(reversed(out))
        to = s['start']
    return []


def map_svg(m, run, s, rule='today', every_name=False, at_xy=(0.0, 0.0), standalone=True, size=None, k=1.0):
    """The map at scale `s`: an <svg> (or a <g> moved by `at_xy` points);
    names and titles `k` times look::small()."""
    fs = SMALL * k
    UID[0] += 1
    uid = UID[0]
    (x0, y0, x1, y1), (l, t, r, b) = frame_of(m, rule)
    w, h = size or ((x1 - x0) * s + l + r, (y1 - y0) * s + t + b)
    ox, oy = at_xy
    at = lambda x, y: (ox + (x - x0) * s + l, oy + (y - y0) * s + t)  # noqa: E731
    lw = max(3 * s, 1.6)
    st_of = run['stations']
    state = lambda i: st_of.get(i, {}).get('state', 'not_in_run')  # noqa: E731
    route_of = lambda i: st_of.get(i, {}).get('route', 'off')  # noqa: E731
    out = []
    right = at(x1, 0)[0]
    for sec in m['sections']:
        used = any(st['section'] == sec['id'] and route_of(st['id']) == 'stop' for st in m['stations'])
        x, y = at(sec['x'], sec['y'])
        off = '' if used else ' off'
        tw = 6.9 * k * len(sec['label'])
        tx = min(x + 2, right - tw - 2)
        out.append(f'<rect class="sec{off}" x="{x:.1f}" y="{y:.1f}" width="{sec["w"] * s:.1f}" height="{sec["h"] * s:.1f}" rx="6"/>')
        out.append(f'<text class="sect{off}" x="{tx:.1f}" y="{y - 3:.1f}">{sec["label"].replace("&", "&amp;")}</text>')
    ax, ay = at(0, 0)
    out.append(f'<g transform="matrix({s:.5f} 0 0 {s:.5f} {ax:.2f} {ay:.2f})" stroke-linecap="round" stroke-linejoin="round">')
    stops = [i for i, v in st_of.items() if v.get('route') == 'stop']
    mine = {}
    for li, line in enumerate(run['lines']):
        for sid in stops:
            for stretch in chain(m, run, line, sid):
                mine[id(stretch)] = (sid, li)
    for stretch in m['stretches']:
        if id(stretch) not in mine:
            out.append(f'<path class="other" d="{stretch["d"]}" stroke-width="{lw * 0.8 / s:.3f}"/>')
    for stretch in m['stretches']:
        hit = mine.get(id(stretch))
        if hit:
            sid, li = hit
            v = st_of[sid]
            solid = v.get('done', 0) > 0 or v['state'] in ('done', 'reused', 'failed')
            cls = 'mine' + ('' if li == 0 else ' second') + ('' if solid else ' ahead')
            out.append(f'<path class="{cls}" d="{stretch["d"]}" stroke-width="{lw / s:.3f}"/>')
    out.append('</g>')
    named = []
    for st in m['stations']:
        cx, cy = at(st['x'], st['y'])
        stt = state(st['id'])
        v = st_of.get(st['id'], {})
        if st.get('file'):
            pw, ph = max(22 * s, 11), max(28 * s, 14)
            px_, py_ = cx - pw / 2, cy - ph / 2
            f = pw * 0.3
            cls = 'page' + (' off' if stt == 'not_in_run' else '')
            out.append(f'<path class="{cls}" d="M{px_:.1f},{py_:.1f} L{px_ + pw - f:.1f},{py_:.1f} L{px_ + pw:.1f},{py_ + f:.1f} '
                       f'L{px_ + pw:.1f},{py_ + ph:.1f} L{px_:.1f},{py_ + ph:.1f} Z"/>')
            ls = min((pw - 4) / (len(st['file']) * 0.62), SMALL * 0.7)
            if ls >= 5:
                out.append(f'<text class="pagel" x="{cx:.1f}" y="{cy + ph * 0.1:.1f}" font-size="{ls:.1f}" text-anchor="middle" '
                           f'dominant-baseline="central">{st["file"]}</text>')
            continue
        sw, sh_ = max(st['w'] * s, 6), max(st['h'] * s, 8)
        rr = min(sw, sh_) / 2
        rx, ry = cx - sw / 2, cy - sh_ / 2
        out.append(f'<rect class="st" x="{rx:.2f}" y="{ry:.2f}" width="{sw:.2f}" height="{sh_:.2f}" rx="{rr:.2f}"/>')
        share = 1.0 if stt in ('done', 'reused', 'failed') else (v.get('done', 0) / v['total'] if v.get('total') else 0)
        if share > 0:
            fh = sh_ * share
            cid = f'c{uid}-{st["id"]}'
            fill = {'failed': 'fill err', 'reused': 'fill reuse'}.get(stt, 'fill')
            out.append(f'<clipPath id="{cid}"><rect x="{rx:.2f}" y="{ry:.2f}" width="{sw:.2f}" height="{sh_:.2f}" rx="{rr:.2f}"/></clipPath>'
                       f'<rect class="{fill}" clip-path="url(#{cid})" x="{rx:.2f}" y="{ry + sh_ - fh:.2f}" width="{sw:.2f}" height="{fh:.2f}"/>')
        out.append(f'<rect class="st-{stt}" x="{rx:.2f}" y="{ry:.2f}" width="{sw:.2f}" height="{sh_:.2f}" rx="{rr:.2f}"/>')
        if stt == 'failed' or (stt == 'running' and run.get('running')):
            out.append(f'<rect class="halo{" err" if stt == "failed" else ""}" x="{rx - 3:.2f}" y="{ry - 3:.2f}" width="{sw + 6:.2f}" '
                       f'height="{sh_ + 6:.2f}" rx="{rr + 3:.2f}"/>')
        if st.get('name') and (every_name or stt != 'not_in_run'):
            named.append((RANK[stt], st, stt, v))
    named.sort(key=lambda t: t[0])
    placed, left_out = [], []
    for _, st, stt, v in named:
        nm = st['name']
        count = f' {v["done"]}/{v["total"]}' if stt in ('running', 'part_done') and v.get('total', 0) > 1 else ''
        tw = 6.6 * k * (len(nm['text']) + len(count))
        x, y = at(nm['x'], nm['y'])
        x_ = {'middle': x - tw / 2, 'end': x - tw}.get(nm.get('anchor', 'start'), x)
        base = nm.get('baseline', 'auto')
        top = {'hanging': y, 'central': y - fs / 2}.get(base, y - fs)
        box = (x_ - 1, top - 1, x_ + tw + 1, top + fs + 1)
        if any(box[0] < q[2] and q[0] < box[2] and box[1] < q[3] and q[1] < box[3] for q in placed):
            left_out.append(nm['text'])
            continue
        placed.append(box)
        dom = {'hanging': 'hanging', 'central': 'central'}.get(base, 'auto')
        cls = 'nm' + {'waiting': ' waiting', 'not_in_run': ' notinrun', 'failed': ' failed'}.get(stt, '')
        out.append(f'<text class="{cls}" x="{x_:.1f}" y="{y:.1f}" dominant-baseline="{dom}">{nm["text"]}'
                   + (f'<tspan class="cnt">{count}</tspan>' if count else '') + '</text>')
    body = ''.join(out)
    info = dict(w=w, h=h, s=s, left_out=left_out, placed=placed)
    if standalone:
        return (f'<svg class="map" width="{w:.0f}" height="{h:.0f}" viewBox="0 0 {w:.1f} {h:.1f}" style="font-size:{fs:.1f}px">'
                f'{body}</svg>'), info
    return body, info


# ---- Scenes ------------------------------------------------------------------------


def mark(state):
    """metro.rs legend_mark: a small station."""
    if state == 'done':
        return '<svg width="14" height="15" viewBox="0 0 14 15"><rect x="4" y="2" width="6" height="11" rx="3" fill="var(--ok)" stroke="var(--ok)"/></svg>'
    if state == 'running':
        return ('<svg width="14" height="19" viewBox="0 0 14 19"><rect x="4" y="4" width="6" height="11" rx="3" fill="var(--panel)" stroke="var(--busy)"/>'
                '<rect x="4.5" y="10" width="5" height="4.5" fill="var(--ok)"/><rect x="1" y="1" width="12" height="17" rx="6" fill="none" '
                'stroke="var(--busy)" stroke-opacity=".4" stroke-width="2"/></svg>')
    if state == 'failed':
        return '<svg width="14" height="15" viewBox="0 0 14 15"><rect x="4" y="2" width="6" height="11" rx="3" fill="var(--err)" stroke="var(--err)"/></svg>'
    if state == 'reused':
        return '<svg width="14" height="15" viewBox="0 0 14 15"><rect x="4" y="2" width="6" height="11" rx="3" fill="var(--ok)" stroke="var(--ok)" opacity=".5"/></svg>'
    if state == 'waiting':
        return '<svg width="14" height="15" viewBox="0 0 14 15"><rect x="4" y="2" width="6" height="11" rx="3" fill="var(--panel)" stroke="var(--mu)"/></svg>'
    return '<svg width="14" height="15" viewBox="0 0 14 15"><rect x="4" y="2" width="6" height="11" rx="3" fill="var(--panel)" stroke="var(--mu)" opacity=".4"/></svg>'


def legend_line(states, caption, open_button=True):
    items = ''.join(f'<span class="lg">{mark(s)}{w}</span>' for s, w in states)
    btn = '<span class="sbtn">Open the Map</span>' if open_button else ''
    return f'<div class="mlegend">{items}<span class="grow"></span><span class="cap">{caption}</span>{btn}</div>'


MEANS = [('done', 'Done', 'every sample has finished this step'),
         ('running', 'Running', 'the fill is the share of samples done; a ring around it'),
         ('reused', 'Reused', 'kept from the run before; not run again'),
         ('waiting', 'Waiting', 'not started yet'),
         ('failed', 'Failed', "a sample's step failed here"),
         ('not_in_run', 'Not in this run', 'other routes and steps these settings skip')]


def legend_list(only=None):
    rows = ''.join(f'<div class="lrow">{mark(s)}<b>{w}</b><span>{m}</span></div>' for s, w, m in MEANS if not only or s in only)
    return f'<div class="llist">{rows}</div>'


STATES_OF = {
    'rnaseq': [('done', 'Done'), ('running', 'Running'), ('waiting', 'Waiting'), ('not_in_run', 'Not in this run')],
    'atacseq': [('done', 'Done'), ('running', 'Running'), ('waiting', 'Waiting'), ('reused', 'Reused'), ('not_in_run', 'Not in this run')],
    'chipseq': [('done', 'Done'), ('running', 'Running'), ('waiting', 'Waiting'), ('not_in_run', 'Not in this run')],
    'cutandrun': [('done', 'Done'), ('running', 'Running'), ('waiting', 'Waiting'), ('failed', 'Failed'), ('not_in_run', 'Not in this run')],
    'quick': [('done', 'Done'), ('running', 'Running'), ('waiting', 'Waiting')],
}
CAPTION = {
    'rnaseq': 'nf-core/rnaseq 3.28.0 · STAR and Salmon',
    'atacseq': 'nf-core/atacseq 2.2.0dev · BWA and MACS3, narrow peaks',
    'chipseq': 'nf-core/chipseq 2.2.0dev · BWA and MACS3 · controls in blue',
    'cutandrun': 'nf-core/cutandrun 3.3.0dev · CUT&amp;Tag · Bowtie2 and SEACR · IgG in blue',
    'quick': "Sandhill's quick count · fastp and Salmon",
}
RUNS = {}


def run_of(name):
    if name not in RUNS:
        RUNS[name] = rna_run() if name == 'rnaseq' else quick_run() if name == 'quick' else run_from(name)
    return RUNS[name]


PAGE_ROOM = {1512: 954, 2560: 1792}


def page_scale(m, room, rule='today', grow=None):
    """The page's scale and text size: today one point per unit at most in
    1,100 points at most; with `grow` (points per unit at most, and a height
    in points at most) the column's width, the names growing with the map
    from 12 to 16 points."""
    if not grow:
        return scale_for(m, min(room, MOST), rule, m.get('max_scale', 1.0)), 1.0
    most, tallest = grow
    s = scale_for(m, room, rule, most)
    w, h = size_at(m, s, rule)
    if h > tallest:
        s *= (tallest - 30) / (h - 30)
    return s, min(max(s, 1.0), 4 / 3)


def page(name, m, room, rule='today', grow=None):
    """The run page's Map, as metro.rs `section` draws it in a column `room`
    points wide: today at most 1,100 points and one point per unit; with
    `grow` (points per unit at most, and a height in points at most) it fills
    the column."""
    run = run_of(name)
    s, k = page_scale(m, room, rule, grow)
    svg, info = map_svg(m, run, s, rule, k=k)
    box = (f'<div class="mapbox" style="width:{info["w"]:.0f}px">{svg}'
           f'{legend_line(STATES_OF[name], CAPTION[name], name != "quick")}</div>')
    head = '<div class="mhead"><svg class="ic s12" viewBox="0 0 16 16"><path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.5"/></svg><b>Map</b></div>'
    return f'<div class="sh pagecol" style="width:{room}px">{head}{box}</div>', info


TAB_AREA = {  # today's map areas, read off the pictures of the app
    'rnaseq': {1512: (1210, 460), 2560: (2048, 840)},
    'atacseq': {1512: (1210, 526), 2560: (2048, 921)},
    'chipseq': {1512: (1210, 472), 2560: (2048, 867)},
    'cutandrun': {1512: (1210, 499), 2560: (2048, 894)},
}
TAB_BODY = {1512: 913 - 38 - 66 + 38, 2560: 1308 - 38 - 66 + 38}   # bar's top to the Console's top, about
ROWS_H = {'rnaseq': 380, 'atacseq': 314 - 67, 'chipseq': 341, 'cutandrun': 314}
TOPLINE = {
    'rnaseq': '2 of 8 samples done · 2 measuring quality · 1h 12m so far · about 1h 40m left',
    'atacseq': '1 of 4 samples done · 3 calling peaks · 1h 50m so far',
    'chipseq': '0 of 4 samples and 0 of 2 controls done · 6 aligning · 21m so far',
    'cutandrun': '0 of 2 samples and 0 of 2 controls done · 4 filtering · 18m 01s so far',
}
TABLE = {
    'cutandrun': (['Sample', 'Group', 'Control', 'State', 'Read pairs', 'Usable fragments', 'Peaks'],
                  [['K562_K…e3_rep1', 'K562', 'K562_IgG_rep1', 'Filtering', '', '', ''],
                   ['K562_K…3_rep2', 'K562', 'K562_IgG_rep2', 'Filtering', '', '', ''],
                   ['Controls', '', '', '', '', '', ''],
                   ['K562_IgG_rep1', '–', '', 'Filtering', '', '', '–'],
                   ['K562_IgG_rep2', '–', '', 'Filtering', '', '', '–'],
                   ['The study', '', '', 'State', '', '', ''],
                   ['Merging the peaks', '', '', 'Waiting', '', '', ''],
                   ['Comparing the samples', '', '', 'Waiting', '', '', ''],
                   ['Making the report', '', '', 'Waiting', '', '', ''],
                   ['Counting the fragments in the peaks', '', '', 'Waiting', '', '', '']],
                  [150, 70, 120, 120, 80, 120, 50]),
    'atacseq': (['Sample', 'Group', 'State', 'Read pairs', 'Usable fragments', 'Peaks'],
                [['K562_rep1', 'K562', 'Done', '', '', ''], ['K562_rep2', 'K562', 'Calling peaks', '', '', ''],
                 ['HepG2_rep1', 'HepG2', 'Calling peaks', '', '', ''], ['HepG2_rep2', 'HepG2', 'Calling peaks', '', '', ''],
                 ['Groups', '', '', '', '', ''], ['K562', '', 'Waiting', '', '', ''], ['HepG2', '', 'Waiting', '', '', '']],
                [150, 90, 140, 80, 120, 50]),
    'chipseq': (['Sample', 'Group', 'Control', 'State', 'Read pairs', 'Usable fragments', 'Peaks'],
                [['K562_CTCF_rep1', 'K562', 'K562_input', 'Aligning', '', '', ''],
                 ['K562_CTCF_rep2', 'K562', 'K562_input', 'Aligning', '', '', ''],
                 ['GM12878_CTCF_rep1', 'GM12878', 'GM12878_input', 'Aligning', '', '', ''],
                 ['GM12878_CTCF_rep2', 'GM12878', 'GM12878_input', 'Aligning', '', '', ''],
                 ['Controls', '', '', '', '', '', ''], ['K562_input', '–', '', 'Aligning', '', '', '–'],
                 ['GM12878_input', '–', '', 'Aligning', '', '', '–'], ['The study', '', '', 'State', '', '', ''],
                 ['Merging the peaks', '', '', 'Waiting', '', '', ''], ['Comparing the samples', '', '', 'Waiting', '', '', ''],
                 ['Making the report', '', '', 'Waiting', '', '', '']],
                [150, 80, 120, 110, 80, 120, 50]),
    'rnaseq': (['Sample', 'State', 'Read pairs', 'Aligned'],
               [['ctrl_1', 'Done', '31.2 M', '91%'], ['ctrl_2', 'Done', '31.2 M', '91%'], ['ctrl_3', 'Measuring quality', '', ''],
                ['ctrl_4', 'Counting', '', ''], ['tgfb_1', 'Measuring quality', '', ''], ['tgfb_2', 'Aligning', '', ''],
                ['tgfb_3', 'Aligning', '', ''], ['tgfb_4', 'Waiting', '', ''], ['The study', 'State', '', ''],
                ['Adding up the counts', 'Waiting', '', ''], ['Comparing the samples', 'Waiting', '', ''], ['Making the report', 'Waiting', '', '']],
               [160, 250, 74, 60]),
}


def table(name):
    head, rows, widths = TABLE.get(name, TABLE['cutandrun'])
    cell = lambda t, w, i: f'<span style="width:{w}px" class="{"r" if i >= {"rnaseq": 2, "atacseq": 3}.get(name, 4) else ""}">{t}</span>'  # noqa: E731
    out = ['<div class="rtab">', '<div class="tr h">' + ''.join(cell(t, w, i) for i, (t, w) in enumerate(zip(head, widths))) + '</div>']
    for k, r in enumerate(rows):
        sub = r[0] in ('Controls', 'The study')
        out.append(f'<div class="tr{" h" if sub else ""}{" odd" if k % 2 else ""}">' + ''.join(cell(t, w, i) for i, (t, w) in enumerate(zip(r, widths))) + '</div>')
    out.append('</div>')
    return ''.join(out)


def bar(name, W):
    pipe, route = CAPTION[name].split(' · ', 1)
    return (f'<div class="tbar" style="width:{W}px"><b>{pipe}</b><span class="mu1">{route} · nf-core\'s default settings</span>'
            f'<span class="grow"></span><span class="spin2"></span><span class="tl">{TOPLINE[name]}</span>'
            '<span class="sbtn">−</span><span class="sbtn">+</span><span class="sbtn">Fit</span></div>')


def tab_today(name, m, width):
    """The Pipeline map tab as it is: the map fitted to its area and in the
    middle of it (lifted clear of the legend), the legend in the corner, the
    rows under the area."""
    W, H = TAB_AREA[name][width]
    run = run_of(name)
    (x0, y0, x1, y1), _ = frame_of(m)
    u, v = x1 - x0, y1 - y0
    s = min((W - 16) / u, (H - 16) / v)
    fx, fy = (W - u * s) / 2 - PAD, (H - v * s) / 2 - PAD
    # pipeline_map.rs frame_in: lifted when a box would run under the legend.
    lw, lh = 420, 120
    top = H - 12 - lh - 8
    lows = [fy + PAD + (sec['y'] + sec['h'] - y0) * s for sec in m['sections'] if fx + PAD + (sec['x'] - x0) * s < 12 + lw]
    if lows and max(lows) > top:
        fy = max(fy - (max(lows) - top), -PAD)
    body, info = map_svg(m, run, s, every_name=True, at_xy=(fx, fy), standalone=False)
    area = (f'<div class="tarea" style="width:{W}px;height:{H}px"><svg class="map" width="{W}" height="{H}">{body}</svg>'
            f'<div class="lcorner">{legend_list()}</div></div>')
    rows = f'<div class="trows" style="width:{W}px">{table(name)}</div>'
    return f'<div class="sh tab" style="width:{W}px">{bar(name, W)}{area}{rows}</div>', dict(info, fy=fy, H=H, W=W)


def tab_new(name, m, width, rule='tight', layout='stack', most=2.0):
    """The tab with the map at the top. `stack`: the map across the tab, its
    names and titles growing with it from 12 to 16 points, the legend's line
    under it and the rows under that; the rows keep today's room (at most 42%
    of the tab, scrolling inside it) and the map fits what is left, by its
    width or, when that is tighter, its height. `side`: the legend and the
    rows beside the map, the map at most 1.6 points per unit."""
    W = TAB_AREA[name][width][0]
    body_h = TAB_AREA[name][width][1] + ROWS_H.get(name, 314)
    run = run_of(name)
    side = layout == 'side'
    rows_w = 720 if side else 0
    map_w = W - (rows_w + 12 if side else 0) - 24
    rows_natural = 16 + 27 * (len(TABLE.get(name, TABLE['cutandrun'])[1]) + 1)
    rows_box = min(rows_natural, 0.42 * body_h)
    s = scale_for(m, map_w + 16, rule, 1.6 if side else most)
    if not side:
        (x0, y0, x1, y1), (l, tp, r, b) = frame_of(m, rule)
        room_h = body_h - 24 - 24 - 12 - rows_box
        s = min(s, (room_h - tp - b) / (y1 - y0))
    k = 1.0 if side else min(max(s, 1.0), 4 / 3)
    svg, info = map_svg(m, run, s, rule, every_name=True, k=k)
    rows = f'<div class="rbox" style="max-height:{rows_box:.0f}px">{table(name)}</div>'
    if side:
        left = f'<div class="tleft" style="width:{map_w}px">{svg}</div>'
        right = (f'<div class="tright" style="width:{rows_w}px">{legend_list([q for q, _ in STATES_OF[name]])}'
                 f'<div class="tsp"></div>{rows}</div>')
        inner = f'<div class="tnew side" style="height:{body_h}px">{left}{right}</div>'
        used = 24 + max(info['h'], 110 + 12 + rows_box)
    else:
        inner = (f'<div class="tnew" style="height:{body_h}px"><div class="tleft" style="width:{map_w}px">{svg}'
                 f'{legend_line(STATES_OF[name], CAPTION[name], False)}</div><div class="tsp"></div>{rows}</div>')
        used = 24 + info['h'] + 24 + 12 + rows_box
    return (f'<div class="sh tab" style="width:{W}px">{bar(name, W)}{inner}</div>',
            dict(info, W=W, body_h=body_h, map_w=map_w, k=k, free_below=body_h - used,
                 rows_cut=rows_natural > rows_box + 0.5))


# ---- Measures ----------------------------------------------------------------------


def ink(m, run, s, rule, k=1.0):
    _, info = map_svg(m, run, s, rule, every_name=True, k=k)
    area = 0.0
    (x0, y0, x1, y1), (l, t, r, b) = frame_of(m, rule)
    for st in m['stations']:
        w, h = (22.0, 28.0) if st.get('file') else (st['w'], st['h'])
        area += max(w * s, 6) * max(h * s, 8)
    for q in info['placed']:
        area += (q[2] - q[0]) * (q[3] - q[1])
    return area, info


def measure_line(label, name, m, rule='today', grow=None):
    run = run_of(name)
    out = []
    for width in (1512, 2560):
        room = PAGE_ROOM[width]
        s, k = page_scale(m, room, rule, grow)
        w, h = size_at(m, s, rule)
        a, info = ink(m, run, s, rule, k)
        out.append(f'page {width}: {w:.0f}x{h:.0f} at {s:.2f}, empty right {room - w:.0f}, '
                   f'stations+names {100 * a / (room * h):.1f}% of the room beside it, names out {len(info["left_out"])}')
    return f'{label}: ' + ' | '.join(out)


# ---- The drawings ------------------------------------------------------------------

CSS = BASE_CSS + r'''
  /* ---- The metro map (app/src/quick/guided/reads/metro.rs) ---- */
  .sh { --metro: #34C57E; --metro2: #4FA3E0; --hair: #262626; }
  [data-gx-theme=light] .sh { --metro: #2DB572; --metro2: #0570B0; --hair: #E5E5E5; }
  svg.map { display: block; overflow: visible; font: 500 12px -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; }
  svg.map .sec { fill: var(--mu); fill-opacity: .06; stroke: var(--hair); stroke-width: .5; }
  svg.map .sec.off { fill: none; stroke-dasharray: 3 3; stroke-opacity: .6; }
  svg.map .sect { fill: var(--mu); font-weight: 600; }
  svg.map .sect.off { fill-opacity: .35; }
  svg.map .other { fill: none; stroke: var(--mu); stroke-opacity: .16; }
  svg.map .mine { fill: none; stroke: var(--metro); }
  svg.map .mine.second { stroke: var(--metro2); }
  svg.map .mine.ahead { stroke-opacity: .36; }
  svg.map .st { fill: var(--panel); }
  svg.map .st-not_in_run { fill: none; stroke: var(--mu); stroke-opacity: .35; stroke-width: 1; }
  svg.map .st-waiting { fill: none; stroke: var(--mu); stroke-width: 1.25; }
  svg.map .st-running { fill: none; stroke: var(--busy); stroke-width: 1.75; }
  svg.map .st-done, svg.map .st-part_done, svg.map .st-reused { fill: none; stroke: var(--ok); stroke-width: 1.25; }
  svg.map .st-failed { fill: none; stroke: var(--err); stroke-width: 1.25; }
  svg.map .fill { fill: var(--ok); }
  svg.map .fill.reuse { fill-opacity: .45; }
  svg.map .fill.err { fill: var(--err); }
  svg.map .halo { fill: none; stroke: var(--busy); stroke-opacity: .4; stroke-width: 2; }
  svg.map .halo.err { stroke: var(--err); }
  svg.map .nm { fill: var(--text); }
  svg.map .nm.waiting { fill: var(--mu); }
  svg.map .nm.notinrun { fill: var(--mu); fill-opacity: .35; }
  svg.map .nm.failed { fill: var(--err); }
  svg.map .cnt { fill: var(--mu); }
  svg.map .page { fill: var(--panel); stroke: var(--mu); stroke-width: 1; }
  svg.map .page.off { stroke-opacity: .35; }
  svg.map .pagel { fill: var(--mu); font-weight: 600; }
  /* ---- The run page's Map ---- */
  .pagecol { background: var(--mid); padding: 8px 0 10px; display: flex; flex-direction: column; gap: 4px; }
  .mhead { display: flex; align-items: center; gap: 2px; height: 20px; font-size: 13px; }
  .mhead svg { color: var(--mu); }
  .mapbox { border: 1px solid var(--line); border-radius: 6px; background: var(--panel); overflow: hidden; }
  .mlegend { height: 27px; display: flex; align-items: center; gap: 12px; padding: 0 8px; border-top: 1px solid var(--line);
    color: var(--mu); white-space: nowrap; font-size: 12px; }
  .mlegend .lg { display: inline-flex; align-items: center; gap: 4px; }
  .mlegend .lg svg { display: block; }
  .mlegend .cap { overflow: hidden; text-overflow: ellipsis; color: var(--mu); }
  .sbtn { display: inline-flex; align-items: center; height: 22px; padding: 0 8px; border-radius: 6px; background: var(--btn);
    color: var(--text); font-size: 12px; box-shadow: var(--raise-sh); white-space: nowrap; flex: none; }
  /* ---- The Pipeline map tab ---- */
  .tab { background: var(--mid); display: flex; flex-direction: column; font-size: 12px; }
  .tbar { height: 28px; flex: none; display: flex; align-items: center; gap: 8px; padding: 0 12px; border-bottom: .5px solid var(--line);
    white-space: nowrap; font-size: 13px; overflow: hidden; }
  .tbar .mu1 { color: var(--mu); overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .tbar .tl { overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .tbar .spin2 { width: 12px; height: 12px; border-radius: 50%; border: 2px solid var(--busy); border-right-color: transparent;
    opacity: .9; flex: none; }
  .tarea { position: relative; background: var(--panel); overflow: hidden; flex: none; }
  .tarea svg.map { position: absolute; left: 0; top: 0; }
  .lcorner { position: absolute; left: 12px; bottom: 12px; }
  .llist { display: flex; flex-direction: column; gap: 4px; }
  .lrow { display: flex; align-items: center; gap: 8px; font-size: 12px; white-space: nowrap; }
  .lrow svg { display: block; }
  .lrow b { width: 104px; font-weight: 500; }
  .lrow span { color: var(--mu); }
  .trows { border-top: .5px solid var(--line); padding: 8px 12px; flex: none; }
  .rtab { border: 1px solid var(--line); border-radius: 6px; overflow: hidden; align-self: flex-start; width: max-content; }
  .tr { height: 27px; display: flex; align-items: center; padding: 0 8px; border-bottom: 1px solid var(--line); white-space: nowrap; }
  .tr:last-child { border-bottom: 0; }
  .tr.h { background: var(--ink6); font-weight: 600; }
  .tr.odd { background: rgba(128,128,128,.035); }
  .tr > span { flex: none; padding-right: 6px; overflow: hidden; text-overflow: ellipsis; }
  .tr > span.r { text-align: right; font-variant-numeric: tabular-nums; }
  .tnew { background: var(--panel); display: flex; flex-direction: column; padding: 12px; overflow: hidden; }
  .tnew.side { flex-direction: row; gap: 12px; align-items: flex-start; }
  .tnew .tleft { flex: none; }
  .tnew .tright { flex: none; display: flex; flex-direction: column; }
  .tnew .tsp { height: 12px; flex: none; }
  .tnew .mlegend { border-top: 0; padding: 0; height: 24px; }
  .tnew .rtab { background: var(--mid); }
  .rbox { overflow: hidden; flex: none; }
  /* ---- The sheets ---- */
  .pair { display: flex; flex-direction: column; gap: 6px; }
  .pair .lab { font: 600 12px -apple-system, sans-serif; color: var(--mu); }
  .stack { display: flex; flex-direction: column; gap: 18px; }
'''


def labelled(text, html):
    return f'<div class="pair sh"><div class="lab">{text}</div>{html}</div>'


def maps_sheet(rows, width):
    """Several maps one under the other, each in a page box `width` wide."""
    return '<div class="stack">' + ''.join(labelled(t, page(n, m, width, rule, grow)[0]) for t, n, m, rule, grow in rows) + '</div>'


GROW = (2.0, 560.0)   # the page's map: at most 2 points per unit and 560 points tall


def drawings():
    cut, chip, atac, rna = today('cutandrun'), today('chipseq'), today('atacseq'), today('rnaseq')
    cut3, chip3, atac3 = drawn('cutandrun-three'), drawn('chipseq-three'), drawn('atacseq-three')
    cutp, chipp, atacp = pack(cut3), pack(chip3), pack(atac3)
    cut_today_packed = pack(cut)
    out = [
        ('today-tab-2560', 'Today: CUT&Tag in the Pipeline map tab at 2,560 points, as built (drawn)', tab_today('cutandrun', cut, 2560)[0]),
        ('a-gaps', 'A. nf-metro asked for gaps of 16: it widens them again to fit its curves (CUT&Tag, page at 1,512)',
         maps_sheet([('Today', 'cutandrun', cut, 'today', None),
                     ('nf-metro with --section-x-gap 16 --section-y-gap 16', 'cutandrun', drawn('cutandrun-tight'), 'today', None)], 954)),
        ('b-three', 'B. Three boxes in each row, laid out by nf-metro (page at 1,512)',
         maps_sheet([('CUT&Tag', 'cutandrun', cut3, 'today', None), ('ChIP-seq', 'chipseq', chip3, 'today', None),
                     ('ATAC-seq', 'atacseq', atac3, 'today', None)], 954)),
        ('c-packed', 'C. Each box round its stations and the boxes closer, made by Sandhill from nf-metro’s layout (page at 1,512)',
         maps_sheet([('CUT&Tag, four and two', 'cutandrun', cut_today_packed, 'tight', None),
                     ('CUT&Tag, three and three (B and C)', 'cutandrun', cutp, 'tight', None),
                     ('ChIP-seq, three and three (B and C)', 'chipseq', chipp, 'tight', None),
                     ('ATAC-seq, three and three (B and C)', 'atacseq', atacp, 'tight', None)], 954)),
        ('d-page-2560', 'D. The page at 2,560 points: today (1,100 points at most), and the map filling the column (B and C)',
         maps_sheet([('Today', 'cutandrun', cut, 'today', None),
                     ('Filling the column: at most 2 points per unit and 560 points tall, names 12 to 16 points', 'cutandrun', cutp, 'tight', GROW)], 1792)),
        ('d-quick', 'D. The quick count’s small map at 1,512 points: today, and its line across the column',
         maps_sheet([('Today', 'quick', quick_map(), 'today', None),
                     ('Across the column', 'quick', quick_map(954), 'today', None)], 954)),
        ('d-tab-2560', 'D. The tab at 2,560 points: the map across the top (B and C), names 12 to 16 points, its legend line, the rows under it',
         tab_new('cutandrun', cutp, 2560)[0]),
        ('d-tab-2560-side', 'D, the other way: the map at the top (B and C), the legend and the rows beside it',
         tab_new('cutandrun', cutp, 2560, layout='side')[0]),
        ('d-tab-2560-alone', 'D alone, the map as nf-metro lays it out today: across the top, the rows under it',
         tab_new('cutandrun', cut, 2560)[0]),
        ('d-tab-1512', 'D. The tab at 1,512 points: the map across the top (B and C), its legend line, the rows under it',
         tab_new('cutandrun', cutp, 1512)[0]),
        ('d-tab-1512-chip', 'D at 1,512 points with the longest rows (ChIP-seq): the rows keep today’s room and scroll, the map fits the rest',
         tab_new('chipseq', chipp, 1512)[0]),
        ('today-tab-1512', 'Today: CUT&Tag in the tab at 1,512 points (drawn)', tab_today('cutandrun', cut, 1512)[0]),
        ('rna-page', 'Bulk RNA-seq on the page at 1,512 points: today, nf-metro’s tighter gaps, and packed by Sandhill',
         maps_sheet([('Today (nf-core’s own drawing)', 'rnaseq', rna, 'today', None),
                     ('nf-metro 2.1.0 with gaps of 16', 'rnaseq', drawn('rnaseq-tight'), 'today', None)], 954)),
        ('all-1512', 'Every map on the page at 1,512 points with B, C and D (Bulk RNA-seq as today but its margins)',
         maps_sheet([('Bulk RNA-seq', 'rnaseq', rna, 'tight', GROW), ('Bulk ATAC-seq', 'atacseq', atacp, 'tight', GROW),
                     ('ChIP-seq', 'chipseq', chipp, 'tight', GROW), ('CUT&RUN and CUT&Tag', 'cutandrun', cutp, 'tight', GROW),
                     ('The quick count', 'quick', quick_map(954), 'today', None)], 954)),
        # One picture for each answer of Q1308–Q1312.
        ('q1308-a', 'Q1308 A: packed, three in each row (CUT&Tag, page at 1,512)', page('cutandrun', cutp, 954, 'tight', GROW)[0]),
        ('q1308-b', 'Q1308 B: packed, four and two', page('cutandrun', cut_today_packed, 954, 'tight', GROW)[0]),
        ('q1308-c', 'Q1308 C: three in each row by nf-metro', page('cutandrun', cut3, 954, 'tight', GROW)[0]),
        ('q1308-d', 'Q1308 D: the map as today', page('cutandrun', cut, 954, 'tight', GROW)[0]),
        ('q1309-a', 'Q1309 A: Bulk RNA-seq as nf-core drew it, the margins of D', page('rnaseq', rna, 954, 'tight', GROW)[0]),
        ('q1309-b', 'Q1309 B: laid out again by nf-metro, gaps of 16', page('rnaseq', drawn('rnaseq-tight'), 954, 'tight', GROW)[0]),
        ('q1311-a', 'Q1311 A: the page at 2,560 points, the map filling the column', page('cutandrun', cutp, 1792, 'tight', GROW)[0]),
        ('q1311-b', 'Q1311 B: at most 1,100 points', page('cutandrun', cutp, 1792, 'tight')[0]),
        ('q1312-a', 'Q1312 A: the quick count across the column', page('quick', quick_map(954), 954)[0]),
        ('q1312-b', 'Q1312 B: 640 points, as now', page('quick', quick_map(), 954)[0]),
    ]
    return out


def write_drawings():
    figs = '\n'.join(f'<figure class="drawing" id="{i}"><p>{i}: {t.replace("&", "&amp;")}</p>{h}</figure>' for i, t, h in drawings())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Metro map: the empty space, drawings</title>
<style>
  html, body {{ margin: 0; background: transparent; }}
  body {{ padding: 12px; font: 13px -apple-system, sans-serif; }}
  figure.drawing {{ margin: 0 0 32px; }}
  figure.drawing > p {{ margin: 0 0 8px; color: #888; }}
  body.solo {{ padding: 0; }}
  body.solo figure.drawing {{ margin: 0; padding: 8px; }}
  body.solo figure.drawing > p {{ display: none; }}
{CSS}
</style>
</head>
<body>
<!-- The drawings of docs/design/metro-map-plan.md ("The empty space,
     2026-12-13"), at their real size, dark by default, light under
     [data-gx-theme=light]. Open with #<id>-light or #<id>-dark to see one
     drawing alone (how the PNGs beside it are made). build.py makes this
     file. -->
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
      var r = f.getBoundingClientRect();
      document.body.setAttribute('data-size', Math.ceil(r.width) + 'x' + Math.ceil(r.height));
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
        sys.exit('--png needs CHROME (a headless Chromium) and PROFILES (a new folder for fresh profiles)')
    url = 'file://' + os.path.join(HERE, 'drawings.html')
    flags = ['--headless', '--disable-gpu', '--hide-scrollbars', '--use-mock-keychain', '--password-store=basic',
             '--default-background-color=00000000']   # transparent round the drawing
    for fid, _, _ in drawings():
        if only and fid not in only:
            continue
        for theme in ('light', 'dark'):
            one = f'{fid}-{theme}'
            profile = os.path.join(profiles, one)
            os.makedirs(profile)
            dom = subprocess.run([chrome, *flags, f'--user-data-dir={profile}-size', '--window-size=3200,2000',
                                  '--virtual-time-budget=2000', '--dump-dom', f'{url}#{one}'],
                                 check=True, capture_output=True, text=True, timeout=90).stdout
            size = re.search(r'data-size="(\d+)x(\d+)"', dom)
            if not size:
                sys.exit(f'{one}: the drawing gave no size')
            mw, mh = map(int, size.groups())
            out = os.path.join(HERE, f'{one}.png')
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.5',
                            f'--window-size={mw},{mh}', '--virtual-time-budget=2000', f'--screenshot={out}', f'{url}#{one}'],
                           check=True, capture_output=True, timeout=90)
            print(out, f'{mw}x{mh}')


def measures():
    cut, chip, atac, rna = today('cutandrun'), today('chipseq'), today('atacseq'), today('rnaseq')
    rows = [('rnaseq today', 'rnaseq', rna, 'today', None), ('rnaseq tight gaps (A)', 'rnaseq', drawn('rnaseq-tight'), 'today', None),
            ('rnaseq margins (D)', 'rnaseq', rna, 'tight', None), ('rnaseq margins, filling (D)', 'rnaseq', rna, 'tight', GROW)]
    for name, m in (('atacseq', atac), ('chipseq', chip), ('cutandrun', cut)):
        three = drawn(f'{name}-three')
        rows += [(f'{name} today', name, m, 'today', None),
                 (f'{name} three (B)', name, three, 'today', None),
                 (f'{name} packed (C)', name, pack(m), 'tight', None),
                 (f'{name} three, packed (B+C)', name, pack(three), 'tight', None),
                 (f'{name} three, packed, filling (B+C+D)', name, pack(three), 'tight', GROW)]
    rows.append(('cutandrun tight gaps (A)', 'cutandrun', drawn('cutandrun-tight'), 'today', None))
    rows += [('quick today', 'quick', quick_map(), 'today', None), ('quick across (D)', 'quick', quick_map(954), 'today', None)]
    for label, name, m, rule, grow in rows:
        (x0, y0, x1, y1), _ = frame_of(m, rule)
        print(f'{label:38s} {x1 - x0:5.0f} x {y1 - y0:4.0f} units  ' + measure_line('', name, m, rule, grow)[2:])
    for name in ('rnaseq', 'atacseq', 'chipseq', 'cutandrun'):
        m = today(name)
        for width in (1512, 2560):
            _, info = tab_today(name, m, width)
            print(f'tab today {name:9s} {width}: scale {info["s"]:.2f}, names out {len(info["left_out"])}')
        pm = pack(drawn(f'{name}-three')) if name != 'rnaseq' else m
        for width in (1512, 2560):
            for layout in ('stack', 'side'):
                _, info = tab_new(name, pm, width, 'tight', layout)
                print(f'tab {layout:5s} {name:9s} {width}: scale {info["s"]:.2f}, names {12 * info["k"]:.0f}pt, map {info["w"]:.0f} x {info["h"]:.0f}, '
                      f'free below about {info["free_below"]:.0f} of {info["body_h"]:.0f}, rows scroll {info["rows_cut"]}, '
                      f'names out {len(info["left_out"])} {info["left_out"]}')


if __name__ == '__main__':
    if '--measure' in sys.argv:
        measures()
        sys.exit(0)
    write_drawings()
    if '--png' in sys.argv:
        write_pngs([a for a in sys.argv[1:] if not a.startswith('--')])
