"""Drawings for docs/design/static-running-mark-plan.md: still marks in
place of the working spinner, and the metro map without its travelling dot.

Writes, beside this file:

- drawings.html: every mockup at its real size, dark by default, light under
  [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see one
  drawing alone (how the PNGs are made);
- with --png, <id>-light.png and <id>-dark.png for each drawing (one and a
  half pixels to the point), made by a headless Chromium named in the CHROME
  environment variable, each started with a fresh profile folder under
  PROFILES, a mock keychain and the basic password store.

Run it with a plain interpreter: /usr/bin/python3 -I build.py [--png]

The Guide, its footer, the Console and the rows are drawn as in
docs/design/ui/running-indicator/drawings.html (as built on 2026-12-07,
app/src/look.rs at Interface size 14, code size 14, Glass off), whose style
sheet and icons are read from there. The metro map is drawn from the app's
own map file (crates/daemon/assets/quick/metro/nf-core-rnaseq.json) the way
app/src/quick/guided/reads/metro.rs draws it, with the made-up run of the
check aid's `quick guided-pipeline running`. The marks are shapes Sandhill
already makes (the spinner's ring standing still, the busy dot), a circle
in the stroke of the catalog's step.done with half of it filled, the
catalog's `run`, and Lucide's hourglass at the revision the icon pipeline
pins (vendor/libraries.json), which the pipeline would pin if it were
chosen. The data is made up: a human bulk RNA-seq analysis of lung
fibroblasts, control and TGF-beta, four samples each.
"""

import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UI = os.path.join(HERE, '..')
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))

src = open(os.path.join(UI, 'running-indicator', 'drawings.html'), encoding='utf-8').read()
BASE_CSS = src[src.find('<style>') + 7: src.find('</style>')]
SYMS = dict(re.findall(r'<symbol id="i-([^"]+)"(.*?</symbol>)', src, flags=re.S))


def system_icon(name):
    s = open(os.path.join(UI, 'icons', 'system', name + '.svg'), encoding='utf-8').read()
    inner = s[s.find('>') + 1: s.rfind('</svg>')]
    return ' viewBox="0 0 16 16">' + inner + '</symbol>'


for n in ['step.done', 'step.failed', 'warning', 'refresh', 'run', 'chevron.down', 'interrupt', 'power', 'history', 'delete']:
    SYMS.setdefault(n, system_icon(n))

# Lucide's stroke on a 24 grid drawn at 16, as every catalog icon is.
LUCIDE = ('<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" '
          'stroke-linejoin="round" transform="matrix(0.666667 0 0 0.666667 0 0)">{}</g>')
# The half-filled circle: step.done's circle with its left half filled.
SYMS['m.half'] = (' viewBox="0 0 16 16">' + LUCIDE.format(
    '<circle cx="12" cy="12" r="10" /><path d="M12 2a10 10 0 0 0 0 20z" fill="currentColor" stroke="none" />') + '</symbol>')
# Lucide's hourglass, revision 53fab88f (the icon pipeline's pin).
SYMS['m.hourglass'] = (' viewBox="0 0 16 16">' + LUCIDE.format(
    '<path d="M5 22h14" /><path d="M5 2h14" />'
    '<path d="M17 22v-4.172a2 2 0 0 0-.586-1.414L12 12l-4.414 4.414A2 2 0 0 0 7 17.828V22" />'
    '<path d="M7 2v4.172a2 2 0 0 0 .586 1.414L12 12l4.414-4.414A2 2 0 0 0 17 6.172V2" />') + '</symbol>')


def ic(name, cls=''):
    return f'<svg class="ic {cls}" aria-hidden="true"><use href="#i-{name}"/></svg>'


# The spinner as built (look::motion::spinner_svg): its track the busy colour
# at 25%, a quarter of it in full from the top; here it never turns.
def quarter(cls=''):
    return (f'<svg class="spin {cls}" viewBox="0 0 16 16" aria-hidden="true"><circle class="t" cx="8" cy="8" r="6"/>'
            '<circle class="a" cx="8" cy="8" r="6" pathLength="100" stroke-dasharray="25 75" transform="rotate(-90 8 8)"/></svg>')


def mark(kind, prompt=False):
    """The running mark `kind` at the small icon size (12), or the Console
    prompt's (9)."""
    s9 = ' s9' if prompt else ''
    if kind == 'quarter':
        return quarter(s9)
    if kind == 'dot':
        return f'<span class="rm-dot{s9}"></span>'
    if kind == 'half':
        return f'<span class="busy-ic">{ic("m.half", "s12" + s9)}</span>'
    if kind == 'hourglass':
        return f'<span class="busy-ic">{ic("m.hourglass", "s12" + s9)}</span>'
    if kind == 'play':
        return f'<span class="busy-ic">{ic("run", "s12" + s9)}</span>'
    raise ValueError(kind)


CSS = BASE_CSS + r'''
  /* ---- What these drawings add ---- */
  .sh svg.ic.s9 { width: 9px; height: 9px; }
  .busy-ic { color: var(--busy); display: inline-flex; flex: none; }
  .rm-dot { width: 7px; height: 7px; border-radius: 50%; background: var(--busy); display: block; flex: none; margin: 2.5px; }
  .rm-dot.s9 { margin: 1px; }
  .sh .spin circle.a { stroke-linecap: round; }
  .scene { display: flex; flex-direction: column; gap: 8px; width: 500px; }
  .scene .top { display: flex; gap: 12px; align-items: flex-start; }
  .scene .side { display: flex; flex-direction: column; gap: 8px; width: 256px; flex: none; }
  .rail.solo { width: 232px; border-right: 0; }
  .rows { display: flex; flex-direction: column; background: var(--mid); }
  .rrow { display: flex; align-items: center; height: 28px; padding: 0 10px; gap: 6px; white-space: nowrap; font-size: 12px; position: relative; }
  .rrow:nth-child(even) { background: var(--ink6); }
  .rrow .nm { width: 64px; flex: none; }
  .rrow .st { display: flex; align-items: center; gap: 4px; flex: 1; min-width: 0; }
  .rrow .slot { width: 12px; height: 12px; display: inline-flex; align-items: center; justify-content: center; flex: none; }
  .rrow .rd { margin-left: auto; color: var(--gmu); font-variant-numeric: tabular-nums; }
  .err { color: var(--err); display: inline-flex; }
  .busyw { color: var(--busy); }
  .edge::before { content: ''; position: absolute; left: 0; top: 3px; bottom: 3px; width: 2px; border-radius: 1px; background: var(--busy); }
  .srow { position: relative; }
  .srow.edge::before { left: -4px; top: 6px; bottom: 6px; }
  .cl-out { display: flex; align-items: center; gap: 6px; height: 24px; padding: 0 10px; background: var(--mid); white-space: nowrap; }
  .cl-out .cap { font: 12px/1 ui-monospace, "SF Mono", SFMono-Regular, Menlo, monospace; color: var(--fa); }
  .cl-out .stt { font: 12px/1 ui-monospace, "SF Mono", SFMono-Regular, Menlo, monospace; color: var(--busy); font-variant-numeric: tabular-nums; }
  .cprompt .pm .busy-ic, .cprompt .pm .spin, .cprompt .pm .rm-dot { margin-left: 1px; }
  .timeline { display: grid; grid-template-columns: 58px 400px; gap: 8px 10px; align-items: center; }
  .timeline .at { color: #8a8a8a; font: 12px/1.3 -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; text-align: right; font-variant-numeric: tabular-nums; }
  .sheet { display: grid; grid-template-columns: 150px repeat(6, 74px); gap: 0; align-items: center; font: 12px/1.3 -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; }
  .sheet > div { height: 34px; display: flex; align-items: center; gap: 6px; padding: 0 8px; border-bottom: 1px solid var(--line); white-space: nowrap; }
  .sheet .hd { color: var(--gmu); height: 28px; }
  .sheet .lb { color: var(--text); font-weight: 600; }
  .sheet .lb small { font-weight: 400; color: var(--gmu); margin-left: 4px; }

  /* ---- The metro map (app/src/quick/guided/reads/metro.rs), as built ---- */
  .sh { --metro: #34C57E; --hair: #262626; }
  [data-gx-theme=light] .sh { --metro: #2DB572; --hair: #E5E5E5; }
  .mapbox { background: var(--mid); }
  svg.map { display: block; overflow: visible; font: 500 12px -apple-system, BlinkMacSystemFont, "SF Pro Text", sans-serif; }
  svg.map .sec { fill: var(--mu); fill-opacity: .06; stroke: var(--hair); stroke-width: .5; }
  svg.map .sec.off { fill: none; stroke-dasharray: 3 3; stroke-opacity: .6; }
  svg.map .sect { fill: var(--mu); font-weight: 600; }
  svg.map .sect.off { fill-opacity: .35; }
  svg.map .other { fill: none; stroke: var(--mu); stroke-opacity: .16; }
  svg.map .mine { fill: none; stroke: var(--metro); }
  svg.map .mine.ahead { stroke-opacity: .36; }
  svg.map .st { fill: var(--panel); }
  svg.map .st-notinrun { fill: none; stroke: var(--mu); stroke-opacity: .35; stroke-width: 1; }
  svg.map .st-waiting { fill: none; stroke: var(--mu); stroke-width: 1.25; }
  svg.map .st-running { fill: none; stroke: var(--busy); stroke-width: 1.75; }
  svg.map .st-done, svg.map .st-partdone { fill: none; stroke: var(--ok); stroke-width: 1.25; }
  svg.map .fill { fill: var(--ok); }
  svg.map .halo { fill: none; stroke: var(--busy); stroke-opacity: .4; stroke-width: 2; }
  svg.map .nm { fill: var(--text); }
  svg.map .nm.waiting { fill: var(--mu); }
  svg.map .nm.notinrun { fill: var(--mu); fill-opacity: .35; }
  svg.map .cnt { fill: var(--mu); }
  svg.map .dot-ring { fill: var(--busy); }
  svg.map .dot-in { fill: #FFFFFF; }
  svg.map .page { fill: var(--panel); stroke: var(--mu); stroke-width: 1; }
  .legend { display: flex; align-items: center; gap: 14px; padding: 6px 10px 8px; font-size: 12px; white-space: nowrap; }
  .legend .lg { display: inline-flex; align-items: center; gap: 6px; }
  .legend .src { margin-left: auto; color: var(--gmu); }
'''

# ---- The Guide's pieces --------------------------------------------------------


def step_list(run_mark, run_words_cls='', edge=False, states='guide'):
    """The step list (the Guide's left rail), Find changed genes running."""
    def row(m, name, sub, on=False, extra=''):
        cls = 'srow' + (' on' if on else '') + extra
        return (f'<div class="{cls}"><span class="mk">{m}</span><span class="tx"><span class="nm">{name}</span>'
                f'<span class="su">{sub}</span></span></div>')
    done = f'<span class="ok">{ic("step.done")}</span>'
    if states == 'dots':
        done = '<span class="rm-dot" style="background:var(--ok)"></span>'
        stale = '<span class="rm-dot" style="background:var(--mu)"></span>'
        todo = '<span class="rm-dot" style="background:var(--fa)"></span>'
    else:
        stale = f'<span class="mu">{ic("refresh")}</span>'
        todo = '<span class="ring"></span>'
    running = (f'<span class="{run_words_cls}">Running · <span class="num">1m 12s</span></span>' if run_words_cls
               else 'Running · <span class="num">1m 12s</span>')
    return ('<div class="sh crop" style="width:232px"><div class="rail solo">'
            + row(done, '1 Your samples', '8 samples · control and TGF-β')
            + row(done, '2 Quality check', 'The samples group by treatment')
            + row(run_mark, '3 Find changed genes', running, on=True, extra=' edge' if edge else '')
            + row(stale, '4 Pathways', 'Out of date: run it again')
            + row(todo, '5 Report', 'Write the report to finish.')
            + '</div></div>')


def footer(run_mark, width=500, busy_time=False):
    t = '<span class="num">1m 12s</span>'
    if busy_time:
        t = f'<span class="busyw">{t}</span>'
    return (f'<div class="sh crop" style="width:{width}px"><div class="gfoot"><span class="msg"><span class="mark">{run_mark}</span>'
            f'<span>Finding changed genes… · {t} so far <span class="faintt">· last time <span class="num">1m 52s</span></span></span>'
            '</span><span class="btn">Stop</span></div></div>')


CHEAD = ('<div class="chead"><span class="ctrack"><span class="ctab on">Console</span><span class="ctab">Terminal</span>'
         '<span class="ctab">Jobs</span></span><span class="grow"></span><span class="cpick"><i class="kdot"></i>'
         f'<span class="mu">{ic("chevron.down")}</span></span><span class="cbtn">{ic("refresh")}</span>'
         f'<span class="cbtn">{ic("power")}</span><span class="cbtn">{ic("interrupt")}</span>'
         f'<span class="cbtn">{ic("history")}</span><span class="cbtn">{ic("delete")}</span>'
         f'<span class="cbtn" style="transform:scaleY(-1)">{ic("chevron.down")}</span></div>')


def prompt_line(pm, right, width=500, head=True):
    """The minimized Console: its tabs and the prompt line."""
    return (f'<div class="sh crop" style="width:{width}px"><div class="con min">' + (CHEAD if head else '')
            + f'<div class="cprompt code"><span class="pm">{pm}</span><span class="caret"></span>'
            f'<span class="rt">{right}</span></div></div></div>')


def cell_line(run_mark):
    return ('<div class="sh crop" style="width:256px"><div class="cl-out"><span class="cap">Output [7]</span>'
            f'{run_mark}<span class="stt">running 12s</span></div></div>')


def count_rows(rows):
    """Rows of the quick count's table: the sample, its mark and state, its reads."""
    out = []
    for name, m, words, reads, extra in rows:
        out.append(f'<div class="rrow{extra}"><span class="nm">{name}</span><span class="st"><span class="slot">{m}</span>'
                   f'<span>{words}</span></span><span class="rd">{reads}</span></div>')
    return '<div class="sh crop" style="width:256px"><div class="rows">' + ''.join(out) + '</div></div>'


def scene(kind):
    """Q1290: the same places with the running mark `kind`."""
    m = mark(kind)
    rows = [('ctrl_3', f'<span class="ok">{ic("step.done", "s12")}</span>', 'Done', '33.0 million', ''),
            ('ctrl_4', m, 'Counting', '', ''),
            ('tgfb_1', '', '<span class="mu">Waiting</span>', '', '')]
    return ('<div class="scene"><div class="top">' + step_list(m)
            + '<div class="side">' + cell_line(m) + count_rows(rows) + '</div></div>'
            + footer(m)
            + prompt_line(mark(kind, prompt=True), '<span class="busyt">running <span class="num">48s</span></span>')
            + '</div>')


def colours(way):
    """Q1291: how running, waiting, done and failed stay apart."""
    if way == 'only':
        dot = lambda c: f'<span class="rm-dot" style="background:var(--{c})"></span>'  # noqa: E731
        run = dot('busy')
        rows = [('ctrl_3', dot('ok'), 'Done', '33.0 million', ''),
                ('ctrl_4', run, 'Counting', '', ''),
                ('tgfb_1', dot('fa'), '<span class="mu">Waiting</span>', '', ''),
                ('tgfb_3', dot('err'), 'Failed', '', '')]
        return ('<div class="scene"><div class="top">' + step_list(run, states='dots')
                + '<div class="side">' + count_rows(rows) + '</div></div></div>')
    run = mark('half')
    edge = way == 'edge'
    counting = '<span class="busyw">Counting</span>' if edge else 'Counting'
    rows = [('ctrl_3', f'<span class="ok">{ic("step.done", "s12")}</span>', 'Done', '33.0 million', ''),
            ('ctrl_4', run, counting, '', ' edge' if edge else ''),
            ('tgfb_1', '', '<span class="mu">Waiting</span>', '', ''),
            ('tgfb_3', f'<span class="err">{ic("step.failed", "s12")}</span>', 'Failed', '', '')]
    return ('<div class="scene"><div class="top">' + step_list(run, run_words_cls='busyw' if edge else '', edge=edge)
            + '<div class="side">' + count_rows(rows) + '</div></div>'
            + footer(run, busy_time=edge) + '</div>')


def timeline(way):
    """Q1292: the minimized Console's prompt line as a command of 1m 56s runs."""
    m = mark('half', prompt=True)
    running = lambda t: f'<span class="busyt">running <span class="num">{t}</span></span>'  # noqa: E731
    took = '<span class="donet">took <span class="num">1m 56s</span></span>'
    shown = {
        '1s': [('0.5 秒', m, ''), ('2 秒', m, running('2.0s')), ('48 秒', m, running('48s')), ('结束后', '&gt;', took)],
        '3s': [('0.5 秒', m, ''), ('2 秒', m, ''), ('48 秒', m, running('48s')), ('结束后', '&gt;', took)],
        'end': [('0.5 秒', m, ''), ('2 秒', m, ''), ('48 秒', m, ''), ('结束后', '&gt;', took)],
    }[way]
    cells = ''.join(f'<span class="at">{at}</span>' + prompt_line(pm, right, width=400, head=False)
                    for at, pm, right in shown)
    return f'<div class="timeline">{cells}</div>'


def places(kind='half'):
    """The mark `kind` in the places the option drawings don't show: the
    Console tab while the Terminal is in front, a counting page's footer,
    the full pipeline's rows, the Pipeline map tab's bar, the Jobs list."""
    m = mark(kind)
    head = ('<div class="sh crop" style="width:500px"><div class="con min"><div class="chead"><span class="ctrack">'
            f'<span class="ctab">{m}Console<span class="busyt num">48s</span></span><span class="ctab on">Terminal</span>'
            '<span class="ctab">Jobs</span></span><span class="grow"></span>'
            f'<span class="cbtn">{ic("history")}</span><span class="cbtn">{ic("delete")}</span>'
            f'<span class="cbtn" style="transform:scaleY(-1)">{ic("chevron.down")}</span></div></div></div>')
    foot = ('<div class="sh crop" style="width:640px"><div class="gfoot"><span class="msg">'
            f'<span class="mark">{m}</span><span>Sample 5 of 8 · counting · <span class="num">42m 10s</span> so far · about '
            '<span class="num">31m</span> left</span></span><span class="btn">Show Log</span><span class="btn">Stop</span></div></div>')
    bar = ('<div class="sh crop" style="width:640px"><div class="topline"><b>nf-core/rnaseq 3.28.0</b>'
           '<span style="color:var(--mu)">STAR and Salmon · nf-core’s default settings</span><span class="grow"></span>'
           f'{m}<span style="flex:none">2 of 8 samples done · 2 measuring quality · <span class="num">1h 12m</span> so far</span></div></div>')
    rows = count_rows([('ctrl_4', m, 'Counting', '', ''), ('tgfb_2', m, 'Aligning', '', ''),
                       ('tgfb_4', '', '<span class="mu">Waiting</span>', '', '')])
    job = ('<div class="sh crop" style="width:372px"><div class="rows"><div class="rrow" style="gap:8px">'
           f'<span class="slot">{m}</span><span>nextflow run nf-core/rnaseq</span>'
           '<span class="rd"><span class="num">12m 04s</span> · 3% CPU · 1.2 GB</span></div></div></div>')
    return ('<div class="scene" style="width:640px">' + head + foot + bar
            + f'<div class="top">{rows}{job}</div></div>')


def marks_sheet():
    """Every candidate beside the marks of the other states, at real size."""
    states = [f'<span class="ok">{ic("step.done", "s12")}</span>', f'<span class="err">{ic("step.failed", "s12")}</span>',
              f'<span class="warn">{ic("warning", "s12")}</span>', f'<span class="mu">{ic("refresh", "s12")}</span>',
              '<span class="ring"></span>']
    head = ('<div class="hd"></div><div class="hd">运行中</div><div class="hd">完成</div><div class="hd">失败</div>'
            '<div class="hd">有问题</div><div class="hd">过期了</div><div class="hd">还没运行</div>')
    rows = ''
    for kind, name, note in [('half', 'A', '半满的圆'), ('quarter', 'B', '停住的转圈'),
                             ('hourglass', 'C', '沙漏'), ('dot', 'D', '实心点'), ('play', 'E', '播放三角')]:
        rows += (f'<div class="lb">{name}<small>{note}</small></div><div>{mark(kind)}<span style="display:inline-flex;margin-left:6px">{mark(kind, prompt=True)}</span></div>'
                 + ''.join(f'<div>{s}</div>' for s in states))
    return f'<div class="sh crop" style="width:604px;padding:4px 8px 6px"><div class="sheet">{head}{rows}</div></div>'


# ---- The metro map -------------------------------------------------------------

MAP = json.load(open(os.path.join(REPO, 'crates/daemon/assets/quick/metro/nf-core-rnaseq.json'), encoding='utf-8'))
STATIONS = {st['id']: st for st in MAP['stations']}
# The check aid's `quick guided-pipeline running` (app/src/quick/checks.rs).
ROUTE = [('fastq_in', True), ('cat_fastq', False), ('fastqc_raw', True), ('umi_tools_extract', False),
         ('trimgalore', True), ('fastqc_trimmed', False), ('bbsplit', False), ('ribodetector', False),
         ('fastqc_filtered', False), ('infer_strandedness', True), ('star', True), ('umi_tools_dedup', False),
         ('salmon_quant', True), ('tximport_ga', True), ('summarized_exp_ga', True), ('picard', True),
         ('bedtools', True), ('bedgraph', True), ('stringtie', True), ('rseqc', True), ('preseq', False),
         ('qualimap', True), ('dupradar', True), ('featurecounts', True), ('deseq2_pca', True),
         ('kraken2', False), ('multiqc_final', True), ('report_final', True)]
STOP = {sid for sid, stop in ROUTE if stop}
# The same in the route's order, so the drawings come out the same each time.
STOPS = [sid for sid, stop in ROUTE if stop]
ON_ROUTE = {sid for sid, _ in ROUTE}
AT = {'fastq_in': (8, 0), 'fastqc_raw': (8, 0), 'trimgalore': (8, 0), 'infer_strandedness': (8, 0),
      'star': (5, 2), 'salmon_quant': (4, 1), 'picard': (3, 1), 'bedtools': (3, 0), 'stringtie': (3, 0),
      'bedgraph': (2, 1), 'rseqc': (2, 1), 'qualimap': (2, 0), 'dupradar': (2, 0), 'featurecounts': (2, 0)}
STUDY = {'tximport_ga', 'summarized_exp_ga', 'deseq2_pca', 'multiqc_final', 'report_final'}


def state_of(sid):
    if sid not in ON_ROUTE or sid not in STOP:
        return 'notinrun', 0, 0
    total = 1 if sid in STUDY else 8
    done, busy = AT.get(sid, (0, 0))
    if busy:
        return 'running', done, total
    if done >= total:
        return 'done', done, total
    if done:
        return 'partdone', done, total
    return 'waiting', done, total


def chain_into(sid, line='star_salmon'):
    """The stretches of this run's line from the stop before `sid` to it."""
    out, cur = [], sid
    while True:
        prev = [s for s in MAP['stretches'] if s['line'] == line and s['end'] == cur]
        if not prev:
            break
        out.insert(0, prev[0])
        cur = prev[0]['start']
        if cur in STOP:
            break
    return out


RANK = {'running': 1, 'partdone': 2, 'done': 3, 'waiting': 4, 'notinrun': 5}


def metro(width, view=None, look='ring', dot_at=0.6, pad=8):
    """The map `width` points wide, or the part `view` (x0, y0, x1, y1 in the
    map's units) at the scale it has at `width`; `look`: ring (no dot, a
    still ring), still (the dot standing 60% along), moving (today's dot)."""
    x0, y0, x1, y1 = 0.0, 0.0, float(MAP['size'][0]), float(MAP['size'][1])
    s = (width - 2 * pad) / (x1 - x0)
    if view:
        x0, y0, x1, y1 = view
    w = (x1 - x0) * s + 2 * pad
    h = (y1 - y0) * s + 2 * pad
    ox, oy = pad - x0 * s, pad - y0 * s
    at = lambda x, y: (ox + x * s, oy + y * s)  # noqa: E731
    lw = max(3 * s, 1.6)
    out = [f'<svg class="map" width="{w:.0f}" height="{h:.0f}" viewBox="0 0 {w:.1f} {h:.1f}">']
    for sec in MAP['sections']:
        used = any(st['section'] == sec['id'] and st['id'] in STOP for st in MAP['stations'])
        x, y = at(sec['x'], sec['y'])
        off = '' if used else ' off'
        out.append(f'<rect class="sec{off}" x="{x:.1f}" y="{y:.1f}" width="{sec["w"] * s:.1f}" height="{sec["h"] * s:.1f}" rx="6"/>')
        out.append(f'<text class="sect{off}" x="{x + 2:.1f}" y="{y - 3:.1f}">{sec["label"]}</text>')
    out.append(f'<g transform="matrix({s:.5f} 0 0 {s:.5f} {ox:.2f} {oy:.2f})" stroke-linecap="round" stroke-linejoin="round">')
    mine = {}
    for sid in STOPS:
        for stretch in chain_into(sid):
            mine[id(stretch)] = sid
    for stretch in MAP['stretches']:
        if id(stretch) not in mine:
            out.append(f'<path class="other" d="{stretch["d"]}" stroke-width="{lw * 0.8 / s:.3f}"/>')
    for stretch in MAP['stretches']:
        sid = mine.get(id(stretch))
        if sid:
            state, done, _ = state_of(sid)
            solid = done > 0 or state == 'done'
            out.append(f'<path class="mine{"" if solid else " ahead"}" d="{stretch["d"]}" stroke-width="{lw / s:.3f}"/>')
    # The path each dot travels, hidden: its stretch from the stop before.
    for sid in STOPS:
        if state_of(sid)[0] == 'running' and look != 'ring':
            d = ' '.join(st['d'] for st in chain_into(sid))
            out.append(f'<path class="trip" data-station="{sid}" d="{d}" fill="none" stroke="none"/>')
    out.append('</g>')
    named = []
    for st in MAP['stations']:
        cx, cy = at(st['x'], st['y'])
        state, done, total = state_of(st['id'])
        if st.get('file'):
            pw, ph = max(22 * s, 11), max(28 * s, 14)
            px_, py_ = cx - pw / 2, cy - ph / 2
            f = pw * 0.3
            out.append(f'<path class="page" d="M{px_:.1f},{py_:.1f} L{px_ + pw - f:.1f},{py_:.1f} L{px_ + pw:.1f},{py_ + f:.1f} '
                       f'L{px_ + pw:.1f},{py_ + ph:.1f} L{px_:.1f},{py_ + ph:.1f} Z"/>')
            continue
        sw, sh_ = max(st['w'] * s, 6), max(st['h'] * s, 8)
        r = min(sw, sh_) / 2
        rx, ry = cx - sw / 2, cy - sh_ / 2
        out.append(f'<rect class="st" x="{rx:.2f}" y="{ry:.2f}" width="{sw:.2f}" height="{sh_:.2f}" rx="{r:.2f}"/>')
        share = 1.0 if state == 'done' else (done / total if total and state in ('running', 'partdone') else 0)
        if share > 0:
            fh = sh_ * share
            cid = f'c-{st["id"]}-{width}-{look}'
            out.append(f'<clipPath id="{cid}"><rect x="{rx:.2f}" y="{ry:.2f}" width="{sw:.2f}" height="{sh_:.2f}" rx="{r:.2f}"/></clipPath>'
                       f'<rect class="fill" clip-path="url(#{cid})" x="{rx:.2f}" y="{ry + sh_ - fh:.2f}" width="{sw:.2f}" height="{fh:.2f}"/>')
        out.append(f'<rect class="st-{state}" x="{rx:.2f}" y="{ry:.2f}" width="{sw:.2f}" height="{sh_:.2f}" rx="{r:.2f}"/>')
        if state == 'running' and look == 'ring':
            out.append(f'<rect class="halo" x="{rx - 3:.2f}" y="{ry - 3:.2f}" width="{sw + 6:.2f}" height="{sh_ + 6:.2f}" rx="{r + 3:.2f}"/>')
        if st.get('name') and state != 'notinrun':
            named.append((RANK[state], st, state, done, total))
    named.sort(key=lambda t: t[0])
    placed = []
    for _, st, state, done, total in named:
        nm = st['name']
        count = f' {done}/{total}' if state in ('running', 'partdone') and total > 1 else ''
        tw = 6.6 * len(nm['text']) + 6.6 * len(count)
        x, y = at(nm['x'], nm['y'])
        x_ = {'middle': x - tw / 2, 'end': x - tw}.get(nm.get('anchor', 'start'), x)
        base = nm.get('baseline', 'auto')
        top = {'hanging': y, 'central': y - 6}.get(base, y - 12)
        box = (x_ - 1, top - 1, x_ + tw + 1, top + 13)
        if any(box[0] < b[2] and b[0] < box[2] and box[1] < b[3] and b[1] < box[3] for b in placed):
            continue
        placed.append(box)
        dom = {'hanging': 'hanging', 'central': 'central'}.get(base, 'auto')
        cls = 'nm' + (' waiting' if state == 'waiting' else '')
        out.append(f'<text class="{cls}" x="{x_:.1f}" y="{y:.1f}" dominant-baseline="{dom}">{nm["text"]}'
                   + (f'<tspan class="cnt">{count}</tspan>' if count else '') + '</text>')
    if look != 'ring':
        share = 0.6 if look == 'still' else dot_at
        for sid in STOPS:
            if state_of(sid)[0] == 'running':
                out.append(f'<g class="dot" data-station="{sid}" data-share="{share}" data-s="{s:.5f}" data-ox="{ox:.2f}" data-oy="{oy:.2f}">'
                           '<circle class="dot-ring" r="3.75"/><circle class="dot-in" r="2"/></g>')
    out.append('</svg>')
    return ''.join(out)


def legend(look):
    run = ('<svg width="16" height="14" viewBox="0 0 16 14"><rect x="5" y="3" width="6" height="8" rx="3" fill="none" stroke="var(--busy)" stroke-width="1.75"/>'
           + ('<rect x="2" y="0" width="12" height="14" rx="6" fill="none" stroke="var(--busy)" stroke-opacity=".4" stroke-width="2"/>' if look == 'ring' else '')
           + '</svg>')
    done = '<svg width="16" height="14" viewBox="0 0 16 14"><rect x="5" y="3" width="6" height="8" rx="3" fill="var(--ok)" stroke="var(--ok)" stroke-width="1.25"/></svg>'
    wait = '<svg width="16" height="14" viewBox="0 0 16 14"><rect x="5" y="3" width="6" height="8" rx="3" fill="none" stroke="var(--mu)" stroke-width="1.25"/></svg>'
    off = '<svg width="16" height="14" viewBox="0 0 16 14"><rect x="5" y="3" width="6" height="8" rx="3" fill="none" stroke="var(--mu)" stroke-opacity=".35" stroke-width="1"/></svg>'
    return (f'<div class="legend"><span class="lg">{done}Done</span><span class="lg">{run}Running</span>'
            f'<span class="lg">{wait}Waiting</span><span class="lg">{off}Not in this run</span>'
            '<span class="src">nf-core/rnaseq 3.28.0 · STAR and Salmon</span></div>')


# The part of the map around STAR and Salmon, at the run page's scale with
# the AI hidden at 1512 (the map 1,100 points wide).
CROP = (300, 40, 1340, 262)


def map_crop(look, dot_at=0.6):
    return f'<div class="sh crop mapbox">{metro(1100, CROP, look, dot_at)}</div>'


def map_page(look):
    return f'<div class="sh crop mapbox" style="width:1100px">{metro(1100, None, look)}{legend(look)}</div>'


# ---- The drawings --------------------------------------------------------------


def drawings():
    return [
        ('marks', 'Every candidate at 12 points (and 9 in the prompt), beside the other states', marks_sheet()),
        ('mark-half', 'A: a half-filled circle', scene('half')),
        ('places', 'A in the other places: the Console tab, a counting page’s footer, the pipeline’s rows, the map tab’s bar, the Jobs list', places('half')),
        ('mark-quarter', 'B: the ring with its quarter, standing still', scene('quarter')),
        ('mark-hourglass', 'C: an hourglass', scene('hourglass')),
        ('mark-dot', 'D: a filled dot', scene('dot')),
        ('colour-shape', 'Colours A: a shape and a colour for each state', colours('shape')),
        ('colour-only', 'Colours B: one dot, a colour for each state', colours('only')),
        ('colour-edge', 'Colours C: as A, with a line at the running row’s edge and its words in the busy colour', colours('edge')),
        ('time-1s', 'Time A: from 1 second', timeline('1s')),
        ('time-3s', 'Time B: from 3 seconds, as now', timeline('3s')),
        ('time-end', 'Time C: only at the end', timeline('end')),
        ('map-ring', 'Map A: no dot; a still ring around each working station', map_crop('ring')),
        ('map-still', 'Map B: the dot standing still 60% along', map_crop('still')),
        ('map-moving', 'Map C: today, the dot travelling (here a third of the way)', map_crop('moving', dot_at=0.33)),
        ('map-ring-page', 'Map A on the run page, 1,100 points wide', map_page('ring')),
    ]


DOTS_JS = r'''
document.querySelectorAll('svg.map g.dot').forEach(function (g) {
  var svg = g.ownerSVGElement;
  var trip = svg.querySelector('path.trip[data-station="' + g.dataset.station + '"]');
  if (!trip) return;
  var s = +g.dataset.s, ox = +g.dataset.ox, oy = +g.dataset.oy;
  var p = trip.getPointAtLength(trip.getTotalLength() * +g.dataset.share);
  g.setAttribute('transform', 'translate(' + (ox + p.x * s).toFixed(2) + ' ' + (oy + p.y * s).toFixed(2) + ')');
});
'''


def write_drawings():
    syms = '\n'.join(f'<symbol id="i-{k}"{v}' for k, v in sorted(SYMS.items()))
    figs = '\n'.join(f'<figure class="drawing" id="{i}"><p>{i}: {t}</p>{h}</figure>' for i, t, h in drawings())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Still running marks: drawings</title>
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
<!-- The drawings of docs/design/static-running-mark-plan.md, at their real
     size, dark by default, light under [data-gx-theme=light]. Open with
     #<id>-light or #<id>-dark to see one drawing alone (how the PNGs beside
     it are made). Made-up data; build.py makes this file. -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true">
{syms}
</svg>
{figs}
<script>
{DOTS_JS}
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
    flags = ['--headless', '--disable-gpu', '--hide-scrollbars', '--use-mock-keychain', '--password-store=basic']
    for fid, _, _ in drawings():
        if only and fid not in only:
            continue
        for theme in ('light', 'dark'):
            one = f'{fid}-{theme}'
            profile = os.path.join(profiles, one)
            os.makedirs(profile)
            dom = subprocess.run([chrome, *flags, f'--user-data-dir={profile}-size', '--window-size=1600,1200',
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


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        write_pngs([a for a in sys.argv[1:] if not a.startswith('--')])
