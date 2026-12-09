# Converts an nf-core pipeline's metro map into Sandhill's map file
# (docs/design/metro-map-plan.md, section 5): the stations with their places,
# sizes and names, the stretches of line between them, the sections, and
# each station's steps. Run when a pin moves, by the developer; never in
# Sandhill.
#
# Run with:
#   /usr/bin/python3 -I tools/metro-map/convert.py MAP.svg metro_map.mmd STEPS.txt \
#       PIPELINE RELEASE COMMIT [SVG-SOURCE MMD-SOURCE] > crates/daemon/assets/quick/metro/FILE.json
#
# MAP.svg is the release's docs/images/<pipeline>_metro_map_animated.svg and
# metro_map.mmd its assets/metro_map.mmd, both at the pinned commit; for a
# pipeline that ships no map, Sandhill's own .mmd (tools/metro-map/<pipeline>/)
# and the SVG nf-metro drew from it, named in the file by SVG-SOURCE and
# MMD-SOURCE. STEPS.txt
# is the pin's list of every step (tools/metro-map/pin_steps.py). All three
# are read as data. The converter stops, saying why, when the two files
# disagree, when a pattern is not of the one shape it knows, or when a
# stretch of line can't be traced from one station to the next.
import hashlib
import json
import math
import re
import sys
from typing import NoReturn

SVG_PATH, MMD_PATH, STEPS_PATH, PIPELINE, RELEASE, COMMIT = sys.argv[1:7]
SOURCES = sys.argv[7:9] if len(sys.argv) > 8 else None

svg_raw = open(SVG_PATH, 'rb').read()
mmd_raw = open(MMD_PATH, 'rb').read()
svg = svg_raw.decode('utf-8')
mmd = mmd_raw.decode('utf-8')
steps = [l.strip() for l in open(STEPS_PATH, encoding='utf-8') if l.strip() and not l.startswith('#')]


def fail(why) -> NoReturn:
    sys.stderr.write(f'convert.py: {why}\n')
    sys.exit(1)


def r2(v):
    return round(float(v), 2)


def unescape(text):
    return text.replace('&amp;', '&').replace('&lt;', '<').replace('&gt;', '>').replace('&quot;', '"')


# ------------------------------------------------------------------ the SVG

m = re.search(r'<metadata id="diagram-manifest"[^>]*><!\[CDATA\[(.*?)\]\]></metadata>', svg, re.S)
if not m:
    fail('the SVG has no diagram manifest')
manifest = json.loads(m.group(1))
if manifest.get('version') != '1.0':
    fail(f'manifest version {manifest.get("version")!r}, not 1.0')
if manifest['match'] != {'flags': 'i', 'target': 'fqProcessName', 'type': 'regex'}:
    fail(f'unknown match rule {manifest["match"]!r}')
made_with = re.search(r'nf-metro v(\d+\.\d+\.\d+)', svg)
if not made_with:
    fail('the SVG doesn\'t say which nf-metro made it')

nodes = {n['id']: n for n in manifest['nodes']}

boxes = {}
for b in re.finditer(r'<rect x="([\d.]+)" y="([\d.]+)" width="([\d.]+)" height="([\d.]+)"[^>]*class="nf-metro-section-box" data-section-id="(\w+)"', svg):
    x, y, w, h, sid = b.groups()
    boxes[sid] = dict(x=r2(x), y=r2(y), w=r2(w), h=r2(h))
section_labels = {}
for t in re.finditer(r'<text x="([\d.]+)" y="([\d.]+)" font-size="([\d.]+)"[^>]*class="nf-metro-section-label" data-section-id="(\w+)">([^<]*)<', svg):
    x, y, size, sid, text = t.groups()
    section_labels[sid] = dict(x=r2(x), y=r2(y), size=r2(size), text=unescape(text))
numbers = {}
for t in re.finditer(r'<text x="([\d.]+)" y="([\d.]+)" font-size="[\d.]+"[^>]*text-anchor="middle" dy="0.3em" data-section-id="(\w+)">(\d+)<', svg):
    x, y, sid, n = t.groups()
    numbers[sid] = dict(x=r2(x), y=r2(y), n=int(n))

names = {}
for t in re.finditer(r'<text x="([\d.]+)" y="([\d.]+)" font-size="([\d.]+)"[^>]*text-anchor="(\w+)" dominant-baseline="(\w+)" data-station-id="(\w+)" class="nf-metro-station-label">([^<]*)<', svg):
    x, y, size, anchor, base, sid, text = t.groups()
    names[sid] = dict(x=r2(x), y=r2(y), size=r2(size), anchor=anchor, baseline=base, text=unescape(text))

pieces = []
for p in re.finditer(r'<path d="([^"]+)"[^>]*data-line-id="(\w+)"', svg):
    d, line = p.groups()
    if re.search(r'[^MLQ\d.,\s-]', d):
        fail(f'a piece of line uses more than M, L and Q: {d[:60]}')
    nums = [float(v) for v in re.findall(r'-?\d+\.?\d*', d)]
    pieces.append(dict(d=d, line=line, p0=(nums[0], nums[1]), p1=(nums[-2], nums[-1])))

# ------------------------------------------------------------------ the .mmd

mmd_lines = {}
for l in re.finditer(r'^%%metro line: (\w+) \| ([^|]+) \| (#[0-9a-fA-F]{6})\s*$', mmd, re.M):
    mmd_lines[l.group(1)] = dict(label=l.group(2).strip(), colour=l.group(3).lower())
files = {f.group(1): f.group(2).strip() for f in re.finditer(r'^%%metro file: (\w+) \| (\w+)\s*$', mmd, re.M)}
scope_m = re.search(r'^%%metro process_scope: ([A-Z0-9_:]+)\s*$', mmd, re.M)
if not scope_m:
    fail('the .mmd names no process_scope')
SCOPE = scope_m.group(1)
endings = {}
for p in re.finditer(r'^%%metro process: (\w+)\s*\| ([A-Z0-9_:]+)\s*$', mmd, re.M):
    endings.setdefault(p.group(1), []).append(p.group(2))
labels_mmd = {}
for s in re.finditer(r'^\s+(\w+)\[([^\]]*)\]\s*$', mmd, re.M):
    labels_mmd[s.group(1)] = s.group(2)
edges = []
for e in re.finditer(r'^\s+(\w+) -->\|([\w,]+)\| (\w+)\s*$', mmd, re.M):
    a, lines, b = e.groups()
    for line in lines.split(','):
        edges.append((line, a, b))

# ------------------------------------------------------------------ the two agree

if set(mmd_lines) != {g['id'] for g in manifest['groups']}:
    fail('the lines of the .mmd and the SVG differ')
for g in manifest['groups']:
    if mmd_lines[g['id']]['colour'] != g['color'].lower():
        fail(f'line {g["id"]}: colours differ')
for sid, n in nodes.items():
    if sid not in labels_mmd:
        fail(f'station {sid} is not in the .mmd')
    want = labels_mmd[sid].strip() or sid
    if want != n['label']:
        fail(f'station {sid}: label {n["label"]!r} in the SVG, {labels_mmd[sid]!r} in the .mmd')
hidden = {s for s, label in labels_mmd.items() if label == 'hidden'}
if set(labels_mmd) - hidden != set(nodes):
    fail(f'stations differ: {sorted(set(labels_mmd) - hidden ^ set(nodes))}')

PATTERN = re.compile(r'\(\?:\^\|:\)' + re.escape(SCOPE) + r':\(\?:\.\+:\)\?([A-Z0-9_:]+)\$')
for sid, n in nodes.items():
    got = []
    for p in n['patterns']:
        pm = PATTERN.fullmatch(p)
        if not pm:
            fail(f'station {sid}: pattern of another shape: {p}')
        got.append(pm.group(1))
    if sorted(got) != sorted(endings.get(sid, [])):
        fail(f'station {sid}: steps {sorted(got)} in the SVG, {sorted(endings.get(sid, []))} in the .mmd')
    if not got and sid not in files:
        fail(f'station {sid} has no steps and is no file')


def matches(name, ending):
    """Sandhill's rule, without a regular expression: the full name ends with
    :ENDING, and SCOPE: stands at its start or after a colon before that."""
    up, end = name.upper(), ':' + ending.upper()
    if not up.endswith(end):
        return False
    head = up[:len(up) - len(end) + 1]
    scope = SCOPE.upper() + ':'
    return head.startswith(scope) or (':' + scope) in head


for name in steps + [SCOPE + ':X:' + e for es in endings.values() for e in es] + ['OTHER:' + SCOPE + ':STAR_ALIGN']:
    for sid, n in nodes.items():
        for p, e in zip(n['patterns'], [PATTERN.fullmatch(p).group(1) for p in n['patterns']]):
            if bool(re.search(p, name, re.I)) != matches(name, e):
                fail(f'the plain rule and the pattern disagree on {name} for {sid}')

# ------------------------------------------------------------------ stretches


def station_at(pt, tol=0.6):
    for n in nodes.values():
        if abs(n['x'] - pt[0]) <= n['w'] / 2 + tol and abs(n['y'] - pt[1]) <= n['h'] / 2 + tol:
            return n['id']
    return None


def key(pt):
    return station_at(pt) or f'{pt[0]:.1f},{pt[1]:.1f}'


stretches = []
uses = [0] * len(pieces)
for line in sorted(mmd_lines):
    mine = [i for i, p in enumerate(pieces) if p['line'] == line]
    out = {}
    for i in mine:
        out.setdefault(key(pieces[i]['p0']), []).append(i)

    def follow(at, run, guard=0):
        if guard > 40:
            fail(f'line {line}: a stretch from {at} never reaches a station')
        for i in out.get(at, []):
            to = key(pieces[i]['p1'])
            if to in nodes:
                yield run + [i], to
            else:
                yield from follow(to, run + [i], guard + 1)

    for sid in nodes:
        for run, to in follow(sid, []):
            for i in run:
                uses[i] += 1
            stretches.append(dict(line=line, start=sid, end=to, d=' '.join(pieces[i]['d'] for i in run)))

unused = [pieces[i]['d'][:40] for i, u in enumerate(uses) if u == 0]
if unused:
    fail(f'{len(unused)} pieces of line join no two stations: {unused[:3]}')

expected = set()
for line, a, b in edges:
    if a in hidden:
        continue
    to, guard = b, 0
    while to in hidden:
        nxt = [e for e in edges if e[0] == line and e[1] == to]
        if len(nxt) != 1:
            fail(f'line {line}: hidden station {to} doesn\'t lead on')
        to = nxt[0][2]
        guard += 1
    expected.add((line, a, to))
traced = {(s['line'], s['start'], s['end']) for s in stretches}
if traced != expected:
    fail(f'stretches differ from the .mmd: traced only {sorted(traced - expected)}, '
         f'in the .mmd only {sorted(expected - traced)}')

# Every stretch starts and ends within a point of its stations' boxes.
for s in stretches:
    nums = [float(v) for v in re.findall(r'-?\d+\.?\d*', s['d'])]
    for (x, y), sid in (((nums[0], nums[1]), s['start']), ((nums[-2], nums[-1]), s['end'])):
        n = nodes[sid]
        dx = max(0.0, abs(x - n['x']) - n['w'] / 2)
        dy = max(0.0, abs(y - n['y']) - n['h'] / 2)
        if math.hypot(dx, dy) > 1.0:
            fail(f'stretch {s["line"]} {s["start"]}->{s["end"]} ends {math.hypot(dx, dy):.2f} from {sid}')

# ------------------------------------------------------------------ the file

if set(boxes) != {r['id'] for r in manifest['regions']} or set(section_labels) != set(boxes):
    fail('the sections of the SVG and its manifest differ')

stations = []
for sid, n in nodes.items():
    st = dict(id=sid, label=n['label'], x=r2(n['x']), y=r2(n['y']), w=r2(n['w']), h=r2(n['h']),
              section=n['region'], lines=sorted(n['groups']))
    if sid in files:
        st['file'] = files[sid]
    else:
        st['steps'] = sorted(endings[sid])
    if sid in names:
        st['name'] = names[sid]
    stations.append(st)

sections = []
for r in manifest['regions']:
    sid = r['id']
    sec = dict(id=sid, label=r['label'], **boxes[sid], name=section_labels[sid])
    if sid in numbers:
        sec['number'] = numbers[sid]
    sections.append(sec)

out = dict(
    format=1,
    pipeline=PIPELINE,
    release=RELEASE,
    commit=COMMIT,
    sources=[
        dict(path=SOURCES[0] if SOURCES else
             f'docs/images/nf-core-{PIPELINE.split("/")[-1]}_metro_map_animated.svg',
             sha256=hashlib.sha256(svg_raw).hexdigest()),
        dict(path=SOURCES[1] if SOURCES else 'assets/metro_map.mmd',
             sha256=hashlib.sha256(mmd_raw).hexdigest()),
    ],
    laid_out_by=f'nf-metro {made_with.group(1)}',
    converted_by='tools/metro-map/convert.py',
    size=[manifest['width'], manifest['height']],
    scope=SCOPE,
    rule='A step belongs to a station when its full name ends with ":" and one of the '
         'station\'s steps, and the scope followed by ":" stands at its start or after a '
         'colon before that; letters\' case doesn\'t count.',
    lines=[dict(id=g['id'], label=g['label'], colour=g['color'].lower()) for g in manifest['groups']],
    sections=sections,
    stations=stations,
    stretches=stretches,
)


def dump(value):
    """One line for each section, station and stretch, so a pin moving
    shows as a readable change."""
    head = {k: v for k, v in value.items() if k not in ('lines', 'sections', 'stations', 'stretches')}
    parts = [json.dumps(k) + ': ' + json.dumps(v, ensure_ascii=False) for k, v in head.items()]
    for k in ('lines', 'sections', 'stations', 'stretches'):
        rows = ',\n    '.join(json.dumps(x, ensure_ascii=False, separators=(', ', ': ')) for x in value[k])
        parts.append(f'{json.dumps(k)}: [\n    {rows}\n  ]')
    return '{\n  ' + ',\n  '.join(parts) + '\n}\n'


sys.stdout.write(dump(out))
covered = sum(1 for name in steps if any(matches(name, e) for es in endings.values() for e in es))
sys.stderr.write(f'convert.py: {len(stations)} stations, {len(stretches)} stretches from '
                 f'{len(pieces)} pieces, {len(sections)} sections; {covered} of {len(steps)} steps '
                 f'match a station.\n')
