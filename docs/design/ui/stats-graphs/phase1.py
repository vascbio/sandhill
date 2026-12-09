"""Phase 1's changed screens for docs/design/stats-graphs-plan.md (statistics and graphs, phase 1: Groups).

Writes, beside this file:

- phase1-drawings.html: the screens phase 1 changes or adds after phase 0 and
  Juanjose's answers (Q1097, Q1098, Q1084 to Q1087), at their real size, dark
  by default and light under [data-gx-theme=light]; #<id>-light or #<id>-dark
  shows one alone;
- with --png, p1-<id>-light.png and p1-<id>-dark.png, made by the headless
  Chromium named in CHROME with a fresh profile folder under PROFILES (a mock
  keychain and the basic password store), as build.py makes its own.

Run it with a plain interpreter: /usr/bin/python3 -I phase1.py

It draws with build.py's pieces (Explore a Table's two columns, the grid, the
white figure) and western-qpcr/build.py's window, buttons and notes column.
The data is build.py's made-up human study (PSA in the medium of LNCaP cells
in five experiments), and every number shown is worked out from it: the SD
ratio limit is Hartley's (the largest of three variances over the smallest,
4 degrees of freedom each, at 95%: 15.46, published as 15.5; its square root,
3.9, for SDs), and Friedman's smallest p with five experiments is the rank
sums' (0.0016, 0.0031 after Holm's for two comparisons) against Wilcoxon's
signed-rank's 0.0625.
"""

import importlib.util
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location('stats_build', os.path.join(HERE, 'build.py'))
b = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(b)
wq = b.wq
ic, btn, cbx, field, table, chk, foot, figure, cell = wq.ic, wq.btn, wq.cbx, wq.field, wq.table, wq.chk, wq.foot, wq.figure, wq.cell
fact, facts_col, explore, pills, opt, num, pword = b.fact, b.facts_col, b.explore, b.pills, b.opt, b.num, b.pword
GROUPS, NPG, EXPS, PSA, RAW, LOG = b.GROUPS, b.NPG, b.EXPS, b.PSA, b.RAW, b.LOG
PROJECT, HEAD, TABS = b.PROJECT, b.HEAD, b.TABS

CSS = b.CSS + r'''
  .btn.off { opacity: .45; }
  /* ---- Phase 1: a cell being typed into, cells the paste reader would not guess ---- */
  table.gr td.edit { box-shadow: inset 0 0 0 2px var(--acc); background: var(--bg, #fff); text-align: left; color: var(--text); }
  table.gr td.edit .caret { display: inline-block; width: 1px; height: 14px; background: var(--acc); vertical-align: -2px; margin-left: 1px; }
  table.gr td.mark { box-shadow: inset 0 0 0 1px var(--warn); color: var(--warn); text-align: left; }
  table.gr td.gap { background: repeating-linear-gradient(135deg, transparent 0 5px, var(--ink6) 5px 6px); }
  .keys { color: var(--gmu); max-width: 640px; }
  .keys kbd { font: inherit; padding: 0 4px; border-radius: 4px; background: var(--ink6); color: var(--text); white-space: nowrap; }
  .dim { opacity: .45; }
  .busy { display: inline-flex; align-items: center; gap: 6px; color: var(--gmu); }
  .busy i { width: 12px; height: 12px; border-radius: 50%; border: 1.5px solid var(--ink20, rgba(127,127,127,.3)); border-top-color: var(--acc); display: inline-block; }
  .stop { border: .5px solid var(--hair); border-left: 2px solid var(--warn); border-radius: 6px; padding: 6px 8px; display: flex; flex-direction: column; gap: 2px; }
  .stop b { font-weight: 600; }
  /* ---- The script and the methods ---- */
  .mbox { border: .5px solid var(--hair); border-radius: 12px; padding: 8px 10px; display: flex; flex-direction: column; gap: 6px; max-width: 820px; }
  .mbox .h { display: flex; align-items: center; gap: 6px; font-weight: 600; }
  .mbox p { margin: 0; line-height: 19px; }
  pre.code { margin: 0; padding: 8px 10px; border-radius: 8px; background: var(--ink3); font: 12px/17px "SF Mono", Menlo, monospace; white-space: pre; overflow: hidden; }
  pre.code .c { color: var(--gmu); }
  pre.code .s { color: #b5562f; }
  [data-gx-theme=light] pre.code .s { color: #a04a1f; }
  /* ---- The plot window and its Save column (app/src/plot_window/ui.rs: the figure, then 260 points) ---- */
  .pw { display: flex; flex-direction: column; border-radius: 12px; overflow: hidden; box-shadow: 0 0 0 .5px var(--hair), 0 18px 40px rgba(0,0,0,.35); background: var(--mid); }
  .pwt { height: 32px; display: flex; align-items: center; gap: 8px; padding: 0 12px; border-bottom: 1px solid var(--line); background: var(--chrome); }
  .pwt .lights2 { display: inline-flex; gap: 8px; }
  .pwt .lights2 i { width: 12px; height: 12px; border-radius: 50%; display: inline-block; background: #ff5f57; }
  .pwt .lights2 i:nth-child(2) { background: #febc2e; }
  .pwt .lights2 i:nth-child(3) { background: #28c840; }
  .pwt .t { flex: 1; text-align: center; font-weight: 600; }
  .pwb { flex: 1; display: flex; min-height: 0; }
  .pwfig { flex: 1; display: flex; align-items: center; justify-content: center; background: var(--ink3); }
  .pwcol { width: 280px; flex: none; background: var(--chrome); border-left: 1px solid var(--line); padding: 10px 12px; display: flex; flex-direction: column; gap: 6px; }
  .pwcol .og { font-weight: 600; padding-top: 6px; }
  .pwcol .orow { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; min-height: 23px; }
  .pwcol .mu2 { color: var(--gmu); font-size: 12px; line-height: 16px; }
  .cap2 { display: inline-flex; border-radius: 7px; background: var(--ink6); padding: 2px; gap: 2px; }
  .cap2 span { padding: 1px 8px; border-radius: 5px; }
  .cap2 span.on { background: var(--mid); box-shadow: 0 0 0 .5px var(--hair); font-weight: 600; }
  .wopt { display: flex; flex-direction: column; gap: 2px; }
  .wrow { display: flex; align-items: center; gap: 6px; min-height: 22px; }
  .wrow .mu2 { margin-left: auto; }
  .pwfig svg.fig { width: 100%; height: 100%; display: block; }
'''

SD = [wq.sd(c) for c in RAW['cols']]
LSD = [wq.sd(c) for c in LOG['cols']]
LIMIT = 3.9  # Hartley's 95% point for 3 variances on 4 degrees of freedom, 15.5; its square root


def grid(rows, sel=None, edit=None, marks=(), gaps=(), name='psa-elisa', note='typed in Sandhill'):
    """build.py's grid, with a cell being typed into (edit=(i, j, text)), cells marked (marks) and empty cells shown as gaps."""
    widths = [64, 78, 96, 118]
    cg = '<col style="width:30px">' + ''.join(f'<col style="width:{c}px">' for c in widths) + '<col style="width:44px">'
    th = '<th class="no"></th><th class="l"></th>' + ''.join(f'<th><i class="dot" style="background:{NPG[g]}"></i>{g}</th>' for g in GROUPS)
    th += f'<th class="new">{ic("add", "s12")}</th>'
    body = ''
    for i, r in enumerate(rows):
        tds = f'<td class="no">{i + 1}</td><td class="rn">{r[0]}</td>'
        for j, v in enumerate(r[1:]):
            if edit and (i, j) == edit[:2]:
                tds += f'<td class="edit">{edit[2]}<span class="caret"></span></td>'
            elif (i, j) in marks:
                tds += f'<td class="mark">{v}</td>'
            elif (i, j) in gaps:
                tds += '<td class="gap"></td>'
            else:
                tds += f'<td{" class=sel" if sel == (i, j) else ""}>{v}</td>'
        body += f'<tr>{tds}<td></td></tr>'
    body += f'<tr><td class="no">{len(rows) + 1}</td><td class="rn"></td>' + '<td></td>' * 4 + '</tr>'
    total = 30 + sum(widths) + 44
    bar = (f'<div class="gridbar"><span class="nm">{name}</span><span class="mu">{note}</span><span class="grow"></span>'
           f'{btn("Paste")}{btn("Import…")}</div>')
    return f'<div class="gridbox" style="width:{total + 1}px">{bar}<table class="gr" style="width:{total}px"><colgroup>{cg}</colgroup><tr>{th}</tr>{body}</table></div>'


def psa_rows():
    return [[EXPS[i]] + [num(v) for v in row] for i, row in enumerate(PSA)]


KEYS = ('<div class="keys">Type to replace what is in a cell. <kbd>Return</kbd> keeps it and goes down, <kbd>Tab</kbd> goes right, the arrows move, '
        '<kbd>Esc</kbd> puts back what was there. Double-click a cell to change part of it. <kbd>⌘V</kbd> pastes from the cell picked; <kbd>⌘Z</kbd> '
        'undoes a change, a whole paste at once.</div>')

FACTS = b.PSA_FACTS_DONE


def warn_spread():
    return (f'<div class="ck"><span class="warn">{ic("warning", "s12")}</span><span>The groups do not vary alike: R1881’s values spread {SD[1] / SD[0]:.1f} times '
            f'wider than Vehicle’s (SD {SD[1]:.1f} against {SD[0]:.1f} ng/mL). Three groups of 5 that truly vary alike spread more than {LIMIT:.1f} times apart only 1 '
            f'time in 20, and this test assumes one spread for all. Values that differ by multiplying do this: as ratios the three spreads are alike ({LSD[0]:.2f}, '
            f'{LSD[1]:.2f} and {LSD[2]:.2f} doublings).<br><span class="btn" style="margin-top:4px">Compare Ratios</span></span></div>')


def results_checks():
    return (warn_spread()
            + chk('ok', '5 experiments, every group in each: the test compares the groups inside each experiment, so a high day and a low day do not count as noise.')
            + chk('ok', '2 comparisons, both with Vehicle. Dunnett’s test keeps the chance of any false alarm at 5% across the two.')
            + chk('ok', '5 values in a group are too few for a test of their shape to tell anything; the dots show no value far from the rest.')
            + chk('ok', 'No value left out.'))


# ---------------------------------------------------------------- the drawings


def typing():
    """The result, with a number being changed beside it (Q1071, Q1087)."""
    (d1, a1, b1, p1), (d2, a2, b2, p2) = RAW['cmp']
    sent = (f'<span class="line1 sent dim">R1881 is {d1:.1f} ng/mL above Vehicle (95% interval {a1:.1f} to {b1:.1f}, {pword(p1)}). With enzalutamide added it is {d2:.1f} '
            f'above ({num(a2)} to {b2:.1f}, {pword(p2)}): by this test it cannot be told from Vehicle.</span>')
    main = ('<div class="gtitle">Compare groups</div>'
            '<div class="prose line1">Each group with Vehicle, inside each experiment. One row is one experiment, so a group is 5 values.</div>'
            + sent +
            '<div class="busy"><i></i><span>Exp 4’s R1881 is being changed: the result is worked out again half a second after you stop typing.</span></div>'
            f'<div class="split" style="gap:12px"><div class="dim">{cell(b.fig_groups("linear"), "PSA by group", 392, btn("Options…"))}</div>'
            f'<div style="display:flex;flex-direction:column;gap:6px;padding-top:4px">{grid(psa_rows(), edit=(3, 1, "23.4"))}{KEYS}</div></div>'
            f'<div class="prose dim" style="max-width:none">{b.anova_line(False)}</div>'
            f'<div class="dim">{b.result_table(False)}</div>')
    notes = wq.notes_col(1, results_checks(), 'the grey lines. Each joins one experiment: R1881 + Enza is above Vehicle in all five, yet p is 0.08. When every '
                         'experiment agrees and the test does not, look at the warning above.')
    ft = foot('ring', 'Changing a number: the result follows when you stop typing.', [btn('Change…'), btn('Script and Methods…')])
    return explore('p1-typing', PROJECT, HEAD, [], facts_col([('psa-elisa', True)], FACTS), main, notes, ft, TABS)


def paste():
    """A paste from Excel with four cells the reader will not guess."""
    rows = psa_rows()
    rows[1][1] = '&lt;0.5'
    rows[2][3] = 'n.d.'
    rows[3][3] = '10-Mar'
    rows[4][2] = '30.2 / 29.8'
    marks = {(1, 0), (2, 2), (3, 2), (4, 1)}
    main = ('<div class="gtitle">Your numbers</div>'
            '<div class="prose line1">15 cells pasted from Excel: 3 columns with a name over each, 5 rows with a name before each. 11 are numbers; 4 are not, '
            'and Sandhill does not guess what they mean. Each is marked here and said in the notes.</div>'
            + grid(rows, marks=marks) + KEYS)
    checks = (chk('warn', 'Exp 2, Vehicle: “&lt;0.5” is not a number. It may mean below what the kit can measure. Type the value to use, or Leave Out… with the reason.')
              + chk('warn', 'Exp 3, R1881 + Enza: “n.d.” is not a number. Type one, or Leave Out… with the reason.')
              + chk('warn', 'Exp 4, R1881 + Enza: Excel turned this into a date (10 March). If it was 10.3, type 10.3.')
              + chk('warn', 'Exp 5, R1881: two numbers in one cell (30.2 and 29.8). If they are repeats of one sample, type their mean; if they are two '
                    'experiments, give each a row.')
              + chk('ok', 'The other 11 read as numbers, with a dot for decimals throughout.')
              + chk('ok', 'Every group has a name over its column; the rows are named Exp 1 to Exp 5.'))
    notes = wq.notes_col(4, checks, 'the marked cells. Nothing is turned into a number by itself: a value left out stays in the table, struck through, and the methods '
                         'say which and why.')
    fcol = facts_col([('psa-elisa', True)], fact('Table', 'Measurements by group', 'you said')
                     + fact('Groups', 'Vehicle, R1881, R1881 + Enza', 'found in the table: the columns')
                     + fact('One row is', 'One experiment, in every group', 'you said') + fact('Compare with', 'Vehicle', 'found in the table: the first column')
                     + fact('Values', 'PSA in the medium, ng/mL', 'you said'))
    ft = foot('warn', '4 cells are not numbers yet. Compare Groups waits for them.', [btn('Leave Out…'), btn('Compare Groups', 'off')])
    return explore('p1-paste', PROJECT, 'Explore a Table · measurements by group · 3 groups, 5 rows · on This Mac', [], fcol, main, notes, ft, TABS)


def results():
    """The approved result, its warning now measured against the groups' sizes (Q1086)."""
    ft = foot('warn', '2 comparisons with Vehicle. 1 warning: the groups do not vary alike.', [btn('Change…'), btn('Script and Methods…')])
    notes = wq.notes_col(1, results_checks(), 'the grey lines. Each joins one experiment: R1881 + Enza is above Vehicle in all five, yet p is 0.08. When every '
                         'experiment agrees and the test does not, look at the warning above.')
    return explore('p1-results', PROJECT, HEAD, [], facts_col([('psa-elisa', True)], FACTS), b.results_main(), notes, ft, TABS)


def gap():
    """One experiment lacks a group (a matched table with a gap), in phase 1 with nothing installed."""
    rows = psa_rows()
    rows[3][3] = ''
    main = ('<div class="gtitle">Your numbers</div>'
            '<div class="prose line1">14 numbers: Exp 4 has none for R1881 + Enza.</div>'
            + grid(rows, gaps={(3, 2)}) +
            '<div class="stop" style="max-width:640px"><b>Exp 4 lacks R1881 + Enza</b><span class="mu">The test compares the groups inside each experiment, so it '
            'uses the 4 experiments that have every group. Exp 4 still shows in the figure, and the methods say it was left out of the test and why.</span></div>')
    checks = (chk('warn', 'Exp 4 has no value for R1881 + Enza, so 4 experiments are tested, not 5. Type the value if it exists.')
              + chk('ok', 'Every other experiment has every group.')
              + chk('ok', 'Vehicle is taken as the group the others are compared with: it is the first column.'))
    notes = wq.notes_col(1, checks, 'Exp 4’s row. A test that keeps every value of an experiment with a gap (a mixed model) needs R packages Sandhill does not '
                         'install yet.')
    ft = foot('warn', '1 warning: Exp 4 lacks a value, so 4 experiments are tested.', [btn('Compare Groups', 'pri')])
    return explore('p1-gap', PROJECT, 'Explore a Table · measurements by group · 3 groups, 5 rows · on This Mac', [],
                   facts_col([('psa-elisa', True)], FACTS), main, notes, ft, TABS)


def repeats():
    """What one row is, answered Repeats of one sample: nothing can be tested (section 2)."""
    q = ('<div class="qbox" style="max-width:640px"><span class="h">What is one row?</span>'
         + opt(False, 'A separate sample each time', 'Row 1 of Vehicle has nothing to do with row 1 of R1881: different animals, people or cultures. 15 samples.')
         + opt(False, 'One experiment, with every group in it', 'Each row was done together on one day, or comes from one person. 5 experiments.')
         + opt(True, 'Repeats of one sample', 'The rows are wells or fields of the same culture. They are averaged first and count as one value.')
         + '<div class="stop"><b>Nothing can be tested</b><span class="mu">Each group is then one sample measured 5 times: there is no second sample to '
           'tell a difference between groups from a difference between cultures. More experiments are needed (other days, other cultures), each as a row of its '
           'own, not another test.</span></div></div>')
    rows = [[f'Well {k}'] + [num(v) for v in row] for k, row in zip('ABCDE', PSA)]
    main = ('<div class="gtitle">Your numbers</div>'
            '<div class="prose line1">15 numbers: 3 columns with a name over each, 5 rows named Well A to Well E.</div>'
            + grid(rows) + q)
    fcol = facts_col([('psa-elisa', True)], fact('Table', 'Measurements by group', 'you said') + fact('Groups', 'Vehicle, R1881, R1881 + Enza', 'found in the table: the columns')
                     + fact('One row is', 'Repeats of one sample', 'you said', open_=True) + fact('Compare with', 'Vehicle', 'found in the table: the first column')
                     + fact('Values', 'PSA in the medium, ng/mL', 'you said'))
    checks = chk('warn', 'Each group is one sample: its 5 wells are averaged into one value, and one value in a group cannot be tested.')
    notes = wq.notes_col(1, checks, 'the rows’ names. Sandhill guessed repeats because they are named Well A to Well E. If the wells came from different days or '
                         'cultures, they are experiments: pick the second answer.')
    ft = foot('warn', 'Can’t test: each group is one sample measured 5 times.', [btn('Compare Groups', 'off')])
    return explore('p1-repeats', PROJECT, 'Explore a Table · measurements by group · 3 groups, 5 rows · on This Mac', [], fcol, main, notes, ft, TABS)


def choose():
    """Change… for phase 1: Friedman's followed by the rank sums, no mixed model yet, Tukey–Kramer named (Q1097, Q1098, Q1084)."""
    main = ('<div class="gtitle">Compare groups: the test</div>'
            '<div class="prose line1">Sandhill picks the test from what the table is. Change an answer and the suggestion follows; the other tests that fit are '
            'under it, each with when to use it.</div>'
            f'<div class="frow"><span class="lbl">Compare</span>{pills(["Each group with Vehicle", "Every pair", "Chosen pairs…"], 0)}</div>'
            f'<div class="frow"><span class="lbl">As</span>{pills(["Differences, as measured", "Ratios"], 1)}'
            '<span class="mu">Ratios: “how many times higher”. For amounts, concentrations and intensities.</span></div>'
            '<div class="sug" style="max-width:760px"><span class="h">ANOVA with the experiment as a block, then Dunnett’s test<span class="tagg">Suggested</span></span>'
            '<ul><li>Three groups, so one test of all three first (ANOVA), not three t-tests.</li>'
            '<li>One row is one experiment, so each group is compared inside its experiment (the block).</li>'
            '<li>Each group with Vehicle: Dunnett’s test, made for comparing with one control. Its p is worked out exactly: the same on every run.</li>'
            '<li>As ratios: the values are compared as doublings (log2), and the answer is said as “times Vehicle”.</li></ul></div>'
            '<div class="sub">Other tests that fit this table</div>'
            + opt(False, 'Friedman’s test, then each group with Vehicle by the ranks inside each experiment',
                  'Uses only the order of the values inside each experiment. For values with a few far from the rest. It sees less: with 5 experiments the '
                  'smallest p it can give a comparison is 0.003.')
            + opt(False, 'One-way ANOVA, then Dunnett’s test, without the experiments',
                  'Treats the 15 values as 15 separate samples. A high day and a low day then count as noise, and real differences are harder to see.')
            + '<div class="sub">Tests that do not fit, and why</div>'
            + opt(False, 'Welch’s t-test, the paired t-test, Mann–Whitney', 'For two groups; this table has three.', off=True)
            + opt(False, 'Tukey’s test (Tukey–Kramer when the groups differ in size)', 'For every pair with every other; you asked for each group with Vehicle. '
                  'Pick Every pair above to use it.', off=True)
            + opt(False, 'Every value with the experiment as a grouping (a mixed model)', 'For when an experiment lacks a group. It needs R packages Sandhill '
                  'does not install yet; here every experiment has every group, so it would give the same answer as the suggested test.', off=True))
    notes = ('<div class="look"><b>How Sandhill chose</b><span>From four facts in What we know: how many groups (3), what one row is (one experiment), which group the '
             'others are compared with (Vehicle), and whether differences or ratios are asked for.</span></div>'
             '<div class="look" style="margin-top:8px"><b>Nothing to install</b><span>Every test here is R’s own or Sandhill’s, run in this session’s R.</span></div>'
             '<div class="look" style="margin-top:8px"><b>The words</b><span>ANOVA: one test of whether any group differs. Block: something that makes values go up '
             'and down together, such as the day. p: how often a difference this large would turn up if the treatments did nothing.</span></div>')
    ft = foot('ring', 'Nothing changes until you choose.', [btn('Cancel'), btn('Use This Test', 'pri')])
    return explore('p1-choose', PROJECT, HEAD, [], facts_col([('psa-elisa', True)], FACTS), main, notes, ft, TABS)


def save():
    """The plot window's Save with TIFF and the named widths (Q1076), for every figure Sandhill draws."""
    fig = b.fig_groups('linear', w=420, h=330)
    col = ('<div class="og" style="padding-top:0">Format</div>'
           '<div class="orow"><span class="cap2"><span>PNG</span><span>SVG</span><span>PDF</span><span class="on">TIFF</span></span></div>'
           '<div class="mu2">TIFF: compressed without loss, colours in RGB.</div>'
           '<div class="og">Width</div><div class="wopt">'
           + ''.join(f'<div class="wrow"><i class="rad{" on" if on else ""}"></i><span>{t}</span><span class="mu2">{mm}</span></div>'
                     for t, mm, on in [('One column', '89 mm', True), ('One and a half columns', '120 mm', False), ('Two columns', '183 mm', False),
                                       ('Typed', 'your own', False)]) + '</div>'
           f'<div class="orow"><span class="mu2" style="width:56px">Height</span>{field("70", style="width:56px")}<span class="mu2">mm</span></div>'
           '<div class="mu2">Text will measure 7 points at this width. Nature asks for 5 to 7.</div>'
           '<div class="og">Resolution</div>'
           f'<div class="orow">{pills(["300", "600", "1,200"], 1)}<span class="mu2">dots per inch</span></div>'
           '<div class="mu2">PDF and SVG need none: their lines and text stay sharp at any size, and a journal can edit the text.</div>'
           '<div class="og">Save to</div>'
           f'<div class="orow"><span class="mu2" style="width:56px">Folder</span>{field("results/figures", style="width:112px")}{btn("Choose…")}</div>'
           f'<div class="orow"><span class="mu2" style="width:56px">File name</span>{field("psa-by-group.tiff", style="width:150px")}</div>'
           '<div class="grow"></div>'
           f'<div class="orow">{btn("Save", "pri")}</div>')
    body = (f'<div class="pw" style="width:940px;height:700px"><div class="pwt"><span class="lights2"><i></i><i></i><i></i></span><span class="t">Plot · PSA by group</span>'
            f'<span style="width:52px"></span></div><div class="pwb"><div class="pwfig"><div style="width:420px;height:330px;background:#fff;border-radius:2px">{fig}</div></div>'
            f'<div class="pwcol">{col}</div></div></div>')
    return f'<div class="sh" style="padding:24px;display:inline-block">{body}</div>'


SCRIPT = '''<span class="c"># Compare groups, as Sandhill ran it on 2026-12-09. Change the arguments and run again;</span>
<span class="c"># it writes into results/redrawn/, never over what Sandhill saved.</span>
source(<span class="s">"scripts/sandhill-stats.R"</span>)
compare_groups(
  table = <span class="s">"tables/psa-elisa.tsv"</span>,
  groups = c(<span class="s">"Vehicle"</span>, <span class="s">"R1881"</span>, <span class="s">"R1881 + Enza"</span>),
  one_row_is = <span class="s">"experiment"</span>,       <span class="c"># or "sample", "repeat"</span>
  compare_with = <span class="s">"Vehicle"</span>,        <span class="c"># or "every pair", or a list of pairs</span>
  compare_as = <span class="s">"differences"</span>,      <span class="c"># or "ratios"</span>
  test = <span class="s">"anova with a block"</span>,     <span class="c"># what Sandhill ran</span>
  comparisons = <span class="s">"dunnett"</span>,
  left_out = NULL,
  <span class="c"># How it looks (Options… in Sandhill).</span>
  kind = <span class="s">"dots"</span>, line = <span class="s">"mean"</span>, bar = <span class="s">"95% interval"</span>, marks = <span class="s">"p"</span>,
  colours = c(Vehicle = <span class="s">"#E64B35"</span>, R1881 = <span class="s">"#4DBBD5"</span>, `R1881 + Enza` = <span class="s">"#00A087"</span>),
  text_size = 13, axis = <span class="s">"even"</span>, axis_name = <span class="s">"PSA in the medium (ng/mL)"</span>,
  file = <span class="s">"results/redrawn/psa-by-group.pdf"</span>, width_mm = 89, height_mm = 70
)'''

METHODS = ('PSA in the medium was measured in 5 independent experiments, each with every group. Values were compared as measured. Groups were compared '
           'with Vehicle by ANOVA with the experiment as a block, followed by Dunnett’s test (two-sided; its p-values and intervals worked out exactly, by '
           'numerical integration). Figures show every experiment, the mean and its 95% confidence interval. No value was left out. R 4.6.2; ggplot2 4.0.5; '
           'PubOmixR 0.3.5; Sandhill 0.1.0.')


def methods():
    """Script and Methods…, in the step’s place as Options… is (section 5)."""
    main = ('<div class="gtitle">Script and methods · Compare groups</div>'
            f'<div class="mbox"><span class="h">Methods<span class="grow"></span>{btn("Copy")}</span><p>{METHODS}</p>'
            '<span class="mu">Written by Sandhill from what ran, never by an AI. It also goes to methods.txt on Export….</span></div>'
            f'<div class="mbox"><span class="h">Script<span class="mu" style="font-weight:400">scripts/psa-elisa-compare.R</span><span class="grow"></span>'
            f'{btn("Copy")}{btn("Save to Project")}</span><pre class="code">{SCRIPT}</pre>'
            '<span class="mu">scripts/sandhill-stats.R is a copy of the code Sandhill ran, saved beside it, so the two cannot drift.</span></div>')
    notes = ('<div class="look"><b>What it needs</b><span>R 4.6 or later. The tests use R alone; the figure needs ggplot2. It runs outside Sandhill and gives '
             'the same comparisons.tsv.</span></div>'
             '<div class="look" style="margin-top:8px"><b>References</b><span>R Core Team (2026), R: A Language and Environment for Statistical Computing. '
             'Dunnett CW (1955), A multiple comparison procedure for comparing several treatments with a control, Journal of the American Statistical '
             'Association 50:1096–1121. Wickham H (2016), ggplot2. Each package’s own citation follows when it is used.</span></div>')
    ft = foot('ok', 'Nothing here changes the result.', [btn('Done', 'pri')])
    return explore('p1-methods', PROJECT, HEAD, [], facts_col([('psa-elisa', True)], FACTS), main, notes, ft, TABS)


def drawings():
    return [
        ('p1-typing', 'Typing straight into a cell, with the result beside it', typing(),
         'Q1087 and Q1071: the cell picked takes the typing at once, as in Excel; the keys are said under the grid. The result dims and is worked out again '
         'half a second after the typing stops.'),
        ('p1-paste', 'A paste with cells Sandhill will not guess', paste(),
         'Section 2’s reader: four cells are not numbers (“&lt;0.5”, “n.d.”, a date Excel made, two numbers in one cell). Each is marked in the grid and said in '
         'the notes with what to do; the test waits for them.'),
        ('p1-results', 'The result: the spread warning measured against the groups’ sizes', results(),
         'Q1086: the approved result, its warning now saying how far apart three groups of 5 spread by chance alone (3.9 times, 1 time in 20), against R1881’s '
         '7.1 times.'),
        ('p1-gap', 'One experiment lacks a group', gap(),
         'Matched rows with a gap, with nothing installed in phase 1 (Q1084): the experiments with every group are tested and the gap is said.'),
        ('p1-repeats', 'What one row is: repeats of one sample', repeats(),
         'The third answer, with only repeats in the table: Sandhill says nothing can be tested and what would make a test possible.'),
        ('p1-choose', 'Change…: the tests phase 1 offers', choose(),
         'Friedman’s test followed by the ranks inside each experiment; Tukey–Kramer named; the mixed model shown but not offered, since phase 1 installs '
         'nothing; Dunnett’s p the same on every run.'),
        ('p1-save', 'The plot window’s Save: TIFF and widths by name', save(),
         'Q1076, for every figure Sandhill draws: TIFF beside PNG, SVG and PDF, a width by a journal’s columns, the resolution, and the size the text will '
         'have.'),
        ('p1-methods', 'Script and Methods…', methods(),
         'Section 5: the methods paragraph written from what ran, and the script that runs it again outside Sandhill.'),
    ]


def write_drawings():
    figs = ''.join(figure(fid, title, inner, cap) for fid, title, inner, cap in drawings())
    syms = ''.join(f'<symbol id="i-{k}"{v}' for k, v in wq.SYMS.items())
    doc = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Statistics and graphs, phase 1: the changed screens</title>
<style>{CSS}
</style>
</head>
<body>
<!-- Phase 1's changed screens for docs/design/stats-graphs-plan.md. Not a Live
     page. Each mockup at its real size, Interface size 14, Glass off: dark on
     .sh, light under [data-gx-theme=light]. #<id>-light or #<id>-dark shows one
     alone. The data is made up, on a human study; phase1.py makes this file. -->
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
    out = os.path.join(HERE, 'phase1-drawings.html')
    open(out, 'w', encoding='utf-8').write(doc)
    print('wrote', out, len(doc))


def write_pngs(only=None):
    chrome = os.environ.get('CHROME')
    profiles = os.environ.get('PROFILES')
    if not chrome or not profiles:
        sys.exit('--png needs CHROME (a headless Chromium) and PROFILES (a folder for fresh profiles)')
    url = 'file://' + os.path.join(HERE, 'phase1-drawings.html')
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
            subprocess.run([chrome, *flags, f'--user-data-dir={profile}', '--force-device-scale-factor=1.25', f'--window-size={mw},{mh}',
                            f'--screenshot={out}', f'{url}#{one}'], check=True, capture_output=True, timeout=90)
            print(out, f'{mw}x{mh}')


if __name__ == '__main__':
    write_drawings()
    if '--png' in sys.argv:
        write_pngs([a for a in sys.argv[1:] if not a.startswith('--')])
