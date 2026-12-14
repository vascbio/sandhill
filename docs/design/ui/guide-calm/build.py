"""Drawings for docs/design/guide-calm-plan.md (a calmer Bulk RNA-seq Guide page).

Writes, beside this file:

- drawings.html: every mockup at its real size, dark by default, light under
  [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see one
  drawing alone (how the PNGs are made);
- with --png, <id>-light.png and <id>-dark.png for each drawing (one and a
  quarter pixels to the point), made by a headless Chromium named in the
  CHROME environment variable (a fresh profile folder under PROFILES, a mock
  keychain and the basic password store).

Run it with a plain interpreter: /usr/bin/python3 -I build.py [--png [ids…]]

The window, the step list, the console and the AI tab come from
docs/design/ui/ai-guide/build.py, which draws them as built (app/src/look.rs
at Interface size 14, Glass off). The figures in fig/ are the real ones the
Guide saved for GEO's GSE52778 (human airway smooth muscle cells, eight
samples, untreated or dexamethasone, four cell lines), run in a test app on
2026-12-13; fig/warn-* come from the same counts with GSM1275863's group
changed to untreated, which gives the Quality check's real warning. The
metro map in fig/map-* is the built map, cropped from the test app's window.

What is new here, and so not in the app: everything the plan proposes. The
Ask AI entries and the suggestion card are the ones built on ghostex/ai-a
(docs/design/ai-guide-plan.md, "As built"), drawn where they will sit.
"""
import importlib.util
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UI = os.path.join(HERE, '..')

_spec = importlib.util.spec_from_file_location('aiguide_build', os.path.join(UI, 'ai-guide', 'build.py'))
base = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(base)

ic, btn, ASK, CODEX = base.ic, base.btn, base.ASK, base.CODEX
base.PROJECT = 'airway-dexamethasone'
base.CONSOLE = base.CONSOLE.replace('R 4.5', 'R 4.6.2 · IRkernel')
RAIL_W = 232

CSS = base.CSS + r'''
  /* ---- Calm: the step's parts (proposed) ---- */
  .gin.calm { gap: 0; padding: 10px 16px 16px; }
  .calm .gtrow { min-height: 25px; }
  .calm .res { color: var(--gmu); margin-top: 2px; }
  .calm .res b { color: var(--text); font-weight: 400; }
  .calm .about { display: inline-flex; align-items: center; gap: 4px; color: var(--mu); margin-top: 6px; font-size: 13px; width: max-content; }
  .calm .about svg.ic { width: 12px; height: 12px; }
  .calm .about.open { color: var(--gmu); }
  .calm .aboutx { color: var(--gmu); max-width: 560px; margin-top: 4px; }
  .calm .block { margin-top: 16px; }
  .calm .block.s12 { margin-top: 12px; }
  .stats { display: flex; gap: 22px; align-items: baseline; }
  .stats .st { display: flex; align-items: baseline; gap: 6px; color: var(--gmu); }
  .stats .st b { font-size: 22px; line-height: 26px; font-weight: 600; color: var(--text); font-variant-numeric: tabular-nums; }
  .stats .st b.hi { color: #E41A1C; } .stats .st b.lo { color: #1F78B4; }
  .sh .stats .st b.hi { color: #FB9A99; } .sh .stats .st b.lo { color: #A6CEE3; }
  [data-gx-theme=light] .sh .stats .st b.hi { color: #E41A1C; } [data-gx-theme=light] .sh .stats .st b.lo { color: #1F78B4; }
  .cgrid { display: flex; flex-wrap: wrap; gap: 14px 12px; align-items: flex-start; }
  .cfig { display: flex; flex-direction: column; gap: 5px; min-width: 0; flex: none; }
  .cfig .pic { width: 100%; aspect-ratio: 4 / 3; background: #fff; border-radius: 6px; overflow: hidden; display: flex; align-items: center; justify-content: center; }
  [data-gx-theme=light] .cfig .pic { box-shadow: inset 0 0 0 .5px var(--hair); }
  .cfig .pic img { width: 100%; height: 100%; object-fit: contain; display: block; }
  .cfig .fcap { display: flex; align-items: center; gap: 6px; min-height: 23px; white-space: nowrap; }
  .cfig .fcap .nm { overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .cfig .fcap .grow { flex: 1; }
  .cfig .fcap .ghost { visibility: hidden; }
  .tbls { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .tbls .tl { color: var(--gmu); margin-right: 2px; }
  .tbls .btn svg.ic { width: 12px; height: 12px; color: var(--mu); }
  /* the notes column */
  .cnotes { display: flex; flex-direction: column; gap: 14px; padding-top: 4px; }
  .wline { display: flex; gap: 6px; align-items: flex-start; padding: 6px 6px 6px 8px; border-radius: 6px; background: rgba(245, 158, 11, .10); }
  .wline > .w { color: var(--warn); margin-top: 2px; flex: none; }
  .wline > .w svg.ic { width: 12px; height: 12px; }
  .wline .t { flex: 1; min-width: 0; }
  .wline .aib { margin-top: -1px; }
  .passed { display: flex; align-items: center; gap: 6px; color: var(--gmu); }
  .passed .ok svg.ic { width: 12px; height: 12px; }
  .passed svg.ic.chev { width: 12px; height: 12px; color: var(--mu); }
  .passed.open { color: var(--text); }
  .plist { display: flex; flex-direction: column; gap: 6px; margin-top: -6px; padding-left: 18px; color: var(--gmu); }
  .cnotes .look { max-width: none; }
  /* the footer */
  .gfoot .msg .warn svg.ic, .gfoot .msg .ok svg.ic { width: 14px; height: 14px; }
  .gfoot .msg .d { color: var(--mu); }
  /* Your samples: plain values, one group of what the sheet offers */
  .stab { border: .5px solid var(--hair); border-radius: 12px; overflow: hidden; font-variant-numeric: tabular-nums; }
  .stab .r { display: flex; align-items: center; height: 30px; padding: 0 10px; white-space: nowrap; gap: 0; }
  .stab .r + .r { border-top: 1px solid var(--line); }
  .stab .r.h { color: var(--gmu); height: 30px; }
  .stab .r > span { flex: none; overflow: hidden; text-overflow: ellipsis; }
  .stab .v { display: inline-flex; align-items: center; gap: 3px; }
  .stab .v svg.ic { width: 10px; height: 10px; color: var(--fa); }
  .stab .cbx { width: 14px; height: 14px; border-radius: 4px; background: var(--acc); display: inline-flex; align-items: center; justify-content: center; color: var(--onacc); }
  .stab .cbx svg.ic { width: 10px; height: 10px; }
  .stab .addf { color: var(--mu); display: inline-flex; align-items: center; gap: 4px; }
  .sgroup { border: .5px solid var(--hair); border-radius: 12px; display: flex; flex-direction: column; flex: none; }
  .sgroup .gr { display: flex; flex-direction: column; gap: 6px; padding: 10px 12px; }
  .sgroup .gr + .gr { border-top: 1px solid var(--line); }
  .sgroup .gr .k { color: var(--gmu); font-size: 12px; line-height: 16px; }
  .sgroup .gr .fl { display: flex; align-items: center; gap: 6px; }
  .sgroup .gr .fl svg.ic { width: 12px; height: 12px; color: var(--mu); }
  .sgroup .gr .bs { display: flex; gap: 6px; flex-wrap: wrap; }
  .sline { display: flex; gap: 6px; align-items: flex-start; }
  .sline .ok svg.ic { width: 12px; height: 12px; }
  .sline .ok { margin-top: 2px; flex: none; }
  .sline .sub { color: var(--gmu); }
  /* the run page */
  .rprog { display: flex; flex-direction: column; gap: 6px; }
  .rprog .bar { height: 4px; border-radius: 2px; background: var(--ink8); overflow: hidden; }
  .rprog .bar i { display: block; height: 100%; background: var(--text); border-radius: 2px; }
  .mapbox { border: .5px solid var(--hair); border-radius: 12px; overflow: hidden; background: var(--mid); }
  .mapbox img { display: block; width: 100%; }
  .mapbox img.lt { display: none; }
  [data-gx-theme=light] .mapbox img.lt { display: block; } [data-gx-theme=light] .mapbox img.dk { display: none; }
  .mapfold { display: flex; align-items: center; gap: 4px; font-weight: 600; margin-bottom: 6px; }
  .mapfold svg.ic { width: 12px; height: 12px; color: var(--mu); }
  .rtab { border: .5px solid var(--hair); border-radius: 12px; overflow: hidden; font-variant-numeric: tabular-nums; }
  .rtab .r { display: flex; align-items: center; height: 27px; padding: 0 10px; white-space: nowrap; }
  .rtab .r + .r { border-top: 1px solid var(--line); }
  .rtab .r.h { color: var(--gmu); }
  .rtab .r > span { flex: none; display: inline-flex; align-items: center; gap: 6px; }
  .rtab .r > span.n { justify-content: flex-end; }
  .rtab .ok svg.ic, .rtab .run svg.ic { width: 12px; height: 12px; }
  .rtab .run { color: var(--acc); }
  .rtab .wt { color: var(--gmu); }
  .runmark { width: 12px; height: 12px; border-radius: 50%; border: 1.5px solid var(--acc); position: relative; overflow: hidden; flex: none; box-sizing: border-box; }
  .runmark::after { content: ''; position: absolute; left: 0; top: 0; bottom: 0; width: 50%; background: var(--acc); }
  .srow .mk .runmark { width: 13px; height: 13px; }
  /* a highlight ring around what a drawing points at */
  .hl { outline: 2px solid #F59E0B; outline-offset: 3px; border-radius: 6px; }
'''

# ---------------------------------------------------------------- the data (real, GSE52778)

SAMPLES = [('GSM1275862', 'untreated', 'N61311'), ('GSM1275863', 'dexamethasone', 'N61311'),
           ('GSM1275866', 'untreated', 'N052611'), ('GSM1275867', 'dexamethasone', 'N052611'),
           ('GSM1275870', 'untreated', 'N080611'), ('GSM1275871', 'dexamethasone', 'N080611'),
           ('GSM1275874', 'untreated', 'N061011'), ('GSM1275875', 'dexamethasone', 'N061011')]

RAIL_NOW = [('skip', '1 Experiment design', 'Skipped: started from a count table'),
            ('ok', '2 Your samples', '8 samples · 2 conditions'),
            ('ok', '3 Quality check', 'No warnings'),
            ('ok', '4 Find changed genes', '988 changed genes'),
            ('ok', '5 Pathways', '166 terms found'),
            ('ok', '6 Report', 'Report written')]
RAIL = [('skip', '1 Experiment design', 'Skipped'), *RAIL_NOW[1:]]
RAIL_WARN = [('skip', '1 Experiment design', 'Skipped'),
             ('ok', '2 Your samples', '8 samples · 2 conditions'),
             ('warn', '3 Quality check', '1 warning: GSM1275863 sits apart'),
             ('ok', '4 Find changed genes', '585 changed genes'),
             ('', '5 Pathways', 'what the changed genes do together'),
             ('', '6 Report', 'figures, tables and methods in one document')]
RAIL_RUN = [('ok', '1 Your reads', '8 samples, paired-end, 38.4 GB'),
            ('run', '2 Count the reads', '2 of 8 samples done'),
            ('', '3 Read quality', 'how well each sample’s reads were counted'),
            ('', '4 Your samples', '8 samples'),
            ('', '5 Quality check', 'how alike the samples are'),
            ('', '6 Find changed genes', 'the genes that differ between groups'),
            ('', '7 Pathways', 'what the changed genes do together'),
            ('', '8 Report', 'figures, tables and methods in one document')]


def rail(rows, on, extra=None):
    html = base.rail([(('' if st == 'run' else st), nm, su) for st, nm, su in rows], on, extra)
    for i, (st, _, _) in enumerate(rows):
        if st == 'run':
            # the still running mark (2026-12-13): a ring half filled
            html = html.replace('<span class="mk"><i class="ring"></i></span>', '<span class="mk"><i class="runmark"></i></span>', 1) if i == on else html
    return html


def sizes(w, h, side):
    base.W, base.H, base.SIDE_W = w, h, side


def widths():
    row = base.W - base.SIDE_W - RAIL_W - 32
    notes = round(row * 0.3)
    main = row - notes - 12
    cell = min(560, (main - 12) // 2)
    return main, notes, cell


def ghead(facts='Bulk RNA-seq · human · 8 samples', files=('airway_counts.tsv', 'samples.csv')):
    chips = ''.join(f'<span class="gchip">{ic("table", "s12 mu")}<span>{f}</span></span>' for f in files)
    return f'<div class="ghead"><span class="facts">{facts}</span><span class="grow"></span>{chips}</div>'


def guide(rail_html, main_html, notes_html, foot_html, head=None):
    m, n, _ = widths()
    notes = f'<div class="notes cnotes" style="width:{n}px">{notes_html}</div>' if notes_html is not None else ''
    return f'''<div class="guide">
  {head or ghead()}
  <div class="gbody"><div class="rail" style="width:{RAIL_W}px">{rail_html}</div>
  <div class="gmain"><div class="gscroll"><div class="gin calm"><div class="step"><div class="main">{main_html}</div>{notes}</div></div></div>
  <div class="gfoot">{foot_html}</div></div></div>
  </div>'''


def title(name, agent):
    return f'<div class="gtrow"><span class="gtitle">{name}</span><span class="grow"></span>{btn("Ask AI", "", ASK) if agent else ""}</div>'


def about(open_text=None):
    if open_text:
        return f'<div class="about open">{ic("chevron.down")}About this step</div><div class="aboutx">{open_text}</div>'
    return f'<div class="about">{ic("chevron.right")}About this step</div>'


def fig(src, name, agent, options=True, hover_only=False, hovered=False):
    _, _, cell = widths()
    ask = base.aib() if agent else ''
    opt = btn('Options…') if options else ''
    tools = f'{opt}{ask}'
    if hover_only and not hovered:
        tools = f'<span class="ghost" style="display:inline-flex;gap:6px">{tools}</span>'
    return (f'<div class="cfig" style="width:{cell}px"><div class="pic"><img src="fig/{src}" alt=""></div>'
            f'<div class="fcap"><span class="nm">{name}</span><span class="grow"></span>{tools}</div></div>')


def stats(items):
    out = ''.join(f'<span class="st"><b class="{c}">{v}</b>{l}</span>' for v, l, c in items)
    return f'<div class="stats">{out}</div>'


def tables(names):
    b = ''.join(btn(n, '', ic('table')) for n in names)
    return f'<div class="tbls"><span class="tl">Tables</span>{b}</div>'


def warn_line(text, agent):
    return f'<div class="wline"><span class="w">{ic("warning")}</span><span class="t">{text}</span>{base.aib() if agent else ""}</div>'


def passed(n, items=None):
    if items:
        rows = ''.join(f'<span>{t}</span>' for t in items)
        return f'<div class="passed open"><span class="ok">{ic("step.done")}</span><span>{n} checks passed</span>{ic("chevron.down", "chev")}</div><div class="plist">{rows}</div>'
    return f'<div class="passed"><span class="ok">{ic("step.done")}</span><span>{n} {"check" if n == 1 else "checks"} passed</span>{ic("chevron.right", "chev")}</div>'


def look(text):
    return f'<div class="look"><b>What to look at</b><span>{text}</span></div>'


def foot(state='ok', words='Ready to continue', buttons=('Change…', 'Run Again', 'Continue')):
    mark = ic('step.done') if state == 'ok' else ic('warning')
    bs = ''.join(btn(b, 'pri' if b == 'Continue' else '') for b in buttons)
    return f'<span class="msg"><span class="{state}">{mark}</span><span>{words}</span></span>{bs}'


# ---------------------------------------------------------------- the steps, calm

QC_LOOK = 'In the PCA, samples of one group should sit near each other and apart from the other groups; in the correlation heatmap, replicates should be the most alike.'
DE_LOOK = 'The farther a dot is from zero, the more that gene changed. High dots on the volcano plot have smaller adjusted p-values. The MA plot shows which changes occur at low or high expression.'
QC_ABOUT = 'Before comparing groups, check the samples look as expected: libraries of similar size, and replicates of a group more like each other than like the other groups.'


def quality(agent=False, warn=False, hover_only=False, hovered=False, open_passes=False):
    pre = 'warn-' if warn else ''
    figs = [('quality-check-library-sizes.png', 'Library sizes'), ('quality-check-count-distribution.png', 'Count distribution'),
            ('quality-check-pca.png', 'PCA'), ('quality-check-sample-correlation.png', 'Sample correlation')]
    cells = ''.join(fig(pre + f, n, agent, hover_only=hover_only, hovered=hovered and i == 2) for i, (f, n) in enumerate(figs))
    res = ('1 warning · 8 libraries, 19.2 to 39.1 million reads' if warn
           else 'No warnings · 8 libraries, 19.2 to 39.1 million reads')
    main = f'''{title('Quality check', agent)}<div class="res">{res}</div>{about()}
      <div class="block cgrid">{cells}</div>'''
    checks = ['Library sizes are similar: 19.2 to 39.1 million reads.']
    if not warn:
        checks.append('Each sample is most like its own group.')
    notes = ''
    if warn:
        notes += warn_line('GSM1275863 is more like the dexamethasone samples than the other untreated samples.', agent)
    notes += passed(len(checks), checks if open_passes else None)
    notes += look(QC_LOOK)
    f = foot('warn', '1 warning · you can still continue') if warn else foot()
    return main, notes, f


SUGGEST = f'''<div class="gcard block s12"><div class="hd">{CODEX}<b>Codex suggests</b><span class="grow"></span><span class="when">23:02</span></div>
      <div class="ttl">Compare the groups within each cell_line</div>
      <div class="why">On the PCA the samples sit by cell_line as well as by group, and each cell_line has a sample of every group.</div>
      {base.chg([('Batch handling', 'None', 'Batch in the model'), ('Which factor identifies the batches?', 'not set', 'cell_line')])}
      <div class="cost">This step has run. Apply changes its choices; it will then be out of date. Nothing runs until you press Run Again.</div>
      <div class="acts">{btn('Dismiss', 'c25')}{btn('Apply', 'c25')}</div></div>'''


def changed(agent=False, card=False, hover_only=False, numbers_in_line=False, warn=False):
    figs = [('find-changed-genes-volcano-dexamethasone-vs-untreated.png', 'Volcano'),
            ('find-changed-genes-ma-dexamethasone-vs-untreated.png', 'MA plot'),
            ('find-changed-genes-heatmap-dexamethasone-vs-untreated.png', 'Heatmap')]
    cells = ''.join(fig(f, n, agent, hover_only=hover_only) for f, n in figs)
    hi, lo, tot = ('534', '454', '988') if not warn else ('321', '264', '585')
    if numbers_in_line:
        res = f'DESeq2 · dexamethasone compared with untreated: <b>{hi}</b> higher, <b>{lo}</b> lower, <b>{tot}</b> in all'
        nums = ''
    else:
        res = 'DESeq2 · dexamethasone compared with untreated'
        nums = f'<div class="block s12">{stats([(hi, "higher", "hi"), (lo, "lower", "lo"), (tot, "in all", "")])}</div>'
    main = f'''{title('Find changed genes', agent)}<div class="res">{res}</div>{about()}{SUGGEST if card else ''}
      {nums}<div class="block cgrid">{cells}</div>
      <div class="block">{tables(['All results', 'Changed genes'])}</div>'''
    notes = passed(2) + look(DE_LOOK)
    return main, notes, foot()


def samples(wide=False):
    cols = [('', 28), ('Sample', 112), ('treatment', 136), ('cell_line', 104), ('', 90)]
    head = (f'<div class="r h"><span style="width:28px"><span class="cbx">{ic("check")}</span></span><span style="width:112px">Sample</span>'
            f'<span style="width:136px" class="v">treatment{ic("chevron.down")}</span><span style="width:104px" class="v">cell_line{ic("chevron.down")}</span>'
            f'<span style="width:90px" class="addf">{ic("add")}Factor</span></div>')
    rows = ''.join(f'<div class="r"><span style="width:28px"><span class="cbx">{ic("check")}</span></span><span style="width:112px">{s}</span>'
                   f'<span style="width:136px" class="v">{t}{ic("chevron.down")}</span><span style="width:104px" class="v">{c}{ic("chevron.down")}</span>'
                   f'<span style="width:90px"></span></div>' for s, t, c in SAMPLES)
    table = f'<div class="stab" style="width:{sum(w for _, w in cols) + 20}px">{head}{rows}</div>'
    group = f'''<div class="sgroup" style="width:250px">
      <div class="gr"><span class="k">Sample sheet</span><span class="fl">{ic('table')}samples.csv</span><span class="bs">{btn('Take Factors From It')}{btn('Import a Sample Sheet…')}</span></div>
      <div class="gr"><span class="k">Gene symbols</span><span>From gene_symbol</span><span class="bs">{btn('Use IDs Instead')}</span></div>
      <div class="gr"><span class="k">The sample table</span><span class="bs">{btn('Open as Table')}</span></div></div>'''
    line = (f'<div class="sline"><span class="ok">{ic("step.done")}</span><span>8 samples in 2 groups: untreated 4, the reference, and dexamethasone 4.'
            f' <span class="sub">Move another group to the top of treatment’s menu to compare against it.</span></span></div>')
    main = f'''{title('Your samples', False)}<div class="res">Check which condition each sample belongs to. If samples were prepared on different days, record that as a batch.</div>
      <div class="block s12">{line}</div>
      <div class="block s12" style="display:flex;gap:16px;align-items:flex-start">{table}{group}</div>
      <div class="block" style="color:var(--mu);font-size:12px">Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.</div>'''
    return main, None, foot(buttons=('Change…', 'Continue'))


def run_page():
    rows = [('ctrl_1', 'ok', 'Done', '31.2 M', '91%'), ('ctrl_2', 'ok', 'Done', '31.2 M', '91%'),
            ('ctrl_3', 'run', 'Measuring quality', '', ''), ('ctrl_4', 'run', 'Counting', '', ''),
            ('tgfb_1', 'run', 'Measuring quality', '', ''), ('tgfb_2', 'run', 'Aligning', '', ''),
            ('tgfb_3', 'run', 'Aligning', '', ''), ('tgfb_4', 'wt', 'Waiting', '', '')]

    def mark(k):
        return {'ok': f'<span class="ok">{ic("step.done")}</span>', 'run': '<i class="runmark"></i>', 'wt': ''}[k]
    body = ''.join(f'<div class="r"><span style="width:150px">{s}</span><span style="width:220px" class="{"wt" if k == "wt" else ""}">{mark(k)}{st}</span>'
                   f'<span class="n" style="width:110px">{rp}</span><span class="n" style="width:80px">{al}</span></div>' for s, k, st, rp, al in rows)
    table = (f'<div class="rtab" style="width:600px"><div class="r h"><span style="width:150px">Sample</span><span style="width:220px">State</span>'
             f'<span class="n" style="width:110px">Read pairs</span><span class="n" style="width:80px">Aligned</span></div>{body}</div>')
    study = (f'<div class="rtab" style="width:600px"><div class="r h"><span style="width:150px">The study</span><span style="width:220px">State</span></div>'
             f'<div class="r"><span style="width:150px">Adding up the counts</span><span style="width:220px" class="wt">Waiting</span></div></div>')
    main = f'''{title('Count the reads', False)}<div class="res">Full pipeline · nf-core/rnaseq 3.28.0 · STAR and Salmon · on This Mac</div>{about()}
      <div class="block rprog"><span><b>2 of 8 samples done</b> · 2 measuring quality · about 1h 40m left</span><div class="bar"><i style="width:25%"></i></div></div>
      <div class="block"><div class="mapfold">{ic('chevron.down')}Map</div><div class="mapbox"><img class="dk" src="fig/map-dark.png" alt=""><img class="lt" src="fig/map-light.png" alt=""></div></div>
      <div class="block">{table}</div><div class="block s12">{study}</div>'''
    f = (f'<span class="msg"><i class="runmark"></i><span>Counting the reads</span><span class="d">· 1h 12m so far</span></span>'
         f'{btn("Show Log")}{btn("Stop")}')
    return main, None, f


# ---------------------------------------------------------------- the AI tab

def side_col(name, convo, comp):
    return base.side(name, convo, comp, w=base.SIDE_W)


def side_plain():
    return side_col('New conversation', base.convo_new().replace('Sol 6.2 · Medium', 'Sol 6.2 · Medium'), base.composer(base.chip('Guide · Find changed genes')))


def side_warn():
    convo = f'''<div class="convo">
    {base.me('Is this a problem for my analysis, and what can I do about it?', base.chip('Quality check · warning', 'warning', False))}
    {base.worked('Worked for 16s', [('Read the Guide: Quality check', ''), ('Read data/samples.csv', '')])}
    <p><b>GSM1275863</b> is labelled untreated in samples.csv, but on the PCA and in the correlation heatmap it sits with the dexamethasone samples. Its library, 19.2 million reads, is the smallest, but the library check passed.</p>
    <p>That pattern is what a swapped label looks like; the counts can’t say which label is true. If your lab notes say it was treated, change its group in Your samples; otherwise you could leave it out.</p>
    {base.tfoot('23:04', ['What would leaving it out cost?', 'Show its top genes'])}
  </div>'''
    return side_col('Is GSM1275863 a problem?', convo, base.composer(base.chip('Guide · Quality check')))


def side_card():
    convo = f'''<div class="convo">
    {base.me('Should I account for the cell line?', base.chip('Quality check · PCA', 'skill', False))}
    {base.worked('Worked for 9s', [('Read the Guide: Quality check', ''), ('Read the Guide: Find changed genes', ''), ('Suggested a change to Find changed genes', '')])}
    <p>Yes, it would help: the four cell lines each have one untreated and one dexamethasone sample, and on the PCA they sit apart by cell line. I put a suggestion in the Guide; nothing changes until you press Apply there.</p>
    <div class="note">{ASK}<span>Suggested a change to Find changed genes</span><span class="grow"></span>{btn('Show in Guide')}</div>
  </div>'''
    return side_col('Should I account for the cell line?', convo, base.composer(base.chip('Guide · Find changed genes')))


def side_none():
    """No agent signed in, as the test app showed it: no Ask AI anywhere."""
    convo = f'''<div class="newc">{ic('codex', 'big')}<span class="nm">Codex</span><span class="sub">Codex’s default model · your ChatGPT plan</span>
    <span class="sub" style="font-size:13px;margin-top:6px">Works on all of airway-dexamethasone.</span></div>'''
    comp = f'''<div class="cbox"><div class="ct">Ask Codex…</div><div class="hint">@ files and variables · # cells · / commands</div>
    <div class="ca"><span class="ib">{ic('add')}</span><span class="pl">Default</span><span class="grow"></span><span class="pl model">{CODEX}<b>Codex’s default model</b><span class="lv">Medium</span></span></div>
    <div style="padding:0 10px 8px;font-size:12px;color:var(--mu)">Codex is not installed on this device.</div>
    <div style="padding:0 8px 8px">{btn('Open Agents', 'c25')}</div></div>'''
    return side_col('New conversation', convo, comp)


# ---------------------------------------------------------------- the drawings

def win(wid, rail_html, step, side, head=None):
    main, notes, f = step
    return base.window(wid, guide(rail_html, main, notes, f, head), side)


def drawings():
    out = []
    S1512 = (1512, 945, 454)
    S2560 = (2560, 1400, 772)
    sug = {3: f'<span class="sg">{ASK}1 suggestion</span>'}

    def at(size, wid, rail_html, step_fn, side_fn, head=None):
        sizes(*size)
        return win(wid, rail_html, step_fn(), side_fn(), head)

    out.append(('a-quality', 'Option A · Quality check, no agent (1512 points)',
                at(S1512, 'a-quality', rail(RAIL, 2), lambda: quality(), side_none),
                'The same step as the “now” picture: no tiles, the explanation folded under About this step, the figures without frames on white, each name at its left edge with Options… at the right, the passed checks folded into one line, What to look at as a sentence.'))
    out.append(('a-quality-warn', 'Option A · Quality check with a warning and an agent (1512 points)',
                at(S1512, 'a-quality-warn', rail(RAIL_WARN, 2), lambda: quality(agent=True, warn=True), side_warn),
                'GSM1275863’s group changed to untreated (real counts): the warning stands first, whole, in a tinted row with its Ask AI; the footer says the warning instead of a green “Ready to continue”. Ask AI on the title line and beside each figure’s Options…, as built on ghostex/ai-a.'))
    out.append(('a-changed', 'Option A · Find changed genes, no agent (1512 points)',
                at(S1512, 'a-changed', rail(RAIL, 3), lambda: changed(), side_none),
                'The numbers as plain figures in the volcano’s colours, without boxes; the heatmap on white (no dark bands); the two tables as two buttons on one line. The notes column no longer repeats Your samples’ groups.'))
    out.append(('a-changed-card', 'Option A · Find changed genes with a suggestion card (1512 points)',
                at(S1512, 'a-changed-card', rail(RAIL, 3, sug), lambda: changed(agent=True, card=True), side_card),
                'The card built on ghostex/ai-a at the top of the step, “1 suggestion” on its line in the step list. The results move down under it and nothing else changes.'))
    out.append(('a-changed-2560', 'Option A · Find changed genes at 2560 points',
                at(S2560, 'a-changed-2560', rail(RAIL, 3), lambda: changed(agent=True), side_none),
                'The same step on a 2560-point window: figures at the width settled on 2026-12-07 (Q920), the notes column at 30% (Q919).'))
    out.append(('a-samples', 'Option A · Your samples (1512 points)',
                at(S1512, 'a-samples', rail(RAIL, 1), lambda: samples(), side_none),
                'One line for the groups (it was said in two), plain values with a small arrow instead of a box around each, and the three cards as one group of rows.'))
    out.append(('a-samples-2560', 'Option A · Your samples at 2560 points',
                at(S2560, 'a-samples-2560', rail(RAIL, 1), lambda: samples(), side_none),
                'At 2560 points the table and its group stay together at the left, as the text does.'))
    out.append(('a-run', 'Option A · A run page: the full pipeline counting (1512 points)',
                at(S1512, 'a-run', rail(RAIL_RUN, 1), run_page, side_none,
                   ghead('Bulk RNA-seq · human, GENCODE 50 · 8 samples', ('reads · 16 FASTQ files', 'samples.csv'))),
                'The progress said once on the page; the footer keeps only the running time, Show Log and Stop; the study’s own line as a small table of its own. The map is the built one (made-up run, human).'))
    out.append(('b-quality', 'Option B · Quality check: a figure’s buttons only under the pointer (1512 points)',
                at(S1512, 'b-quality', rail(RAIL_WARN, 2), lambda: quality(agent=True, warn=True, hover_only=True, hovered=True), side_warn),
                'As option A, but each figure shows only its name; Options… and Ask AI appear while the pointer is over that figure (here the PCA). Their room is kept, so nothing moves.'))
    out.append(('b-changed', 'Option B · Find changed genes: the numbers in the sentence (1512 points)',
                at(S1512, 'b-changed', rail(RAIL, 3), lambda: changed(agent=True, hover_only=True, numbers_in_line=True), side_none),
                'As option A, but the three numbers are part of the result’s sentence, and the figures’ buttons show only under the pointer.'))
    return out


def write_drawings():
    syms = '\n'.join(f'<symbol id="i-{k}"{v}' for k, v in base.SYMS.items())
    figs = '\n'.join(base.figure(fid, t, inner, cap) for fid, t, inner, cap in drawings())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>A calmer Guide page: drawings</title>
<style>{CSS}</style>
</head>
<body>
<!-- Drawings for docs/design/guide-calm-plan.md. Not a Live page. Each mockup
     is at its real size, Interface size 14, Glass off: dark on .sh, light
     under [data-gx-theme=light]. Open with #<id>-light or #<id>-dark to see
     one drawing alone (how the PNGs beside it are made). The figures are the
     Guide's own, on GEO's GSE52778 (human); build.py makes this file. -->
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
    flags = ['--headless', '--disable-gpu', '--hide-scrollbars', '--use-mock-keychain', '--password-store=basic',
             '--allow-file-access-from-files']
    for fid, _, _, _ in drawings():
        if only and fid not in only:
            continue
        for theme in ('light', 'dark'):
            one = f'{fid}-{theme}'
            profile = os.path.join(profiles, one)
            os.makedirs(profile)
            dom = subprocess.run([chrome, *flags, f'--user-data-dir={profile}-size', '--window-size=2800,1700', '--virtual-time-budget=3000',
                                  '--dump-dom', f'{url}#{one}'], check=True, capture_output=True, text=True, timeout=120).stdout
            mw, mh = map(int, re.search(r'data-size="(\d+)x(\d+)"', dom).groups())
            out = os.path.join(HERE, f'{one}.png')
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.25', f'--window-size={mw},{mh}',
                            '--virtual-time-budget=3000', f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=120)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        only = [a for a in sys.argv[1:] if not a.startswith('--')]
        write_pngs(only)
