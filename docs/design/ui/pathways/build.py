"""Drawings for docs/design/pathways-plan.md (the Guide's Pathways step,
redesigned).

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
docs/design/ui/find-changed-genes/build.py and, through it,
docs/design/ui/guide-calm/build.py, which draw them as built. The data is
human: GEO's GSE52778 (airway smooth muscle cells), the eight samples with
Find changed genes' "Each cell_line against N61311", three comparisons, as
run in a test app on 2026-12-16. fig/pathways-* are the Guide's own figures
from that run; fig/proposed-* are the same results drawn as the plan proposes
(one panel when a side has no terms; the bar plot's sides named; the gene
sets named in words), made by proposed.R with PubOmixR 0.3.7 from the saved
results. The pictures of today's page are in now/.

The window is 1,760 by 1,100 points, the right column and the Console
hidden, as in the pictures of today's page.
"""
import importlib.util
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
UI = os.path.join(HERE, '..')

_spec = importlib.util.spec_from_file_location('fcg_build', os.path.join(UI, 'find-changed-genes', 'build.py'))
fcg = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(fcg)
calm, base = fcg.calm, fcg.base
ic, btn = base.ic, base.btn
pills, checkbox, pop = fcg.pills, fcg.checkbox, fcg.pop

W, H = 1760, 1100
AGENT = True  # Ask AI on the title and beside each figure, as in Juanjose's picture

CSS = fcg.CSS + r'''
  /* ---- Pathways (proposed) ---- */
  .pw .ran { color: var(--gmu); margin-top: 6px; max-width: 900px; }
  .pw .ran b { color: var(--text); font-weight: 400; }
  .pw .cmps { display: flex; flex-direction: column; margin-top: 14px; }
  .pw .cmp { display: flex; align-items: baseline; gap: 10px; padding: 8px 0 7px; border-top: 1px solid var(--line); }
  .pw .cmp:last-child { border-bottom: 1px solid var(--line); }
  .pw .cmp .chev { color: var(--mu); width: 12px; flex: none; position: relative; top: 1px; }
  .pw .cmp .chev svg.ic { width: 12px; height: 12px; }
  .pw .cmp .nm { font-weight: 600; }
  .pw .cmp .nums { color: var(--gmu); display: inline-flex; gap: 12px; }
  .pw .cmp .nums b { font-weight: 600; font-variant-numeric: tabular-nums; color: var(--text); }
  .pw .cmp .nums b.hi { color: #E41A1C; } .pw .cmp .nums b.lo { color: #1F78B4; }
  .sh .pw .cmp .nums b.hi { color: #FB9A99; } .sh .pw .cmp .nums b.lo { color: #A6CEE3; }
  [data-gx-theme=light] .sh .pw .cmp .nums b.hi { color: #E41A1C; } [data-gx-theme=light] .sh .pw .cmp .nums b.lo { color: #1F78B4; }
  .pw .opened { padding-bottom: 14px; }
  .pw .opened .block:first-child { margin-top: 4px; }
  .pw .field.num { width: 70px; font-family: inherit; font-size: 13px; }
  .pw .fields { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; margin-top: 6px; }
  .pw .fields .w { color: var(--text); }
  .menu .mi .t .f.lic { color: var(--gmu); }
'''

# ---------------------------------------------------------------- the data (GSE52778, human)

RAIL_BEFORE = [('skip', '1 Experiment design', 'Skipped'),
               ('ok', '2 Your samples', '8 samples · 2 conditions'),
               ('ok', '3 Quality check', 'No warnings'),
               ('ok', '4 Find changed genes', '3 comparisons · 1,201 changed genes'),
               ('', '5 Pathways', 'what the changed genes do together'),
               ('', '6 Report', 'figures, tables and methods in one document')]
RAIL_RUN = [*RAIL_BEFORE[:4], ('run', '5 Pathways', 'Running · 9s'), *RAIL_BEFORE[5:]]
RAIL_DONE = [*RAIL_BEFORE[:4], ('ok', '5 Pathways', '3 comparisons · 318 terms found'), *RAIL_BEFORE[5:]]
HEAD = ('Bulk RNA-seq · human · 8 samples', ('airway_counts.tsv', 'samples.csv'))

EXPLAIN = ('Pathways and other gene sets that stand out among the changed genes. For each comparison it makes two figures '
           '(Dot plot and Bar plot) and two tables (Higher terms and Lower terms).')
COMPARES = '3 comparisons: each cell_line against N61311. <span class="link">Show all 3</span>'
ORA = 'Over-representation (clusterProfiler)'
METHODS = [ORA, 'Over-representation (g:Profiler)', 'GSEA (fgsea)']
SETS = ['GO biological process', 'GO cellular component', 'GO molecular function', 'KEGG pathways', 'Reactome',
        'WikiPathways', 'Transcription factor targets', 'My own GMT file…']
CUTS = 'Terms: adjusted p below 0.05, gene sets of 10 to 500 genes, similar GO terms not merged.'
RAN = f'Found with <b>{ORA}</b> · <b>GO biological process</b> · terms with adjusted p below 0.05, gene sets of 10 to 500 genes'
RUNNING = (f'{ORA} · GO biological process · <span class="d">3 comparisons · terms with adjusted p below 0.05, '
           'gene sets of 10 to 500 genes · the changed genes of Find changed genes (adjusted p below 0.05, more than 2-fold)</span>')
LOOK = ('In the dot plots, each dot is a term: further right, a larger share of the changed genes are in it; bigger dots hold more genes, '
        'and the colour shows how sure. In the bar plots, the longer the bar, the surer.')

ORA_HELP = ('Gene sets shared by more of the changed genes than chance would give, the genes higher and the genes lower tested apart, '
            'with every tested gene as the background. It takes Find changed genes’ changed genes: adjusted p below 0.05 and more than 2-fold.')
GSEA_HELP = ('Gene sets whose genes gather at the top or the bottom when every tested gene is ranked from higher to lower. '
             'It ranks every tested gene by fold change and p-value, so Find changed genes’ cutoffs don’t apply.')
GO_HELP = 'Gene Ontology’s biological processes, from org.Hs.eg.db: works offline, nothing is downloaded.'
KEGG_HELP = ('KEGG’s pathways, free for academic use. Downloaded once into results/genesets, then used from there, '
             'so the results repeat offline.')
MERGE_HELP = ('Of each group of GO terms that share most of their genes, keeps the one most significant '
              '(clusterProfiler’s simplify). Only over-representation with clusterProfiler on GO takes it.')

# (comparison, higher, lower, figures now, figures proposed)
CMPS = [('N052611 vs N61311', 73, 26,
         ('pathways-dot-n052611-vs-n61311.png', 'pathways-bar-n052611-vs-n61311.png'),
         ('pathways-dot-n052611-vs-n61311.png', 'proposed-bar-n052611-vs-n61311.png')),
        ('N080611 vs N61311', 180, 0,
         ('pathways-dot-n080611-vs-n61311.png', 'pathways-bar-n080611-vs-n61311.png'), None),
        ('N061011 vs N61311', 39, 0,
         ('pathways-dot-n061011-vs-n61311.png', 'pathways-bar-n061011-vs-n61311.png'),
         ('proposed-dot-n061011-vs-n61311.png', 'proposed-bar-n061011-vs-n61311.png'))]


def title():
    return calm.title('Pathways', AGENT)


def head():
    return calm.ghead(*HEAD)


def sec(name, first=False):
    return f'<div class="sec{" first" if first else ""}">{name}</div>'


def line(text, cls='line muted read'):
    return f'<div class="{cls}">{text}</div>'


def help_block(name, text):
    return f'<div class="h"><b>{name}</b><span class="f">{text}</span></div>'


def foot(words, buttons, mark='circle', primary=None):
    m = {'circle': '', 'ok': ic('step.done'), 'warn': ic('warning')}[mark]
    bs = ''.join(btn(b, 'pri' if b == primary else '') for b in buttons)
    cls = 'ok' if mark == 'ok' else ''
    return f'<span class="msg"><span class="{cls}">{m}</span><span>{words}</span></span>{bs}'


def foot_running():
    return (f'<span class="msg"><span class="run"><i class="runmark"></i></span><span>Finding enriched pathways · 9s so far · last time 15s</span></span>'
            f'{btn("Stop")}')


def cmp_row(name, hi, lo, open_=False):
    chev = ic('chevron.down' if open_ else 'chevron.right')
    return (f'<div class="cmp"><span class="chev">{chev}</span><span class="nm">{name}</span>'
            f'<span class="nums"><span><b class="hi">{hi}</b> higher</span><span><b class="lo">{lo}</b> lower</span>'
            f'<span><b>{hi + lo}</b> in all</span></span></div>')


def opened(figs):
    cells = calm.fig(figs[0], 'Dot plot', AGENT) + calm.fig(figs[1], 'Bar plot', AGENT)
    return (f'<div class="opened"><div class="block cgrid">{cells}</div>'
            f'<div class="block">{calm.tables(["Higher terms", "Lower terms"])}</div></div>')


def results(open_at=0, proposed=True):
    out = ''
    for i, (name, hi, lo, now, prop) in enumerate(CMPS):
        out += cmp_row(name, hi, lo, i == open_at)
        if i == open_at:
            out += opened(prop if proposed and prop else now)
    return f'<div class="cmps">{out}</div>'


# ---------------------------------------------------------------- option A: the same page, each thing said once

def a_ready():
    main = f'''<div class="fc pw">{title()}<div class="res read">{EXPLAIN}</div>{line(COMPARES, "line read")}
      {sec("Method")}{pills(METHODS, ORA)}{line(ORA_HELP)}
      {sec("Gene sets")}{pills(SETS, "GO biological process")}{line("Works offline.")}
      {sec("Cutoffs")}
      <div class="fields"><span class="w">Terms with an adjusted p below</span><span class="field num">0.05</span></div>
      <div class="fields"><span class="w">Gene sets of</span><span class="field num">10</span><span class="w">to</span><span class="field num">500</span><span class="w">genes</span></div>
      {checkbox("Merge similar GO terms", False)}</div>'''
    return main, None, foot('Run this step to continue.', ('Find Enriched Pathways',), primary='Find Enriched Pathways')


# ---------------------------------------------------------------- option B: three rows, each with its menu

def b_rows():
    return f'''<div class="rows">
      <div class="r"><span class="k">Method</span><span class="v">{ORA}<span class="d">The changed genes against every tested gene, higher and lower apart.</span></span>{pop("Over-representation")}</div>
      <div class="r"><span class="k">Gene sets</span><span class="v">GO biological process<span class="d">Works offline.</span></span>{pop("GO biological process")}</div>
      <div class="r"><span class="k">Cutoffs</span><span class="v">Terms with an adjusted p below 0.05<span class="d">Gene sets of 10 to 500 genes · similar GO terms not merged</span></span>{pop("Cutoffs")}</div></div>'''


def b_ready():
    main = f'<div class="fc pw">{title()}<div class="res read">{EXPLAIN}</div>{line(COMPARES, "line read")}{b_rows()}</div>'
    return main, None, foot('Run this step to continue.', ('Find Enriched Pathways',), primary='Find Enriched Pathways')


def b_menu():
    notes = {'GO biological process': 'Works offline.', 'GO cellular component': 'Works offline.', 'GO molecular function': 'Works offline.',
             'KEGG pathways': 'Free for academic use. Downloaded once.', 'Reactome': 'Downloaded once.', 'WikiPathways': 'Downloaded once.',
             'Transcription factor targets': 'MSigDB’s GTRD; TRANSFAC with g:Profiler. Downloaded once.'}
    items = ''
    for s in SETS[:-1]:
        on = s == 'GO biological process'
        items += (f'<div class="mi {"on" if on else ""}"><span class="ck">{ic("check") if on else ""}</span>'
                  f'<span class="t"><span>{s}</span><span class="f lic">{notes[s]}</span></span></div>')
    menu = f'''<div class="menu" style="left:338px;top:176px;width:420px">{items}<div class="sep"></div>
      <div class="mi"><span class="ck"></span><span class="t"><span>My Own GMT File…</span></span></div></div>'''
    main = f'<div class="fc pw" style="position:relative">{title()}<div class="res read">{EXPLAIN}</div>{line(COMPARES, "line read")}{b_rows()}{menu}</div>'
    return main, None, foot('Run this step to continue.', ('Find Enriched Pathways',), primary='Find Enriched Pathways')


# ---------------------------------------------------------------- option C: the choices at the left, their help at the right

def c_choices(method=ORA, sets='GO biological process', merge=True):
    return f'''{sec("Method", True)}<div class="row">{pills(METHODS, method)}</div>
      {sec("Gene sets")}<div class="row">{pop(sets)}</div>
      {sec("Cutoffs")}<div class="line read">{CUTS if merge else CUTS.replace(", similar GO terms not merged", "")} <span class="link">Change…</span></div>'''


def c_help(gsea=False):
    if gsea:
        return f'''<div class="help">{help_block("The method: GSEA (fgsea)", GSEA_HELP)}{help_block("The gene sets: KEGG pathways", KEGG_HELP)}</div>'''
    return f'''<div class="help">{help_block("The method: " + ORA, ORA_HELP)}{help_block("The gene sets: GO biological process", GO_HELP)}
      {help_block("Merge similar GO terms", MERGE_HELP)}</div>'''


def c_ready():
    main = f'<div class="fc pw">{title()}<div class="res read">{EXPLAIN}</div>{line(COMPARES, "line read")}{c_choices()}</div>'
    return main, c_help(), foot('Run this step to continue.', ('Find Enriched Pathways',), primary='Find Enriched Pathways')


def c_cutoffs():
    main = f'''<div class="fc pw">{title()}<div class="res read">{EXPLAIN}</div>{line(COMPARES, "line read")}
      {sec("Method", True)}<div class="row">{pills(METHODS, ORA)}</div>
      {sec("Gene sets")}<div class="row">{pop("GO biological process")}</div>
      {sec("Cutoffs")}
      <div class="fields"><span class="w">Terms with an adjusted p below</span><span class="field num">0.05</span></div>
      <div class="fields"><span class="w">Gene sets of</span><span class="field num">10</span><span class="w">to</span><span class="field num">500</span><span class="w">genes</span></div>
      {checkbox("Merge similar GO terms", False)}<div class="line"><span class="link">Done</span></div></div>'''
    return main, c_help(), foot('Run this step to continue.', ('Find Enriched Pathways',), primary='Find Enriched Pathways')


def c_change():
    main = f'''<div class="fc pw">{title()}<div class="about">{ic("chevron.right")}About this step</div>
      {c_choices("GSEA (fgsea)", "KEGG pathways", merge=False)}
      <div class="ran">{RAN}</div>{results(0)}</div>'''
    notes = c_help(gsea=True) + '<div style="height:18px"></div>' + calm.look(LOOK)
    return main, notes, foot('Your changes apply when it runs again.', ('Hide Choices', 'Run Again', 'Continue'), 'ok', 'Continue')


# ---------------------------------------------------------------- every option: while it runs, and the results

def running():
    main = f'''<div class="fc pw">{title()}<div class="res read">{EXPLAIN}</div><div class="sumline">{RUNNING}</div></div>'''
    return main, None, foot_running()


def done(open_at=0):
    main = f'''<div class="fc pw">{title()}<div class="about">{ic("chevron.right")}About this step</div>
      <div class="ran">{RAN}</div>{results(open_at)}</div>'''
    return main, calm.look(LOOK), foot('Ready to continue', ('Change…', 'Run Again', 'Continue'), 'ok', 'Continue')


def done_a():
    # Option A and B after a run: the same results; Change… shows the choices above them.
    return done(0)


# ---------------------------------------------------------------- the drawings

def win(wid, rail_rows, on, step):
    main, notes, f = step
    calm.sizes(W, H, 0)
    base.PROJECT = 'airway-dexamethasone'
    return base.window(wid, calm.guide(calm.rail(rail_rows, on), main, notes, f, head()), '')


def drawings():
    return [
        ('all-running', 'Every option · while it runs', win('all-running', RAIL_RUN, 4, running()),
         'Run closes the choices; one line says what runs, as Find changed genes does since 2026-12-15 (F2).'),
        ('all-done', 'Every option · finished: what it was found with, each comparison a row, the first open', win('all-done', RAIL_DONE, 4, done(0)),
         'One line names the method and gene sets the results were found with. Each comparison is a row with its numbers; the first is open, the others folded (P2). '
         'The bar plot names its two sides and its gene sets in words; its names no longer run into each other (P4).'),
        ('all-third', 'Every option · finished, the third comparison opened', win('all-third', RAIL_DONE, 4, done(2)),
         'N061011 vs N61311 has 39 terms higher and none lower: its dot plot is one panel at the full width, so its numbers are apart, and its bar plot has no empty half (P4).'),
        ('a-ready', 'Option A · before the run, the choices in one column', win('a-ready', RAIL_BEFORE, 4, a_ready()),
         'Today’s page, each thing said once: the comparisons in one line, the method’s line under the method, KEGG’s licence out of its button, '
         'only the choices the method takes (P3). The eight gene sets stay buttons.'),
        ('b-ready', 'Option B · before the run: three rows, each with its menu', win('b-ready', RAIL_BEFORE, 4, b_ready()),
         'Method, Gene sets and Cutoffs as one group of rows: each shows its value and one line, and its menu holds the choices.'),
        ('b-menu', 'Option B · the Gene sets menu open', win('b-menu', RAIL_BEFORE, 4, b_menu()),
         'Each gene set with where it comes from; KEGG’s licence on its line. My Own GMT File… at the end.'),
        ('c-ready', 'Option C · before the run: the choices at the left, their help at the right', win('c-ready', RAIL_BEFORE, 4, c_ready()),
         'The three methods as buttons, the gene sets as a menu, the cutoffs in one line with Change…. The 30% column says what the chosen method and gene sets are, as Find changed genes’ option C does.'),
        ('c-cutoffs', 'Option C · the cutoffs’ Change… open', win('c-cutoffs', RAIL_BEFORE, 4, c_cutoffs()),
         'The three numbers and Merge similar GO terms open in place of the line; Done closes them.'),
        ('c-change', 'Option C · after the run, Change… open and other choices picked (Juanjose’s picture)', win('c-change', RAIL_DONE, 4, c_change()),
         'GSEA and KEGG picked, not run yet: the results keep the line that says they were found with over-representation on GO biological process, '
         'and the footer says the changes apply when it runs again. The help at the right is for the choices picked, above What to look at.'),
    ]


def write_drawings():
    syms = '\n'.join(f'<symbol id="i-{k}"{v}' for k, v in base.SYMS.items())
    figs = '\n'.join(base.figure(fid, t, inner, cap) for fid, t, inner, cap in drawings())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Pathways, redesigned: drawings</title>
<style>{CSS}
  .btn.dis {{ opacity: .45; }}
</style>
</head>
<body>
<!-- Drawings for docs/design/pathways-plan.md. Not a Live page. Each mockup
     is at its real size, Interface size 14, Glass off: dark on .sh, light
     under [data-gx-theme=light]. Open with #<id>-light or #<id>-dark to see
     one drawing alone (how the PNGs beside it are made). The data is GEO's
     GSE52778 (human); build.py makes this file. -->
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
