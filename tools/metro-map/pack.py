# Packs a map file made by convert.py from nf-metro's layout: each section's
# box drawn round its stations, their names and the bends of its lines, the
# boxes moved closer in their rows, and the lines between boxes drawn again
# with rounded corners (Juanjose, 2026-12-13, Q1308;
# docs/design/metro-map-plan.md, "The empty space"). nf-metro keeps 50 units
# round every box's content and as much between boxes, which it widens again
# to fit its curves; nothing in its settings removes that room. Run by the
# developer when a pin moves, never in Sandhill, for Sandhill's own maps
# (not nf-core/rnaseq's, which stays as nf-core drew it, Q1309).
#
# Run with:
#   /usr/bin/python3 -I tools/metro-map/pack.py MAP.json > crates/daemon/assets/quick/metro/FILE.json
#
# MAP.json is convert.py's output. Every station keeps its place in its box,
# its name and its steps; the lines inside a box keep their shape. The packer
# stops, saying why, when a line no longer starts and ends at its stations,
# when a station or its name leaves its box, when two boxes overlap, or when
# a line between two boxes crosses a third.
import json
import math
import re
import sys
from typing import NoReturn

MARGIN_X = 14.0     # units round a box's content, left and right
MARGIN_Y = 12.0     # above and below
GAP_X = 24.0        # between boxes in a row
GAP_Y = 30.0        # between rows: room for the lower row's titles
NAME = 14.0         # nf-metro's name size, in the map's units
STUB = 10.0         # a line's straight run out of a box before it turns
SIDE_BY_SIDE = 4.0  # between lines turning together


# The boxes a line passes through on its way, by (line, start, end).
PASSES = {}


def fail(why) -> NoReturn:
    sys.stderr.write(f'pack.py: {why}\n')
    sys.exit(1)


# ---- Paths: M, L and Q, as convert.py writes them --------------------------------

NUM = r'-?\d+(?:\.\d+)?(?:e-?\d+)?'


def parse(d):
    toks = re.findall(r'[A-Za-z]|' + NUM, d)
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
            subs[-1].append(('Q', (float(toks[i + 1]), float(toks[i + 2])),
                             (float(toks[i + 3]), float(toks[i + 4]))))
            i += 5
        else:
            fail(f'a path command this packer does not know: {c}')
    return subs


def points(sub):
    return [sub[0]] + [seg[-1] for seg in sub[1:]]


def moved(sub, dx, dy):
    t = lambda p: (p[0] + dx, p[1] + dy)  # noqa: E731
    return [t(sub[0])] + [tuple([seg[0]] + [t(p) for p in seg[1:]]) for seg in sub[1:]]


def write(subs):
    out = []
    for sub in subs:
        out.append(f'M{sub[0][0]:.1f},{sub[0][1]:.1f}')
        for seg in sub[1:]:
            out.append(seg[0] + ' '.join(f'{p[0]:.1f},{p[1]:.1f}' for p in seg[1:]))
    return ' '.join(out)


def rounded(pts, r=10.0):
    """A path through axis-aligned `pts` with rounded corners."""
    clean = [pts[0]]
    for p in pts[1:]:
        if math.dist(p, clean[-1]) > 0.01:
            clean.append(p)
    pts = []
    for p in clean:  # a point in the middle of a straight run goes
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


def direction(a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    if abs(dx) >= abs(dy):
        return (1 if dx > 0 else -1, 0)
    return (0, 1 if dy > 0 else -1)


def inside(p, box, tol=0.6):
    x, y, w, h = box
    return x - tol <= p[0] <= x + w + tol and y - tol <= p[1] <= y + h + tol


def name_box(nm):
    size = nm.get('size', NAME)
    tw = 0.56 * size * len(nm['text'])
    x0 = {'middle': nm['x'] - tw / 2, 'end': nm['x'] - tw}.get(nm['anchor'], nm['x'])
    top = {'hanging': nm['y'], 'central': nm['y'] - size / 2}.get(nm['baseline'], nm['y'] - size)
    return (x0, top, x0 + tw, top + size)


# ---- Packing --------------------------------------------------------------------


def pack(m):
    secs = {s['id']: (s['x'], s['y'], s['w'], s['h']) for s in m['sections']}
    sec_of = {st['id']: st['section'] for st in m['stations']}
    mid = lambda sub: points(sub)[len(points(sub)) // 2]  # noqa: E731
    # What each box holds: its stations, their names, its own lines, and the
    # bends of the lines leaving or entering it (only their straight piece to
    # the old edge is cut).
    content = {}
    for st in m['stations']:
        w, h = (22.0, 28.0) if st.get('file') else (st['w'], st['h'])
        content.setdefault(st['section'], []).append((st['x'] - w / 2, st['y'] - h / 2, st['x'] + w / 2, st['y'] + h / 2))
        if st.get('name'):
            content[st['section']].append(name_box(st['name']))
    parsed = []
    for s in m['stretches']:
        subs = parse(s['d'])
        a, b = sec_of[s['start']], sec_of[s['end']]
        if a == b:
            content[a].extend((p[0], p[1], p[0], p[1]) for sub in subs for p in points(sub))
            parsed.append((s, subs, None))
            continue
        # Its parts box by box in the line's order: the box it leaves, any it
        # passes through (nf-metro routes some lines through a box with no
        # stop of theirs), the box it enters. The pieces between boxes go.
        parts = []
        for sub in subs:
            here = next((k for k in (a, b) if inside(mid(sub), secs[k])),
                        next((k for k in secs if inside(mid(sub), secs[k])), None))
            if here is None:
                continue
            if parts and parts[-1][0] == here:
                parts[-1][1].append(sub)
            else:
                parts.append((here, [sub]))
        if len(parts) < 2 or parts[0][0] != a or parts[-1][0] != b:
            fail(f'the line {s["line"]} from {s["start"]} to {s["end"]} does not leave its box and enter the other')
        for n, (k, chunk) in enumerate(parts):
            for i, sub in enumerate(chunk):
                pts = points(sub)
                if n > 0 and i == 0 and len(sub) > 1 and sub[1][0] == 'L':
                    pts = pts[1:]
                if n < len(parts) - 1 and i == len(chunk) - 1 and sub[-1][0] == 'L':
                    pts = pts[:-1]
                content[k].extend((p[0], p[1], p[0], p[1]) for p in pts)
        if len(parts) > 2:
            PASSES[(s['line'], s['start'], s['end'])] = {k for k, _ in parts[1:-1]}
        parsed.append((s, subs, parts))
    new = {}
    for sec in m['sections']:
        rects = content.get(sec['id'])
        if not rects:
            fail(f'section {sec["id"]} holds no station')
        x0 = min(r[0] for r in rects) - MARGIN_X
        y0 = min(r[1] for r in rects) - MARGIN_Y
        x1 = max(r[2] for r in rects) + MARGIN_X
        y1 = max(r[3] for r in rects) + MARGIN_Y
        # A box is never narrower than its title.
        title = 0.6 * NAME * len(sec['label']) + 4
        if x1 - x0 < title:
            x1 = x0 + title
        new[sec['id']] = [x0, y0, x1 - x0, y1 - y0]
    # Rows: boxes whose middles were close; a row keeps its lines' height, so
    # the lines between its boxes stay straight.
    rows = []
    for k in sorted(secs, key=lambda k: secs[k][1] + secs[k][3] / 2):
        middle = secs[k][1] + secs[k][3] / 2
        if rows and abs(middle - rows[-1]['mid']) < 90:
            rows[-1]['ids'].append(k)
        else:
            rows.append(dict(mid=middle, ids=[k]))
    at = {st['id']: st for st in m['stations']}

    def right_to_left(ids):
        inner = [s for s in m['stretches'] if sec_of[s['start']] in ids and sec_of[s['end']] in ids]
        back = sum(1 for s in inner if at[s['end']]['x'] < at[s['start']]['x'])
        return back * 2 > len(inner)
    off = {}
    y = 0.0
    widths = []
    for row in rows:
        row['ids'] = sorted(row['ids'], key=lambda k: secs[k][0])
        dy = y - min(new[k][1] for k in row['ids'])
        for k in row['ids']:
            off[k] = [0.0, dy]
        y = max(new[k][1] + new[k][3] for k in row['ids']) + dy + GAP_Y
        widths.append(sum(new[k][2] for k in row['ids']) + GAP_X * (len(row['ids']) - 1))
    full = max(widths)
    for row, width in zip(rows, widths):
        x = full - width if right_to_left(row['ids']) else 0.0
        for k in row['ids']:
            off[k][0] = x - new[k][0]
            x += new[k][2] + GAP_X
    out = dict(m)
    out['sections'] = []
    for s in m['sections']:
        dx, dy = off[s['id']]
        s2 = dict(s, x=round(new[s['id']][0] + dx, 1), y=round(new[s['id']][1] + dy, 1),
                  w=round(new[s['id']][2], 1), h=round(new[s['id']][3], 1))
        for key in ('name', 'number'):  # nf-metro's own title marks move with the box
            if isinstance(s.get(key), dict):
                s2[key] = dict(s[key], x=round(s2['x'] + (s[key]['x'] - s['x']), 1), y=round(s2['y'] + (s[key]['y'] - s['y']), 1))
        out['sections'].append(s2)
    nbox = {s['id']: (s['x'], s['y'], s['w'], s['h']) for s in out['sections']}
    out['stations'] = []
    for st in m['stations']:
        dx, dy = off[st['section']]
        st2 = dict(st, x=round(st['x'] + dx, 1), y=round(st['y'] + dy, 1))
        if st.get('name'):
            st2['name'] = dict(st['name'], x=round(st['name']['x'] + dx, 1), y=round(st['name']['y'] + dy, 1))
        out['stations'].append(st2)
    joins = {}
    pieces = []
    for s, subs, parts in parsed:
        if parts is None:
            pieces.append((s, [write([moved(sub, *off[sec_of[s['start']]]) for sub in subs])]))
            continue
        chunks = [[moved(sub, *off[k]) for sub in chunk] for k, chunk in parts]
        ways = []
        for n, (k, _) in enumerate(parts):
            way_in = way_out = None
            if n > 0:
                chunks[n], way_in = cut_in(chunks[n], nbox[k])
            if n < len(parts) - 1:
                chunks[n], way_out = cut_out(chunks[n], nbox[k])
            ways.append((way_in, way_out))
        out_pieces = [write(chunks[0])]
        for n in range(len(parts) - 1):
            slot = [None]
            P, Q = points(chunks[n][-1])[-1], points(chunks[n + 1][0])[0]
            joins.setdefault((parts[n][0], parts[n + 1][0]), []).append((P, ways[n][1], Q, ways[n + 1][0], slot))
            out_pieces += [slot, write(chunks[n + 1])]
        pieces.append((s, out_pieces))
    for group in joins.values():
        route(group)
    stretches = [(s, dict(s, d=' '.join(p if isinstance(p, str) else write([p[0]]) for p in ps))) for s, ps in pieces]
    # The stretches in the converter's order.
    order = {id(s): i for i, s in enumerate(m['stretches'])}
    out['stretches'] = [s2 for s, s2 in sorted(stretches, key=lambda t: order[id(t[0])])]
    xs = [p[0] for s in out['stretches'] for sub in parse(s['d']) for p in points(sub)] + \
         [b[0] + b[2] for b in nbox.values()]
    ys = [p[1] for s in out['stretches'] for sub in parse(s['d']) for p in points(sub)] + \
         [b[1] + b[3] for b in nbox.values()]
    out['size'] = [math.ceil(max(xs) + 8), math.ceil(max(ys) + 8)]
    out['packed_by'] = (f'tools/metro-map/pack.py: boxes {MARGIN_X:g} units round their content left and right, '
                        f'{MARGIN_Y:g} above and below, {GAP_X:g} apart in a row, rows {GAP_Y:g} apart')
    return out


def cut_out(subs, box):
    """A line's part in the box it leaves: its last straight piece now ends at
    the box's new edge. Returns the parts and the way it leaves."""
    last = subs[-1]
    pts = points(last)
    d = direction(pts[-2], pts[-1])
    x, y, w, h = box
    end = pts[-1]
    edge = {(1, 0): (x + w, end[1]), (-1, 0): (x, end[1]), (0, 1): (end[0], y + h), (0, -1): (end[0], y)}[d]
    if last[-1][0] == 'L' and (edge[0] - pts[-2][0]) * d[0] + (edge[1] - pts[-2][1]) * d[1] > 0:
        subs = subs[:-1] + [last[:-1] + [('L', edge)]]
    return subs, d


def cut_in(subs, box):
    first = subs[0]
    pts = points(first)
    d = direction(pts[0], pts[1])
    x, y, w, h = box
    start = pts[0]
    edge = {(1, 0): (x, start[1]), (-1, 0): (x + w, start[1]), (0, 1): (start[0], y), (0, -1): (start[0], y + h)}[d]
    if first[1][0] == 'L' and (pts[1][0] - edge[0]) * d[0] + (pts[1][1] - edge[1]) * d[1] > 0:
        subs = [[edge] + first[1:]] + subs[1:]
    return subs, d


def crosses(p, q):
    def orient(a, b, c):
        v = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        return 0 if abs(v) < 1e-6 else (1 if v > 0 else -1)

    def hit(a, b, c, d):
        return orient(a, b, c) * orient(a, b, d) < 0 and orient(c, d, a) * orient(c, d, b) < 0
    return any(hit(p[i], p[i + 1], q[j], q[j + 1]) for i in range(len(p) - 1) for j in range(len(q) - 1))


def route(group):
    """The joins of the lines between two boxes, each (P, its way out, Q, its
    way in, a slot for the path): out of the first box its own way, along,
    and into the second its own way; side by side lines turn one inside the
    other (whichever way crosses fewest)."""
    def corners(P, da, Q, db, shift):
        P1 = (P[0] + da[0] * STUB, P[1] + da[1] * STUB)
        Q1 = (Q[0] - db[0] * STUB, Q[1] - db[1] * STUB)
        if da[0] and db[0]:
            if da == db and abs(P[1] - Q[1]) < 0.5:
                return [P, Q]
            c = (P1[0] if da == db else (max(P1[0], Q1[0]) if da[0] > 0 else min(P1[0], Q1[0]))) + shift
            return [P, (c, P[1]), (c, Q[1]), Q]
        if da[1] and db[1]:
            if da == db and abs(P[0] - Q[0]) < 0.5:
                return [P, Q]
            c = (P1[1] if da == db else (max(P1[1], Q1[1]) if da[1] > 0 else min(P1[1], Q1[1]))) + shift
            return [P, (P[0], c), (Q[0], c), Q]
        if da[0]:
            return [P, (Q[0], P[1]), Q]
        return [P, (P[0], Q[1]), Q]
    rank = sorted(range(len(group)), key=lambda i: group[i][0][1] if group[i][1][0] else group[i][0][0])
    best = None
    for sign in (1, -1):
        trial = {i: corners(group[i][0], group[i][1], group[i][2], group[i][3],
                            sign * SIDE_BY_SIDE * (r - (len(rank) - 1) / 2)) for r, i in enumerate(rank)}
        clash = sum(crosses(trial[i], trial[j]) for i in trial for j in trial if i < j)
        if best is None or clash < best[0]:
            best = (clash, trial)
    for i, poly in best[1].items():
        group[i][4][0] = rounded(poly)


# ---- Checks -----------------------------------------------------------------------


def check(m):
    at = {st['id']: st for st in m['stations']}
    box = {s['id']: (s['x'], s['y'], s['w'], s['h']) for s in m['sections']}
    for s in m['stretches']:
        subs = parse(s['d'])
        p0, p1 = subs[0][0], points(subs[-1])[-1]
        a, b = at[s['start']], at[s['end']]
        for (p, st, end) in ((p0, a, 'start'), (p1, b, 'end')):
            if abs(p[0] - st['x']) > st['w'] / 2 + 1 or abs(p[1] - st['y']) > st['h'] / 2 + 1:
                fail(f'the line {s["line"]} from {s["start"]} to {s["end"]} does not {end} at its station')
        if a['section'] != b['section']:
            through = PASSES.get((s['line'], s['start'], s['end']), set())
            others = [k for k in box if k not in (a['section'], b['section']) and k not in through]
            for sub in subs:
                for p, q in zip(points(sub), points(sub)[1:]):
                    for k in others:
                        x, y, w, h = box[k]
                        lo, hi = (min(p[0], q[0]), min(p[1], q[1])), (max(p[0], q[0]), max(p[1], q[1]))
                        if lo[0] < x + w - 0.5 and hi[0] > x + 0.5 and lo[1] < y + h - 0.5 and hi[1] > y + 0.5:
                            fail(f'the line {s["line"]} from {s["start"]} to {s["end"]} crosses the box {k}')
    for st in m['stations']:
        x, y, w, h = box[st['section']]
        rects = [(st['x'] - st['w'] / 2, st['y'] - st['h'] / 2, st['x'] + st['w'] / 2, st['y'] + st['h'] / 2)]
        if st.get('name'):
            rects.append(name_box(st['name']))
        for r in rects:
            if r[0] < x - 0.5 or r[1] < y - 0.5 or r[2] > x + w + 0.5 or r[3] > y + h + 0.5:
                fail(f'the station {st["id"]} or its name leaves the box {st["section"]}')
    ids = list(box)
    for i, k in enumerate(ids):
        for j in ids[i + 1:]:
            a, b = box[k], box[j]
            if a[0] < b[0] + b[2] and b[0] < a[0] + a[2] and a[1] < b[1] + b[3] and b[1] < a[1] + a[3]:
                fail(f'the boxes {k} and {j} overlap')


def dump(value):
    """One line for each section, station and stretch, as convert.py writes."""
    head = {k: v for k, v in value.items() if k not in ('lines', 'sections', 'stations', 'stretches')}
    parts = [json.dumps(k) + ': ' + json.dumps(v, ensure_ascii=False) for k, v in head.items()]
    for k in ('lines', 'sections', 'stations', 'stretches'):
        rows = ',\n    '.join(json.dumps(x, ensure_ascii=False, separators=(', ', ': ')) for x in value[k])
        parts.append(f'{json.dumps(k)}: [\n    {rows}\n  ]')
    return '{\n  ' + ',\n  '.join(parts) + '\n}\n'


if __name__ == '__main__':
    if len(sys.argv) != 2:
        fail('usage: pack.py MAP.json')
    src = json.load(open(sys.argv[1], encoding='utf-8'))
    if src.get('packed_by'):
        fail('this map is packed already')
    packed = pack(src)
    check(packed)
    old = (src['size'][0] * src['size'][1])
    sys.stderr.write(f'pack.py: {len(packed["sections"])} boxes, {len(packed["stations"])} stations, '
                     f'{len(packed["stretches"])} stretches; {packed["size"][0]} x {packed["size"][1]} units, '
                     f'{100 * packed["size"][0] * packed["size"][1] / old:.0f}% of nf-metro\'s {src["size"][0]} x {src["size"][1]}\n')
    sys.stdout.write(dump(packed))
