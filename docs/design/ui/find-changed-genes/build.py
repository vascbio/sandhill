"""Drawings for docs/design/find-changed-genes-plan.md, part 3 (the Guide's
Find changed genes page, redesigned).

Writes, beside this file:

- drawings.html: every mockup at its real size, dark by default, light under
  [data-gx-theme=light]; open it with #<id>-light or #<id>-dark to see one
  drawing alone (how the PNGs are made);
- with --png, <id>-light.png and <id>-dark.png for each drawing (one and a
  quarter pixels to the point), made by a headless Chromium named in the
  CHROME environment variable (a fresh profile folder under PROFILES, a mock
  keychain and the basic password store).

Run it with a plain interpreter: /usr/bin/python3 -I build.py [--png [ids…]]

The window, the step list and the step's parts come from
docs/design/ui/guide-calm/build.py (and through it ai-guide/build.py), which
draw them as built. The data is human: GEO's GSE52778 (airway smooth muscle
cells): the 18-sample test table (the 8 samples repeated under made-up
names) for the two-factor choices, and the 8 samples themselves for the
designs that can't run and for the finished step, whose figures are the
Guide's own (guide-calm/fig). The pictures of today's page are in now/.

The window is drawn as Juanjose's picture shows it: 1,700 points wide, the
right column and the Console hidden.
"""
import importlib.util
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UI = os.path.join(HERE, '..')

_spec = importlib.util.spec_from_file_location('calm_build', os.path.join(UI, 'guide-calm', 'build.py'))
calm = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(calm)
base = calm.base
ic, btn = base.ic, base.btn

W, H = 1700, 1110
calm.sizes(W, H, 0)
base.CONSOLE = ''
base.PROJECT = 'airway-18'

CSS = calm.CSS + r'''
  /* ---- Find changed genes (proposed) ---- */
  .fc { display: flex; flex-direction: column; gap: 0; }
  .fc .read { max-width: 640px; }
  .fc .muted { color: var(--gmu); }
  .fc .sec { color: var(--gmu); font-weight: 600; margin-top: 16px; margin-bottom: 4px; }
  .fc .sec.first { margin-top: 12px; }
  .fc .row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; margin-top: 4px; }
  .fc .row .lab { color: var(--gmu); width: 92px; flex: none; }
  .fc .pills { display: flex; gap: 4px; flex-wrap: wrap; }
  .fc .line { margin-top: 4px; }
  .fc .link { color: var(--acc); }
  .fc .cb { display: inline-flex; align-items: center; gap: 6px; margin-top: 6px; }
  .fc .cb i { width: 14px; height: 14px; border-radius: 4px; background: var(--acc); color: var(--onacc); display: inline-flex; align-items: center; justify-content: center; }
  .fc .cb i svg.ic { width: 10px; height: 10px; }
  .fc .cb i.off { background: none; border: 1px solid var(--hair); }
  .fc .design { display: flex; flex-direction: column; align-items: flex-start; gap: 1px; margin-top: 6px; }
  .fc .design .f { color: var(--gmu); }
  .fc .radios { display: flex; flex-direction: column; gap: 2px; margin-top: 4px; }
  .fc .rd { display: flex; align-items: center; gap: 8px; min-height: 24px; padding: 0 8px; border-radius: 6px; width: max-content; max-width: 100%; }
  .fc .rd i { width: 14px; height: 14px; border-radius: 50%; border: 1px solid var(--hair); flex: none; position: relative; background: var(--btn); }
  .fc .rd.on { background: var(--ink8); }
  .fc .rd.on i { border-color: var(--acc); background: var(--acc); }
  .fc .rd.on i::after { content: ''; position: absolute; left: 4px; top: 4px; width: 4px; height: 4px; border-radius: 50%; background: var(--onacc); }
  .fc .rd.off { color: var(--fa); }
  .fc .rd.off i { opacity: .5; }
  .fc .rd .f { color: var(--gmu); margin-left: 6px; }
  .fc .why { display: flex; gap: 6px; align-items: flex-start; color: var(--gmu); margin: 8px 0 2px; max-width: 640px; }
  .fc .why .w { color: var(--warn); flex: none; margin-top: 2px; } .fc .why .w svg.ic { width: 12px; height: 12px; }
  .pop { display: inline-flex; align-items: center; gap: 6px; height: 21px; padding: 0 6px 0 9px; border-radius: 6px; border: .5px solid var(--hair); background: var(--btn); white-space: nowrap; }
  .pop svg.ic { width: 10px; height: 10px; color: var(--mu); }
  .sumline { color: var(--text); margin-top: 10px; max-width: 900px; }
  .sumline .d { color: var(--gmu); }
  /* Option B: one group of rows, each with its menu */
  .rows { border: .5px solid var(--hair); border-radius: 12px; display: flex; flex-direction: column; margin-top: 12px; max-width: 760px; }
  .rows .r { display: grid; grid-template-columns: 118px 1fr auto; align-items: start; gap: 10px; padding: 9px 12px; }
  .rows .r + .r { border-top: 1px solid var(--line); }
  .rows .r .k { color: var(--gmu); }
  .rows .r .v .d { color: var(--gmu); display: block; margin-top: 1px; }
  .menu { position: absolute; z-index: 5; background: var(--float); border: .5px solid var(--hair); border-radius: 10px; box-shadow: 0 8px 24px rgba(0,0,0,.22), 0 1px 3px rgba(0,0,0,.12);
    padding: 5px; width: 520px; display: flex; flex-direction: column; font-size: 13px; line-height: 18px; }
  .menu .mh { display: flex; align-items: center; gap: 8px; padding: 6px 8px 8px; border-bottom: 1px solid var(--line); margin-bottom: 4px; }
  .menu .mh .k { color: var(--gmu); }
  .menu .mi { display: flex; gap: 8px; padding: 5px 8px; border-radius: 6px; align-items: flex-start; }
  .menu .mi .ck { width: 14px; flex: none; color: var(--text); } .menu .mi .ck svg.ic { width: 12px; height: 12px; }
  .menu .mi .t { display: flex; flex-direction: column; }
  .menu .mi .t .f { color: var(--gmu); font-size: 12px; }
  .menu .mi.on { background: var(--tint); }
  .menu .mi.off { color: var(--fa); }
  .menu .sep { height: 1px; background: var(--line); margin: 4px 6px; }
  .menu .why { display: flex; gap: 6px; padding: 4px 8px 2px; color: var(--gmu); font-size: 12px; line-height: 16px; }
  .menu .why .w { color: var(--warn); flex: none; } .menu .why .w svg.ic { width: 12px; height: 12px; }
  /* Option C: help for the choice in the notes column */
  .help { display: flex; flex-direction: column; gap: 14px; padding-top: 4px; }
  .help .h { display: flex; flex-direction: column; gap: 3px; }
  .help .h b { font-weight: 600; }
  .help .h .f { color: var(--gmu); }
  .help .h .code { font-family: var(--mono, ui-monospace, Menlo, monospace); font-size: 12px; color: var(--gmu); }
  /* the formula field */
  .field { display: flex; align-items: center; height: 24px; padding: 0 8px; border-radius: 6px; border: .5px solid var(--hair); background: var(--float); width: 360px;
    font-family: var(--mono, ui-monospace, Menlo, monospace); font-size: 12px; }
  .gfoot .msg .run { display: inline-flex; align-items: center; }
  .gfoot .msg i.runmark { display: inline-block; width: 13px; height: 13px; flex: none; }
'''

# ---------------------------------------------------------------- the data (GSE52778, human)

RAIL18 = [('skip', '1 Experiment design', 'Skipped'),
          ('ok', '2 Your samples', '18 samples · 2 conditions'),
          ('ok', '3 Quality check', 'No warnings'),
          ('', '4 Find changed genes', 'the genes that differ between groups'),
          ('', '5 Pathways', 'what the changed genes do together'),
          ('', '6 Report', 'figures, tables and methods in one document')]
RAIL18_RUN = [*RAIL18[:3], ('run', '4 Find changed genes', 'Running · 14s'), *RAIL18[4:]]
RAIL8 = calm.RAIL
HEAD18 = ('Bulk RNA-seq · 18 samples', ('airway18_counts.tsv', 'airway18_samples.csv'))
HEAD8 = ('Bulk RNA-seq · human · 8 samples', ('airway_counts.tsv', 'samples.csv'))

FACTORS = ['treatment', 'cell_line', 'GEO sample', 'group', 'batch']
EXPLAIN = ('Compare the groups and get a fold change and an adjusted p-value for each gene. '
           'For each comparison it makes a volcano plot, an MA plot and a heatmap, and two tables: all results and the changed genes.')
COMPARES = '4 comparisons: dexamethasone vs untreated within each cell_line.'
CHANGED = 'Changed: adjusted p below 0.05 and more than 2-fold.'
WALD = ('A Wald test compares two things and gives their fold change. An LRT asks if several terms matter together; '
        'its p-value answers that wider question, and you pick the comparison for the fold change. edgeR and limma use F-tests for the wider question.')

# The five ready-made designs for two factors, named from the factors
# (treatment first, cell_line second): today's fixed words in brackets.
DESIGNS = [
    ('cell_line within each treatment group', '~ group_2 (treatment and cell_line together) · Wald test',
     'A start when the second factor is a dose: each cell_line against N61311, separately in each treatment group.', 'Effect of treatment within each genotype'),
    ('dexamethasone vs untreated within each cell_line', '~ group_2 (treatment and cell_line together) · Wald test',
     'When each cell_line may respond differently. 4 results tables, one per cell_line.', 'Effect of genotype at each dose'),
    ('dexamethasone vs untreated, the same in every cell_line', '~ cell_line + treatment · Wald test',
     'When dexamethasone is expected to change genes the same way in every cell_line. 1 results table.', 'Genotype effect, the same at every dose'),
    ('Does dexamethasone act differently by cell_line?', '~ treatment + cell_line + treatment:cell_line against ~ treatment + cell_line · LRT',
     'Tests whether the response differs between cell_lines.', 'Does treatment act differently by genotype?'),
    ('Genes that differ by cell_line, in either treatment group', '~ treatment + cell_line + treatment:cell_line against ~ treatment · LRT',
     'Finds a difference between cell_lines whether or not the treatment groups differ in it.', 'Genes that respond to treatment in either genotype'),
]
CHOSEN = 1
BATCHES = ['None', 'Batch in the model', 'Pairs or donors in the model', 'Unknown batches: SVA', 'Unknown batches: RUVSeq', 'ComBat-seq', 'ComBat-ref']
GREY_WHY = ('4 designs need at least two samples in every combination of treatment and cell_line, and each combination here has one '
            '(only GSM1275862 is untreated and N61311). The design that can run treats cell_line as a pairing:')
SUMMARY = ('DESeq2 · dexamethasone vs untreated within each cell_line · <span class="d">4 results tables · no batch correction · '
           'changed: adjusted p below 0.05 and more than 2-fold</span>')


def pills(items, on, cls=''):
    return '<span class="pills">' + ''.join(btn(x, 'pri' if x == on else cls) for x in items) + '</span>'


def checkbox(label, on=True):
    return f'<span class="cb"><i class="{"" if on else "off"}">{ic("check") if on else ""}</i>{label}</span>'


def pop(value):
    return f'<span class="pop">{value}{ic("chevron.down")}</span>'


def radio(label, on=False, off=False, formula=''):
    cls = 'on' if on else ('off' if off else '')
    f = f'<span class="f">{formula}</span>' if formula else ''
    return f'<span class="rd {cls}"><i></i><span>{label}</span>{f}</span>'


def foot_ready(words='Run this step to continue.', primary='Find Changed Genes', extra=('Change…',)):
    bs = ''.join(btn(b) for b in extra) + btn(primary, 'pri')
    return f'<span class="msg"><span>{words}</span></span>{bs}'


def foot_running():
    return (f'<span class="msg"><span class="run"><i class="runmark"></i></span><span>Finding changed genes · 14s so far</span></span>'
            f'{btn("Stop")}')


def head(h):
    return calm.ghead(*h)


def title(name='Find changed genes'):
    return f'<div class="gtrow"><span class="gtitle">{name}</span></div>'


CUT = ' <span class="link">Change…</span>'


def top(compares=True, cut=False):
    out = f'{title()}<div class="res read">{EXPLAIN}</div>'
    if compares:
        out += f'<div class="line read">{COMPARES} <span class="link">Show all 4</span></div><div class="line read">{CHANGED}{CUT if cut else ""}</div>'
    return out


def factor_rows(first='treatment', second='cell_line', factors=FACTORS):
    return (f'<div class="row"><span class="lab">Compare</span>{pills(factors, first)}</div>'
            f'<div class="row"><span class="lab">Within each</span>{pills(["None", *[f for f in factors if f != first]], second)}</div>')


# ---------------------------------------------------------------- option A: the same page, each thing said once

def a_ready():
    designs = ''
    for i, (t, f, n, _) in enumerate(DESIGNS):
        designs += (f'<div class="design">{btn(t, "pri" if i == CHOSEN else "")}<span class="f">{f}</span>'
                    f'<span class="muted read">{n}</span></div>')
    main = f'''<div class="fc">{top()}
      <div class="sec">Method</div>{pills(["DESeq2", "edgeR", "limma-voom"], "DESeq2")}{checkbox("Shrink fold changes with apeglm")}
      <div class="sec">What do you want to find?</div>
      <div class="row">{pills(["Ready-made design", "Write my own formula"], "Ready-made design")}<span class="link">Wald or LRT?</span></div>
      {factor_rows()}{designs}
      <div class="sec">Batch handling</div>{pills(BATCHES, "None")}<div class="line muted">No batch correction.</div></div>'''
    return main, None, foot_ready()


def a_grey():
    designs = ''
    for i, (t, f, n, _) in enumerate(DESIGNS):
        off = i != 2
        designs += (f'<div class="design">{btn(t, "pri" if i == 2 else ("dis" if off else ""))}<span class="f">{f}</span>'
                    + ('' if off else f'<span class="muted read">{n}</span>') + '</div>')
    main = f'''<div class="fc">{title()}<div class="about">{ic("chevron.right")}About this step</div>
      <div class="line read">1 comparison: dexamethasone vs untreated, cell_line accounted for.</div><div class="line read">{CHANGED}</div>
      <div class="sec">What do you want to find?</div>
      <div class="row">{pills(["Ready-made design", "Write my own formula"], "Ready-made design")}<span class="link">Wald or LRT?</span></div>
      {factor_rows(factors=["treatment", "cell_line"])}
      <div class="why"><span class="w">{ic("warning")}</span><span>{GREY_WHY} <b>dexamethasone vs untreated, the same in every cell_line</b>.</span></div>
      {designs}
      <div class="sec">Batch handling</div>{pills(BATCHES, "None")}<div class="line muted">No batch correction.</div></div>'''
    return main, None, foot_ready('Ready to run again with the design that can run.', 'Run Again', ('Hide Choices',))


# ---------------------------------------------------------------- option B: one group of rows, each with its menu

def b_rows():
    t, f, n, _ = DESIGNS[CHOSEN]
    return f'''<div class="rows">
      <div class="r"><span class="k">Method</span><span class="v">DESeq2<span class="d">Fold changes shrunk with apeglm</span></span>{pop("DESeq2")}</div>
      <div class="r"><span class="k">What to find</span><span class="v">{t}<span class="d">{f} · 4 results tables</span></span>{pop("Ready-made")}</div>
      <div class="r"><span class="k">Batch handling</span><span class="v">None<span class="d">No batch correction.</span></span>{pop("None")}</div>
      <div class="r"><span class="k">Changed when</span><span class="v">adjusted p below 0.05 and more than 2-fold</span>{pop("Cutoffs")}</div></div>'''


def b_ready():
    main = f'<div class="fc">{top(compares=False)}{b_rows()}</div>'
    return main, None, foot_ready(extra=())


def b_menu():
    items = ''
    for i, (t, f, n, _) in enumerate(DESIGNS):
        cls = 'on' if i == CHOSEN else ''
        items += f'<div class="mi {cls}"><span class="ck">{ic("check") if i == CHOSEN else ""}</span><span class="t"><span>{t}</span><span class="f">{f}</span></span></div>'
    menu = f'''<div class="menu" style="left:132px;top:96px">
      <div class="mh"><span class="k">Compare</span>{pop("treatment")}<span class="k">within each</span>{pop("cell_line")}</div>
      {items}<div class="sep"></div>
      <div class="mi"><span class="ck"></span><span class="t"><span>Write My Own Formula…</span></span></div></div>'''
    main = f'<div class="fc" style="position:relative">{top(compares=False)}{b_rows()}{menu}</div>'
    return main, None, foot_ready(extra=())


# ---------------------------------------------------------------- option C: the choices at the left, their help at the right

def c_help(design=CHOSEN, grey=False):
    t, f, n, _ = DESIGNS[design]
    if grey:
        n = 'When dexamethasone is expected to change genes the same way in every cell_line: each cell_line’s untreated sample is its dexamethasone sample’s pair. 1 results table.'
    return f'''<div class="help">
      <div class="h"><b>The design</b><span>{t}</span><span class="code">{f.replace(" · ", "<br>")}</span><span class="f">{n}</span></div>
      <div class="h"><b>Wald or LRT?</b><span class="f">{WALD}</span></div>
      <div class="h"><b>Batch handling: None</b><span class="f">No batch correction. Batch in the model is the usual choice when samples were prepared in batches you recorded.</span></div></div>'''


def c_designs(grey=False):
    out = ''
    for i, (t, _, _, _) in enumerate(DESIGNS):
        if grey:
            out += radio(t, on=i == 2, off=i != 2)
        else:
            out += radio(t, on=i == CHOSEN)
    return f'<div class="radios">{out}</div>'


def c_choices(grey=False, factors=FACTORS):
    why = (f'<div class="why"><span class="w">{ic("warning")}</span><span>{GREY_WHY} <b>dexamethasone vs untreated, the same in every cell_line</b>.</span></div>'
           if grey else '')
    return f'''<div class="sec first">Method</div><div class="row">{pills(["DESeq2", "edgeR", "limma-voom"], "DESeq2")}{checkbox("Shrink fold changes with apeglm", not grey)}</div>
      <div class="sec">What do you want to find?</div>
      <div class="row">{pills(["Ready-made design", "Write my own formula"], "Ready-made design")}</div>
      {factor_rows(factors=factors)}{why}{c_designs(grey)}
      <div class="sec">Batch handling</div><div class="row">{pop("None")}</div>'''


def c_ready():
    main = f'<div class="fc">{top(cut=True)}{c_choices()}</div>'
    return main, c_help(), foot_ready(extra=())


def c_grey():
    main = f'''<div class="fc">{title()}<div class="about">{ic("chevron.right")}About this step</div>
      <div class="line read">1 comparison: dexamethasone vs untreated, cell_line accounted for.</div><div class="line read">{CHANGED}{CUT}</div>
      {c_choices(grey=True, factors=["treatment", "cell_line"])}</div>'''
    return main, c_help(2, grey=True), foot_ready('Ready to run again.', 'Run Again', ('Hide Choices',))


def c_own():
    main = f'''<div class="fc">{top(compares=False)}<div class="line read">1 comparison: dexamethasone vs untreated.</div><div class="line read">{CHANGED}{CUT}</div>
      <div class="sec first">Method</div><div class="row">{pills(["DESeq2", "edgeR", "limma-voom"], "DESeq2")}{checkbox("Shrink fold changes with apeglm")}</div>
      <div class="sec">What do you want to find?</div>
      <div class="row">{pills(["Ready-made design", "Write my own formula"], "Write my own formula")}</div>
      <div class="row"><span class="lab">Formula</span><span class="field">~ cell_line + treatment</span></div>
      <div class="row"><span class="lab">Test</span>{pills(["Wald test", "LRT (full vs reduced)"], "Wald test")}</div>
      <div class="row"><span class="lab">Contrast</span>{pills(["Two levels", "One coefficient"], "Two levels")}</div>
      <div class="row"><span class="lab">Factor</span>{pills(["treatment", "cell_line"], "treatment")}{pop("dexamethasone vs untreated")}</div>
      <div class="sec">Batch handling</div><div class="row">{pop("None")}</div></div>'''
    notes = f'''<div class="help">
      <div class="h"><b>Your formula</b><span class="f">Use the sample factors: treatment, cell_line, GEO_sample, group, batch. Sandhill checks it before it runs and says what is wrong in plain words.</span></div>
      <div class="h"><b>Wald or LRT?</b><span class="f">{WALD}</span></div></div>'''
    return main, notes, foot_ready(extra=())


def c_done_change():
    figs = [('find-changed-genes-volcano-dexamethasone-vs-untreated.png', 'Volcano'),
            ('find-changed-genes-ma-dexamethasone-vs-untreated.png', 'MA plot')]
    cells = ''.join(calm.fig(f, n, False) for f, n in figs)
    pairs = f'''<div class="sec">Comparisons to test</div>
      <div class="row">{checkbox("dexamethasone vs untreated")}<span class="link">Swap</span></div>'''
    main = f'''<div class="fc">{title()}<div class="about">{ic("chevron.right")}About this step</div>
      <div class="res">DESeq2 · dexamethasone compared with untreated</div><div class="line read">{CHANGED}{CUT}</div>
      <div class="sec first">Method</div><div class="row">{pills(["DESeq2", "edgeR", "limma-voom"], "DESeq2")}{checkbox("Shrink fold changes with apeglm")}</div>
      <div class="sec">What do you want to find?</div>
      <div class="row">{pills(["Ready-made design", "Write my own formula"], "Ready-made design")}</div>
      {factor_rows(second="None", factors=["treatment", "cell_line"])}
      <div class="radios">{radio("Compare chosen pairs", on=True)}{radio("Each group against untreated")}</div>{pairs}
      <div class="sec">Batch handling</div><div class="row">{pop("None")}</div>
      <div class="block s12">{calm.stats([("534", "higher", "hi"), ("454", "lower", "lo"), ("988", "in all", "")])}</div>
      <div class="block cgrid">{cells}</div></div>'''
    notes = f'''<div class="help">
      <div class="h"><b>The design</b><span>Compare chosen pairs</span><span class="code">~ treatment<br>Wald test</span><span class="f">For one or more specific comparisons, such as treated vs control. Each ticked pair gets its own results table.</span></div>
      <div class="h"><b>Wald or LRT?</b><span class="f">{WALD}</span></div></div>{calm.passed(2)}{calm.look(calm.DE_LOOK)}'''
    return main, notes, foot_ready('Your changes apply when it runs again.', 'Run Again', ('Hide Choices',))


# ---------------------------------------------------------------- every option: while it runs

def running():
    main = f'''<div class="fc">{title()}<div class="res read">{EXPLAIN}</div><div class="sumline">{SUMMARY}</div></div>'''
    return main, None, foot_running()


# ---------------------------------------------------------------- the drawings

def win(wid, rail_html, step, h):
    main, notes, f = step
    calm.sizes(W, H, 0)
    base.PROJECT = 'airway-18' if h is HEAD18 else 'airway-dexamethasone'
    return base.window(wid, calm.guide(rail_html, main, notes, f, head(h)), '')


def drawings():
    r18, r8 = calm.rail(RAIL18, 3), calm.rail(RAIL8, 3)
    rrun = calm.rail(RAIL18_RUN, 3)
    return [
        ('all-running', 'Every option · while it runs (18 samples)', win('all-running', rrun, running(), HEAD18),
         'Run closes the choices; one line says what is running. The rest of the page waits for the results.'),
        ('a-ready', 'Option A · before the run, choices shown (18 samples)', win('a-ready', r18, a_ready(), HEAD18),
         'Today’s page, each thing said once: what it makes in the explanation, the comparisons in one line, the cutoffs once, Wald or LRT behind a link, the designs named from the factors, every line within the reading width.'),
        ('a-grey', 'Option A · designs that can’t run (8 samples)', win('a-grey', r8, a_grey(), HEAD8),
         'Four designs greyed, their reason said once above them with the design that can run; each greyed design keeps its formula.'),
        ('b-ready', 'Option B · before the run: four rows (18 samples)', win('b-ready', r18, b_ready(), HEAD18),
         'Each choice is one row with its value and a menu; the chosen design’s formula under its name.'),
        ('b-menu', 'Option B · the What to find menu open (18 samples)', win('b-menu', r18, b_menu(), HEAD18),
         'The menu holds the two factors, the designs with their formulas, and Write My Own Formula…'),
        ('c-ready', 'Option C · before the run: the choices at the left, their help at the right (18 samples)', win('c-ready', r18, c_ready(), HEAD18),
         'The designs as one list of names; the chosen one’s formula, test and use in the right column, with Wald or LRT and the batch handling’s note. Batch handling is a menu.'),
        ('c-grey', 'Option C · designs that can’t run (8 samples)', win('c-grey', r8, c_grey(), HEAD8),
         'The four greyed designs stay in the list; their reason once, above them, with the design that can run.'),
        ('c-own', 'Option C · Write my own formula (8 samples)', win('c-own', r8, c_own(), HEAD8),
         'The formula, its test and the contrast at the left; what the formula may use and Wald or LRT at the right.'),
        ('c-done-change', 'Option C · after the run, Change… open (8 samples)', win('c-done-change', r8, c_done_change(), HEAD8),
         'The choices above the results, the result’s line said once; one tick per pair with Swap instead of both directions.'),
    ]


def write_drawings():
    syms = '\n'.join(f'<symbol id="i-{k}"{v}' for k, v in base.SYMS.items())
    figs = '\n'.join(base.figure(fid, t, inner, cap) for fid, t, inner, cap in drawings())
    figs = figs.replace('src="fig/', 'src="../guide-calm/fig/')
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Find changed genes, redesigned: drawings</title>
<style>{CSS}
  .btn.dis {{ opacity: .45; }}
</style>
</head>
<body>
<!-- Drawings for docs/design/find-changed-genes-plan.md, part 3. Not a Live
     page. Each mockup is at its real size, Interface size 14, Glass off: dark
     on .sh, light under [data-gx-theme=light]. Open with #<id>-light or
     #<id>-dark to see one drawing alone (how the PNGs beside it are made).
     The data is GEO's GSE52778 (human); build.py makes this file. -->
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
